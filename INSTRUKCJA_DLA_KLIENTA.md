# Warstwa Music Deck – instrukcja

Deck pokazuje na ekranie to, co gra na komputerze (okładkę, tytuł, wykonawcę, czas), a trzema klawiszami przełączasz utwory i pauzujesz.
Do działania potrzebna jest darmowa aplikacja **Warstwa Music Deck** na Windows 10/11.

---

## 1. Zainstaluj aplikację

1. Pobierz instalator: **https://github.com/hauknaMatata/warstwa-music-deck-releases/releases/latest**
   (plik **Warstwa_Music_Deck_Setup.exe**).
2. Uruchom go dwuklikiem.
3. Jeśli pojawi się niebieskie okno **„System Windows ochronił ten komputer”**:
   kliknij **Więcej informacji**, a potem **Uruchom mimo to**.
   Aplikacja jest bezpieczna, po prostu nie ma jeszcze płatnego certyfikatu Microsoftu.
4. Przejdź przez instalator. Na końcu możesz zaznaczyć:
   - **Ikona na pulpicie**,
   - **Uruchamiaj razem z Windows**, żeby deck działał od razu po włączeniu komputera.

### Gdy Windows blokuje instalator („Zasady kontroli aplikacji zablokowały ten plik”)
To funkcja **Inteligentna kontrola aplikacji** (Smart App Control). Blokuje programy bez certyfikatu Microsoftu.

1. Kliknij prawym przyciskiem na **Warstwa_Music_Deck_Setup.exe** → **Właściwości**.
2. Na dole zakładki **Ogólne** zaznacz **Odblokuj** (jeśli jest) → **OK**.
3. Uruchom instalator jeszcze raz.

Jeśli dalej blokuje, możesz ją wyłączyć: **Start → Zabezpieczenia Windows → Kontrola aplikacji i przeglądarki → Ustawienia inteligentnej kontroli aplikacji → Wyłączone**.
Uwaga: na części komputerów nie da się jej potem włączyć z powrotem bez resetu Windowsa. Antywirus działa dalej normalnie. Jeśli nie chcesz jej wyłączać, napisz do nas.

---

## 2. Podłącz deck

1. Podłącz deck kablem USB do komputera.
2. Otwórz aplikację. W prawym górnym rogu status zmieni się z żółtego **„Szukam decka…”** na zielony **„Połączono · WD-…”**.
3. Włącz muzykę w **Spotify, YouTube Music, YouTube w przeglądarce albo Apple Music**. Na decku pojawi się okładka i tytuł.

Jeśli status jest czerwony, **„To nie jest oryginalny deck”**, to aplikacja wykryła urządzenie, które nie jest deckiem Warstwy. Działa tylko z oryginalnymi deckami.

---

## 3. Klawisze decka

| Klawisz | Co robi |
|---|---|
| **lewy** | poprzedni utwór |
| **środkowy** | pauza / play |
| **prawy** | następny utwór |
| **lewy + prawy przytrzymane 10 s** | menu języka na decku |

W menu języka **środkowy** klawisz przełącza Polski / English. Przytrzymaj znowu **lewy + prawy przez 10 s**, żeby zapisać.

---

## 4. Aplikacja

- **Na ekranie decka**: podgląd tego, co teraz widać na decku.
- **Motyw ekranu**: wybierz wygląd decka:
  - **Czaszka**,
  - **Neon**,
  - **Retro**,
  - **Winyl**: płyta kręci się, a igła najeżdża na nią przy odtwarzaniu,
  - **Biały**,
  - **Czarny**,
  - **Niebieski**,
  - **Claude**: maskotka Claude Code pokazuje, czy Claude pracuje, odpoczywa (wędkuje albo pije kawę) czy śpi, a pod nią gra muzyka. Kiedy leci muzyka, czasem tańczy,
  - **iPod**: duże niebieskie słowa piosenki na białym ekranie, wpadają słowo po słowie,
  - **Tekst**: jak w Apple Music: okładka po lewej, tekst piosenki po prawej, rozmyte kolorowe tło.
- Teksty piosenek pobierają się z darmowej bazy LRCLIB (wysyłany jest tylko tytuł, wykonawca i długość utworu). Jeśli bazy nie ma danej piosenki, pokazuje się „brak tekstu”.
- **Połącz plan Claude**: na motywie Claude pokazuje zużycie limitów planu Pro/Max (5 h i tydzień). Dane przychodzą z Claude Code w terminalu, po pierwszej wiadomości. Jeśli masz już własny pasek stanu w Claude Code, aplikacja go nie nadpisze.
- **Język**: Polski / English, na decku i w aplikacji.
- **Wygląd aplikacji**: Ciemny / Jasny.
- **Uruchamiaj razem z Windows**: aplikacja startuje sama, schowana obok zegara.

Zamknięcie okna (✕) **chowa** aplikację obok zegara, a deck działa dalej.
Kliknij ikonkę Warstwy obok zegara, żeby otworzyć okno. **Zamknij** w menu tej ikonki wyłącza aplikację całkiem.

---

## 5. Aktualizacje

### Aplikacja aktualizuje się sama
Przy starcie i potem co godzinę aplikacja sprawdza, czy jest nowa wersja. Jeśli jest:
1. W górnym pasku pojawia się **„Pobieram aktualizację…”**.
2. Aplikacja pobiera nową wersję i sprawdza jej podpis Warstwy. Podrobiony plik zostanie odrzucony.
3. Aktualizacja instaluje się sama i aplikacja włącza się z powrotem.

