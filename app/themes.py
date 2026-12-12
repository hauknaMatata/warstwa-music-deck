"""Motywy ekranu Warstwa Music Deck (296x240, ekran lezy poziomo). Kazdy motyw: render(st, lang) -> obraz PIL.
st: None (nic nie gra) albo dict title, artist, cover (PIL albo None), pos, end, playing."""
import os
from PIL import Image, ImageDraw, ImageFont, ImageOps, ImageFilter

from grafiki import SKULL, STAR, CRYSTAL

W, H = 296, 240
S = 2                                         # rysujemy 2x wieksze i zmniejszamy = gladkie krawedzie
FONTS = os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts")
TXT = {"pl": dict(idle="NIC NIE GRA", play="GRA", pause="PAUZA", now="TERAZ GRA", nosig="BRAK SYGNALU"),
       "en": dict(idle="NOTHING PLAYING", play="PLAY", pause="PAUSE", now="NOW PLAYING", nosig="NO SIGNAL")}
_font_cache = {}


def font(name, px):
    key = (name, px)
    if key not in _font_cache:
        try:
            _font_cache[key] = ImageFont.truetype(os.path.join(FONTS, name), px * S)
        except OSError:                       # brak czcionki w systemie - wbudowana
            _font_cache[key] = ImageFont.load_default(px * S)
    return _font_cache[key]


def mmss(sec):
    return f"{int(sec) // 60}:{int(sec) % 60:02d}"


class Canvas:
    """Rysowanie we wspolrzednych ekranu (296x240) na obrazie 2x."""
    def __init__(self, bg):
        self.bg = bg
        self.im = Image.new("RGB", (W * S, H * S), bg)
        self.d = ImageDraw.Draw(self.im)

    def box(self, x0, y0, x1, y1, fill=None, outline=None, width=1, r=0):
        xy = [x0 * S, y0 * S, x1 * S - 1, y1 * S - 1]
        if r:
            self.d.rounded_rectangle(xy, r * S, fill=fill, outline=outline, width=width * S)
        else:
            self.d.rectangle(xy, fill=fill, outline=outline, width=width * S)

    def text(self, x, y, s, f, fill, anchor="la"):
        self.d.text((x * S, y * S), s, font=f, fill=fill, anchor=anchor)

    def fit(self, s, f, max_w):
        """Tekst przyciety z wielokropkiem do max_w pikseli ekranu."""
        if self.d.textlength(s, font=f) <= max_w * S:
            return s
        while s and self.d.textlength(s + "...", font=f) > max_w * S:
            s = s[:-1]
        return s.rstrip() + "..."

    def shrink(self, s, name, sizes, max_w):
        """Najwiekszy rozmiar czcionki, w ktorym tekst sie miesci (najmniejszy, gdy zaden)."""
        for px in sizes:
            if self.d.textlength(s, font=font(name, px)) <= max_w * S:
                return font(name, px)
        return font(name, sizes[-1])

    def graphic(self, g, cx, cy, k, color):
        for plus, sh in g:
            self.d.polygon([((cx + x * k) * S, (cy - y * k) * S) for x, y in sh], fill=color if plus else self.bg)

    def cover(self, img, x, y, size):
        self.im.paste(ImageOps.fit(img.convert("RGB"), (size * S, size * S), Image.LANCZOS), (x * S, y * S))

    def done(self):
        return self.im.resize((W, H), Image.LANCZOS)


def _progress(st):
    return min(max(st["pos"] / st["end"], 0), 1) if st["end"] > 0 else 0


