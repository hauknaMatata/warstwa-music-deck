// Warstwa Music Deck - firmware. ESP32 D1 mini (MiniKit) + ekran 2.01" ST7789 240x296 (poziomo) + 3 klawisze.
// Protokol z apka: patrz app-rs/src/device.rs (2 Mbit/s; "WR"/"WS" = naklejka plyty krecona przez deck).
// Menu jezyka: przytrzymaj 1 i 3 naraz przez 10 s; srodkowy (2) zmienia wybor; znowu 1+3 przez 10 s = zapisz.
// Biblioteki: "Adafruit ST7735 and ST7789 Library" + "Adafruit GFX Library". Plytka: "MH ET LIVE ESP32MiniKit".
// Tozsamosc decka (klucz) siedzi w pamieci NVS, nie w programie - wgrywa ja vendor_tools/vendor_tool.py provision.
// Dzieki temu jeden plik firmware pasuje do kazdego decka i apka moze go aktualizowac.
#include <Adafruit_GFX.h>
#include <Adafruit_ST7789.h>
#include <SPI.h>
#include <Preferences.h>
#include "mbedtls/ecdsa.h"
#include "mbedtls/sha256.h"
#include "esp_random.h"
#include "splash.h"            // ekrany startowe PL/EN (vendor_tools/build_splash.py)
#include <Update.h>

#define FW_VERSION "1.3.0"     // podnies przy kazdym wydaniu (vendor_tool.py publish-firmware)

#define TFT_CS   5             // SCL=18, SDA=23 (sprzetowe SPI)
#define TFT_DC   16
#define TFT_RST  17
#define TFT_BLK  4

const int KEY[3] = {26, 33, 21};          // poprzedni (26), play/pauza (33), nastepny (21) - tak jak przylutowane
const char KEYCODE[3] = {'A', 'B', 'C'};  // poprzedni, play/pauza, nastepny
const uint32_t BAUD = 2000000;          // to samo w app-rs/src/device.rs
const int CHUNK = 1024;                   // pikseli na kawalek, tak samo jak CHUNK w device.py
const int W = 296, H = 240;
// ustawienia pod ten ekran 2.01" (sprawdzone na zdjeciach):
const int ROT = 3;
const bool INVERT = false, BGR = true, MIRROR = true;
const int SHIFT_X = 0;
const uint16_t BG = 0x0822, PINK = 0xF972, PURPLE = 0x91FF, WHITE = 0xF79F;
const uint32_t HOLD_MS = 10000;
const char AUTH_PREFIX[] = "WARSTWA-AUTH-v1";   // to samo w device.py

class TFT : public Adafruit_ST7789 {
 public:
  using Adafruit_ST7789::Adafruit_ST7789;
  void fitPanel() {
    uint8_t m = (ROT == 1 ? 0x60 : 0xA0);
    if (MIRROR) m ^= 0x80;
    if (BGR) m |= 0x08;
    sendCommand(ST77XX_MADCTL, &m, 1);
    _xstart = 0; _ystart = 0;               // cala pamiec ekranu w kolorze tla - bez smieci przy krawedzi
    startWrite(); setAddrWindow(0, 0, 320, 240); writeColor(BG, 320UL * 240); endWrite();
    _xstart = SHIFT_X;
  }
};
TFT tft(TFT_CS, TFT_DC, TFT_RST);
Preferences prefs;
uint16_t buf[CHUNK];
uint8_t DEV_PRIV[32], DEV_PUB[65], DEV_CERT[80], certLen = 0;   // z NVS ("ident")
bool haveId = false;
bool keyDown[3];
uint32_t keyT[3];
uint8_t lang = 0, sel = 0;                // 0 = polski, 1 = english
bool menuOpen = false, menuToggle = false, menuDirty = false, langChanged = false;
bool comboUsed = false, comboFired = false;
uint32_t comboStart = 0;

