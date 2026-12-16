//! Ustawienia w %APPDATA%\WarstwaDeck\settings.json (Linux: ~/.config/WarstwaDeck). Nieznane wartosci sa ignorowane.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::themes::{DEFAULT, Lang, THEMES};

#[cfg(windows)]
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("WarstwaDeck")
}

/// $XDG_CONFIG_HOME albo ~/.config
#[cfg(not(windows))]
pub fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(not(windows))]
pub fn data_dir() -> PathBuf {
    config_home().join("WarstwaDeck")
}

#[derive(Serialize, Deserialize, Default)]
struct File { theme: Option<String>, lang: Option<String>, ui: Option<String> }

#[derive(Clone)]
pub struct Settings { pub theme: String, pub lang: Lang, pub light: bool }

impl Settings {
    pub fn load() -> Settings {
        let f: File = std::fs::read(data_dir().join("settings.json")).ok()
            .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let theme = f.theme.filter(|t| THEMES.iter().any(|(k, _, _)| k == t)).unwrap_or_else(|| DEFAULT.into());
        let lang = if f.lang.as_deref() == Some("en") { Lang::En } else { Lang::Pl };
        Settings { theme, lang, light: f.ui.as_deref() == Some("light") }
    }

    /// Zapis atomowy: przerwany zapis nie psuje ustawien.
    pub fn save(&self) {
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let f = File { theme: Some(self.theme.clone()), lang: Some(if self.lang == Lang::En { "en" } else { "pl" }.into()),
                     ui: Some(if self.light { "light" } else { "dark" }.into()) };
        if let Ok(json) = serde_json::to_vec(&f) {
            let tmp = dir.join("settings.json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, dir.join("settings.json"));
            }
        }
    }
}