# ---------------- 1. CZASZKA: roz i fiolet, naklejki ----------------
def skull(st, lang):
    BG, PINK, PURPLE, DIM, WHITE = (10, 6, 18), (255, 46, 151), (150, 60, 255), (58, 30, 96), (245, 240, 255)
    c, t = Canvas(BG), TXT[lang]
    F = "impact.ttf"
    if not st:
        c.graphic(SKULL, W / 2, 80, 12, PINK)
        for x, y, k, col in ((40, 40, 6, PURPLE), (256, 60, 5, PURPLE), (60, 130, 3, PINK), (240, 140, 4, PINK)):
            c.graphic(STAR, x, y, k, col)
        c.text(W / 2, 180, t["idle"], c.shrink(t["idle"], F, (30, 26, 22), 280), WHITE, "mm")
        c.text(W / 2, 208, "WARSTWA", font(F, 15), PURPLE, "mm")
        return c.done()
    c.box(14, 14, 154, 154, fill=PURPLE)
    c.box(8, 8, 148, 148, fill=PINK)
    c.box(11, 11, 145, 145, fill=BG)
    if st["cover"]:
        c.cover(st["cover"], 11, 11, 134)
    else:
        c.graphic(SKULL, 78, 76, 9, PINK)
    c.graphic(SKULL, 226, 54, 7, PINK)
    for x, y, k, col in ((168, 14, 5, PURPLE), (287, 96, 4, PURPLE), (170, 100, 3, PINK)):
        c.graphic(STAR, x, y, k, col)
    c.box(172, 114, 280, 144, fill=PINK if st["playing"] else DIM)
    c.text(226, 129, t["play"] if st["playing"] else t["pause"], font(F, 21), BG if st["playing"] else WHITE, "mm")
    title = st["title"] or "???"
    f = c.shrink(title, F, (28, 24, 20), W - 16)
    c.text(8, 173, c.fit(title, f, W - 16), f, WHITE, "lm")
    c.text(8, 195, c.fit(st["artist"] or "", font(F, 16), W - 16), font(F, 16), PURPLE, "lm")
    if st["end"] > 0:
        x = 12 + (W - 24) * _progress(st)
        c.box(12, 208, W - 12, 214, fill=DIM)
        c.box(12, 208, x, 214, fill=PINK)
        c.graphic(CRYSTAL, x, 211, 1.25, WHITE)
        c.text(8, 230, mmss(st["pos"]), font(F, 15), WHITE, "lm")
        c.text(W - 8, 229, "-" + mmss(st["end"] - st["pos"]), font(F, 20), PINK, "rm")
    return c.done()


# ---------------- 2. NEON: czern, cyjan i magenta, swiecace ramki ----------------
def neon(st, lang):
    BG, CYAN, MAG, GRID, WHITE = (4, 4, 12), (0, 240, 255), (255, 40, 200), (40, 16, 70), (235, 250, 255)
    c, t = Canvas(BG), TXT[lang]
    F = "impact.ttf"
    for i in range(7):                                 # perspektywiczna siatka na dole
        y = 240 - (i * i) * 1.6
        c.d.line([(0, y * S), (W * S, y * S)], fill=GRID, width=S)
    for i in range(-6, 7):
        c.d.line([((W / 2 + i * 10) * S, 160 * S), ((W / 2 + i * 60) * S, H * S)], fill=GRID, width=S)

    def glow_box(x0, y0, x1, y1, col):
        for g, a in ((6, 0.18), (4, 0.35), (2, 0.6)):
            cc = tuple(int(BG[k] + (col[k] - BG[k]) * a) for k in range(3))
            c.box(x0 - g, y0 - g, x1 + g, y1 + g, outline=cc, width=2, r=6)
        c.box(x0, y0, x1, y1, outline=col, width=2, r=4)

    if not st:
        f = font(F, 46)
        for dx, col in ((2, MAG), (-2, CYAN)):
            c.text(W / 2 + dx, 90, "WARSTWA", f, col, "mm")
        c.text(W / 2, 90, "WARSTWA", f, WHITE, "mm")
        c.text(W / 2, 140, t["idle"], c.shrink(t["idle"], F, (24, 20), 270), CYAN, "mm")
        return c.done()
    if st["cover"]:
        c.cover(st["cover"], 12, 12, 128)
    else:
        c.text(76, 76, "?", font(F, 80), MAG, "mm")
    glow_box(12, 12, 140, 140, CYAN)
    c.text(156, 30, t["now"], font(F, 15), MAG, "lm")
    c.box(156, 46, 284, 49, fill=MAG)
    state = t["play"] if st["playing"] else t["pause"]
    glow_box(156, 104, 284, 136, MAG if st["playing"] else GRID)
    c.text(220, 120, state, font(F, 20), WHITE, "mm")
    if st["end"] > 0:
        c.text(156, 72, mmss(st["pos"]), font(F, 24), CYAN, "lm")
        c.text(284, 72, mmss(st["end"]), font(F, 16), MAG, "rm")
    title = st["title"] or "???"
    f = c.shrink(title, F, (28, 24, 20), W - 24)
    c.text(12, 168, c.fit(title, f, W - 24), f, WHITE, "lm")
    c.text(12, 192, c.fit(st["artist"] or "", font(F, 16), W - 24), font(F, 16), CYAN, "lm")
    if st["end"] > 0:
        x1 = 12 + (W - 24) * _progress(st)
        c.box(12, 212, W - 12, 218, outline=GRID, width=1, r=3)
        steps = max(int(x1 - 12), 1)
        for i in range(steps):                         # przejscie magenta -> cyjan
            a = i / max(W - 24, 1)
            col = tuple(int(MAG[k] + (CYAN[k] - MAG[k]) * a) for k in range(3))
            c.box(12 + i, 212, 13 + i, 218, fill=col)
    return c.done()