// Krecaca sie naklejka plyty (motyw Winyl): apka wysyla ja raz, deck obraca sama ~30 klatek/s.
const int SPIN_MAX = 80;
uint16_t spinSrc[SPIN_MAX * SPIN_MAX], spinOut[SPIN_MAX * SPIN_MAX];
int spinX = 0, spinY = 0, spinD = 0;
int16_t spinSpeed = 0;                    // stopnie na sekunde, 0 = stoi
float spinAngle = 0;
uint32_t spinT = 0;

// Ramie z igla (motyw Winyl): apka wysyla tlo obszaru ramienia, deck sam rysuje i przesuwa ramie.
// Geometria i kolory jak w app-rs/src/themes.rs (vinyl).
const float ARM_PX = 270, ARM_PY = 20, ARM_LEN = 140, ARM_REST = 112, ARM_ON = 141;
const uint16_t ARM_CREAM = 0xF739, ARM_GREY = 0x9470, ARM_BG = 0x1883;
const int ARM_MAX_PX = 160 * 180;
int armX = 0, armY = 0, armW = 0, armH = 0;
uint16_t *armBg = nullptr;
GFXcanvas16 *armCv = nullptr;
float armPos = 0;                         // 0 = na podporce, 1 = na plycie
uint32_t armT = 0;

// klawisz 2 od razu; 1 i 3 po puszczeniu, zeby trzymanie 1+3 nie przelaczalo utworow
void pollKeys() {
  uint32_t now = millis();
  for (int i = 0; i < 3; i++) {
    bool d = digitalRead(KEY[i]) == LOW;
    if (d != keyDown[i] && now - keyT[i] > 30) {
      keyDown[i] = d; keyT[i] = now;
      if (i == 1) {
        if (d && menuOpen) { sel ^= 1; menuDirty = true; }
        else if (d) Serial.write(KEYCODE[1]);
      } else if (!d && !comboUsed && !menuOpen) Serial.write(KEYCODE[i]);
    }
  }
  if (keyDown[0] && keyDown[2]) {
    comboUsed = true;
    if (!comboStart) comboStart = now | 1;
    if (!comboFired && now - comboStart >= HOLD_MS) { comboFired = true; menuToggle = true; }
  } else {
    comboStart = 0; comboFired = false;
    if (!keyDown[0] && !keyDown[2]) comboUsed = false;
  }
}

bool readExact(uint8_t *p, size_t n) {
  uint32_t t = millis();
  while (n) {
    int a = Serial.available();
    if (a > 0) {
      size_t r = Serial.readBytes(p, min((size_t)a, n));
      p += r; n -= r; t = millis();
    } else {
      pollKeys();
      if (millis() - t > 1000) return false;
    }
  }
  return true;
}

void centerText(const char *s, int y, int size, uint16_t color) {
  tft.setTextSize(size); tft.setTextColor(color);
  tft.setCursor((W - (int)strlen(s) * 6 * size) / 2, y); tft.print(s);
}

void drawMenu() {
  tft.fillScreen(BG);
  centerText("JEZYK / LANGUAGE", 22, 2, PURPLE);
  const char *opt[2] = {"POLSKI", "ENGLISH"};
  for (int i = 0; i < 2; i++) {
    int y = 62 + i * 64;
    if (sel == i) tft.fillRoundRect(48, y, 200, 50, 8, PINK);
    else tft.drawRoundRect(48, y, 200, 50, 8, PURPLE);
    centerText(opt[i], y + 14, 3, sel == i ? BG : WHITE);
  }
  centerText(sel ? "middle key = change" : "srodkowy = zmien", 200, 1, WHITE);
  centerText(sel ? "hold 1+3 for 10 s = save" : "1+3 przez 10 s = zapisz", 214, 1, WHITE);
}

void drawSplash() { tft.drawRGBBitmap(0, 0, lang ? SPLASH_EN : SPLASH_PL, W, H); }

void setLang(uint8_t l) {
  lang = l & 1;
  prefs.putUChar("lang", lang);
}

static int rng(void *, unsigned char *out, size_t len) { esp_fill_random(out, len); return 0; }

