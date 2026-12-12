# Blokada firmware w ESP32 (jeszcze NIE zrobiona)

Teraz klucz decka jest zapisany w firmware, ale pamięć flash nie jest zaszyfrowana. Ktoś,
kto ma deck i odpowiednią wiedzę, może odczytać flash przez USB i skopiować klucz jednego
decka. Klucza sprzedawcy w decku nie ma, więc nadal nie da się podpisać nowych podróbek.
Skopiowany klucz można jednak wgrać do wielu klonów.

Blokada robi dwie rzeczy:
- **Flash encryption**: zawartość pamięci jest szyfrowana kluczem zapisanym w samym chipie,
  więc odczyt przez USB daje tylko szum.
- **Secure boot**: chip uruchamia tylko firmware podpisany twoim kluczem, więc nie da się
  wgrać obcego programu, który wyciągnie dane.

## Uwaga: to jest NIEODWRACALNE
Obie funkcje wypalają bezpieczniki (eFuse) w chipie. Pomyłka może trwale zablokować płytkę
albo uniemożliwić aktualizacje. Dlatego:
1. Robimy to na **jednej płytce testowej**, a nie na decku klienta.
2. Wymaga to zbudowania firmware w **ESP-IDF** (z Arduino jako komponentem). Gotowy
   bootloader z Arduino IDE nie obsługuje tych funkcji.
3. Trzeba wygenerować i bezpiecznie przechować **klucz podpisu secure boot**, tak jak
   `vendor_secret/`. Bez niego nie wgrasz już żadnej aktualizacji.
4. Najpierw tryb „development” (pozwala jeszcze wgrywać), a dopiero po teście „release”.

Powiedz, kiedy chcesz to zrobić. Przeprowadzę to krok po kroku na płytce testowej.
