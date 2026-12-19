//! Motywy ekranu (296x240). Te same uklady co app/themes.py w wersji Python.
use image::RgbImage;

use crate::graphics::{CRYSTAL, SKULL, STAR};
use crate::render::{Canvas, Rgb, W, H, fit_square, mix, t};

#[derive(Clone)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub cover: Option<RgbImage>,
    pub playing: bool,
    pub pos: f64,
    pub end: f64,
    /// Kiedy odczytano pos (do liczenia pozycji teraz, np. tekst piosenki).
    pub at: std::time::Instant,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lang { Pl, En }

pub struct Texts { pub idle: &'static str, pub play: &'static str, pub pause: &'static str, pub now: &'static str, pub nosig: &'static str }

pub fn texts(l: Lang) -> Texts {
    match l {
        Lang::Pl => Texts { idle: "NIC NIE GRA", play: "GRA", pause: "PAUZA", now: "TERAZ GRA", nosig: "BRAK SYGNALU" },
        Lang::En => Texts { idle: "NOTHING PLAYING", play: "PLAY", pause: "PAUSE", now: "NOW PLAYING", nosig: "NO SIGNAL" },
    }
}

/// (klucz w ustawieniach, nazwa PL, nazwa EN)
pub const THEMES: [(&str, &str, &str); 10] = [
    ("skull", "Czaszka", "Skull"), ("neon", "Neon", "Neon"), ("retro", "Retro", "Retro"),
    ("vinyl", "Winyl", "Vinyl"), ("minimal", "Biały", "White"), ("minimal_dark", "Czarny", "Black"),
    ("blue", "Niebieski", "Blue"), ("claude", "Claude", "Claude"),
    ("ipod", "iPod", "iPod"), ("lyrics", "Tekst", "Lyrics"),
];
pub const DEFAULT: &str = "skull";

/// Stan animacji (na razie tylko winyl): kat plyty i polozenie ramienia 0 = podporka, 1 = na plycie.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Anim { pub angle: f32, pub arm: f32 }

impl Anim {
    /// Ramie na plycie - do podgladow motywu.
    pub fn on() -> Anim { Anim { angle: 0.0, arm: 1.0 } }

    /// Przesuwa animacje o dt sekund. Zwraca true, gdy obraz sie jeszcze zmienia.
    pub fn step(&mut self, playing: bool, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.5);
        let target = if playing { 1.0 } else { 0.0 };
        self.arm += (target - self.arm).clamp(-dt * 1.5, dt * 1.5);
        if playing { self.angle = (self.angle + dt * 120.0) % 360.0; }
        playing || self.arm != target
    }
}

/// Naklejka plyty w motywie Winyl: (x, y, bok). Deck obraca ja sam.
pub const VINYL_LABEL: (u16, u16, u16) = (56, 60, 72);
/// Obszar ramienia w motywie Winyl: (x, y, w, h). Deck sam rysuje w nim ramie (firmware: drawArm).
pub const VINYL_ARM: (u16, u16, u16, u16) = (144, 0, 152, 168);

/// Czy motyw ma animacje (wtedy klatki wysylamy czesciej).
pub fn animated(theme: &str) -> bool { theme == "vinyl" }

/// Motywy z tekstem piosenki: obraz zmienia sie w rytm utworu, wiec deck odswiezamy co 0,1 s.
pub fn live(theme: &str) -> bool { matches!(theme, "ipod" | "lyrics") }

pub fn render(theme: &str, st: Option<&Track>, lang: Lang, anim: &Anim) -> Canvas {
    match theme {
        "neon" => neon(st, lang),
        "minimal" => minimal(st, lang, false),
        "minimal_dark" => minimal(st, lang, true),
        "blue" => blue(st, lang),
        "retro" => retro(st, lang),
        "vinyl" => vinyl(st, lang, anim),
        "claude" => crate::claude::render(st, lang),
        "ipod" | "lyrics" => crate::lyrics::render(theme, st, lang),
        _ => skull(st, lang),
    }
}