// odpowiedz na wyzwanie: "WA" + pub + n + cert + m + podpis(AUTH_PREFIX + wyzwanie)
void authenticate() {
  uint8_t ch[32];
  if (!readExact(ch, 32)) return;
  uint8_t msg[sizeof(AUTH_PREFIX) - 1 + 32], hash[32], sig[MBEDTLS_ECDSA_MAX_LEN];
  memcpy(msg, AUTH_PREFIX, sizeof(AUTH_PREFIX) - 1);
  memcpy(msg + sizeof(AUTH_PREFIX) - 1, ch, 32);
  mbedtls_sha256(msg, sizeof(msg), hash, 0);
  mbedtls_ecdsa_context ctx;
  mbedtls_ecdsa_init(&ctx);
  size_t slen = 0;
  bool ok = haveId && mbedtls_ecp_read_key(MBEDTLS_ECP_DP_SECP256R1, &ctx, DEV_PRIV, sizeof(DEV_PRIV)) == 0 &&
            mbedtls_ecdsa_write_signature(&ctx, MBEDTLS_MD_SHA256, hash, 32, sig, sizeof(sig), &slen, rng, NULL) == 0;
  mbedtls_ecdsa_free(&ctx);
  if (!ok) return;
  Serial.write("WA", 2);
  Serial.write(DEV_PUB, sizeof(DEV_PUB));
  Serial.write(certLen); Serial.write(DEV_CERT, certLen);
  Serial.write((uint8_t)slen); Serial.write(sig, slen);
}

void loadIdentity() {
  Preferences id;
  id.begin("ident", true);
  certLen = id.getBytes("cert", DEV_CERT, sizeof(DEV_CERT));
  haveId = id.getBytes("priv", DEV_PRIV, 32) == 32 && id.getBytes("pub", DEV_PUB, 65) == 65 && certLen > 0;
  id.end();
}

// "WI" klucz(32) + pub(65) + n + cert(n): tylko raz, na decku bez tozsamosci; 'K' zapisano, 'X' odmowa
void receiveIdentity() {
  uint8_t priv[32], pub[65], n, cert[80];
  if (!readExact(priv, 32) || !readExact(pub, 65) || !readExact(&n, 1) || n == 0 || n > 80 || !readExact(cert, n)) return;
  if (haveId) { Serial.write('X'); return; }
  Preferences id;
  id.begin("ident", false);
  id.putBytes("priv", priv, 32); id.putBytes("pub", pub, 65); id.putBytes("cert", cert, n);
  id.end();
  loadIdentity();
  Serial.write(haveId ? 'K' : 'X');
}

void drawUpdate(int pct) {                  // pct < 0: ekran startowy aktualizacji
  if (pct < 0) {
    tft.fillScreen(BG);
    centerText(lang ? "UPDATING DECK" : "AKTUALIZACJA DECKA", 64, 2, WHITE);
    tft.drawRoundRect(38, 104, 220, 26, 8, PURPLE);
    centerText(lang ? "do not unplug the deck" : "nie odlaczaj decka", 186, 1, PURPLE);
    return;
  }
  tft.fillRoundRect(42, 108, max(8, 212 * pct / 100), 18, 6, PINK);
  char t[8]; snprintf(t, sizeof(t), "%d%%", pct);
  tft.fillRect(100, 142, 96, 20, BG);
  centerText(t, 144, 2, WHITE);
}

// "WU" + rozmiar (uint32) + obraz w kawalkach po CHUNK*2 bajtow, kazdy potwierdzany 'K'; na koncu 'D' (ok) albo 'X'
void receiveUpdate() {
  uint32_t size;
  if (!readExact((uint8_t *)&size, 4)) return;
  spinD = 0; spinSpeed = 0; armW = 0;       // animacje nie rysuja po pasku
  bool ok = size > 0 && Update.begin(size);
  drawUpdate(-1);
  drawUpdate(0);
  uint32_t done = 0;
  int shown = 0;
  while (done < size) {
    size_t n = min((uint32_t)sizeof(buf), size - done);
    if (!readExact((uint8_t *)buf, n)) { Update.abort(); drawSplash(); return; }
    if (ok && Update.write((uint8_t *)buf, n) != n) ok = false;
    done += n;
    int pct = (uint64_t)done * 100 / size;
    if (pct != shown) { shown = pct; drawUpdate(pct); }
    Serial.write('K');
  }
  ok = ok && Update.end(true);              // sprawdza sume obrazu; zly obraz = zostaje stary firmware
  Serial.write(ok ? 'D' : 'X');
  Serial.flush();
  if (!ok) { Update.abort(); drawSplash(); return; }
  centerText(lang ? "DONE - RESTARTING" : "GOTOWE - RESTART", 214, 1, WHITE);
  delay(500);
  ESP.restart();
}

