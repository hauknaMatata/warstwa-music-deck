// Aktualizacje: najnowsze wydanie z publicznego repo, instalator podpisany kluczem sprzedawcy.
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};
use windows::{core::HSTRING, Foundation::Uri, Storage::Streams::DataReader, Web::Http::HttpClient};

use crate::vendor_public::VENDOR_PUBLIC_KEY;

const API: &str = "https://api.github.com/repos/hauknaMatata/warstwa-music-deck-releases/releases/latest";
const DL: &str = "https://github.com/hauknaMatata/warstwa-music-deck-releases/releases/download/";
const SETUP: &str = "Warstwa_Music_Deck_Setup.exe";

#[derive(Clone, PartialEq, Debug)]
pub struct Release { pub version: String, exe: String, sig: String }

#[derive(Clone, PartialEq, Debug)]
pub enum Upd { None, Available(Release), Busy, Failed(Release) }

fn get(url: &str) -> windows::core::Result<Vec<u8>> {
    let c = HttpClient::new()?;
    c.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from("WarstwaMusicDeck"))?;
    let buf = c.GetBufferAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join()?;   // blad przy statusie != 2xx
    let mut v = vec![0u8; buf.Length()? as usize];
    DataReader::FromBuffer(&buf)?.ReadBytes(&mut v)?;
    Ok(v)
}

/// "0.6.1" > "0.6.0"; smieci = nie nowsza
pub fn newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| s.trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>();
    matches!((parse(latest), parse(current)), (Some(a), Some(b)) if a > b)
}

/// Nowsze wydanie niz ta apka, albo None (brak sieci, brak wydan, ta sama wersja).
pub fn check() -> Option<Release> {
    let json: serde_json::Value = serde_json::from_slice(&get(API).ok()?).ok()?;
    let version = json["tag_name"].as_str()?.trim_start_matches('v').to_string();
    if !newer(&version, env!("CARGO_PKG_VERSION")) { return None; }
    let url = |name: &str| json["assets"].as_array()?.iter()
        .find(|a| a["name"] == name)?["browser_download_url"].as_str()
        .filter(|u| u.starts_with(DL)).map(String::from);   // tylko z naszego repo
    Some(Release { exe: url(SETUP)?, sig: url(&format!("{SETUP}.sig"))?, version })
}

pub fn verify(data: &[u8], sig: &[u8]) -> bool {
    let (Ok(key), Ok(sig)) = (VerifyingKey::from_sec1_bytes(&VENDOR_PUBLIC_KEY), Signature::from_der(sig)) else { return false };
    key.verify(data, &sig).is_ok()
}

/// true tylko za pierwszym razem dla danej wersji (zapisane w folderze danych apki).
pub fn first_try(version: &str) -> bool {
    let path = crate::settings::data_dir().join("update_tried.txt");
    if std::fs::read_to_string(&path).is_ok_and(|v| v.trim() == version) { return false; }
    let _ = std::fs::create_dir_all(crate::settings::data_dir());
    std::fs::write(&path, version).is_ok()
}

/// Pobiera, sprawdza podpis, uruchamia instalator i zamyka apke (instalator ja potem wlaczy).
pub fn install(r: &Release) -> Result<(), String> {
    let exe = get(&r.exe).map_err(|e| e.to_string())?;
    let sig = get(&r.sig).map_err(|e| e.to_string())?;
    if !verify(&exe, &sig) { return Err("zly podpis instalatora".into()); }
    let path = std::env::temp_dir().join(format!("Warstwa_Music_Deck_Setup_{}.exe", r.version));
    std::fs::write(&path, &exe).map_err(|e| e.to_string())?;
    let setup = std::process::Command::new(&path).args(["/SILENT", "/SP-", "/NORESTART"]).spawn().map_err(|e| e.to_string())?;
    // Smart App Control nie pozwala instalatorowi wlaczyc apki - wlacza ja PowerShell (podpisany przez Microsoft) po instalacji
    if let Ok(exe) = std::env::current_exe() {
        use std::os::windows::process::CommandExt;
        let exe = exe.to_string_lossy().replace('\'', "''");
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command",
                   &format!("Wait-Process -Id {}; Start-Process -FilePath '{exe}'", setup.id())])
            .creation_flags(0x0800_0000)   // CREATE_NO_WINDOW
            .spawn();
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("0.6.0", "0.5.1"));
        assert!(newer("v1.0.0", "0.9.9"));
        assert!(newer("0.10.0", "0.9.0"));
        assert!(!newer("0.5.1", "0.5.1"));
        assert!(!newer("0.5.0", "0.5.1"));
        assert!(!newer("bzdura", "0.5.1"));
    }

    #[test]
    fn accepts_vendor_signature() {
        // vendor_tool.py sign-release na tresci "warstwa-update-test"
        let sig = [0x30, 0x45, 0x02, 0x20, 0x10, 0x2d, 0x2c, 0x26, 0xa6, 0x58, 0xfa, 0x2b, 0xb6, 0x44, 0x7d, 0x25, 0x2e, 0x67, 0x0b, 0xc3, 0x58, 0x62, 0x41, 0xb1, 0xa9, 0xa4, 0x8f, 0x6d, 0xd6, 0x65, 0x9a, 0x09, 0x3f, 0x0a, 0x9e, 0xbb, 0x02, 0x21, 0x00, 0xec, 0x8b, 0xf1, 0xbc, 0xa8, 0x8e, 0x0e, 0x50, 0xd3, 0xc5, 0x31, 0x4e, 0x0c, 0xf8, 0x3c, 0x91, 0x43, 0xd3, 0xed, 0x56, 0x8e, 0x92, 0x61, 0x42, 0x35, 0x02, 0xb3, 0x7d, 0x9a, 0x1e, 0x5f, 0xe4];
        assert!(verify(b"warstwa-update-test", &sig));
        assert!(!verify(b"warstwa-update-tesT", &sig));
    }

    #[test]
    fn rejects_bad_signature() {
        assert!(!verify(b"instalator", b"\x30\x06\x02\x01\x01\x02\x01\x01"));
        assert!(!verify(b"instalator", b"smieci"));
    }
}
