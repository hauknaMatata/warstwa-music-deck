"""Warstwa Music Deck - apka na PC (Windows). Czyta z systemu, co teraz gra (Spotify, Apple Music,
YouTube Music, cokolwiek), rysuje ekran w wybranym motywie i wysyla go do decka po USB.
Klawisze decka = poprzedni / play-pauza / nastepny. Ikonka przy zegarze: motyw, jezyk, autostart.

Bezpieczenstwo: bez praw administratora, bez internetu, bez zbierania danych. Laczy sie tylko z deckiem,
ktory przejdzie sprawdzenie autentycznosci (device.py). Ustawienia i log w %APPDATA%\\WarstwaDeck.
"""
import asyncio, ctypes, datetime, io, json, logging, os, sys, threading, time
from logging.handlers import RotatingFileHandler

import numpy as np
from PIL import Image, ImageDraw

import device, themes
from grafiki import SKULL
from vendor_public import VENDOR_PUBLIC_KEY

APP = "Warstwa Music Deck"
DATA = os.path.join(os.environ.get("APPDATA", os.path.expanduser("~")), "WarstwaDeck")
SETTINGS = os.path.join(DATA, "settings.json")
MEDIA_KEYS = {"prev": 0xB1, "play": 0xB3, "next": 0xB0}
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
log = logging.getLogger("warstwa")


# ---------------- ustawienia ----------------
class Settings:
    def __init__(self):
        self.lock = threading.Lock()
        self.theme, self.lang = themes.DEFAULT, "pl"
        self.status = "szukam decka..."
        self.redraw = True                      # przerysuj caly ekran przy nastepnej klatce
        self.lang_to_deck = None                # jezyk do wyslania na deck
        try:
            with open(SETTINGS, encoding="utf-8") as f:
                d = json.load(f)
            if d.get("theme") in themes.THEMES:     # tylko znane wartosci - plik mogl zostac zmieniony recznie
                self.theme = d["theme"]
            if d.get("lang") in ("pl", "en"):
                self.lang = d["lang"]
        except (OSError, ValueError, AttributeError):
            pass

    def save(self):
        os.makedirs(DATA, exist_ok=True)
        tmp = SETTINGS + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump({"theme": self.theme, "lang": self.lang}, f)
        os.replace(tmp, SETTINGS)               # zapis atomowy - przerwany zapis nie psuje ustawien

    def set(self, theme=None, lang=None, from_deck=False):
        with self.lock:
            if theme in themes.THEMES:
                self.theme = theme
            if lang in ("pl", "en") and lang != self.lang:
                self.lang = lang
                if not from_deck:
                    self.lang_to_deck = lang
            self.redraw = True
            self.save()


# ---------------- co teraz gra (Windows) ----------------
async def thumbnail(ref):
    from winsdk.windows.storage.streams import Buffer, InputStreamOptions
    stream = await ref.open_read_async()
    size = min(stream.size, 8 * 1024 * 1024)            # okladka max 8 MB
    buf = Buffer(size)
    await stream.read_async(buf, size, InputStreamOptions.READ_AHEAD)
    im = Image.open(io.BytesIO(bytes(memoryview(buf)[:buf.length])))
    im.thumbnail((600, 600))                            # zabezpieczenie przed ogromnymi obrazkami
    return im.convert("RGB")


async def now_playing(mgr, cache):
    s = next((x for x in mgr.get_sessions() if x.get_playback_info().playback_status == 4),
             mgr.get_current_session())
    if not s:
        return None
    p = await s.try_get_media_properties_async()
    t = s.get_timeline_properties()
    playing = s.get_playback_info().playback_status == 4
    end = (t.end_time - t.start_time).total_seconds()
    pos = (t.position - t.start_time).total_seconds()
    if playing and end > 0:     # system podaje pozycje tylko przy zdarzeniach - doliczamy czas od wtedy
        pos += (datetime.datetime.now(datetime.timezone.utc) - t.last_updated_time).total_seconds()
    key = (p.title, p.artist)
    if cache.get("key") != key:
        cache.update(key=key, cover=None, tries=4)
    if cache["tries"] and p.thumbnail:
        cache["tries"] -= 1
        try:
            cache["cover"] = await thumbnail(p.thumbnail)
        except Exception as e:
            log.info("okladka: %r", e)
    artist = (p.artist or "").split(" — ")[0]           # Apple Music podaje "wykonawca — album"
    return dict(title=(p.title or "")[:200], artist=artist[:200], cover=cache["cover"], playing=playing,
                pos=min(max(pos, 0), max(end, 0)), end=max(end, 0))


# ---------------- obraz ----------------
def rgb565(im):
    a = np.asarray(im.convert("RGB")).astype(np.uint16)
    return ((a[..., 0] >> 3) << 11 | (a[..., 1] >> 2) << 5 | a[..., 2] >> 3).astype("<u2")


def dirty(new, old):
    """Najmniejszy prostokat (x, y, w, h) obejmujacy zmienione piksele albo None."""
    if old is None:
        return 0, 0, device.W, device.H
    diff = new != old
    ys, xs = np.flatnonzero(diff.any(1)), np.flatnonzero(diff.any(0))
    return (int(xs[0]), int(ys[0]), int(xs[-1] - xs[0] + 1), int(ys[-1] - ys[0] + 1)) if len(ys) else None


def press(key):
    vk = MEDIA_KEYS[key]
    ctypes.windll.user32.keybd_event(vk, 0, 0, 0)
    ctypes.windll.user32.keybd_event(vk, 0, 2, 0)


