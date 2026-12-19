"""Warstwa Music Deck - narzedzie SPRZEDAWCY (nie dawac klientom!).

  init                      tworzy klucz sprzedawcy (vendor_secret/vendor_private.pem) i wpisuje
                            jego czesc publiczna do apki (app/vendor_public.py). Robi sie RAZ.
  provision --port COM5     tworzy nowa tozsamosc decka (klucz podpisany kluczem sprzedawcy),
                            wgrywa firmware z ta tozsamoscia i zapisuje ja w vendor_secret/devices/.
  reflash --id WD-XXXX --port COM5   wgrywa firmware ponownie z istniejaca tozsamoscia.

Kazdy deck ma wlasny klucz prywatny (P-256). Apka sprawdza: 1) ze klucz decka jest podpisany
kluczem sprzedawcy, 2) ze deck umie podpisac losowe wyzwanie tym kluczem. Apka zna tylko klucz
PUBLICZNY sprzedawcy, wiec z apki nie da sie zrobic podrobki.

vendor_secret/ trzymaj w kopii zapasowej OFFLINE (pendrive) i nigdy nikomu nie wysylaj.
"""
import argparse, os, re, secrets, shutil, subprocess, sys, tempfile
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SECRET = os.path.join(ROOT, "vendor_secret")
VENDOR_KEY = os.path.join(SECRET, "vendor_private.pem")
DEVICES = os.path.join(SECRET, "devices")
APP_PUB = os.path.join(ROOT, "app", "vendor_public.py")
FW_DIR = os.path.join(ROOT, "firmware", "warstwa_deck")
CERT_PREFIX = b"WARSTWA-DEV-v1"          # to samo w app/device.py
CLI = os.path.expandvars(r"%LOCALAPPDATA%\Programs\Arduino IDE\resources\app\lib\backend\resources\arduino-cli.exe")
FQBN = "esp32:esp32:mhetesp32minikit"


def pub_bytes(key):
    return key.public_key().public_bytes(serialization.Encoding.X962, serialization.PublicFormat.UncompressedPoint)


def cmd_sign_release(a):
    """Podpis instalatora dla aktualizacji w apce (app-rs/src/update.rs sprawdza go kluczem publicznym)."""
    with open(a.file, "rb") as f:
        sig = load_vendor().sign(f.read(), ec.ECDSA(hashes.SHA256()))
    with open(a.file + ".sig", "wb") as f:
        f.write(sig)
    print("podpisano:", a.file + ".sig")


RELEASES = "hauknaMatata/warstwa-music-deck-releases"


def cmd_publish(a):
    """Bierze instalator (Windows) i AppImage (Linux) z ostatniego udanego buildu CI, podpisuje i wystawia jako wydanie - apki same go znajda."""
    with open(os.path.join(ROOT, "app-rs", "Cargo.toml"), encoding="utf-8") as f:
        ver = re.search(r'^version = "(.+)"', f.read(), re.M).group(1)
    run = a.run or subprocess.check_output(["gh", "run", "list", "-L1", "--status", "success", "--json", "databaseId",
                                            "-q", ".[0].databaseId"], cwd=ROOT, text=True).strip()
    tmp = tempfile.mkdtemp()
    subprocess.check_call(["gh", "run", "download", run, "-n", "warstwa-music-deck", "-D", tmp], cwd=ROOT)
    exe = os.path.join(tmp, "dist-ci", "installer", "Warstwa_Music_Deck_Setup.exe")
    # wersja na Linuksa z tego samego buildu (osobny job, osobny artefakt)
    subprocess.check_call(["gh", "run", "download", run, "-n", "warstwa-music-deck-linux", "-D", os.path.join(tmp, "linux")], cwd=ROOT)
    appimage = os.path.join(tmp, "linux", "Warstwa_Music_Deck-x86_64.AppImage")
    status = authenticode(exe)
    print("podpis Authenticode instalatora:", status)
    if a.require_signed and status != "Valid":
        shutil.rmtree(tmp, ignore_errors=True)
        sys.exit("NIE wydaje: instalator nie ma poprawnego podpisu Authenticode (%s). Zobacz docs/PODPIS_CYFROWY.md" % status)
    if status != "Valid":
        print("UWAGA: wydanie bedzie NIEPODPISANE (Authenticode). Windows moze ostrzegac uzytkownikow.")
    files = []
    for f in (exe, appimage):
        cmd_sign_release(argparse.Namespace(file=f))
        files += [f, f + ".sig"]
    subprocess.check_call(["gh", "release", "create", "v" + ver, *files, "-R", RELEASES, "--latest",
                           "--title", "Warstwa Music Deck v" + ver, "--notes", a.notes])
    shutil.rmtree(tmp, ignore_errors=True)
    print("wydano v%s - apki pokaza przycisk aktualizacji (sprawdzaja przy starcie i co godzine, same sie instaluja)" % ver)


