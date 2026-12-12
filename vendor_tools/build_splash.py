"""Generuje firmware/warstwa_deck/splash.h: ekrany startowe decka (PL i EN) z domyslnego motywu apki."""
import os, sys
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "app"))
import numpy as np
import themes


def arr(name, lang):
    a = np.asarray(themes.render(themes.DEFAULT, None, lang).convert("RGB")).astype(np.uint16)
    v = ((a[..., 0] >> 3) << 11 | (a[..., 1] >> 2) << 5 | a[..., 2] >> 3).ravel()
    rows = (",".join("0x%04X" % x for x in v[i:i + 16]) for i in range(0, len(v), 16))
    return "const uint16_t %s[] PROGMEM = {\n%s\n};\n" % (name, ",\n".join(rows))


out = os.path.join(ROOT, "firmware", "warstwa_deck", "splash.h")
with open(out, "w") as f:
    f.write("// wygenerowane: python vendor_tools/build_splash.py\n#pragma once\n" + arr("SPLASH_PL", "pl") + arr("SPLASH_EN", "en"))
print("zapisano", out)