# ---------------- 3. MINIMAL: jasny, czysty, duza okladka ----------------
def minimal(st, lang):
    BG, INK, GREY, LINE = (244, 242, 237), (22, 22, 24), (120, 120, 126), (210, 208, 202)
    c, t = Canvas(BG), TXT[lang]
    B, R = "segoeuib.ttf", "segoeui.ttf"
    if not st:
        c.text(W / 2, 104, "warstwa", font(B, 40), INK, "mm")
        c.box(W / 2 - 20, 132, W / 2 + 20, 134, fill=INK)
        c.text(W / 2, 156, t["idle"].lower(), font(R, 16), GREY, "mm")
        return c.done()
    if st["cover"]:
        c.cover(st["cover"], 16, 16, 150)
    else:
        c.box(16, 16, 166, 166, fill=LINE)
        c.text(91, 91, "♪", font("seguisym.ttf", 60), GREY, "mm")
    cx, cy = 230, 70                                   # duza ikona: trojkat = gra, dwie kreski = pauza
    if st["playing"]:
        c.d.polygon([((cx - 14) * S, (cy - 20) * S), ((cx - 14) * S, (cy + 20) * S), ((cx + 20) * S, cy * S)], fill=INK)
    else:
        c.box(cx - 16, cy - 20, cx - 4, cy + 20, fill=INK)
        c.box(cx + 4, cy - 20, cx + 16, cy + 20, fill=INK)
    c.text(230, 112, (t["play"] if st["playing"] else t["pause"]).lower(), font(R, 14), GREY, "mm")
    if st["end"] > 0:
        c.text(230, 150, "-" + mmss(st["end"] - st["pos"]), font(B, 22), INK, "mm")
    title = st["title"] or "???"
    f = c.shrink(title, B, (22, 19, 16), W - 32)
    c.text(16, 186, c.fit(title, f, W - 32), f, INK, "lm")
    c.text(16, 207, c.fit(st["artist"] or "", font(R, 15), W - 32), font(R, 15), GREY, "lm")
    if st["end"] > 0:
        c.box(16, 224, W - 16, 226, fill=LINE)
        c.box(16, 224, 16 + (W - 32) * _progress(st), 226, fill=INK)
    return c.done()


