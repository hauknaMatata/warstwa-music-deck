//! Co teraz gra: Windows Media (to samo zrodlo co nakladka glosnosci Windows) - dziala ze Spotify,
//! Apple Music, YouTube Music w przegladarce i kazda inna apka, ktora pokazuje sie w Windows.
use image::RgbImage;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;

use crate::themes::Track;

const MAX_COVER: u32 = 8 * 1024 * 1024;        // okladka max 8 MB
const TICKS: f64 = 10_000_000.0;               // 100 ns

pub struct NowPlaying {
    mgr: Manager,
    key: (String, String),
    cover: Option<RgbImage>,
    tries: u8,
    clock: Clock,
}

/// Wlasny zegar utworu. Odtwarzacze (np. Apple Music) nie zawsze odswiezaja pozycje w Windows przy pauzie
/// i wznowieniu, wiec liczymy czas sami i wierzymy systemowi tylko, gdy poda nowa pozycje (np. po przewinieciu).
#[derive(Default)]
struct Clock { raw: i64, pos: f64, at: Option<std::time::Instant>, playing: bool }

impl Clock {
    fn now(&self) -> f64 {
        self.pos + match (self.playing, self.at) { (true, Some(t)) => t.elapsed().as_secs_f64(), _ => 0.0 }
    }
    /// raw = pozycja od systemu (bez doliczania), reported = z doliczonym czasem od jej odczytu
    fn update(&mut self, fresh: bool, raw: i64, reported: f64, playing: bool) -> f64 {
        // Apple Music przy pauzie/wznowieniu podaje stara pozycje sprzed kilku sekund - male cofniecie ignorujemy.
        // shortcut: przewiniecie wstecz o mniej niz 10 s nie zostanie wychwycone, az odtwarzacz poda kolejna pozycje.
        let stale = !fresh && self.at.is_some() && reported < self.now() && self.now() - reported < 10.0;
        if !stale && (fresh || raw != self.raw || self.at.is_none()) {
            *self = Clock { raw, pos: reported, at: Some(std::time::Instant::now()), playing };
        } else if raw != self.raw || playing != self.playing {
            *self = Clock { raw, pos: self.now(), at: Some(std::time::Instant::now()), playing };
        }
        self.now()
    }
}

fn now_ticks_1601() -> i64 {
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (unix.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn is_playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false)
}

fn read_cover(s: &Session) -> Option<RgbImage> {
    let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = (stream.Size().ok()? as u32).min(MAX_COVER);
    if size == 0 { return None; }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let got = reader.LoadAsync(size).ok()?.join().ok()?;
    let mut buf = vec![0u8; got as usize];
    reader.ReadBytes(&mut buf).ok()?;
    let img = image::load_from_memory(&buf).ok()?;     // dekoder z limitami biblioteki image
    Some(img.thumbnail(600, 600).to_rgb8())
}

impl NowPlaying {
    pub fn new() -> windows::core::Result<Self> {
        Ok(NowPlaying { mgr: Manager::RequestAsync()?.join()?, key: Default::default(), cover: None, tries: 0, clock: Clock::default() })
    }

    /// Nowy utwor, a okladka jeszcze sie nie wczytala (najwyzej kilka prob).
    pub fn waiting_for_cover(&self) -> bool { self.tries > 0 && self.cover.is_none() }

    pub fn get(&mut self) -> Option<Track> {
        // kilka zrodel naraz: bierzemy to, ktore akurat gra
        let sessions = self.mgr.GetSessions().ok()?;
        let s = sessions.into_iter().find(is_playing).or_else(|| self.mgr.GetCurrentSession().ok())?;
        let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title: String = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default().chars().take(200).collect();
        let artist_full = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
        let artist: String = artist_full.split(" — ").next().unwrap_or("").chars().take(200).collect();  // Apple Music: "wykonawca — album"
        let playing = is_playing(&s);
        let tl = s.GetTimelineProperties().ok()?;
        let start = tl.StartTime().map(|t| t.duration).unwrap_or(0);
        let end = (tl.EndTime().map(|t| t.duration).unwrap_or(0) - start) as f64 / TICKS;
        let raw = tl.Position().map(|t| t.duration).unwrap_or(0);
        let mut pos = (raw - start) as f64 / TICKS;
        if playing && end > 0.0 {   // system podaje pozycje tylko przy zdarzeniach - doliczamy czas od wtedy
            if let Ok(t) = tl.LastUpdatedTime() {
                pos += (now_ticks_1601() - t.universal_time) as f64 / TICKS;
            }
        }
        let key = (title.clone(), artist.clone());
        let pos = self.clock.update(key != self.key, raw, pos, playing);
        if key != self.key {
            self.key = key;
            self.cover = None;
            self.tries = 6;                     // okladka pojawia sie chwile po zmianie utworu (6 x 150 ms)
        }
        if self.tries > 0 && self.cover.is_none() {
            self.tries -= 1;
            self.cover = read_cover(&s);
        }
        Some(Track { title, artist, cover: self.cover.clone(), playing, pos: pos.clamp(0.0, end.max(0.0)), end: end.max(0.0), at: std::time::Instant::now() })
    }
}

/// Klawisze decka -> klawisze multimediow Windows (dziala z kazdym odtwarzaczem).
pub fn control(cmd: crate::device::Event) {
    use crate::device::Event;
    use windows::Win32::UI::Input::KeyboardAndMouse::{KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, keybd_event};
    let vk: u8 = match cmd { Event::Prev => 0xB1, Event::Play => 0xB3, Event::Next => 0xB0, _ => return };
    unsafe {
        keybd_event(vk, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::Clock;

    #[test]
    fn clock_pause_resume() {
        let mut c = Clock::default();
        assert!((10.0..10.05).contains(&c.update(true, 100, 10.0, true)));
        // pauza bez nowej pozycji od systemu: zatrzymujemy sie tam, gdzie bylismy
        let p = c.update(false, 100, 10.0, false);
        assert!((10.0..10.1).contains(&p));
        // wznowienie z "doliczona" przerwa od systemu (stara pozycja + 60 s) - ignorujemy, gramy dalej od pauzy
        let r = c.update(false, 100, 70.0, true);
        assert!((p - r).abs() < 0.05, "{p} {r}");
        // system podal nowa pozycje (przewiniecie) - wierzymy jej
        assert!((c.update(false, 555, 42.0, true) - 42.0).abs() < 0.05);
        // pauza ze stara pozycja (3 s wstecz) - zostajemy przy swoim czasie, bez cofania napisow
        let p = c.update(false, 600, 39.0, false);
        assert!((p - 42.0).abs() < 0.05, "{p}");
        assert!((c.update(false, 600, 39.0, true) - 42.0).abs() < 0.05);
        // przewiniecie wstecz o wiecej niz 10 s - wierzymy
        assert!((c.update(false, 700, 5.0, true) - 5.0).abs() < 0.05);
    }
}