def authenticode(path):
    """Status podpisu Authenticode z PowerShella (Valid, NotSigned, ...); poza Windows 'unknown'."""
    if os.name != "nt":
        return "unknown"
    return subprocess.run(["powershell", "-NoProfile", "-Command",
                           "(Get-AuthenticodeSignature -LiteralPath $env:WARSTWA_SIG_FILE).Status.ToString()"],
                          env={**os.environ, "WARSTWA_SIG_FILE": path}, capture_output=True, text=True).stdout.strip() or "unknown"


def load_vendor():
    if not os.path.exists(VENDOR_KEY):
        sys.exit("brak klucza sprzedawcy - najpierw: python vendor_tool.py init")
    with open(VENDOR_KEY, "rb") as f:
        return serialization.load_pem_private_key(f.read(), password=None)


def cmd_init(_):
    os.makedirs(DEVICES, exist_ok=True)
    if os.path.exists(VENDOR_KEY):
        print("klucz sprzedawcy juz istnieje - NIE nadpisuje (inaczej stare decki przestalyby dzialac)")
        key = load_vendor()
    else:
        key = ec.generate_private_key(ec.SECP256R1())
        with open(VENDOR_KEY, "wb") as f:
            f.write(key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                                      serialization.NoEncryption()))
        print("nowy klucz sprzedawcy:", VENDOR_KEY, "- ZROB KOPIE OFFLINE")
    with open(APP_PUB, "w") as f:
        f.write('# wygenerowane przez vendor_tools/vendor_tool.py init - klucz PUBLICZNY sprzedawcy\n'
                'VENDOR_PUBLIC_KEY = bytes.fromhex("%s")\n' % pub_bytes(key).hex())
    print("zapisano", APP_PUB)


def c_array(name, data):
    return "const uint8_t %s[%d] = {%s};\n" % (name, len(data), ",".join("0x%02X" % b for b in data))


def new_identity():
    vendor = load_vendor()
    dev = ec.generate_private_key(ec.SECP256R1())
    pub = pub_bytes(dev)
    cert = vendor.sign(CERT_PREFIX + pub, ec.ECDSA(hashes.SHA256()))
    priv = dev.private_numbers().private_value.to_bytes(32, "big")
    dev_id = "WD-" + pub[1:4].hex().upper()
    header = ("// %s - TAJNE, nie udostepniac. Wygenerowane przez vendor_tool.py provision\n#pragma once\n"
              '#define DEVICE_ID "%s"\n' % (dev_id, dev_id)
              + c_array("DEV_PRIV", priv) + c_array("DEV_PUB", pub) + c_array("DEV_CERT", cert))
    path = os.path.join(DEVICES, dev_id + ".h")
    with open(path, "w") as f:
        f.write(header)
    return dev_id, path


def read_identity(path):
    """bajty z naglowka decka w vendor_secret/devices (DEV_PRIV, DEV_PUB, DEV_CERT)"""
    with open(path) as f:
        text = f.read()
    get = lambda name: bytes(int(x, 16) for x in re.search(name + r"\[\d+\] = \{(.*?)\}", text).group(1).split(","))
    return get("DEV_PRIV"), get("DEV_PUB"), get("DEV_CERT")


def write_identity(path, port):
    """firmware jest wspolny - klucz decka idzie do jego pamieci NVS przez kabel ("WI"), raz na deck"""
    import serial, time
    priv, pub, cert = read_identity(path)
    s = serial.Serial()
    s.port, s.baudrate, s.timeout = port, 2000000, 0.2
    s.dtr = s.rts = False                  # inaczej deck wisi w resecie
    s.open()
    time.sleep(3)
    s.reset_input_buffer()
    s.write(b"WI" + priv + pub + bytes([len(cert)]) + cert)
    end = time.time() + 5
    while time.time() < end:
        b = s.read(1)
        if b == b"K": print("klucz decka zapisany"); break
        if b == b"X": print("deck ma juz klucz - zostawiam"); break
    else:
        sys.exit("deck nie potwierdzil zapisu klucza")
    s.close()