# ---------------- 4. RETRO: bursztynowy terminal z liniami ----------------
def retro(st, lang):
    BG, AMB, DIM = (16, 10, 2), (255, 176, 0), (120, 80, 0)
    c, t = Canvas(BG), TXT[lang]
    M = "consolab.ttf"
    c.box(4, 4, W - 4, H - 4, outline=DIM, width=1)
    if not st:
        c.text(16, 30, "WARSTWA-OS v1.0", font(M, 14), DIM, "lm")
        c.text(16, 100, "> " + t["nosig"] + "_", c.shrink("> " + t["nosig"] + "_", M, (24, 20, 16), 264), AMB, "lm")
        c.text(16, 130, "> " + t["idle"], c.shrink("> " + t["idle"], M, (16, 14), 264), DIM, "lm")
    else:
        c.text(14, 20, ">> " + t["now"], font(M, 13), DIM, "lm")
        if st["cover"]:                                # okladka w odcieniach bursztynu
            g = ImageOps.fit(st["cover"].convert("L"), (100 * S, 100 * S), Image.LANCZOS)
            g = ImageOps.autocontrast(g).point(lambda v: v // 64 * 85)        # 4 poziomy jasnosci
            c.im.paste(ImageOps.colorize(g, BG, AMB), (14 * S, 32 * S))
        else:
            c.box(14, 32, 114, 132, outline=DIM, width=1)
            c.text(64, 82, "?", font(M, 40), DIM, "mm")
        state = "[ " + (t["play"] if st["playing"] else t["pause"]) + " ]"
        c.text(128, 46, state, font(M, 18), AMB if st["playing"] else DIM, "lm")
        if st["end"] > 0:
            c.text(128, 80, mmss(st["pos"]) + " / " + mmss(st["end"]), font(M, 16), AMB, "lm")
        title = st["title"] or "???"
        f = c.shrink(title, M, (20, 17, 14), W - 28)
        c.text(14, 156, c.fit(title, f, W - 28), f, AMB, "lm")
        c.text(14, 180, c.fit(st["artist"] or "", font(M, 14), W - 28), font(M, 14), DIM, "lm")
        if st["end"] > 0:
            n = 24
            full = round(n * _progress(st))
            c.text(14, 212, "[" + "#" * full + "-" * (n - full) + "]", font(M, 15), AMB, "lm")
    for y in range(0, H * S, 3 * S):                  # linie jak na starym monitorze
        c.d.line([(0, y), (W * S, y)], fill=(0, 0, 0), width=1)
    return c.done()


# ---------------- 5. WINYL: plyta z okladka jako naklejka ----------------
def vinyl(st, lang):
    BG, DISC, GROOVE, CREAM, ORANGE = (24, 18, 26), (8, 8, 10), (36, 34, 40), (240, 228, 205), (255, 120, 60)
    c, t = Canvas(BG), TXT[lang]
    F = "impact.ttf"
    cx, cy, r = 92, 96, 82

    def disc(label):
        c.d.ellipse([(cx - r) * S, (cy - r) * S, (cx + r) * S, (cy + r) * S], fill=DISC)
        for rr in range(r - 6, 40, -6):
            c.d.ellipse([(cx - rr) * S, (cy - rr) * S, (cx + rr) * S, (cy + rr) * S], outline=GROOVE, width=1)
        lr = 36
        if label is not None:
            lab = ImageOps.fit(label.convert("RGB"), (2 * lr * S, 2 * lr * S), Image.LANCZOS)
            mask = Image.new("L", lab.size, 0)
            ImageDraw.Draw(mask).ellipse([0, 0, lab.size[0] - 1, lab.size[1] - 1], fill=255)
            c.im.paste(lab, ((cx - lr) * S, (cy - lr) * S), mask)
        else:
            c.d.ellipse([(cx - lr) * S, (cy - lr) * S, (cx + lr) * S, (cy + lr) * S], fill=ORANGE)
        c.d.ellipse([(cx - 3) * S, (cy - 3) * S, (cx + 3) * S, (cy + 3) * S], fill=BG)
        c.d.arc([(cx - r + 10) * S, (cy - r + 10) * S, (cx + r - 10) * S, (cy + r - 10) * S], 200, 250,
                fill=(90, 88, 96), width=2 * S)       # odblysk

    if not st:
        disc(None)
        c.text(186, 80, "WARSTWA", font(F, 26), CREAM, "lm")
        c.text(186, 108, t["idle"], c.shrink(t["idle"], F, (18, 15, 12), 104), ORANGE, "lm")
        return c.done()
    disc(st["cover"])
    c.d.line([(270 * S, 20 * S), (250 * S, 40 * S), (200 * S, 120 * S)], fill=CREAM, width=3 * S)   # ramie
    c.d.ellipse([(264 * S), (14 * S), (276 * S), (26 * S)], fill=CREAM)
    c.box(194, 116, 206, 128, fill=CREAM)
    c.text(236, 150, t["play"] if st["playing"] else t["pause"], font(F, 16), ORANGE if st["playing"] else (150, 140, 130), "mm")
    title = st["title"] or "???"
    f = c.shrink(title, F, (24, 20, 17), W - 24)
    c.text(12, 196, c.fit(title, f, W - 24), f, CREAM, "lm")
    c.text(12, 216, c.fit(st["artist"] or "", font(F, 14), W - 120), font(F, 14), ORANGE, "lm")
    if st["end"] > 0:
        c.text(W - 12, 216, "-" + mmss(st["end"] - st["pos"]), font(F, 14), CREAM, "rm")
        c.box(12, 230, W - 12, 233, fill=GROOVE)
        c.box(12, 230, 12 + (W - 24) * _progress(st), 233, fill=ORANGE)
    return c.done()


THEMES = {"skull": ("Czaszka", "Skull", skull), "neon": ("Neon", "Neon", neon),
          "minimal": ("Minimal", "Minimal", minimal), "retro": ("Retro", "Retro", retro),
          "vinyl": ("Winyl", "Vinyl", vinyl)}
DEFAULT = "skull"


def render(theme, st, lang):
    return THEMES.get(theme, THEMES[DEFAULT])[2](st, lang if lang in TXT else "pl")