# ---------------- glowna petla ----------------
async def run(cfg, stop):
    from winsdk.windows.media.control import GlobalSystemMediaTransportControlsSessionManager as Manager
    mgr = await Manager.request_async()
    rejected = {}                                       # port -> czas odrzucenia (nieoryginalny deck)

    def on_event(ev):
        if ev in MEDIA_KEYS:
            press(ev)
        elif ev in ("lang_pl", "lang_en"):
            cfg.set(lang=ev[-2:], from_deck=True)

    while not stop.is_set():
        ports = [p for p in device.candidate_ports() if time.time() - rejected.get(p, 0) > 30]
        if not ports:
            cfg.status = "szukam decka..."
            await asyncio.sleep(3)
            continue
        port = ports[0]
        try:
            with device.Deck(port, VENDOR_PUBLIC_KEY, on_event) as deck:
                cfg.status = "polaczono: " + deck.device_id
                log.info("polaczono %s (%s)", port, deck.device_id)
                deck.set_language(cfg.lang)
                last, cache = None, {}
                while not stop.is_set():
                    with cfg.lock:
                        if cfg.redraw:
                            cfg.redraw, last = False, None
                        if cfg.lang_to_deck:
                            deck.set_language(cfg.lang_to_deck)
                            cfg.lang_to_deck = None
                        theme, lang = cfg.theme, cfg.lang
                    frame = rgb565(themes.render(theme, await now_playing(mgr, cache), lang))
                    rect = dirty(frame, last)
                    if rect:
                        deck.send(frame, rect)
                        last = frame
                    for _ in range(10):                 # 0.5 s do nastepnej klatki, klawisze co 50 ms
                        deck.poll()
                        await asyncio.sleep(0.05)
        except device.NotGenuine as e:
            rejected[port] = time.time()
            cfg.status = "to nie jest oryginalny deck"
            log.warning("%s: %s", port, e)
        except Exception as e:                          # wypiety kabel, blad portu - nie padaj
            cfg.status = "szukam decka..."
            log.info("%s: %r - ponawiam", port, e)
            await asyncio.sleep(3)


# ---------------- autostart ----------------
def exe_path():
    return sys.executable if getattr(sys, "frozen", False) else None


def autostart_enabled():
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
            return winreg.QueryValueEx(k, "WarstwaMusicDeck")[0] == '"%s"' % exe_path()
    except OSError:
        return False


def set_autostart(on):
    import winreg
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_SET_VALUE) as k:
        if on and exe_path():
            winreg.SetValueEx(k, "WarstwaMusicDeck", 0, winreg.REG_SZ, '"%s"' % exe_path())
        else:
            try:
                winreg.DeleteValue(k, "WarstwaMusicDeck")
            except OSError:
                pass


# ---------------- ikonka przy zegarze ----------------
def tray_icon_image():
    im = Image.new("RGBA", (128, 128), (10, 6, 18, 255))
    d = ImageDraw.Draw(im)
    for plus, sh in SKULL:
        d.polygon([(64 + x * 8, 64 - y * 8) for x, y in sh], fill=(255, 46, 151, 255) if plus else (10, 6, 18, 255))
    return im


def make_tray(cfg, stop):
    import pystray
    from pystray import Menu, MenuItem as Item
    L = lambda pl, en: (lambda _: pl if cfg.lang == "pl" else en)

    def theme_item(key):
        names = themes.THEMES[key]
        return Item(lambda _: names[0] if cfg.lang == "pl" else names[1], lambda: cfg.set(theme=key),
                    checked=lambda _: cfg.theme == key, radio=True)

    def quit_(icon):
        stop.set()
        icon.stop()

    menu = Menu(
        Item(lambda _: cfg.status, None, enabled=False),
        Menu.SEPARATOR,
        Item(L("Motyw", "Theme"), Menu(*[theme_item(k) for k in themes.THEMES])),
        Item(L("Jezyk", "Language"), Menu(
            Item("Polski", lambda: cfg.set(lang="pl"), checked=lambda _: cfg.lang == "pl", radio=True),
            Item("English", lambda: cfg.set(lang="en"), checked=lambda _: cfg.lang == "en", radio=True))),
        Item(L("Uruchamiaj z Windows", "Start with Windows"), lambda: set_autostart(not autostart_enabled()),
             checked=lambda _: autostart_enabled(), visible=bool(exe_path())),
        Menu.SEPARATOR,
        Item(L("Zamknij", "Quit"), quit_))
    return pystray.Icon("WarstwaMusicDeck", tray_icon_image(), APP, menu)


def single_instance():
    ctypes.windll.kernel32.CreateMutexW(None, False, "Local\\WarstwaMusicDeck")
    return ctypes.windll.kernel32.GetLastError() != 183      # 183 = juz dziala


def main():
    os.makedirs(DATA, exist_ok=True)
    h = RotatingFileHandler(os.path.join(DATA, "warstwa.log"), maxBytes=256_000, backupCount=1, encoding="utf-8")
    h.setFormatter(logging.Formatter("%(asctime)s %(message)s"))
    log.addHandler(h); log.setLevel(logging.INFO)
    if not single_instance():
        return
    cfg, stop = Settings(), threading.Event()
    icon = make_tray(cfg, stop)
    icon.run_detached()
    try:
        asyncio.run(run(cfg, stop))
    finally:
        icon.stop()


if __name__ == "__main__":
    main()