def flash(ident_path, port):
    r = subprocess.run([CLI, "compile", "--upload", "-p", port, "--fqbn", FQBN, FW_DIR])
    if r.returncode:
        sys.exit("blad kompilacji/wgrywania (kod %d)" % r.returncode)
    write_identity(ident_path, port)


def cmd_publish_firmware(a):
    """Wspolny firmware dla wszystkich deckow: kompilacja, podpis, wydanie fw-<wersja>. Apki zaproponuja aktualizacje."""
    with open(os.path.join(FW_DIR, "warstwa_deck.ino"), encoding="utf-8") as f:
        ver = re.search(r'#define FW_VERSION "(.+?)"', f.read()).group(1)
    tmp = tempfile.mkdtemp()
    subprocess.check_call([CLI, "compile", "--fqbn", FQBN, "--build-path", os.path.join(tmp, "b"), FW_DIR])
    bin_path = os.path.join(tmp, "warstwa_deck.bin")
    shutil.copy(os.path.join(tmp, "b", "warstwa_deck.ino.bin"), bin_path)
    cmd_sign_release(argparse.Namespace(file=bin_path))
    subprocess.check_call(["gh", "release", "create", "fw-" + ver, bin_path, bin_path + ".sig", "-R", RELEASES,
                           "--latest=false", "--title", "Firmware decka " + ver, "--notes", a.notes])
    shutil.rmtree(tmp, ignore_errors=True)
    print("wydano firmware %s - apki pokaza 'zaktualizuj decka'" % ver)


def cmd_provision(a):
    dev_id, path = new_identity()
    print("nowy deck:", dev_id)
    flash(path, a.port)
    print("gotowe:", dev_id, "- tozsamosc zapisana w", path)


def cmd_reflash(a):
    path = os.path.join(DEVICES, a.id + ".h")
    if not os.path.exists(path):
        sys.exit("nie ma takiego decka: " + path)
    flash(path, a.port)
    print("wgrano ponownie", a.id)


def selftest():
    """sprawdza, ze podpis z tozsamosci przechodzi weryfikacje apki (bez plytki)"""
    sys.path.insert(0, os.path.join(ROOT, "app"))
    import device
    vendor = ec.generate_private_key(ec.SECP256R1())
    dev = ec.generate_private_key(ec.SECP256R1())
    pub = pub_bytes(dev)
    cert = vendor.sign(CERT_PREFIX + pub, ec.ECDSA(hashes.SHA256()))
    ch = secrets.token_bytes(32)
    sig = dev.sign(device.AUTH_PREFIX + ch, ec.ECDSA(hashes.SHA256()))
    vp = pub_bytes(vendor)
    assert device.verify_identity(vp, ch, pub, cert, sig)
    assert not device.verify_identity(vp, secrets.token_bytes(32), pub, cert, sig)      # inne wyzwanie
    other = ec.generate_private_key(ec.SECP256R1())
    assert not device.verify_identity(pub_bytes(other), ch, pub, cert, sig)             # inny sprzedawca
    print("selftest ok")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("init")
    p = sub.add_parser("provision"); p.add_argument("--port", required=True)
    p = sub.add_parser("reflash"); p.add_argument("--id", required=True); p.add_argument("--port", required=True)
    sub.add_parser("selftest")
    p = sub.add_parser("sign-release"); p.add_argument("file")
    p = sub.add_parser("publish-firmware"); p.add_argument("--notes", default="Nowy firmware decka.")
    p = sub.add_parser("publish"); p.add_argument("--run", default=""); p.add_argument("--notes", default="Nowa wersja aplikacji.")
    p.add_argument("--require-signed", action="store_true", help="nie wydawaj, jesli instalator nie ma poprawnego podpisu Authenticode")
    a = ap.parse_args()
    {"init": cmd_init, "provision": cmd_provision, "reflash": cmd_reflash, "selftest": lambda _: selftest(),
     "sign-release": cmd_sign_release, "publish": cmd_publish, "publish-firmware": cmd_publish_firmware}[a.cmd](a)
