"""Grafiki jako lista (plus, wielokat): WYPUKLE wielokaty (x, y) nakladane po kolei -
plus=True dokleja, plus=False wycina z tego, co juz jest (dzieki temu cos moze byc "z tylu").
Ok. 12 x 12 jednostek, srodek w (0, 0). Grafiki-wkladki maja byc "miesiste": przerwy i
otwory min. 0.35, zeby w skali 2 dalo sie je wydrukowac i wlozyc palcami."""
import math

FONT = r"C:\Windows\Fonts\impact.ttf"     # gdy brak pliku, Blender uzyje swojej czcionki


def mirror_x(shapes): return [[(-x, y) for x, y in sh] for sh in shapes]
def mirror_y(shapes): return [[(x, -y) for x, y in sh] for sh in shapes]
def scale(shapes, k): return [[(x * k, y * k) for x, y in sh] for sh in shapes]
def plus(shapes): return [(True, sh) for sh in shapes]


def _hull2d(pts):
    """Otoczka wypukla, przeciwnie do ruchu wskazowek zegara."""
    pts = sorted(set((round(x, 9), round(y, 9)) for x, y in pts))
    def half(seq):
        h = []
        for p in seq:
            while len(h) >= 2 and (h[-1][0] - h[-2][0]) * (p[1] - h[-2][1]) - (h[-1][1] - h[-2][1]) * (p[0] - h[-2][0]) <= 0:
                h.pop()
            h.append(p)
        return h[:-1]
    return half(pts) + half(pts[::-1])


def _offset(poly, d):
    """Wypukly wielokat powiekszony (d > 0) lub pomniejszony (d < 0) o d."""
    h = _hull2d(poly)
    n, lines, out = len(h), [], []
    for i in range(n):
        (x0, y0), (x1, y1) = h[i], h[(i + 1) % n]
        l = math.hypot(x1 - x0, y1 - y0)
        dx, dy = (x1 - x0) / l, (y1 - y0) / l
        lines.append(((x0 + dy * d, y0 - dx * d), (dx, dy)))    # normalna na zewnatrz = (dy, -dx)
    for i in range(n):
        (p1, d1), (p2, d2) = lines[i - 1], lines[i]
        cr = d1[0] * d2[1] - d1[1] * d2[0]
        if abs(cr) < 1e-9:
            out.append(p2)
        else:
            t = ((p2[0] - p1[0]) * d2[1] - (p2[1] - p1[1]) * d2[0]) / cr
            out.append((p1[0] + t * d1[0], p1[1] + t * d1[1]))
    return out


def grow(graphic, d):
    """Ta sama grafika z luzem d dookola: plusy rosna, wyciecia maleja (gniazdo pod wkladke)."""
    return [(p, _offset(sh, d if p else -d)) for p, sh in graphic] if d else graphic
def minus(shapes): return [(False, sh) for sh in shapes]


def rotate(shapes, deg):
    c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg))
    return [[(x * c - y * s, x * s + y * c) for x, y in sh] for sh in shapes]


def arc(cx, cy, rx, ry, a0=0, a1=360, n=24):
    pts = [(cx + rx * math.cos(math.radians(a0 + (a1 - a0) * i / n)),
            cy + ry * math.sin(math.radians(a0 + (a1 - a0) * i / n))) for i in range(n + 1)]
    return pts[:-1] if a1 - a0 == 360 else pts


def ring(rx, ry, w, n=32):
    """Pierscien-elipsa o grubosci w jako n wypuklych odcinkow (lekko na zakladke)."""
    return [arc(0, 0, rx, ry, 360 * i / n - 1, 360 * (i + 1) / n + 1, 1)
            + arc(0, 0, rx - w, ry - w, 360 * (i + 1) / n + 1, 360 * i / n - 1, 1) for i in range(n)]


# krysztal z orbitami (karta v9): orbity to cienkie rowki, krysztal (4 fasety) to wkladka
RINGS = (plus(rotate(ring(6.5, 2.3, 0.5), 32) + rotate(ring(6.5, 2.3, 0.5), -32))
         + minus([[(0, 7.0), (2.6, 0), (0, -7.0), (-2.6, 0)]]))
CRYSTAL = plus([[(sx * 0.2, sy * 0.25), (sx * 2.0, sy * 0.25), (sx * 0.2, sy * 6.4)]
                for sx in (-1, 1) for sy in (-1, 1)])

# gwiazdka o promieniu 1
_star_pts = [(math.sin(math.radians(72 * i)), math.cos(math.radians(72 * i))) for i in range(5)]
_in = [(0.4 * math.sin(math.radians(72 * i + 36)), 0.4 * math.cos(math.radians(72 * i + 36))) for i in range(5)]
STAR = plus([_in] + [[_star_pts[i], _in[i], _in[i - 1]] for i in range(5)])

# planeta: pierscien (cienki rowek) chowa sie za tarcza (wkladka)
PLANET_RING = plus(rotate(ring(7.2, 1.7, 0.45), -12)) + minus([arc(0, 0, 3.9, 3.9)])
PLANET_DISC = plus([arc(0, 0, 3.5, 3.5)])

