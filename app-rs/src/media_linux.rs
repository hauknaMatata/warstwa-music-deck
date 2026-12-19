//! Co teraz gra na Linuksie: MPRIS (D-Bus) - Spotify, przegladarki (YouTube Music), VLC, Rhythmbox
//! i kazdy inny odtwarzacz, ktory pokazuje sie w panelu multimediow pulpitu.
use image::RgbImage;
use mpris::{PlaybackStatus, Player, PlayerFinder};
use std::io::Read;

use crate::themes::Track;

const MAX_COVER: u64 = 8 * 1024 * 1024;        // okladka max 8 MB

pub struct NowPlaying {
    finder: PlayerFinder,
    key: (String, String),
    cover: Option<RgbImage>,
    tries: u8,
}

fn playing(p: &Player) -> bool {
    p.get_playback_status().map(|s| s == PlaybackStatus::Playing).unwrap_or(false)
}

/// Odtwarzacz, ktory akurat gra, a jak zaden - pierwszy z brzegu.
fn active(finder: &PlayerFinder) -> Option<Player> {
    let mut all = finder.find_all().ok()?;
    let i = all.iter().position(playing).unwrap_or(0);
    (!all.is_empty()).then(|| all.swap_remove(i))
}

/// "file:///home/x/Ok%C5%82adka.jpg" -> sciezka
fn file_path(url: &str) -> Option<String> {
    let raw = url.strip_prefix("file://")?.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let Some(b) = std::str::from_utf8(&raw[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(raw[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn read_cover(url: &str) -> Option<RgbImage> {
    let mut buf = Vec::new();
    if let Some(path) = file_path(url) {
        std::fs::File::open(path).ok()?.take(MAX_COVER).read_to_end(&mut buf).ok()?;
    } else if url.starts_with("https://") || url.starts_with("http://") {
        buf = crate::update::get_limited(url, MAX_COVER).ok()?;
    } else {
        return None;
    }
    let img = image::load_from_memory(&buf).ok()?;     // dekoder z limitami biblioteki image
    Some(img.thumbnail(600, 600).to_rgb8())
}

impl NowPlaying {
    pub fn new() -> Result<Self, String> {
        Ok(NowPlaying { finder: PlayerFinder::new().map_err(|e| e.to_string())?, key: Default::default(), cover: None, tries: 0 })
    }

    /// Nowy utwor, a okladka jeszcze sie nie wczytala (najwyzej kilka prob).
    pub fn waiting_for_cover(&self) -> bool { self.tries > 0 && self.cover.is_none() }

    pub fn get(&mut self) -> Option<Track> {
        let p = active(&self.finder)?;
        let meta = p.get_metadata().ok()?;
        let title: String = meta.title().unwrap_or_default().chars().take(200).collect();
        let artist: String = meta.artists().map(|a| a.join(", ")).unwrap_or_default().chars().take(200).collect();
        let end = meta.length().map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let pos = p.get_position().map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let key = (title.clone(), artist.clone());
        if key != self.key {
            self.key = key;
            self.cover = None;
            self.tries = 6;                     // okladka pojawia sie chwile po zmianie utworu (6 x 150 ms)
        }
        if self.tries > 0 && self.cover.is_none() {
            self.tries -= 1;
            self.cover = meta.art_url().and_then(read_cover);
        }
        Some(Track { title, artist, cover: self.cover.clone(), playing: playing(&p), pos: pos.clamp(0.0, end.max(0.0)), end: end.max(0.0), at: std::time::Instant::now() })
    }
}

/// Klawisze decka -> odtwarzacz, ktory akurat gra.
pub fn control(cmd: crate::device::Event) {
    use crate::device::Event;
    let Some(p) = PlayerFinder::new().ok().and_then(|f| active(&f)) else { return };
    let _ = match cmd {
        Event::Prev => p.previous(),
        Event::Play => p.play_pause(),
        Event::Next => p.next(),
        _ => Ok(()),
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_urls() {
        assert_eq!(super::file_path("file:///tmp/Ok%C5%82adka%20a.jpg").as_deref(), Some("/tmp/Okładka a.jpg"));
        assert_eq!(super::file_path("file:///tmp/100%"), Some("/tmp/100%".into()));
        assert_eq!(super::file_path("https://x/y.jpg"), None);
    }
}
