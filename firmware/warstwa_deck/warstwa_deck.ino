// Warstwa Music Deck - firmware. ESP32 D1 mini (MiniKit) + ekran 2.01" ST7789 240x296 (poziomo) + 3 klawisze.
// Protokol z apka: patrz app/device.py.
// Menu jezyka: przytrzymaj 1 i 3 naraz przez 10 s; srodkowy (2) zmienia wybor; znowu 1+3 przez 10 s = zapisz.
// Biblioteki: "Adafruit ST7735 and ST7789 Library" + "Adafruit GFX Library". Plytka: "MH ET LIVE ESP32MiniKit".
// NIE wgrywac recznie: tozsamosc decka (device_identity.h) dodaje vendor_tools/vendor_tool.py provision.
#include <Adafruit_GFX.h>
#include <Adafruit_ST7789.h>
#include <SPI.h>
#include <Preferences.h>
#include "mbedtls/ecdsa.h"
#include "mbedtls/sha256.h"
#include "esp_random.h"
#include "splash.h"            // ekrany startowe PL/EN (vendor_tools/build_splash.py)
#include "device_identity.h"   // DEV_PRIV, DEV_PUB, DEV_CERT - tylko na czas wgrywania

#define TFT_CS   5             // SCL=18, SDA=23 (sprzetowe SPI)
#define TFT_DC   16
#define TFT_RST  17
#define TFT_BLK  4

const int KEY[3] = {32, 33, 25};          // od lewej: 1, 2, 3
const char KEYCODE[3] = {'A', 'B', 'C'};  // poprzedni, play/pauza, nastepny
const uint32_t BAUD = 921600;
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
bool keyDown[3];
uint32_t keyT[3];
uint8_t lang = 0, sel = 0;                // 0 = polski, 1 = english
bool menuOpen = false, menuToggle = false, menuDirty = false, langChanged = false;
bool comboUsed = false, comboFired = false;
uint32_t comboStart = 0;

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
  bool ok = mbedtls_ecp_read_key(MBEDTLS_ECP_DP_SECP256R1, &ctx, DEV_PRIV, sizeof(DEV_PRIV)) == 0 &&
            mbedtls_ecdsa_write_signature(&ctx, MBEDTLS_MD_SHA256, hash, 32, sig, sizeof(sig), &slen, rng, NULL) == 0;
  mbedtls_ecdsa_free(&ctx);
  if (!ok) return;
  Serial.write("WA", 2);
  Serial.write(DEV_PUB, sizeof(DEV_PUB));
  Serial.write((uint8_t)sizeof(DEV_CERT)); Serial.write(DEV_CERT, sizeof(DEV_CERT));
  Serial.write((uint8_t)slen); Serial.write(sig, slen);
}

void receiveFrame() {
  uint16_t r[4];
  if (!readExact((uint8_t *)r, 8)) return;
  int x = r[0], y = r[1], w = r[2], h = r[3];
  if (w == 0 || h == 0 || x + w > W || y + h > H) return;       // zle wymiary - ignoruj
  int32_t left = (int32_t)w * h;
  bool draw = !menuOpen;                  // w menu odbieramy klatki (apka czeka na 'K'), ale ich nie rysujemy
  if (draw) { tft.startWrite(); tft.setAddrWindow(x, y, w, h); }
  while (left > 0) {
    int n = min((int32_t)CHUNK, left);
    if (!readExact((uint8_t *)buf, n * 2)) break;
    if (draw) tft.writePixels(buf, n);
    left -= n;
    Serial.write('K');
  }
  if (draw) tft.endWrite();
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
  if (Serial.available() && Serial.read() == 'W') {
    uint8_t c;
    if (!readExact(&c, 1)) return;
    if (c == 'F') receiveFrame();
    else if (c == 'A') authenticate();
    else if (c == 'L' && readExact(&c, 1) && (c == 'P' || c == 'E')) {
      uint8_t l = c == 'E';
      if (l != lang) { setLang(l); if (menuOpen) { menuOpen = false; drawSplash(); } }
    }
  }
}