# polkole promieni (same wlosy)
def _ray(deg, length, r0=0.8, hw=1.0):
    c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg))
    return [(r0 * c - hw * s, r0 * s + hw * c), (r0 * c + hw * s, r0 * s - hw * c), (length * c, length * s)]
BURST = plus([arc(0, 0, 2.2, 2.2, 0, 180)] + [_ray(10 + 20 * i, 3.6 if i % 2 else 5.0) for i in range(9)])

def seg(p, q, w=0.5):
    """Kreska od p do q o grubosci w (rysy-graffiti)."""
    dx, dy = q[0] - p[0], q[1] - p[1]
    l = math.hypot(dx, dy)
    nx, ny = -dy / l * w / 2, dx / l * w / 2
    return plus([[(p[0] + nx, p[1] + ny), (p[0] - nx, p[1] - ny), (q[0] - nx, q[1] - ny), (q[0] + nx, q[1] + ny)]])

# ikony odtwarzania na keycapy (mm)
_bar = lambda x0, x1: [(x0, -3.4), (x1, -3.4), (x1, 3.4), (x0, 3.4)]
PREV = plus([_bar(-4.2, -3.0), [(-2.4, 0), (4.2, 3.4), (4.2, -3.4)]])
NEXT = plus(mirror_x([sh for _, sh in PREV]))
PLAYPAUSE = plus([[(-4.6, 3.4), (-4.6, -3.4), (0.2, 0)], _bar(1.2, 2.4), _bar(3.4, 4.6)])


# ---- czaszka odrysowana ze screena; wspolrzedne w pikselach powiekszenia 990 px ----
_PX = 72.0                                  # pikseli na jednostke
def _p(pts): return [((x - 497) / _PX, (500 - y) / _PX) for x, y in pts]
def _e(cx, cy, rx, ry, n=32): return arc((cx - 497) / _PX, (500 - cy) / _PX, rx / _PX, ry / _PX, n=n)

_valleys = [(240, 478), (255, 403), (340, 318), (415, 282), (580, 277), (665, 315), (752, 400), (775, 478)]
_tips = [(118, 428), (175, 222), (318, 213), (497, 85), (681, 210), (822, 213), (878, 412)]
_hair = ([_p(_valleys + [(670, 575), (340, 577)])]                                   # srodek gwiazdy
         + [_p([_tips[i], _valleys[i], _valleys[i + 1]]) for i in range(7)]          # 7 kolcow
         + [_p([(65, 577), (240, 478), (340, 577)]), _p([(930, 567), (670, 575), (775, 478)])])  # dolne kolce

def _bone(a, b, hw, knob):
    dx, dy = b[0] - a[0], b[1] - a[1]
    l = math.hypot(dx, dy)
    dx, dy = dx / l, dy / l
    nx, ny = -dy, dx
    bar = [(p[0] + s * nx * hw, p[1] + s * ny * hw) for p, s in ((a, 1), (a, -1), (b, -1), (b, 1))]
    return [_p(bar)] + [_e(p[0] + s * nx * 36 + e * dx * 8, p[1] + s * ny * 36 + e * dy * 8, knob, knob, 16)
                        for p, e in ((a, -1), (b, 1)) for s in (-1, 1)]

def _head(s):                               # sylwetka czaszki pomniejszona o s pikseli (s < 0 powieksza)
    return [_e(501, 557, 168 - s, 163 - s, 40),
            _p([(338 + s, 590), (664 - s, 590), (598 - s, 730 - s), (408 + s, 730 - s)]),      # policzki
            _p([(410 + s, 714 + s), (590 - s, 714 + s), (590 - s, 820), (560 - .7 * s, 862 - .7 * s),
                (500, 882 - s), (440 + .7 * s, 862 - .7 * s), (410 + s, 820)])]               # szczeka

# Wersja pod wkladki: wlosy, czaszka i kosci to pelne kawalki oddzielone przerwa _GAP (zostaje
# w niej zeberko obudowy); oczy, nos, diament i zeby to otwory, przez ktore widac dno gniazda.
_GAP, _SLOT = 30, 13                        # piksele: przerwa miedzy kawalkami, polowa szczeliny
SKULL = (plus(_bone((215, 668), (790, 858), 33, 44) + _bone((785, 665), (210, 862), 33, 44))
         + minus([_p([(40, 570), (960, 570), (960, 577 + _GAP), (40, 577 + _GAP)])])   # odstep kosci od wlosow
         + plus(_hair)
         + minus(_head(-_GAP)) + plus(_head(0))
         + minus([_e(425, 600, 50, 58), _e(573, 598, 50, 58),                                 # oczy
                  _p([(497, 648), (466, 694), (480, 702), (514, 702), (528, 694)]),           # nos
                  _p([(497, 425), (521, 470), (497, 520), (474, 470)]),                       # diament na czole
                  _p([(390, 716), (610, 716), (610, 716 + 2 * _SLOT), (390, 716 + 2 * _SLOT)])]  # linia ust
                 + [_p([(x - _SLOT, 730), (x + _SLOT, 730), (x + _SLOT, 808), (x - _SLOT, 808)])
                    for x in (452, 500, 548)]))                                               # zeby

# zgodnosc z obudowa.py do czasu przejscia na wkladki
ATOM = RINGS + CRYSTAL
PLANET = PLANET_RING + PLANET_DISC
