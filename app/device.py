"""Polaczenie z deckiem po USB: wykrycie, sprawdzenie autentycznosci, wysylanie obrazu, klawisze.

Protokol (921600 bodow):
  apka -> deck: "WA" + 32 B wyzwania            prosba o podpis
                "WF" + x y w h (uint16 LE) + piksele RGB565 LE w kawalkach po CHUNK*2 B, deck odsyla 'K'
                "WL" + 'P' / 'E'                ustaw jezyk
  deck -> apka: 'A' / 'B' / 'C'                 klawisze (poprzedni / play-pauza / nastepny)
                'P' / 'E'                       jezyk wybrany w menu decka
                "WA" + pub(65) + n + cert(n) + m + podpis(m)   odpowiedz na wyzwanie
Kazdy inny bajt od decka jest ignorowany.
"""
import secrets, struct, time
import serial
from serial.tools import list_ports
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import ec

BAUD, CHUNK = 921600, 1024
W, H = 296, 240
CERT_PREFIX = b"WARSTWA-DEV-v1"
AUTH_PREFIX = b"WARSTWA-AUTH-v1"
USB_VIDS = {0x1A86}                       # uklad USB decka (CH9102 / CH340)
EVENTS = {ord("A"): "prev", ord("B"): "play", ord("C"): "next", ord("P"): "lang_pl", ord("E"): "lang_en"}


class NotGenuine(Exception):
    pass


def verify_identity(vendor_pub, challenge, dev_pub, cert, sig):
    """True tylko gdy klucz decka podpisal sprzedawca ORAZ deck podpisal nasze wyzwanie."""
    try:
        vendor = ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256R1(), vendor_pub)
        dev = ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256R1(), dev_pub)
        vendor.verify(cert, CERT_PREFIX + dev_pub, ec.ECDSA(hashes.SHA256()))
        dev.verify(sig, AUTH_PREFIX + challenge, ec.ECDSA(hashes.SHA256()))
        return True
    except (InvalidSignature, ValueError):
        return False


def candidate_ports():
    return [p.device for p in list_ports.comports() if p.vid in USB_VIDS]


class Deck:
    def __init__(self, port, vendor_pub, on_event):
        self.on_event = on_event
        self.vendor_pub = vendor_pub
        self.ser = serial.Serial()
        self.ser.port, self.ser.baudrate, self.ser.timeout = port, BAUD, 1
        self.ser.dtr = self.ser.rts = False   # domyslne DTR/RTS trzymaja ESP32 w resecie
        self.device_id = None

    def __enter__(self):
        self.ser.open()
        self.ser.rts = True; time.sleep(0.1); self.ser.rts = False   # czysty restart decka
        time.sleep(3)
        self.ser.reset_input_buffer()
        self.authenticate()
        return self

    def __exit__(self, *exc):
        self.ser.close()

    def _read(self, n):
        b = self.ser.read(n)
        if len(b) != n:
            raise TimeoutError("deck nie odpowiada")
        return b

    def _event(self, b):
        ev = EVENTS.get(b)
        if ev:
            self.on_event(ev)

    def authenticate(self):
        ch = secrets.token_bytes(32)
        self.ser.write(b"WA" + ch)
        deadline = time.time() + 3
        prev = None
        while True:                                   # szukamy "WA"; po drodze moga przyjsc klawisze
            if time.time() > deadline:
                raise NotGenuine("brak odpowiedzi na wyzwanie")
            b = self.ser.read(1)
            if not b:
                continue
            if prev == b"W" and b == b"A":
                break
            if b != b"W":
                self._event(b[0])
            prev = b
        pub = self._read(65)
        cert = self._read(self._read(1)[0])
        sig = self._read(self._read(1)[0])
        if not verify_identity(self.vendor_pub, ch, pub, cert, sig):
            raise NotGenuine("to nie jest oryginalny Warstwa Music Deck")
        self.device_id = "WD-" + pub[1:4].hex().upper()

    def set_language(self, lang):
        self.ser.write(b"WL" + (b"E" if lang == "en" else b"P"))

    def send(self, frame, rect):
        x, y, w, h = rect
        data = frame[y:y + h, x:x + w].tobytes()
        self.ser.write(b"WF" + struct.pack("<4H", x, y, w, h))
        for i in range(0, len(data), CHUNK * 2):
            self.ser.write(data[i:i + CHUNK * 2])
            while True:                               # czekamy na 'K'; po drodze moga przyjsc klawisze
                b = self._read(1)
                if b == b"K":
                    break
                self._event(b[0])

    def poll(self):
        for b in self.ser.read(self.ser.in_waiting):
            self._event(b)
