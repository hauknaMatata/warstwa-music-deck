//! Motywy z tekstem piosenki: "iPod" (duze niebieskie slowa na bialym ekranie, slowo po slowie) i "Tekst"
//! (jak Apple Music: okladka po lewej, linijki po prawej, rozmyte tlo z okladki).
//! Tekst z czasami z LRCLIB (lrclib.net, darmowa otwarta baza). Wysylamy tylko tytul, wykonawce i dlugosc utworu.
use image::{RgbImage, imageops::FilterType};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::render::{Canvas, Rgb, Txt, W, H, mix, t};
use crate::themes::{Lang, Track};

/// Wyprzedzenie: wyslanie zmienionego obrazu na deck (2 Mbit/s) trwa ok. 0,3 s, wiec rysujemy linijke wczesniej,
/// zeby pojawila sie na ekranie dokladnie wtedy, kiedy jest spiewana.
/// shortcut: stala zmierzona dla calego ekranu; przy mniejszych zmianach linijka wpada odrobine za wczesnie.
/// Ile trwa wyslanie klatki na decka (ms): tyle wczesniej rysujemy tekst. Ustawia petla decka.
pub static LEAD_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(350);

/// Duze klatki (zmiana wiersza) ustawiaja wyprzedzenie od razu, male obnizaja je powoli.
pub fn note_send(ms: u32) {
    use std::sync::atomic::Ordering::Relaxed;
    let prev = LEAD_MS.load(Relaxed);
    LEAD_MS.store(ms.max(prev * 19 / 20).clamp(60, 1500), Relaxed);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub t: f64, pub text: String }

/// Tekst LRC: "[mm:ss.xx] linijka", kilka znacznikow czasu w jednej linii, puste linijki = przerwa.
pub fn parse_lrc(s: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for raw in s.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(body) = rest.strip_prefix('[') {
            let Some(end) = body.find(']') else { break };
            let tag = &body[..end];
            rest = &body[end + 1..];
            if let Some((m, sec)) = tag.split_once(':') {
                if let (Ok(m), Ok(sec)) = (m.trim().parse::<f64>(), sec.trim().parse::<f64>()) { times.push(m * 60.0 + sec); }
            }
        }
        for t in times { out.push(Line { t, text: rest.trim().to_string() }); }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

/// Indeks aktualnej linijki (ostatnia, ktora juz sie zaczela).
pub fn current(lines: &[Line], pos: f64) -> Option<usize> {
    lines.iter().rposition(|l| l.t <= pos)
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

fn fetch(artist: &str, title: &str, dur: f64) -> Option<Vec<Line>> {
    let pick = |v: &serde_json::Value| v.get("syncedLyrics").and_then(|s| s.as_str()).map(parse_lrc).filter(|l| !l.is_empty());
    let url = format!("https://lrclib.net/api/get?artist_name={}&track_name={}&duration={}", enc(artist), enc(title), dur.round() as i64);
    if let Some(v) = crate::update::fetch_small(&url).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
        if let Some(l) = pick(&v) { return Some(l); }
    }
    // dlugosc z odtwarzacza bywa inna niz w bazie: szukamy po nazwie i bierzemy najblizsza dlugosc
    let url = format!("https://lrclib.net/api/search?artist_name={}&track_name={}", enc(artist), enc(title));
    let list: Vec<serde_json::Value> = serde_json::from_slice(&crate::update::fetch_small(&url)?).ok()?;
    list.iter().filter(|v| pick(v).is_some())
        .min_by_key(|v| ((v.get("duration").and_then(|d| d.as_f64()).unwrap_or(1e9) - dur).abs() * 10.0) as i64)
        .and_then(pick)
}

#[derive(Clone)]
pub enum Lyr { Pending, Missing, Found(Arc<Vec<Line>>) }

static CACHE: Mutex<Option<HashMap<(String, String), Lyr>>> = Mutex::new(None);

/// Tekst utworu z pamieci; za pierwszym razem pobiera go w tle (wtedy Pending).
pub fn lyrics_for(st: &Track) -> Lyr {
    let key = (st.artist.clone(), st.title.clone());
    if key.0 == "Warstwa" && key.1 == "Nocna jazda" { return Lyr::Missing; }   // przykladowy utwor z podgladu: bez sieci
    let mut c = CACHE.lock().unwrap();
    let map = c.get_or_insert_with(HashMap::new);
    if let Some(l) = map.get(&key) { return l.clone(); }
    map.insert(key.clone(), Lyr::Pending);
    let dur = st.end;
    std::thread::spawn(move || {
        let got = fetch(&key.0, &key.1, dur).map(|l| Lyr::Found(Arc::new(l))).unwrap_or(Lyr::Missing);
        if let Some(m) = CACHE.lock().unwrap().as_mut() { m.insert(key, got); }
    });
    Lyr::Pending
}

/// Pozycja w utworze teraz (od chwili odczytu z odtwarzacza) plus wyprzedzenie.
pub fn pos_now(st: &Track) -> f64 {
    let p = st.pos + if st.playing { st.at.elapsed().as_secs_f64() + LEAD_MS.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1000.0 } else { 0.0 };
    if st.end > 0.0 { p.min(st.end) } else { p }
}

/// Lamanie tekstu na wiersze o szerokosci max_w.
fn wrap(c: &Canvas, s: &str, tx: Txt, max_w: f32) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for w in s.split_whitespace() {
        match rows.last_mut() {
            Some(r) if c.text_width(&format!("{r} {w}"), tx) <= max_w => { r.push(' '); r.push_str(w); }
            _ => rows.push(w.to_string()),
        }
    }
    rows
}

