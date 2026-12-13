# Warstwa Music Deck

Deck z ekranem 2.01" i 3 klawiszami. Apka na Windows pokazuje na nim, co teraz gra
(Spotify, Apple Music, YouTube Music i każde inne źródło widoczne w Windows), a klawisze
sterują muzyką.

## Dla klienta
1. Podłącz deck kablem USB.
2. Uruchom `Warstwa Music Deck.exe`. Przy zegarze pojawi się ikonka z czaszką.
3. Prawy klik na ikonkę:
   - **Motyw**: Czaszka, Neon, Minimal, Retro albo Winyl
   - **Język**: Polski albo English (deck przełącza się razem z apką)
   - **Uruchamiaj z Windows**: apka startuje sama
   - **Zamknij**

Język można też zmienić na samym decku: przytrzymaj klawisze 1 i 3 przez 10 s, środkowym
wybierz język, potem znowu przytrzymaj 1+3 przez 10 s, żeby zapisać.

Apka nie potrzebuje praw administratora, nie łączy się z internetem i nie zbiera danych.
Ustawienia i log są w `%APPDATA%\WarstwaDeck`.

## Zabezpieczenie: apka działa tylko z oryginalnym deckiem
- Każdy deck ma własny klucz prywatny (P-256), wgrywany do firmware przy produkcji.
- Klucz decka jest podpisany **kluczem sprzedawcy** (`vendor_secret/vendor_private.pem`).
- Apka zna tylko **publiczną** część klucza sprzedawcy (`app/vendor_public.py`). Przy każdym
  połączeniu wysyła losowe wyzwanie i sprawdza podpis decka oraz podpis sprzedawcy.
  Podróbka bez twojego klucza nie przejdzie, a z samej apki nie da się go wyciągnąć.

**`vendor_secret/` to najważniejszy plik firmy:** zrób kopię na pendrive i trzymaj offline.
Nigdy go nie wysyłaj ani nie wrzucaj do internetu. Jeśli go zgubisz, nie podpiszesz nowych decków.
Jeśli wycieknie, ktoś może robić podróbki.

## Produkcja (dla ciebie)
Wymagania: Arduino IDE z pakietem esp32 i bibliotekami Adafruit ST7789 i GFX, a w folderze
projektu `.venv` (już jest).

```powershell
.venv\Scripts\python.exe vendor_tools\vendor_tool.py provision --port COM5
```
Tworzy nową tożsamość decka (np. `WD-992460`), wgrywa firmware i zapisuje klucz w
`vendor_secret/devices/`. Robisz to raz dla każdego sprzedanego decka.

Ponowne wgranie tego samego decka (np. po zmianie firmware):
```powershell
.venv\Scripts\python.exe vendor_tools\vendor_tool.py reflash --id WD-992460 --port COM5
```

Budowanie `.exe` po zmianach w apce: polecenie PyInstaller jest w `build_exe.ps1`.

## Do zrobienia przed sprzedażą
1. **Podpis cyfrowy .exe** (certyfikat Code Signing, ok. 200–400 zł/rok). Bez niego Windows
   SmartScreen pokazuje klientom ostrzeżenie „nieznany wydawca”.
2. **Zablokowanie firmware w ESP32** (szyfrowanie flash i secure boot), żeby nikt nie
   odczytał klucza z płytki. To jest NIEODWRACALNE (wypala bezpieczniki eFuse), robimy to
   osobno, najpierw na jednej płytce testowej. Opis: `BLOKADA_FIRMWARE.md`.
3. Nazwy, grafiki i motywy są oryginalne. Nie dodawaj nazw artystów, okładek albumów ani
   cudzych logo.

## Licencja
Kod jest open source na licencji GPL-3.0 (plik `LICENSE`): możesz go używać i zmieniać, ale swoją przerobioną wersję musisz też wydać jako open source na GPL-3.0. Klucze sprzedawcy i decków (`vendor_secret/`) nie są częścią repo.