// Bufor klatki: caly prostokat najpierw do RAM, potem na ekran jednym ruchem (bez "zjezdzania" z gory na dol).
// Kawalki po 24 wiersze, bo duzy jeden blok czesto sie nie miesci w pamieci ESP32.
const int SEG_PX = W * 24, NSEG = (W * H + SEG_PX - 1) / SEG_PX;
uint16_t *seg[NSEG];
bool segTried = false, segOk = false;

bool frameBuffer() {
  if (segTried) return segOk;
  segTried = true;
  for (int i = 0; i < NSEG; i++) {
    seg[i] = (uint16_t *)malloc(SEG_PX * 2);
    if (!seg[i]) { while (i--) free(seg[i]); return segOk = false; }   // za malo pamieci: rysujemy jak dawniej
  }
  return segOk = true;
}

bool dropFrameBuffer() {                  // zwalnia bufor; klatki rysujemy wtedy jak dawniej
  if (!segOk) return false;
  for (int i = 0; i < NSEG; i++) free(seg[i]);
  segOk = false;
  return true;
}

void receiveFrame() {
  uint16_t r[4];
  if (!readExact((uint8_t *)r, 8)) return;
  int x = r[0], y = r[1], w = r[2], h = r[3];
  if (w == 0 || h == 0 || x + w > W || y + h > H) return;       // zle wymiary - ignoruj
  int32_t left = (int32_t)w * h;
  bool draw = !menuOpen;                  // w menu odbieramy klatki (apka czeka na 'K'), ale ich nie rysujemy
  bool buffered = draw && frameBuffer();
  if (draw && !buffered) { tft.startWrite(); tft.setAddrWindow(x, y, w, h); }
  int32_t at = 0;
  bool whole = true;
  while (left > 0) {
    int n = min((int32_t)CHUNK, left);
    if (!readExact((uint8_t *)buf, n * 2)) { whole = false; break; }
    if (buffered) {
      for (int done = 0; done < n;) {        // kawalek moze przejsc przez granice segmentow
        int s = (at + done) / SEG_PX, o = (at + done) % SEG_PX, k = min(n - done, SEG_PX - o);
        memcpy(seg[s] + o, buf + done, k * 2);
        done += k;
      }
      at += n;
    } else if (draw) tft.writePixels(buf, n);
    left -= n;
    Serial.write('K');
  }
  if (buffered && whole) {                   // cala klatka naraz; urwana zostaje niewidoczna
    tft.startWrite(); tft.setAddrWindow(x, y, w, h);
    for (int32_t done = 0; done < at; done += SEG_PX) tft.writePixels(seg[done / SEG_PX], min((int32_t)SEG_PX, at - done));
    tft.endWrite();
  } else if (draw && !buffered) tft.endWrite();
  // klatka zamalowala naklejke - od razu narysuj ja pod aktualnym katem
  if (draw && spinD && x < spinX + spinD && spinX < x + w && y < spinY + spinD && spinY < y + h) drawSpin();
  if (draw && armW && x < armX + armW && armX < x + w && y < armY + armH && armY < y + h) drawArm();
}