pub fn render(theme: &str, st: Option<&Track>, lang: Lang) -> Canvas {
    let (lyr, pos) = match st {
        Some(s) if !s.title.is_empty() => (lyrics_for(s), pos_now(s)),
        _ => (Lyr::Missing, 0.0),
    };
    if theme == "ipod" { ipod(st, &lyr, pos, lang) } else { apple(st, &lyr, pos, lang) }
}

fn info(lyr: &Lyr, lang: Lang) -> &'static str {
    match (lyr, lang) {
        (Lyr::Pending, Lang::Pl) => "szukam tekstu…",
        (Lyr::Pending, Lang::En) => "looking for lyrics…",
        (_, Lang::Pl) => "brak tekstu",
        (_, Lang::En) => "no lyrics",
    }
}

const WF: f32 = W as f32;

// ---------------- iPod ----------------
pub fn ipod(st: Option<&Track>, lyr: &Lyr, pos: f64, lang: Lang) -> Canvas {
    let (bg, ink, grey): (Rgb, Rgb, Rgb) = ((244, 247, 252), (38, 72, 178), (150, 160, 180));
    let mut c = Canvas::new(bg);
    let font = "segoeui.ttf";
    let Some(st) = st.filter(|s| !s.title.is_empty()) else {
        c.text(WF / 2.0, 120.0, if lang == Lang::Pl { "nic nie gra" } else { "nothing playing" }, t(font, 26.0), grey, "mm");
        return c;
    };
    // tekst do pokazania i ile slow juz widac
    let (text, shown) = match lyr {
        Lyr::Found(lines) => match current(lines, pos) {
            Some(i) => {
                let l = &lines[i];
                let next = lines.get(i + 1).map(|n| n.t).unwrap_or(l.t + 4.0);
                let words = l.text.split_whitespace().count().max(1);
                // slowa wpadaja po kolei przez pierwsze 70% linijki (max 3 s)
                let span = ((next - l.t) * 0.7).clamp(0.3, 3.0);
                let k = ((pos - l.t) / span).clamp(0.0, 1.0);
                (if l.text.is_empty() { "\u{266A}".to_string() } else { l.text.clone() }, ((k * words as f64).ceil() as usize).max(1))
            }
            None => (st.title.clone(), usize::MAX),
        },
        _ => (st.title.clone(), usize::MAX),
    };
    let (max_w, max_h) = (WF - 36.0, 200.0);
    let mut chosen = (t(font, 22.0), wrap(&c, &text, t(font, 22.0), max_w));
    for px in [44.0, 38.0, 33.0, 28.0, 24.0] {
        let rows = wrap(&c, &text, t(font, px), max_w);
        if rows.len() as f32 * px * 1.18 <= max_h && rows.iter().all(|r| c.text_width(r, t(font, px)) <= max_w) {
            chosen = (t(font, px), rows);
            break;
        }
    }
    let (tx, rows) = chosen;
    let lh = tx.px * 1.18;
    let mut y = (H as f32 - 24.0) / 2.0 - rows.len() as f32 * lh / 2.0 + lh / 2.0;
    let mut left = shown;
    for row in &rows {
        // wiersz ukladamy w calosci (zeby nie skakal), rysujemy tylko slowa, ktore juz padly
        let mut x = (WF - c.text_width(row, tx)) / 2.0;
        for w in row.split(' ') {
            if left == 0 { break; }
            c.text(x, y, w, tx, ink, "lm");
            x += c.text_width(&format!("{w} "), tx);
            left -= 1;
        }
        y += lh;
    }
    let bottom = if matches!(lyr, Lyr::Found(_)) { st.title.clone() } else { info(lyr, lang).to_string() };
    let s = c.fit(&bottom, t(font, 12.0), WF - 24.0);
    c.text(WF / 2.0, H as f32 - 14.0, &s, t(font, 12.0), grey, "mm");
    c
}

// ---------------- Tekst (Apple Music) ----------------
static BACKDROP: Mutex<Option<(String, Arc<RgbImage>, Rgb)>> = Mutex::new(None);