fn mmss(sec: f64) -> String {
    let s = sec.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn progress(st: &Track) -> f32 {
    if st.end > 0.0 { (st.pos / st.end).clamp(0.0, 1.0) as f32 } else { 0.0 }
}

fn title_of(st: &Track) -> &str { if st.title.is_empty() { "???" } else { &st.title } }

const WF: f32 = W as f32;

// ---------------- 1. CZASZKA ----------------
fn skull(st: Option<&Track>, lang: Lang) -> Canvas {
    let (bg, pink, purple, dim, white): (Rgb, Rgb, Rgb, Rgb, Rgb) =
        ((10, 6, 18), (255, 46, 151), (150, 60, 255), (58, 30, 96), (245, 240, 255));
    let mut c = Canvas::new(bg);
    let tx = texts(lang);
    let f = "impact.ttf";
    let Some(st) = st else {
        c.graphic(SKULL, WF / 2.0, 80.0, 12.0, pink);
        for (x, y, k, col) in [(40.0, 40.0, 6.0, purple), (256.0, 60.0, 5.0, purple), (60.0, 130.0, 3.0, pink), (240.0, 140.0, 4.0, pink)] {
            c.graphic(STAR, x, y, k, col);
        }
        let ft = c.shrink(tx.idle, f, &[30.0, 26.0, 22.0], 280.0);
        c.text(WF / 2.0, 180.0, tx.idle, ft, white, "mm");
        c.text(WF / 2.0, 208.0, "WARSTWA", t(f, 15.0), purple, "mm");
        return c;
    };
    c.rect(14.0, 14.0, 154.0, 154.0, purple);
    c.rect(8.0, 8.0, 148.0, 148.0, pink);
    c.rect(11.0, 11.0, 145.0, 145.0, bg);
    match &st.cover {
        Some(img) => c.cover(img, 11, 11, 134),
        None => c.graphic(SKULL, 78.0, 76.0, 9.0, pink),
    }
    c.graphic(SKULL, 226.0, 54.0, 7.0, pink);
    for (x, y, k, col) in [(168.0, 14.0, 5.0, purple), (287.0, 96.0, 4.0, purple), (170.0, 100.0, 3.0, pink)] {
        c.graphic(STAR, x, y, k, col);
    }
    c.rect(172.0, 114.0, 280.0, 144.0, if st.playing { pink } else { dim });
    c.text(226.0, 129.0, if st.playing { tx.play } else { tx.pause }, t(f, 21.0), if st.playing { bg } else { white }, "mm");
    let title = title_of(st);
    let ft = c.shrink(title, f, &[28.0, 24.0, 20.0], WF - 16.0);
    let s = c.fit(title, ft, WF - 16.0);
    c.text(8.0, 173.0, &s, ft, white, "lm");
    let s = c.fit(&st.artist, t(f, 16.0), WF - 16.0);
    c.text(8.0, 195.0, &s, t(f, 16.0), purple, "lm");
    if st.end > 0.0 {
        let x = 12.0 + (WF - 24.0) * progress(st);
        c.rect(12.0, 208.0, WF - 12.0, 214.0, dim);
        c.rect(12.0, 208.0, x, 214.0, pink);
        c.graphic(CRYSTAL, x, 211.0, 1.25, white);
        c.text(8.0, 230.0, &mmss(st.pos), t(f, 15.0), white, "lm");
        c.text(WF - 8.0, 229.0, &format!("-{}", mmss(st.end - st.pos)), t(f, 20.0), pink, "rm");
    }
    c
}

// ---------------- 2. NEON ----------------
fn neon(st: Option<&Track>, lang: Lang) -> Canvas {
    let (bg, cyan, mag, grid, white): (Rgb, Rgb, Rgb, Rgb, Rgb) =
        ((4, 4, 12), (0, 240, 255), (255, 40, 200), (40, 16, 70), (235, 250, 255));
    let mut c = Canvas::new(bg);
    let tx = texts(lang);
    let f = "impact.ttf";
    for i in 0..7 {
        let y = 240.0 - (i * i) as f32 * 1.6;
        c.polyline(&[(0.0, y), (WF, y)], 1.0, grid);
    }
    for i in -6..=6 {
        c.polyline(&[(WF / 2.0 + i as f32 * 10.0, 160.0), (WF / 2.0 + i as f32 * 60.0, H as f32)], 1.0, grid);
    }
    let glow_box = |c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, col: Rgb| {
        for (g, a) in [(6.0, 0.18), (4.0, 0.35), (2.0, 0.6)] {
            c.outline(x0 - g, y0 - g, x1 + g, y1 + g, 6.0, 2.0, mix(bg, col, a));
        }
        c.outline(x0, y0, x1, y1, 4.0, 2.0, col);
    };
    let Some(st) = st else {
        let big = t(f, 46.0);
        c.text(WF / 2.0 + 2.0, 90.0, "WARSTWA", big, mag, "mm");
        c.text(WF / 2.0 - 2.0, 90.0, "WARSTWA", big, cyan, "mm");
        c.text(WF / 2.0, 90.0, "WARSTWA", big, white, "mm");
        let ft = c.shrink(tx.idle, f, &[24.0, 20.0], 270.0);
        c.text(WF / 2.0, 140.0, tx.idle, ft, cyan, "mm");
        return c;
    };
    match &st.cover {
        Some(img) => c.cover(img, 12, 12, 128),
        None => c.text(76.0, 76.0, "?", t(f, 80.0), mag, "mm"),
    }
    glow_box(&mut c, 12.0, 12.0, 140.0, 140.0, cyan);
    c.text(156.0, 30.0, tx.now, t(f, 15.0), mag, "lm");
    c.rect(156.0, 46.0, 284.0, 49.0, mag);
    glow_box(&mut c, 156.0, 104.0, 284.0, 136.0, if st.playing { mag } else { grid });
    c.text(220.0, 120.0, if st.playing { tx.play } else { tx.pause }, t(f, 20.0), white, "mm");
    if st.end > 0.0 {
        c.text(156.0, 72.0, &mmss(st.pos), t(f, 24.0), cyan, "lm");
        c.text(284.0, 72.0, &mmss(st.end), t(f, 16.0), mag, "rm");
    }
    let title = title_of(st);
    let ft = c.shrink(title, f, &[28.0, 24.0, 20.0], WF - 24.0);
    let s = c.fit(title, ft, WF - 24.0);
    c.text(12.0, 168.0, &s, ft, white, "lm");
    let s = c.fit(&st.artist, t(f, 16.0), WF - 24.0);
    c.text(12.0, 192.0, &s, t(f, 16.0), cyan, "lm");
    if st.end > 0.0 {
        c.outline(12.0, 212.0, WF - 12.0, 218.0, 3.0, 1.0, grid);
        let x1 = 12.0 + (WF - 24.0) * progress(st);
        let mut x = 12.0;
        while x < x1 {
            c.rect(x, 212.0, x + 1.0, 218.0, mix(mag, cyan, (x - 12.0) / (WF - 24.0)));
            x += 1.0;
        }
    }
    c
}

// ---------------- 3. MINIMAL ----------------
fn minimal(st: Option<&Track>, lang: Lang, dark: bool) -> Canvas {
    let (bg, ink, grey, line): (Rgb, Rgb, Rgb, Rgb) = if dark {
        ((0, 0, 0), (240, 240, 242), (130, 130, 136), (48, 48, 52))
    } else {
        ((255, 255, 255), (16, 16, 18), (120, 120, 126), (222, 222, 226))
    };
    let mut c = Canvas::new(bg);
    let tx = texts(lang);
    let (b, r) = ("segoeuib.ttf", "segoeui.ttf");
    let Some(st) = st else {
        c.text(WF / 2.0, 104.0, "warstwa", t(b, 40.0), ink, "mm");
        c.rect(WF / 2.0 - 20.0, 132.0, WF / 2.0 + 20.0, 134.0, ink);
        c.text(WF / 2.0, 156.0, &tx.idle.to_lowercase(), t(r, 16.0), grey, "mm");
        return c;
    };
    match &st.cover {
        Some(img) => c.cover(img, 16, 16, 150),
        None => {
            c.rect(16.0, 16.0, 166.0, 166.0, line);
            c.text(91.0, 91.0, "\u{266A}", t("seguisym.ttf", 60.0), grey, "mm");
        }
    }
    let (cx, cy) = (230.0, 70.0);
    if st.playing {
        c.polygon(&[(cx - 14.0, cy - 20.0), (cx - 14.0, cy + 20.0), (cx + 20.0, cy)], ink);
    } else {
        c.rect(cx - 16.0, cy - 20.0, cx - 4.0, cy + 20.0, ink);
        c.rect(cx + 4.0, cy - 20.0, cx + 16.0, cy + 20.0, ink);
    }
    let state = if st.playing { tx.play } else { tx.pause }.to_lowercase();
    c.text(230.0, 112.0, &state, t(r, 14.0), grey, "mm");
    if st.end > 0.0 {
        c.text(230.0, 150.0, &format!("-{}", mmss(st.end - st.pos)), t(b, 22.0), ink, "mm");
    }
    let title = title_of(st);
    let ft = c.shrink(title, b, &[22.0, 19.0, 16.0], WF - 32.0);
    let s = c.fit(title, ft, WF - 32.0);
    c.text(16.0, 186.0, &s, ft, ink, "lm");
    let s = c.fit(&st.artist, t(r, 15.0), WF - 32.0);
    c.text(16.0, 207.0, &s, t(r, 15.0), grey, "lm");
    if st.end > 0.0 {
        c.rect(16.0, 224.0, WF - 16.0, 226.0, line);
        c.rect(16.0, 224.0, 16.0 + (WF - 32.0) * progress(st), 226.0, ink);
    }
    c
}

// ---------------- NIEBIESKI ----------------
fn blue(st: Option<&Track>, lang: Lang) -> Canvas {
    let (top, bottom, accent, light, track, white): (Rgb, Rgb, Rgb, Rgb, Rgb, Rgb) =
        ((5, 10, 32), (12, 34, 96), (74, 102, 240), (150, 182, 255), (30, 46, 112), (245, 248, 255));
    let mut c = Canvas::new(top);
    for y in 0..H {                                       // gradient z gory na dol
        c.rect(0.0, y as f32, WF, y as f32 + 1.0, mix(top, bottom, y as f32 / H as f32));
    }
    for (r, a) in [(70.0, 0.10), (50.0, 0.16), (32.0, 0.24)] {   // poswiata w rogu
        c.circle(WF - 10.0, 10.0, r, mix(bottom, accent, a));
    }
    let tx = texts(lang);
    let (b, r) = ("segoeuib.ttf", "segoeui.ttf");
    let Some(st) = st else {
        c.text(WF / 2.0, 100.0, "warstwa", t(b, 42.0), white, "mm");
        c.rrect(WF / 2.0 - 24.0, 128.0, WF / 2.0 + 24.0, 132.0, 2.0, accent);
        c.text(WF / 2.0, 156.0, &tx.idle.to_lowercase(), t(r, 17.0), light, "mm");
        return c;
    };
    c.rrect(10.0, 10.0, 150.0, 150.0, 12.0, accent);       // niebieska ramka okladki
    match &st.cover {
        Some(img) => c.cover(img, 14, 14, 132),
        None => {
            c.rrect(14.0, 14.0, 146.0, 146.0, 10.0, track);
            c.text(80.0, 80.0, "\u{266A}", t("seguisym.ttf", 64.0), light, "mm");
        }
    }
    let (cx, cy) = (222.0, 58.0);
    c.circle(cx, cy, 32.0, accent);
    if st.playing {
        c.polygon(&[(cx - 9.0, cy - 14.0), (cx - 9.0, cy + 14.0), (cx + 15.0, cy)], white);
    } else {
        c.rrect(cx - 12.0, cy - 14.0, cx - 3.0, cy + 14.0, 2.0, white);
        c.rrect(cx + 3.0, cy - 14.0, cx + 12.0, cy + 14.0, 2.0, white);
    }
    let state = if st.playing { tx.play } else { tx.pause };
    c.text(cx, 106.0, state, t(b, 14.0), light, "mm");
    if st.end > 0.0 {
        c.text(cx, 134.0, &format!("-{}", mmss(st.end - st.pos)), t(b, 24.0), white, "mm");
    }
    let title = title_of(st);
    let ft = c.shrink(title, b, &[24.0, 20.0, 17.0], WF - 28.0);
    let s = c.fit(title, ft, WF - 28.0);
    c.text(14.0, 178.0, &s, ft, white, "lm");
    let s = c.fit(&st.artist, t(r, 16.0), WF - 28.0);
    c.text(14.0, 201.0, &s, t(r, 16.0), light, "lm");
    if st.end > 0.0 {
        let x1 = 14.0 + (WF - 28.0) * progress(st);
        c.rrect(14.0, 220.0, WF - 14.0, 226.0, 3.0, track);
        c.rrect(14.0, 220.0, x1.max(20.0), 226.0, 3.0, light);
        c.circle(x1, 223.0, 6.0, white);
    }
    c
}

// ---------------- 4. RETRO ----------------
fn retro(st: Option<&Track>, lang: Lang) -> Canvas {
    let (bg, amb, dim): (Rgb, Rgb, Rgb) = ((16, 10, 2), (255, 176, 0), (120, 80, 0));
    let mut c = Canvas::new(bg);
    let tx = texts(lang);
    let m = "consolab.ttf";
    c.outline(4.0, 4.0, WF - 4.0, H as f32 - 4.0, 0.0, 1.0, dim);
    match st {
        None => {
            c.text(16.0, 30.0, "WARSTWA-OS v1.0", t(m, 14.0), dim, "lm");
            let a = format!("> {}_", tx.nosig);
            let ft = c.shrink(&a, m, &[24.0, 20.0, 16.0], 264.0);
            c.text(16.0, 100.0, &a, ft, amb, "lm");
            let b = format!("> {}", tx.idle);
            let ft = c.shrink(&b, m, &[16.0, 14.0], 264.0);
            c.text(16.0, 130.0, &b, ft, dim, "lm");
        }
        Some(st) => {
            c.text(14.0, 20.0, &format!(">> {}", tx.now), t(m, 13.0), dim, "lm");
            match &st.cover {
                Some(img) => {
                    let mut g = fit_square(img, 100);
                    let (lo, hi) = g.pixels().fold((255u8, 0u8), |(lo, hi), p| {
                        let v = luma(p.0);
                        (lo.min(v), hi.max(v))
                    });
                    let span = (hi.saturating_sub(lo)).max(1) as f32;
                    for p in g.pixels_mut() {
                        let v = ((luma(p.0) - lo) as f32 / span * 255.0) as u32;
                        let q = (v / 64 * 85).min(255) as f32 / 255.0;        // 4 poziomy jasnosci
                        let col = mix(bg, amb, q);
                        p.0 = [col.0, col.1, col.2];
                    }
                    c.paste(&g, 14, 32, false);
                }
                None => {
                    c.outline(14.0, 32.0, 114.0, 132.0, 0.0, 1.0, dim);
                    c.text(64.0, 82.0, "?", t(m, 40.0), dim, "mm");
                }
            }
            let state = format!("[ {} ]", if st.playing { tx.play } else { tx.pause });
            c.text(128.0, 46.0, &state, t(m, 18.0), if st.playing { amb } else { dim }, "lm");
            if st.end > 0.0 {
                c.text(128.0, 80.0, &format!("{} / {}", mmss(st.pos), mmss(st.end)), t(m, 16.0), amb, "lm");
            }
            let title = title_of(st);
            let ft = c.shrink(title, m, &[20.0, 17.0, 14.0], WF - 28.0);
            let s = c.fit(title, ft, WF - 28.0);
            c.text(14.0, 156.0, &s, ft, amb, "lm");
            let s = c.fit(&st.artist, t(m, 14.0), WF - 28.0);
            c.text(14.0, 180.0, &s, t(m, 14.0), dim, "lm");
            if st.end > 0.0 {
                let n = 24;
                let full = (n as f32 * progress(st)).round() as usize;
                let bar = format!("[{}{}]", "#".repeat(full), "-".repeat(n - full));
                c.text(14.0, 212.0, &bar, t(m, 15.0), amb, "lm");
            }
        }
    }
    let mut y = 0;
    while y < H {                                     // linie jak na starym monitorze
        c.darken_line(y, 0.5);
        y += 3;
    }
    c
}

fn luma(p: [u8; 3]) -> u8 {
    ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8
}

// ---------------- 5. WINYL ----------------
/// Obrot kwadratowego obrazka o deg stopni wokol srodka (dwuliniowo).
fn rotate(img: &RgbImage, deg: f32) -> RgbImage {
    let (w, h) = img.dimensions();
    let (sn, cs) = deg.to_radians().sin_cos();
    let (cx, cy) = ((w as f32 - 1.0) / 2.0, (h as f32 - 1.0) / 2.0);
    RgbImage::from_fn(w, h, |x, y| {
        let (dx, dy) = (x as f32 - cx, y as f32 - cy);
        let sx = (cx + dx * cs + dy * sn).clamp(0.0, w as f32 - 1.0);
        let sy = (cy - dx * sn + dy * cs).clamp(0.0, h as f32 - 1.0);
        let (x0, y0) = (sx.floor() as u32, sy.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
        let px = |x: u32, y: u32, k: usize| img.get_pixel(x, y).0[k] as f32;
        image::Rgb(std::array::from_fn(|k| {
            let top = px(x0, y0, k) * (1.0 - fx) + px(x1, y0, k) * fx;
            let bot = px(x0, y1, k) * (1.0 - fx) + px(x1, y1, k) * fx;
            (top * (1.0 - fy) + bot * fy).round() as u8
        }))
    })
}

/// Naklejka bez okladki: pomaranczowa z kremowym paskiem, zeby bylo widac obrot.
fn plain_label(size: u32, orange: Rgb, cream: Rgb) -> RgbImage {
    let s = size as f32;
    RgbImage::from_fn(size, size, |x, y| {
        let (dx, dy) = (x as f32 - s / 2.0, y as f32 - s / 2.0);
        let d = (dx * dx + dy * dy).sqrt();
        let c = if (d > s * 0.38 && d < s * 0.42) || (dx.abs() < s * 0.06 && dy < -s * 0.12 && dy > -s * 0.34) { cream } else { orange };
        image::Rgb([c.0, c.1, c.2])
    })
}

fn vinyl(st: Option<&Track>, lang: Lang, anim: &Anim) -> Canvas {
    let (bg, disc_c, groove, cream, orange): (Rgb, Rgb, Rgb, Rgb, Rgb) =
        ((24, 18, 26), (8, 8, 10), (36, 34, 40), (240, 228, 205), (255, 120, 60));
    let mut c = Canvas::new(bg);
    let tx = texts(lang);
    let f = "impact.ttf";
    let (cx, cy, r, lr) = (92.0, 96.0, 82.0, 36.0);

    // plyta: rowki i odblask stoja, kreci sie naklejka
    c.circle(cx, cy, r, disc_c);
    let mut rr = r - 6.0;
    while rr > 40.0 {
        c.ring(cx, cy, rr, 0.5, groove);
        rr -= 6.0;
    }
    let size = (2.0 * lr) as u32;
    let label = match st.and_then(|s| s.cover.as_ref()) {
        Some(img) => fit_square(img, size),
        None => plain_label(size, orange, cream),
    };
    c.paste(&rotate(&label, anim.angle), (cx - lr) as i32, (cy - lr) as i32, true);
    c.circle(cx, cy, 3.0, bg);
    c.arc(cx, cy, r - 10.0, 200.0, 250.0, 2.0, (90, 88, 96));

    // ramie: obrot wokol osi (270, 20) miedzy podporka a rowkami przy krawedzi plyty
    let (px, py, len) = (270.0f32, 20.0f32, 140.0f32);
    let (rest, on) = (112.0f32, 141.0f32);
    let rest_head = (px + len * rest.to_radians().cos(), py + len * rest.to_radians().sin());
    c.rrect(rest_head.0 - 4.0, rest_head.1 + 6.0, rest_head.0 + 4.0, rest_head.1 + 20.0, 2.0, (70, 66, 76)); // podporka ramienia
    // arm < 0: bez ramienia - na decku rysuje je firmware (te same liczby co drawArm w .ino)
    if anim.arm >= 0.0 {
    let k = anim.arm * anim.arm * (3.0 - 2.0 * anim.arm);                  // lagodny start i koniec
    let a = (rest + (on - rest) * k).to_radians();
    let (ux, uy) = (a.cos(), a.sin());
    let head = (px + len * ux, py + len * uy);
    c.circle(px - 16.0 * ux, py - 16.0 * uy, 8.0, (150, 140, 130));        // przeciwwaga
    c.polyline(&[(px, py), (px + 0.55 * len * ux + 6.0 * uy, py + 0.55 * len * uy - 6.0 * ux), head], 3.0, cream);
    let (hx, hy) = (ux * 0.94 - uy * 0.34, uy * 0.94 + ux * 0.34);         // glowica lekko skrecona
    let (vx, vy) = (-hy, hx);
    let corner = |a: f32, b: f32| (head.0 + hx * a + vx * b, head.1 + hy * a + vy * b);
    c.polygon(&[corner(-4.0, -5.0), corner(10.0, -5.0), corner(10.0, 5.0), corner(-4.0, 5.0)], cream);
    c.circle(px, py, 7.0, cream);
    c.circle(px, py, 3.0, bg);
    }

    let Some(st) = st else {
        let ft = c.shrink(tx.idle, f, &[24.0, 20.0, 17.0], WF - 24.0);
        c.text(12.0, 196.0, tx.idle, ft, cream, "lm");
        c.text(12.0, 216.0, "WARSTWA", t(f, 14.0), orange, "lm");
        return c;
    };
    c.text(186.0, 30.0, if st.playing { tx.play } else { tx.pause }, t(f, 16.0),
           if st.playing { orange } else { (150, 140, 130) }, "lm");
    let title = title_of(st);
    let ft = c.shrink(title, f, &[24.0, 20.0, 17.0], WF - 24.0);
    let s = c.fit(title, ft, WF - 24.0);
    c.text(12.0, 196.0, &s, ft, cream, "lm");
    let s = c.fit(&st.artist, t(f, 14.0), WF - 120.0);
    c.text(12.0, 216.0, &s, t(f, 14.0), orange, "lm");
    if st.end > 0.0 {
        c.text(WF - 12.0, 216.0, &format!("-{}", mmss(st.end - st.pos)), t(f, 14.0), cream, "rm");
        c.rect(12.0, 230.0, WF - 12.0, 233.0, groove);
        c.rect(12.0, 230.0, 12.0 + (WF - 24.0) * progress(st), 233.0, orange);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anim_arm_moves_and_stops() {
        let mut a = Anim::default();
        assert!(a.step(true, 0.3));
        assert!(a.arm > 0.0 && a.angle > 0.0);
        for _ in 0..10 { a.step(true, 0.3); }
        assert_eq!(a.arm, 1.0);
        let ang = a.angle;
        for _ in 0..10 { a.step(false, 0.3); }
        assert_eq!(a.arm, 0.0);
        assert_eq!(a.angle, ang);                    // pauza: plyta stoi
        assert!(!a.step(false, 0.3));                // nic sie nie zmienia -> nie trzeba klatek
    }

    #[test]
    fn rotate_keeps_center_and_turns() {
        let img = RgbImage::from_fn(9, 9, |x, _| image::Rgb([if x > 4 { 255 } else { 0 }, 0, 0]));
        assert_eq!(rotate(&img, 0.0).get_pixel(8, 4).0[0], 255);
        assert_eq!(rotate(&img, 180.0).get_pixel(8, 4).0[0], 0);   // prawa strona trafia na lewo
    }
}