// Klatka skompresowana: pary (ile, kolor). Plaskie tlo = kilka razy mniej bajtow przez kabel.
void receiveRle() {
  uint16_t r[4]; uint32_t pairs;
  if (!readExact((uint8_t *)r, 8) || !readExact((uint8_t *)&pairs, 4)) return;
  int x = r[0], y = r[1], w = r[2], h = r[3];
  bool ok = w > 0 && h > 0 && x + w <= W && y + h <= H;   // zle wymiary: dane odbieramy (apka czeka na 'K'), nie rysujemy
  bool draw = ok && !menuOpen;
  bool buffered = draw && frameBuffer();
  if (draw && !buffered) { tft.startWrite(); tft.setAddrWindow(x, y, w, h); }
  int32_t total = (int32_t)w * h, at = 0;
  bool whole = true;
  while (pairs > 0) {
    int n = min((uint32_t)(CHUNK / 2), pairs);
    if (!readExact((uint8_t *)buf, n * 4)) { whole = false; break; }
    for (int i = 0; i < n; i++) {
      int32_t cnt = min((int32_t)buf[2 * i], total - at);
      uint16_t c = buf[2 * i + 1];
      if (buffered) {
        for (int32_t k = 0; k < cnt;) {
          int s = (at + k) / SEG_PX, o = (at + k) % SEG_PX, m = min(cnt - k, (int32_t)(SEG_PX - o));
          for (int q = 0; q < m; q++) seg[s][o + q] = c;
          k += m;
        }
      } else if (draw && cnt > 0) tft.writeColor(c, cnt);
      at += cnt;
    }
    pairs -= n;
    Serial.write('K');
  }
  if (buffered && whole && at == total) {
    tft.startWrite(); tft.setAddrWindow(x, y, w, h);
    for (int32_t done = 0; done < at; done += SEG_PX) tft.writePixels(seg[done / SEG_PX], min((int32_t)SEG_PX, at - done));
    tft.endWrite();
  } else if (draw && !buffered) tft.endWrite();
  if (draw && spinD && x < spinX + spinD && spinX < x + w && y < spinY + spinD && spinY < y + h) drawSpin();
  if (draw && armW && x < armX + armW && armX < x + w && y < armY + armH && armY < y + h) drawArm();
}

// RGB565 (bajty jak z apki) -> skladowe i z powrotem, do wygladzania obrotu
static inline void unpack(uint16_t c, int &r, int &g, int &b) { r = c >> 11; g = (c >> 5) & 63; b = c & 31; }

void drawSpin() {
  if (spinD == 0 || menuOpen) return;
  float a = spinAngle * DEG_TO_RAD, sn = sinf(a), cs = cosf(a);
  float c = (spinD - 1) / 2.0f, r2 = (spinD / 2.0f) * (spinD / 2.0f);
  for (int y = 0; y < spinD; y++) {
    for (int x = 0; x < spinD; x++) {
      float dx = x - c, dy = y - c;
      int i = y * spinD + x;
      if (dx * dx + dy * dy > r2) { spinOut[i] = spinSrc[i]; continue; }   // poza naklejka: rowki stoja
      float sx = c + dx * cs + dy * sn, sy = c - dx * sn + dy * cs;
      int x0 = constrain((int)sx, 0, spinD - 1), y0 = constrain((int)sy, 0, spinD - 1);
      int x1 = min(x0 + 1, spinD - 1), y1 = min(y0 + 1, spinD - 1);
      float fx = constrain(sx - x0, 0.0f, 1.0f), fy = constrain(sy - y0, 0.0f, 1.0f);
      int r[4], g[4], b[4];
      unpack(spinSrc[y0 * spinD + x0], r[0], g[0], b[0]);
      unpack(spinSrc[y0 * spinD + x1], r[1], g[1], b[1]);
      unpack(spinSrc[y1 * spinD + x0], r[2], g[2], b[2]);
      unpack(spinSrc[y1 * spinD + x1], r[3], g[3], b[3]);
      float w0 = (1 - fx) * (1 - fy), w1 = fx * (1 - fy), w2 = (1 - fx) * fy, w3 = fx * fy;
      int rr = r[0] * w0 + r[1] * w1 + r[2] * w2 + r[3] * w3 + 0.5f;
      int gg = g[0] * w0 + g[1] * w1 + g[2] * w2 + g[3] * w3 + 0.5f;
      int bb = b[0] * w0 + b[1] * w1 + b[2] * w2 + b[3] * w3 + 0.5f;
      spinOut[i] = (rr << 11) | (gg << 5) | bb;
    }
  }
  tft.startWrite();
  tft.setAddrWindow(spinX, spinY, spinD, spinD);
  tft.writePixels(spinOut, spinD * spinD);
  tft.endWrite();
}

