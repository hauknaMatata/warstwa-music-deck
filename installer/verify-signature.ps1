# Sprawdza podpis Authenticode plikow EXE. Konczy sie bledem, jesli ktorykolwiek nie jest poprawny.
# Uzycie: ./installer/verify-signature.ps1 <plik.exe> [<plik2.exe> ...]
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Files)
$bad = 0
foreach ($f in $Files) {
  if (-not (Test-Path -LiteralPath $f)) { Write-Output "::error::Brak pliku: $f"; $bad++; continue }
  $s = Get-AuthenticodeSignature -LiteralPath $f
  $subject = $s.SignerCertificate.Subject
  Write-Output "$f"
  Write-Output "  Status:    $($s.Status) $($s.StatusMessage)"
  Write-Output "  Wystawca:  $subject"
  Write-Output "  Znacznik:  $($s.TimeStamperCertificate.Subject)"
  if ($s.Status -ne 'Valid') { Write-Output "::error::Podpis niepoprawny ($($s.Status)): $f"; $bad++ }
  elseif (-not $s.TimeStamperCertificate) { Write-Output "::error::Brak znacznika czasu RFC3161: $f"; $bad++ }
  elseif ($s.SignerCertificate.SignatureAlgorithm.FriendlyName -notmatch 'sha256|sha384|sha512') {
    Write-Output "::error::Certyfikat nie uzywa SHA-2: $f"; $bad++
  }
}
if ($bad) { exit 1 }
Write-Output "Wszystkie podpisy poprawne."