Jeśli coś się nie uda (np. zablokuje to Windows), pojawi się czerwony przycisk **„Nie udało się — spróbuj ponownie”**. Możesz też pobrać instalator ręcznie z linku z punktu 1.

### Aktualizacja decka (firmware)
Gdy wydamy nowe oprogramowanie decka, w górnym pasku aplikacji pojawi się niebieski przycisk
**„Nowy firmware — zaktualizuj decka do v…”**.

1. Kliknij go.
2. Na ekranie decka pojawi się **„AKTUALIZACJA DECKA”** i pasek postępu z procentami. Aplikacja pokazuje te same procenty.
3. **Nie odłączaj decka**, dopóki pasek nie dojdzie do końca (około 10 sekund).
4. Deck sam się zrestartuje i połączy z aplikacją.

Aktualizacja jest bezpieczna: deck przyjmuje tylko kompletny, sprawdzony plik. Jeśli coś przerwie aktualizację (np. wyjmiesz kabel), deck zostaje na poprzedniej wersji. Wtedy kliknij przycisk jeszcze raz.

---

## 6. Gdy coś nie działa

| Problem | Co zrobić |
|---|---|
| Status ciągle **„Szukam decka…”** | Wyjmij i włóż kabel USB. Użyj kabla do danych (niektóre kable tylko ładują). Spróbuj innego portu USB. |
| Deck nic nie pokazuje, choć muzyka gra | Sprawdź, czy odtwarzacz jest na liście z punktu 2. Zatrzymaj i włącz muzykę jeszcze raz. |
| Klawisze nie przełączają utworów | Kliknij raz w okno odtwarzacza i spróbuj znowu. W YouTube „następny” działa tylko w playliście. |
| Aplikacja zniknęła | Szukaj ikonki obok zegara (czasem pod strzałką **^**). |
| Inny problem | Napisz do nas przez **warstwa.online**. |

## 7. Linux

1. Pobierz **Warstwa_Music_Deck-x86_64.AppImage** z https://github.com/hauknaMatata/warstwa-music-deck-releases/releases/latest.
2. Nadaj mu prawo uruchamiania i włącz go:
   ```
   chmod +x Warstwa_Music_Deck-x86_64.AppImage
   ./Warstwa_Music_Deck-x86_64.AppImage
   ```
3. **Dostęp do USB (tylko raz):** Linux domyślnie nie pozwala zwykłym programom używać portu decka.
   Wpisz w terminalu, a potem wyloguj się i zaloguj ponownie:
   ```
   sudo usermod -aG dialout $USER
   ```
   (Arch / Manjaro: zamiast `dialout` wpisz `uucp`.)

- Muzyka: działa każdy odtwarzacz widoczny w panelu multimediów pulpitu (Spotify, YouTube Music
  w przeglądarce, VLC, Rhythmbox…).
- Zamknięcie okna **kończy** aplikację (na Windows chowa ją do zasobnika).
- Ikonka w zasobniku: w GNOME potrzebne jest rozszerzenie **AppIndicator** (w Ubuntu jest od razu).
- Aktualizacje działają tak samo: AppImage sam podmienia się na nową, podpisaną wersję.

---

# Warstwa Music Deck – guide (English)

**Install**
1. Download **Warstwa_Music_Deck_Setup.exe** from https://github.com/hauknaMatata/warstwa-music-deck-releases/releases/latest and run it.
2. If you see **“Windows protected your PC”**, click **More info → Run anyway**.
3. If Windows says **“An app control policy blocked this file”** (Smart App Control): right-click the file → **Properties** → tick **Unblock** → run it again.

**Connect**
- Plug the deck in over USB. The app shows a green **“Connected”**.
- Play music in Spotify, YouTube Music, YouTube or Apple Music.

**Keys**
- left = previous
- middle = play/pause
- right = next
- hold left + right for 10 s = language menu on the deck

**App**
- Screen themes:
  - Skull
  - Neon
  - Retro
  - Vinyl (the record spins while playing)
  - White
  - Black
  - Blue
  - Claude: the Claude Code mascot shows whether Claude is working, resting (fishing or having coffee) or asleep, with music below.
  - iPod: big blue song lyrics on a white screen, word by word
  - Lyrics: Apple Music style: cover on the left, synced lyrics on the right
- **Connect Claude plan**: shows your Pro/Max plan limits (5 h and week) on the Claude theme. Data comes from Claude Code in the terminal after your first message.
- Language, light/dark look, start with Windows.
- Closing the window keeps the app next to the clock. Use **Quit** in the tray icon menu to exit.

**Updates**
- The app updates itself: it checks at start and every hour, then installs the signed update.
- When new deck firmware is out, click **“New firmware — update deck to v…”**. The deck shows a progress bar; don't unplug it until it restarts (about 10 s).

**Linux**
- Download **Warstwa_Music_Deck-x86_64.AppImage**, then `chmod +x` it and run it.
- USB access (once): `sudo usermod -aG dialout $USER`, then log out and back in (Arch: `uucp` instead of `dialout`).
- Works with any player shown in your desktop's media controls (MPRIS).
- Closing the window quits the app. GNOME needs the AppIndicator extension for the tray icon.
- The AppImage updates itself to new signed versions.