/// Rozmyta, przyciemniona okladka na cale tlo (liczona raz na utwor) i jej sredni kolor.
fn backdrop(st: &Track) -> Option<(Arc<RgbImage>, Rgb)> {
    let img = st.cover.as_ref()?;
    let key = format!("{}|{}", st.artist, st.title);
    let mut b = BACKDROP.lock().unwrap();
    if let Some((k, im, avg)) = b.as_ref() { if *k == key { return Some((im.clone(), *avg)); } }
    let small = image::imageops::resize(img, 60, 50, FilterType::Triangle);
    let mut big = image::imageops::resize(&image::imageops::blur(&small, 4.0), W, H, FilterType::Triangle);
    let mut sum = [0u64; 3];
    for p in big.pixels_mut() {
        for j in 0..3 { p.0[j] = (p.0[j] as f32 * 0.5) as u8; sum[j] += p.0[j] as u64; }
    }
    let n = (W * H) as u64;
    let avg = ((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8);
    let im = Arc::new(big);
    *b = Some((key, im.clone(), avg));
    Some((im, avg))
}

pub fn apple(st: Option<&Track>, lyr: &Lyr, pos: f64, lang: Lang) -> Canvas {
    let white: Rgb = (250, 250, 252);
    let (b, r) = ("segoeuib.ttf", "segoeui.ttf");
    let Some(st) = st.filter(|s| !s.title.is_empty()) else {
        let mut c = Canvas::new((24, 24, 30));
        c.text(WF / 2.0, 120.0, if lang == Lang::Pl { "nic nie gra" } else { "nothing playing" }, t(b, 18.0), (150, 150, 160), "mm");
        return c;
    };
    let back = backdrop(st);
    let avg = back.as_ref().map(|(_, a)| *a).unwrap_or((30, 30, 40));
    let mut c = Canvas::new(avg);
    if let Some((im, _)) = &back { c.paste(im, 0, 0, false); }
    let dim = |k: f32| mix(white, avg, k);

    // lewa kolumna: okladka, tytul, wykonawca, pasek postepu
    match &st.cover {
        Some(img) => c.cover(img, 12, 28, 104),
        None => { c.rect(12.0, 28.0, 116.0, 132.0, dim(0.7)); c.text(64.0, 80.0, "\u{266A}", t("seguisym.ttf", 40.0), white, "mm"); }
    }
    let s1 = c.fit(&st.title, t(b, 12.0), 106.0);
    c.text(12.0, 148.0, &s1, t(b, 12.0), white, "lm");
    let s2 = c.fit(&st.artist, t(r, 11.0), 106.0);
    c.text(12.0, 164.0, &s2, t(r, 11.0), dim(0.4), "lm");
    if st.end > 0.0 {
        let p = (pos / st.end).clamp(0.0, 1.0) as f32;
        c.rect(12.0, 180.0, 116.0, 182.0, dim(0.7));
        c.rect(12.0, 180.0, 12.0 + 104.0 * p, 182.0, white);
    }

    // prawa kolumna: poprzednia linijka, aktualna (jasna, gruba), nastepne coraz ciemniejsze
    let (x, w) = (130.0, WF - 130.0 - 10.0);
    let Lyr::Found(lines) = lyr else {
        c.text(x, 80.0, info(lyr, lang), t(b, 15.0), dim(0.4), "lm");
        return c;
    };
    let i = current(lines, pos);
    let text_of = |j: usize| if lines[j].text.is_empty() { "\u{266A}".to_string() } else { lines[j].text.clone() };
    let cur_t = t(b, 16.0);
    let other_t = t(b, 14.0);
    let start = i.unwrap_or(0);
    let mut y = 64.0;
    // wczesniejsza linijka nad aktualna
    if let Some(prev) = i.and_then(|i| i.checked_sub(1)) {
        let rows = wrap(&c, &text_of(prev), other_t, w);
        let lh = other_t.px * 1.22;
        let mut py = y - 10.0 - rows.len() as f32 * lh;
        for row in rows { if py > -lh { c.text(x, py, &row, other_t, dim(0.65), "la"); } py += lh; }
    }
    for (n, j) in (start..lines.len()).enumerate() {
        let is_cur = Some(j) == i;
        let tx = if is_cur { cur_t } else { other_t };
        let col = if is_cur { white } else { dim((0.45 + n as f32 * 0.12).min(0.8)) };
        let lh = tx.px * 1.22;
        for row in wrap(&c, &text_of(j), tx, w) {
            if y > H as f32 { break; }
            c.text(x, y, &row, tx, col, "la");
            y += lh;
        }
        y += 10.0;
        if y > H as f32 { break; }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc() {
        let l = parse_lrc("[ar:X]\n[00:12.50] Pierwsza linijka\n[00:15.00][01:02.00] Refren\n[00:20.10]\n");
        assert_eq!(l.len(), 4);
        assert_eq!(l[0], Line { t: 12.5, text: "Pierwsza linijka".into() });
        assert_eq!(l[1].text, "Refren");
        assert_eq!(l[2], Line { t: 20.1, text: String::new() });
        assert_eq!(l[3].t, 62.0);
        assert_eq!(current(&l, 5.0), None);
        assert_eq!(current(&l, 16.0), Some(1));
        assert_eq!(current(&l, 100.0), Some(3));
        assert_eq!(enc("Łódź & co"), "%C5%81%C3%B3d%C5%BA%20%26%20co");
    }
}
