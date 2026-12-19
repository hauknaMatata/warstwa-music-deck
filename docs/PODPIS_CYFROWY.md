# Podpis cyfrowy EXE (Microsoft Artifact Signing)

CI (`.github/workflows/build.yml`, job `app`) podpisuje dwa pliki:

1. `dist-ci\Warstwa Music Deck.exe` — zaraz po kompilacji, **przed** MSIX i Inno Setup (instalator pakuje już podpisaną apkę),
2. `dist-ci\installer\Warstwa_Music_Deck_Setup.exe` — po zbudowaniu instalatora.

Podpis: SHA256, znacznik czasu RFC3161 `http://timestamp.acs.microsoft.com` (SHA256). Po każdym podpisie
`installer/verify-signature.ps1` sprawdza `Get-AuthenticodeSignature`: status musi być `Valid` i musi być znacznik czasu,
inaczej build kończy się błędem. Podsumowanie runu („Podpis cyfrowy”) pokazuje status obu plików.

Podpisujemy tylko buildy z gałęzi `main`. Bez konfiguracji build przechodzi, ale pokazuje ostrzeżenie
„Pliki EXE będą NIEPODPISANE” — nic nie udaje podpisu.

Klucz sprzedawcy (`vendor_secret/`) nie ma z tym nic wspólnego: zostaje lokalnie, a `vendor_tool.py publish` dalej robi
podpisy `.sig` dla aktualizacji jak dotąd.

## Wymagania Microsoftu (stan: grudzień 2026, sprawdź aktualne na learn.microsoft.com)

- **Kto może dostać certyfikat Public Trust:** organizacje z USA, Kanady, UE, Wielkiej Brytanii, Australii, Nowej Zelandii,
  Japonii, Korei Płd., Singapuru, Szwajcarii, Norwegii i Izraela. **Osoby prywatne tylko z USA i Kanady.**
  Z Polski potrzebna jest więc zarejestrowana firma (np. JDG lub spółka) i pełnoletni właściciel konta Azure.
- Konto Azure z subskrypcją (płatną), tenant Microsoft Entra.
- Usługa jest płatna (plan Basic lub Premium, rozliczenie od utworzenia konta podpisu; brak darmowego planu).
  Ceny: https://azure.microsoft.com/pricing/details/artifact-signing/
- Weryfikacja tożsamości w portalu: od 1 do ok. 30 dni roboczych.

## Konfiguracja w Azure (raz)

1. Portal Azure → subskrypcja → *Resource providers* → zarejestruj `Microsoft.CodeSigning`.
2. Utwórz **Artifact Signing account** (region np. Poland Central). Zapisz *Account URI* (np. `https://plc.codesigning.azure.net/`).
3. W koncie: *Identity validations* → nowa walidacja (Public, organizacja). Potrzebna rola *Artifact Signing Identity Verifier*.
4. Po zatwierdzeniu: *Certificate profiles* → nowy profil **Public Trust**, wybierz walidację. Zapisz nazwę profilu.
5. Microsoft Entra ID → *App registrations* → nowa aplikacja (np. `warstwa-github-signing`). Zapisz *Application (client) ID*
   i *Directory (tenant) ID*.
6. W aplikacji: *Certificates & secrets* → *Federated credentials* → *GitHub Actions deploying Azure resources*:
   organizacja `hauknaMatata`, repozytorium `warstwa-music-deck`, typ *Branch*, gałąź `main`. Hasło (client secret) nie jest potrzebne.
7. Konto podpisu → *Access control (IAM)* → *Add role assignment* → rola **Artifact Signing Certificate Profile Signer**
   → przypisz aplikacji z kroku 5.

## Konfiguracja w GitHub (repo `warstwa-music-deck`)

*Settings → Secrets and variables → Actions*

Zakładka **Secrets** → *New repository secret*:

| Nazwa | Wartość |
|---|---|
| `AZURE_CLIENT_ID` | Application (client) ID z kroku 5 |
| `AZURE_TENANT_ID` | Directory (tenant) ID z kroku 5 |
| `AZURE_SUBSCRIPTION_ID` | ID subskrypcji Azure |

Zakładka **Variables** → *New repository variable*:

| Nazwa | Wartość |
|---|---|
| `AZURE_SIGNING_ENDPOINT` | Account URI, np. `https://plc.codesigning.azure.net/` |
| `AZURE_SIGNING_ACCOUNT` | nazwa konta Artifact Signing |
| `AZURE_CERT_PROFILE` | nazwa profilu certyfikatu |
| `REQUIRE_SIGNING` | `true` — od teraz build bez poprawnego podpisu kończy się błędem (opcjonalnie) |

Jeśli ustawisz tylko część z sześciu wartości, build zatrzyma się z listą brakujących.
Ręczny run (*Actions → build → Run workflow*) ma też przełącznik „Wymagaj podpisu”.

## Wydanie

```
.venv\Scripts\python.exe vendor_tools\vendor_tool.py publish --run <id runu> --require-signed --notes "..."
```

`--require-signed` sprawdza podpis pobranego instalatora i **odmawia wydania**, jeśli status nie jest `Valid`.
Bez tej flagi wydanie przejdzie, ale skrypt wypisze ostrzeżenie o braku podpisu.

## Jak sprawdzić podpis samemu

PowerShell:

```
Get-AuthenticodeSignature ".\Warstwa_Music_Deck_Setup.exe" | Format-List Status, StatusMessage, SignerCertificate, TimeStamperCertificate
```

Oczekiwane `Status : Valid`. Albo: prawy klik na pliku → *Właściwości* → *Podpisy cyfrowe* → *Szczegóły*.

## Uczciwie o SmartScreen

Poprawny podpis nie gwarantuje, że Windows SmartScreen nie pokaże ostrzeżenia. SmartScreen ocenia też reputację
pliku i wydawcy, która rośnie z czasem i liczbą pobrań. Podpis sprawia, że wydawca jest znany, a plik nie da się
niepostrzeżenie zmienić.
