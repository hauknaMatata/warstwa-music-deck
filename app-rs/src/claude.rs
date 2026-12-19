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

/// Folder ustawien Claude Code: $CLAUDE_CONFIG_DIR albo ~/.claude
fn claude_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR") { return Some(PathBuf::from(d)); }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    Some(PathBuf::from(home).join(".claude"))
}

fn projects_dir() -> Option<PathBuf> { claude_dir().map(|d| d.join("projects")) }

// ---------------- limity planu (pasek stanu Claude Code) ----------------
// Claude Code podaje skryptowi paska stanu JSON z rate_limits (plany Pro/Max). "Polacz plan" ustawia nasz exe
// jako ten skrypt: zapisuje limity do pliku, ktory czyta motyw. Bez tokenow i bez hasla.

fn limits_file() -> PathBuf { crate::settings::data_dir().join("claude_limits.json") }

/// Procent zuzycia okna (0-100) albo None, gdy brak danych. Po czasie resetu okno jest puste.
fn window(v: &serde_json::Value, now: i64) -> Option<f64> {
    let pct = v.get("used_percentage")?.as_f64()?;
    let reset = v.get("resets_at").and_then(|r| r.as_i64()).unwrap_or(i64::MAX);
    Some(if now >= reset { 0.0 } else { pct.clamp(0.0, 100.0) })
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Limits { pub five_hour: Option<f64>, pub week: Option<f64> }

pub fn parse_limits(rl: &serde_json::Value, now: i64) -> Limits {
    Limits { five_hour: rl.get("five_hour").and_then(|w| window(w, now)), week: rl.get("seven_day").and_then(|w| window(w, now)) }
}

fn now_secs() -> i64 { SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs() as i64 }

fn read_limits() -> Limits {
    std::fs::read(limits_file()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .map(|v| parse_limits(&v, now_secs())).unwrap_or_default()
}

/// Wywolanie z Claude Code (`--statusline`): JSON na stdin, zapis limitow, krotki tekst na pasek stanu.
pub fn statusline() {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let v: serde_json::Value = serde_json::from_str(&input).unwrap_or_default();
    let Some(rl) = v.get("rate_limits").filter(|r| r.is_object()) else { println!("warstwa deck"); return };
    let dir = crate::settings::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let tmp = dir.join("claude_limits.json.tmp");
    if std::fs::write(&tmp, rl.to_string()).is_ok() { let _ = std::fs::rename(&tmp, limits_file()); }
    let l = parse_limits(rl, now_secs());
    let f = |p: Option<f64>| p.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "-".into());
    println!("5h {} · 7d {}", f(l.five_hour), f(l.week));
}

fn settings_path() -> Option<PathBuf> { claude_dir().map(|d| d.join("settings.json")) }

fn our_command() -> String {
    let exe = std::env::var("APPIMAGE").ok().filter(|p| !p.is_empty())
        .or_else(|| std::env::current_exe().ok().map(|p| p.display().to_string())).unwrap_or_default();
    format!("\"{}\" --statusline", exe.replace('\\', "/"))
}

fn is_ours(v: &serde_json::Value) -> bool {
    v.pointer("/statusLine/command").and_then(|c| c.as_str()).is_some_and(|c| c.ends_with("--statusline") && c.contains("arstwa"))
}

fn read_settings() -> Result<serde_json::Value, String> {
    let Some(p) = settings_path() else { return Err("brak folderu domowego".into()) };
    match std::fs::read(&p) {
        Ok(b) if b.iter().all(|c| c.is_ascii_whitespace()) => Ok(serde_json::json!({})),
        Ok(b) => serde_json::from_slice(&b).map_err(|_| "settings.json Claude Code ma błąd, nie ruszam go".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(serde_json::json!({})),
        Err(e) => Err(e.to_string()),
    }
}

/// Czy plan jest polaczony (nasz exe jest paskiem stanu Claude Code).
pub fn linked() -> bool { read_settings().is_ok_and(|v| is_ours(&v)) }

/// Polacz / odlacz plan. Nie nadpisuje cudzego paska stanu; reszta ustawien Claude Code zostaje.
pub fn link(on: bool) -> Result<(), String> {
    let mut v = read_settings()?;
    let Some(obj) = v.as_object_mut() else { return Err("settings.json Claude Code ma nieoczekiwany format".into()) };
    let ours = is_ours(&serde_json::Value::Object(obj.clone()));
    if on {
        if obj.contains_key("statusLine") && !ours { return Err("Masz już własny pasek stanu w Claude Code".into()); }
        obj.insert("statusLine".into(), serde_json::json!({ "type": "command", "command": our_command() }));
    } else if ours {
        obj.remove("statusLine");
    } else {
        return Ok(());
    }
    let p = settings_path().ok_or("brak folderu domowego")?;
    if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    let tmp = p.with_extension("json.warstwa.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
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

static CACHE: Mutex<Option<(Instant, Mood, Limits)>> = Mutex::new(None);

/// Stan Claude i limity planu, sprawdzane najwyzej co 2 s (deck i podglad rysuja czesciej).
pub fn status() -> (Mood, Limits) {
    let mut c = CACHE.lock().unwrap();
    match *c {
        Some((at, m, l)) if at.elapsed() < Duration::from_secs(2) => (m, l),
        _ => { let (m, l) = (read_mood(), read_limits()); *c = Some((Instant::now(), m, l)); (m, l) }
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

/// Co widac na decku. Odpoczynek zmienia zajecie co minute; taniec tylko gdy gra muzyka i nie zawsze.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scene { Laptop, Fishing, Coffee, Dance, Sleep }

pub fn scene(mood: Mood, playing: bool, f: u64) -> Scene {
    match mood {
        Mood::Work => Scene::Laptop,
        Mood::Sleep => Scene::Sleep,
        Mood::Rest => {
            let opts: &[Scene] = if playing { &[Scene::Dance, Scene::Fishing, Scene::Dance, Scene::Coffee] }
                                 else { &[Scene::Fishing, Scene::Coffee] };
            let minute = f / 120;
            opts[((minute * 7 + 3) % opts.len() as u64) as usize]
        }
    }
}

pub fn render(st: Option<&Track>, lang: Lang) -> Canvas {
    let (m, l) = status();
    let f = tick();
    render_at(st, lang, scene(m, st.is_some_and(|t| t.playing), f), l, f)
}

pub fn render_at(st: Option<&Track>, lang: Lang, sc: Scene, lim: Limits, f: u64) -> Canvas {
    let night = sc == Scene::Sleep;
    let dance = sc == Scene::Dance;
    let (sky, text, dim) = if night { ((16, 18, 40), (230, 230, 240), (130, 130, 160)) }
                           else if dance { ((34, 18, 52), (240, 236, 250), (160, 140, 190)) }
                           else { ((244, 239, 228), INK, (120, 112, 100)) };
    let mut c = Canvas::new(sky);
    let s = 6.0;                         // piksel maskotki
    let odd = f % 2 == 1;
    let (b, r) = ("segoeuib.ttf", "segoeui.ttf");
    let pl = lang == Lang::Pl;
    let label = match sc {
        Scene::Laptop => if pl { "Claude pracuje" } else { "Claude is working" },
        Scene::Fishing | Scene::Coffee => if pl { "Claude odpoczywa" } else { "Claude is resting" },
        Scene::Dance => if pl { "Claude tańczy" } else { "Claude is dancing" },
        Scene::Sleep => if pl { "Claude śpi" } else { "Claude is asleep" },
    };
    match sc {
        Scene::Laptop => {
            // siedzi przy laptopie, lapki na zmiane pisza, na ekranie przybywa kodu
            c.rect(0.0, 118.0, WF, 124.0, (150, 110, 80));
            clawd(&mut c, 30.0, 70.0, s, true, if odd { [0.0, 1.0] } else { [1.0, 0.0] });
            c.rrect(124.0, 44.0, 224.0, 112.0, 6.0, (40, 44, 52));
            c.rect(116.0, 112.0, 232.0, 118.0, (90, 94, 104));
            for i in 0..(f % 6 + 1) {
                let y = 56.0 + i as f32 * 8.5;
                let w = [56.0, 36.0, 70.0, 28.0, 50.0, 42.0][i as usize];
                c.rect(134.0 + (i % 2) as f32 * 9.0, y, 134.0 + w, y + 4.0, if i % 3 == 0 { ORANGE } else { (150, 200, 160) });
            }
        }
        Scene::Fishing => {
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
            c.polyline(&[(104.0, 64.0), (170.0, 30.0)], 3.0, (90, 60, 40));   // wedka
            c.polyline(&[(170.0, 30.0), (196.0, 104.0 + bob)], 1.0, (60, 60, 60));
            c.circle(196.0, 104.0 + bob, 5.0, (230, 60, 50));
            c.rect(191.0, 104.0 + bob, 201.0, 109.0 + bob, (250, 250, 250));
            c.circle(140.0, 24.0, 14.0, (250, 200, 80));            // slonce
        }
        Scene::Coffee => {
            // przerwa na kawe: para unosi sie z kubka
            c.rect(0.0, 118.0, WF, 124.0, (150, 110, 80));
            clawd(&mut c, 50.0, 70.0, s, true, [0.0, 1.0]);
            c.rrect(140.0, 92.0, 166.0, 118.0, 3.0, (250, 250, 250));
            c.ring(170.0, 104.0, 7.0, 3.0, (250, 250, 250));
            for i in 0..3 {
                let y = 84.0 - ((f + i) % 3) as f32 * 14.0;
                c.circle(148.0 + i as f32 * 6.0, y, 3.0, (200, 196, 190));
            }
        }
        Scene::Dance => {
            // parkiet z migajacymi plytkami, maskotka skacze w rytm, lecace nutki
            let tiles = [(230, 70, 140), (70, 120, 230), (250, 200, 70), (90, 210, 150)];
            for i in 0..12 {
                let x = i as f32 * 25.0;
                c.rect(x, 118.0, x + 24.0, 124.0, tiles[(i + f as usize) % 4]);
            }
            let up = if odd { 6.0 } else { 0.0 };
            clawd(&mut c, 70.0, 64.0 + 6.0 - up, s, true, if odd { [1.0, 1.0] } else { [0.0, 1.0] });
            for i in 0..3u64 {
                let k = ((f + i * 2) % 4) as f32;
                c.text(170.0 + i as f32 * 18.0, 96.0 - k * 14.0 - i as f32 * 6.0, "\u{266A}", t("seguisym.ttf", 16.0), tiles[i as usize], "mm");
            }
            c.circle(40.0, 30.0, 10.0, (200, 200, 210));               // kula disco
            for (dx, dy) in [(-4.0, -4.0), (3.0, 2.0), (-2.0, 5.0)] {
                c.rect(40.0 + dx, 30.0 + dy, 42.0 + dx, 32.0 + dy, if odd { (255, 255, 255) } else { (150, 150, 170) });
            }
        }
        Scene::Sleep => {
            // spi, nad nim rosnace "Z", ksiezyc i gwiazdy
            c.rect(0.0, 118.0, WF, 124.0, (50, 50, 80));
            clawd(&mut c, 50.0, 70.0, s, false, [0.0, 0.0]);
            c.circle(150.0, 26.0, 13.0, (240, 236, 200));
            c.circle(156.0, 22.0, 11.0, sky);
            for (x, y) in [(30.0, 52.0), (110.0, 14.0), (190.0, 30.0), (200.0, 70.0)] { c.rect(x, y, x + 2.0, y + 2.0, dim); }
            for i in 0..3u64 {
                let k = ((f + i) % 3) as f32;
                c.text(150.0 + i as f32 * 16.0 + k * 4.0, 72.0 - i as f32 * 12.0 - k * 3.0, "Z", t(b, 12.0 + i as f32 * 5.0), text, "mm");
            }
        }
    }
    c.text(WF / 2.0, SCENE_H - 14.0, label, t(b, 15.0), if night || dance { text } else { INK }, "mm");

    // limit 5 h: kolo z procentami w prawym gornym rogu; tydzien pod nim
    if let Some(pct) = lim.five_hour {
        let (cx, cy, rr) = (258.0, 40.0, 26.0);
        let col = if pct >= 90.0 { (220, 50, 50) } else { ORANGE };
        c.ring(cx, cy, rr, 7.0, mix(sky, text, 0.15));
        if pct > 0.5 { c.arc(cx, cy, rr - 3.5, -90.0, -90.0 + 360.0 * pct as f32 / 100.0, 7.0, col); }
        c.text(cx, cy - 2.0, &format!("{pct:.0}%"), t(b, 15.0), text, "mm");
        c.text(cx, cy + 12.0, "5 h", t(r, 10.0), dim, "mm");
    }
    if let Some(pct) = lim.week {
        let name = if pl { "tydzień" } else { "week" };
        c.text(258.0, 80.0, &format!("{name} {pct:.0}%"), t(b, 11.0), if pct >= 90.0 { (220, 50, 50) } else { text }, "mm");
    }

    // muzyka pod scena: okladka z tytulem wysrodkowane
    let panel = mix(sky, if night || dance { (255, 255, 255) } else { (0, 0, 0) }, 0.07);
    c.rect(0.0, SCENE_H, WF, 240.0, panel);
    let Some(st) = st else {
        let idle = if pl { "nic nie gra" } else { "nothing playing" };
        c.text(WF / 2.0, 195.0, idle, t(r, 15.0), dim, "mm");
        return c;
    };
    let title = if st.title.is_empty() { "???" } else { &st.title };
    let max_text = WF - 24.0 - 66.0 - 14.0;
    let ft = c.shrink(title, b, &[18.0, 16.0, 14.0], max_text);
    let s1 = c.fit(title, ft, max_text);
    let s2 = c.fit(&st.artist, t(r, 14.0), max_text);
    let tw = c.text_width(&s1, ft).max(c.text_width(&s2, t(r, 14.0))).max(120.0);
    let x0 = ((WF - (66.0 + 14.0 + tw)) / 2.0).round();
    let tx = x0 + 80.0;
    match &st.cover {
        Some(img) => c.cover(img, x0 as i32, 162, 66),
        None => { c.rect(x0, 162.0, x0 + 66.0, 228.0, dim); c.text(x0 + 33.0, 195.0, "\u{266A}", t("seguisym.ttf", 30.0), panel, "mm"); }
    }
    c.text(tx, 180.0, &s1, ft, text, "lm");
    c.text(tx, 201.0, &s2, t(r, 14.0), dim, "lm");
    if st.end > 0.0 {
        let p = (st.pos / st.end).clamp(0.0, 1.0) as f32;
        c.rect(tx, 218.0, tx + tw, 221.0, mix(panel, dim, 0.5));
        c.rect(tx, 218.0, tx + tw * p, 221.0, ORANGE);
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

    #[test]
    fn scenes() {
        assert_eq!(scene(Mood::Work, true, 0), Scene::Laptop);
        assert_eq!(scene(Mood::Sleep, true, 0), Scene::Sleep);
        let rest = |playing| (0..20u64).map(|m| scene(Mood::Rest, playing, m * 120)).collect::<Vec<_>>();
        assert!(!rest(false).contains(&Scene::Dance));                        // bez muzyki nie tanczy
        assert!(rest(true).contains(&Scene::Dance) && rest(true).contains(&Scene::Fishing));   // z muzyka czasem tanczy
    }

    #[test]
    fn limits() {
        let rl = serde_json::json!({"five_hour": {"used_percentage": 23.5, "resets_at": 1000}, "seven_day": {"used_percentage": 41.2, "resets_at": 5000}});
        assert_eq!(parse_limits(&rl, 500), Limits { five_hour: Some(23.5), week: Some(41.2) });
        assert_eq!(parse_limits(&rl, 2000), Limits { five_hour: Some(0.0), week: Some(41.2) });   // okno 5 h sie zresetowalo
        assert_eq!(parse_limits(&serde_json::json!({}), 0), Limits::default());
        assert!(is_ours(&serde_json::json!({"statusLine": {"command": "\"C:/Program Files/Warstwa Music Deck/Warstwa Music Deck.exe\" --statusline"}})));
        assert!(!is_ours(&serde_json::json!({"statusLine": {"command": "bash ~/.claude/line.sh"}})));
    }
}
