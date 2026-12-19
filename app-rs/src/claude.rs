//! Motyw "Claude": maskotka Claude Code pokazuje, czy Claude pracuje, odpoczywa (wedkuje / kawa) czy spi,
//! a pod nia gra muzyka. Stan bierzemy z najnowszego zapisu rozmowy Claude Code (~/.claude/projects/*/*.jsonl),
//! bez logowania i bez sieci: wybranie motywu = polaczenie z Claude.
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use crate::render::{Canvas, Rgb, W, mix, t};
use crate::themes::{Lang, Track};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood { Work, Rest, Sleep }

/// Czysta logika stanu: wiek pliku w s i ostatnia linia zapisu.
/// shortcut: zgadujemy z zapisu rozmowy (bez hookow Claude Code); przy dlugim myśleniu bez zapisu po 10 min pokaze odpoczynek.
pub fn classify(age: f64, last: &str) -> Mood {
    let mid_turn = (last.contains("\"role\":\"user\"") && !last.contains("Request interrupted"))
        || (last.contains("\"role\":\"assistant\"") && last.contains("\"type\":\"tool_use\""));
    if age < 20.0 || (mid_turn && age < 600.0) { Mood::Work }
    else if age < 1800.0 { Mood::Rest }
    else { Mood::Sleep }
}

fn projects_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR") { return Some(PathBuf::from(d).join("projects")); }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    Some(PathBuf::from(home).join(".claude").join("projects"))
}

/// Ostatnia niepusta linia pliku (czytamy tylko koniec).
fn last_line(p: &PathBuf) -> String {
    let Ok(mut f) = std::fs::File::open(p) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(64 * 1024)));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").to_string()
}

fn read_mood() -> Mood {
    let newest = projects_dir().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten()
        .filter_map(|proj| std::fs::read_dir(proj.path()).ok()).flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(m, _)| *m);
    let Some((modified, path)) = newest else { return Mood::Sleep };
    let age = SystemTime::now().duration_since(modified).unwrap_or_default().as_secs_f64();
    classify(age, &last_line(&path))
}

static CACHE: Mutex<Option<(Instant, Mood)>> = Mutex::new(None);

/// Stan Claude, sprawdzany najwyzej co 2 s (deck i podglad rysuja czesciej).
pub fn mood() -> Mood {
    let mut c = CACHE.lock().unwrap();
    match *c {
        Some((at, m)) if at.elapsed() < Duration::from_secs(2) => m,
        _ => { let m = read_mood(); *c = Some((Instant::now(), m)); m }
    }
}

// ---------------- rysowanie ----------------
const ORANGE: Rgb = (217, 119, 87);
const INK: Rgb = (20, 20, 24);

/// Maskotka z pikseli: '#' cialo, 'o' oko. Ramiona w wierszach 3-4, nogi na dole.
const CLAWD: [&str; 8] = [
    "..#########..",
    "..#########..",
    "..##o###o##..",
    "#############",
    "#############",
    "..#########..",
    "..#.#...#.#..",
    "..#.#...#.#..",
];

/// Rysuje maskotke: lewy gorny rog (x, y), piksel = s. eyes = otwarte oczy, arm = podniesienie ramion (0/1).
fn clawd(c: &mut Canvas, x: f32, y: f32, s: f32, eyes: bool, arm: [f32; 2]) {
    for (r, row) in CLAWD.iter().enumerate() {
        for (k, ch) in row.chars().enumerate() {
            let (px, mut py) = (x + k as f32 * s, y + r as f32 * s);
            if (r == 3 || r == 4) && (k < 2 || k > 10) { py -= if k < 2 { arm[0] } else { arm[1] } * s; }
            match ch {
                '#' => c.rect(px, py, px + s, py + s, ORANGE),
                'o' if eyes => c.rect(px, py, px + s, py + s, INK),
                'o' => { c.rect(px, py, px + s, py + s, ORANGE); c.rect(px, py + s * 0.6, px + s, py + s, INK); }
                _ => {}
            }
        }
    }
}