// gruba linia jako dwa trojkaty + zaokraglony koniec
void thickLine(GFXcanvas16 *c, float x0, float y0, float x1, float y1, float w, uint16_t col) {
  float dx = x1 - x0, dy = y1 - y0, l = sqrtf(dx * dx + dy * dy);
  if (l < 0.01f) return;
  float nx = -dy / l * w / 2, ny = dx / l * w / 2;
  c->fillTriangle(x0 + nx, y0 + ny, x1 + nx, y1 + ny, x1 - nx, y1 - ny, col);
  c->fillTriangle(x0 + nx, y0 + ny, x1 - nx, y1 - ny, x0 - nx, y0 - ny, col);
  c->fillCircle(x1, y1, w / 2, col);
}

void drawArm() {
  if (armW == 0 || menuOpen) return;
  memcpy(armCv->getBuffer(), armBg, armW * armH * 2);
  float k = armPos * armPos * (3 - 2 * armPos);                 // lagodny start i koniec
  float a = (ARM_REST + (ARM_ON - ARM_REST) * k) * DEG_TO_RAD, ux = cosf(a), uy = sinf(a);
  float px = ARM_PX - armX, py = ARM_PY - armY;
  float hx0 = px + ARM_LEN * ux, hy0 = py + ARM_LEN * uy;          // glowica
  float ex = px + 0.55f * ARM_LEN * ux + 6 * uy, ey = py + 0.55f * ARM_LEN * uy - 6 * ux;
  armCv->fillCircle(px - 16 * ux, py - 16 * uy, 8, ARM_GREY);       // przeciwwaga
  thickLine(armCv, px, py, ex, ey, 3, ARM_CREAM);
  thickLine(armCv, ex, ey, hx0, hy0, 3, ARM_CREAM);
  float hx = ux * 0.94f - uy * 0.34f, hy = uy * 0.94f + ux * 0.34f, vx = -hy, vy = hx;
  float cx[4], cy[4], A[4] = {-4, 10, 10, -4}, B[4] = {-5, -5, 5, 5};
  for (int i = 0; i < 4; i++) { cx[i] = hx0 + hx * A[i] + vx * B[i]; cy[i] = hy0 + hy * A[i] + vy * B[i]; }
  armCv->fillTriangle(cx[0], cy[0], cx[1], cy[1], cx[2], cy[2], ARM_CREAM);
  armCv->fillTriangle(cx[0], cy[0], cx[2], cy[2], cx[3], cy[3], ARM_CREAM);
  armCv->fillCircle(px, py, 7, ARM_CREAM);
  armCv->fillCircle(px, py, 3, ARM_BG);
  tft.drawRGBBitmap(armX, armY, armCv->getBuffer(), armW, armH);
}

// "WM" x y w h (uint16) + tlo obszaru ramienia (kawalki z 'K'); w = 0 wylacza ramie
void receiveArm() {
  uint16_t r[4];
  if (!readExact((uint8_t *)r, 8)) return;
  int x = r[0], y = r[1], w = r[2], h = r[3];
  if (w == 0 || h == 0) { armW = 0; return; }
  if ((int32_t)w * h > ARM_MAX_PX || x + w > W || y + h > H) return;
  if (w != armW || h != armH || !armBg) {
    free(armBg); delete armCv;
    armBg = (uint16_t *)malloc(w * h * 2);
    armCv = new GFXcanvas16(w, h);
    if ((!armBg || !armCv->getBuffer()) && dropFrameBuffer()) {   // ramie winyla wazniejsze niz bufor klatki
      free(armBg); delete armCv;
      armBg = (uint16_t *)malloc(w * h * 2);
      armCv = new GFXcanvas16(w, h);
    }
    if (!armBg || !armCv->getBuffer()) { armW = 0; return; }
  }
  int32_t left = (int32_t)w * h, at = 0;
  while (left > 0) {
    int n = min((int32_t)CHUNK, left);
    if (!readExact((uint8_t *)(armBg + at), n * 2)) { armW = 0; return; }
    at += n; left -= n;
    Serial.write('K');
  }
  armX = x; armY = y; armW = w; armH = h;
  drawArm();
}

// "WR" x y d (uint16) + d*d pikseli (kawalki z 'K'); d = 0 wylacza krecenie
void receiveSpin() {
  uint16_t r[3];
  if (!readExact((uint8_t *)r, 6)) return;
  int x = r[0], y = r[1], d = r[2];
  if (d == 0) { spinD = 0; spinSpeed = 0; return; }
  if (d > SPIN_MAX || x + d > W || y + d > H) return;
  int32_t left = (int32_t)d * d, at = 0;
  while (left > 0) {
    int n = min((int32_t)CHUNK, left);
    if (!readExact((uint8_t *)(spinSrc + at), n * 2)) { spinD = 0; return; }
    at += n; left -= n;
    Serial.write('K');
  }
  spinX = x; spinY = y; spinD = d;
  drawSpin();
}

void setup() {
  Serial.setRxBufferSize(4096);
  Serial.begin(BAUD);
  Serial.setTimeout(50);
  for (int i = 0; i < 3; i++) pinMode(KEY[i], INPUT_PULLUP);
  pinMode(TFT_BLK, OUTPUT);
  digitalWrite(TFT_BLK, HIGH);
  tft.init(240, 296);
  tft.setRotation(ROT);
  tft.fitPanel();
  tft.invertDisplay(INVERT);
  prefs.begin("warstwa", false);
  lang = prefs.getUChar("lang", 0) & 1;
  loadIdentity();
  drawSplash();
}

void loop() {
  pollKeys();
  if (menuToggle) {
    menuToggle = false;
    if (!menuOpen) { menuOpen = true; sel = lang; drawMenu(); }
    else {
      menuOpen = false; setLang(sel);
      drawSplash();
      Serial.write(lang ? 'E' : 'P');     // apka zapisze jezyk i przerysuje caly ekran
    }
  }
  if (menuOpen && menuDirty) { menuDirty = false; drawMenu(); }
  uint32_t now = millis();
  if (spinD && spinSpeed && now - spinT >= 33) {
    spinAngle = fmodf(spinAngle + spinSpeed * (now - spinT) / 1000.0f, 360.0f);
    spinT = now;
    drawSpin();
  } else if (!spinSpeed) spinT = now;
  float armTarget = spinSpeed ? 1 : 0;      // gra = igla na plycie, pauza = ramie na podporce
  if (armW && armPos != armTarget && now - armT >= 33) {
    float step = (now - armT) / 1000.0f * 1.5f;
    armPos = armTarget > armPos ? min(armTarget, armPos + step) : max(armTarget, armPos - step);
    armT = now;
    drawArm();
  } else if (armPos == armTarget) armT = now;
  if (Serial.available() && Serial.read() == 'W') {
    uint8_t c;
    if (!readExact(&c, 1)) return;
    if (c == 'F') receiveFrame();
    else if (c == 'Z') receiveRle();
    else if (c == 'R') receiveSpin();
    else if (c == 'M') receiveArm();
    else if (c == 'S') { int16_t v; if (readExact((uint8_t *)&v, 2)) spinSpeed = v; }
    else if (c == 'A') authenticate();
    else if (c == 'V') { Serial.write('V'); Serial.write((uint8_t)strlen(FW_VERSION)); Serial.write(FW_VERSION); }
    else if (c == 'U') receiveUpdate();
    else if (c == 'I') receiveIdentity();
    else if (c == 'L' && readExact(&c, 1) && (c == 'P' || c == 'E')) {
      uint8_t l = c == 'E';
      if (l != lang) { setLang(l); if (menuOpen) { menuOpen = false; drawSplash(); } }
    }
  }
}