/// Numer klatki: zmienia sie 2 razy na sekunde (tak czesto deck dostaje obraz).
fn tick() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as u64 / 500
}

const WF: f32 = W as f32;
const SCENE_H: f32 = 150.0;

pub fn render(st: Option<&Track>, lang: Lang) -> Canvas {
    render_at(st, lang, mood(), tick())
}

pub fn render_at(st: Option<&Track>, lang: Lang, mood: Mood, f: u64) -> Canvas {
    let night = mood == Mood::Sleep;
    let (sky, text, dim) = if night { ((16, 18, 40), (230, 230, 240), (130, 130, 160)) }
                           else { ((244, 239, 228), INK, (120, 112, 100)) };
    let mut c = Canvas::new(sky);
    let s = 6.0;                         // piksel maskotki
    let odd = f % 2 == 1;
    let (b, r) = ("segoeuib.ttf", "segoeui.ttf");
    let pl = lang == Lang::Pl;
    let label = match mood {
        Mood::Work => if pl { "Claude pracuje" } else { "Claude is working" },
        Mood::Rest => if pl { "Claude odpoczywa" } else { "Claude is resting" },
        Mood::Sleep => if pl { "Claude śpi" } else { "Claude is asleep" },
    };
    match mood {
        Mood::Work => {
            // biurko z laptopem, ramiona na zmiane "pisza", na ekranie przybywa linii kodu
            c.rect(0.0, 118.0, WF, 124.0, (150, 110, 80));
            clawd(&mut c, 40.0, 70.0, s, true, if odd { [0.0, 1.0] } else { [1.0, 0.0] });
            c.rrect(150.0, 40.0, 260.0, 112.0, 6.0, (40, 44, 52));
            c.rect(140.0, 112.0, 270.0, 118.0, (90, 94, 104));
            for i in 0..(f % 6 + 1) {
                let y = 52.0 + i as f32 * 9.0;
                let w = [60.0, 40.0, 75.0, 30.0, 55.0, 45.0][i as usize];
                c.rect(162.0 + (i % 2) as f32 * 10.0, y, 162.0 + w, y + 4.0, if i % 3 == 0 { ORANGE } else { (150, 200, 160) });
            }
        }
        Mood::Rest if (f / 120) % 2 == 0 => {
            // wedkowanie z pomostu: splawik podskakuje na falach
            let water = (90, 150, 200);
            c.rect(0.0, 100.0, WF, SCENE_H, water);
            for i in 0..8 {
                let x = (i as f32 * 40.0 + if odd { 10.0 } else { 0.0 }) % WF;
                c.rect(x, 110.0 + (i % 3) as f32 * 12.0, x + 14.0, 112.0 + (i % 3) as f32 * 12.0, mix(water, (255, 255, 255), 0.4));
            }
            c.rect(0.0, 96.0, 120.0, 106.0, (140, 100, 70));        // pomost
            c.rect(20.0, 106.0, 28.0, SCENE_H, (110, 78, 54));
            c.rect(90.0, 106.0, 98.0, SCENE_H, (110, 78, 54));
            clawd(&mut c, 30.0, 48.0, s, true, [0.0, 1.0]);
            let bob = if odd { 2.0 } else { -1.0 };
            c.polyline(&[(104.0, 64.0), (170.0, 22.0)], 3.0, (90, 60, 40));   // wedka
            c.polyline(&[(170.0, 22.0), (200.0, 104.0 + bob)], 1.0, (60, 60, 60));
            c.circle(200.0, 104.0 + bob, 5.0, (230, 60, 50));
            c.rect(195.0, 104.0 + bob, 205.0, 109.0 + bob, (250, 250, 250));
            c.circle(250.0, 30.0, 16.0, (250, 200, 80));            // slonce
        }
        Mood::Rest => {
            // przerwa na kawe: para unosi sie z kubka
            c.rect(0.0, 118.0, WF, 124.0, (150, 110, 80));
            clawd(&mut c, 60.0, 70.0, s, true, [0.0, 1.0]);
            c.rrect(150.0, 92.0, 176.0, 118.0, 3.0, (250, 250, 250));
            c.ring(180.0, 104.0, 7.0, 3.0, (250, 250, 250));
            for i in 0..3 {
                let y = 84.0 - ((f + i) % 3) as f32 * 14.0;
                c.circle(158.0 + i as f32 * 6.0, y, 3.0, (200, 196, 190));
            }
        }
        Mood::Sleep => {
            // spi na lezaco, nad nim rosnace "Z", ksiezyc i gwiazdy
            c.rect(0.0, 118.0, WF, 124.0, (50, 50, 80));
            clawd(&mut c, 70.0, 70.0, s, false, [0.0, 0.0]);
            c.circle(250.0, 32.0, 14.0, (240, 236, 200));
            c.circle(256.0, 28.0, 12.0, sky);
            for (x, y) in [(30.0, 20.0), (120.0, 14.0), (200.0, 40.0), (160.0, 60.0)] { c.rect(x, y, x + 2.0, y + 2.0, dim); }
            for i in 0..3u64 {
                let k = ((f + i) % 3) as f32;
                c.text(170.0 + i as f32 * 16.0 + k * 4.0, 70.0 - i as f32 * 14.0 - k * 4.0, "Z", t(b, 12.0 + i as f32 * 5.0), text, "mm");
            }
        }
    }
    c.text(WF / 2.0, SCENE_H - 14.0, label, t(b, 15.0), if night { text } else { INK }, "mm");

    // muzyka pod scena
    let panel = mix(sky, if night { (255, 255, 255) } else { (0, 0, 0) }, 0.07);
    c.rect(0.0, SCENE_H, WF, 240.0, panel);
    let Some(st) = st else {
        let idle = if pl { "nic nie gra" } else { "nothing playing" };
        c.text(WF / 2.0, 195.0, idle, t(r, 15.0), dim, "mm");
        return c;
    };
    match &st.cover {
        Some(img) => c.cover(img, 12, 162, 66),
        None => { c.rect(12.0, 162.0, 78.0, 228.0, dim); c.text(45.0, 195.0, "\u{266A}", t("seguisym.ttf", 30.0), panel, "mm"); }
    }
    let title = if st.title.is_empty() { "???" } else { &st.title };
    let ft = c.shrink(title, b, &[18.0, 16.0, 14.0], WF - 100.0);
    let s1 = c.fit(title, ft, WF - 100.0);
    c.text(90.0, 178.0, &s1, ft, text, "lm");
    let s2 = c.fit(&st.artist, t(r, 14.0), WF - 100.0);
    c.text(90.0, 199.0, &s2, t(r, 14.0), dim, "lm");
    if st.end > 0.0 {
        let p = (st.pos / st.end).clamp(0.0, 1.0) as f32;
        c.rect(90.0, 218.0, WF - 12.0, 221.0, mix(panel, dim, 0.5));
        c.rect(90.0, 218.0, 90.0 + (WF - 102.0) * p, 221.0, ORANGE);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moods() {
        let tool = r#"{"message":{"role":"assistant","content":[{"type":"tool_use","id":"x"}]}}"#;
        let done = r#"{"message":{"role":"assistant","content":[{"type":"text","text":"gotowe"}]}}"#;
        let prompt = r#"{"message":{"role":"user","content":"zrob cos"}}"#;
        assert_eq!(classify(5.0, done), Mood::Work);
        assert_eq!(classify(300.0, tool), Mood::Work);
        assert_eq!(classify(300.0, prompt), Mood::Work);
        assert_eq!(classify(300.0, done), Mood::Rest);
        assert_eq!(classify(900.0, tool), Mood::Rest);
        assert_eq!(classify(4000.0, done), Mood::Sleep);
        assert_eq!(classify(300.0, r#"{"message":{"role":"user","content":"[Request interrupted by user]"}}"#), Mood::Rest);
    }
}
