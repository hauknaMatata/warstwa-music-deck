//! Plotno 296x240 do rysowania motywow: ksztalty (tiny-skia, wygladzane), tekst (czcionki z Windows, ab_glyph),
//! okladki (image). Wyjscie: RGB565 dla decka albo RGB do podgladu.
use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use image::{RgbImage, imageops::FilterType};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::graphics::Graphic;

pub const W: u32 = 296;
pub const H: u32 = 240;
pub type Rgb = (u8, u8, u8);

// ---------------- czcionki ----------------
static FONTS: OnceLock<Mutex<HashMap<&'static str, Option<&'static FontVec>>>> = OnceLock::new();

/// Czcionka z %WINDIR%\Fonts (nie dolaczamy cudzych czcionek do apki).
#[cfg(windows)]
pub fn font_data(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    std::fs::read(format!(r"{dir}\Fonts\{name}")).ok()
}

/// Linux nie ma czcionek Windows - otwarte zamienniki (licencja OFL, fonts/) wbudowane w apke.
#[cfg(not(windows))]
pub fn font_data(name: &str) -> Option<Vec<u8>> {
    let b: &[u8] = match name {
        "segoeuisl.ttf" => include_bytes!("../fonts/NotoSans-Light.ttf"),
        "segoeuib.ttf" => include_bytes!("../fonts/NotoSans-Bold.ttf"),
        "seguibl.ttf" => include_bytes!("../fonts/NotoSans-Black.ttf"),
        "impact.ttf" => include_bytes!("../fonts/Anton-Regular.ttf"),
        "consolab.ttf" => include_bytes!("../fonts/NotoSansMono-Bold.ttf"),
        "seguisym.ttf" => include_bytes!("../fonts/NotoSansSymbols-Regular.ttf"),
        _ => include_bytes!("../fonts/NotoSans-Regular.ttf"),
    };
    Some(b.to_vec())
}

/// Czcionka po nazwie pliku z Windows. Brak -> Arial -> None.
pub fn font(name: &'static str) -> Option<&'static FontVec> {
    let map = FONTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut m = map.lock().unwrap();
    *m.entry(name).or_insert_with(|| {
        [name, "arial.ttf"].iter().find_map(|n| {
            FontVec::try_from_vec(font_data(n)?).ok().map(|f| &*Box::leak(Box::new(f)))
        })
    })
}

/// Rozmiar jak w PIL: px = wysokosc em w pikselach.
fn scale_for(f: &FontVec, px: f32) -> PxScale {
    let upem = f.units_per_em().unwrap_or(1000.0);
    PxScale::from(px * f.height_unscaled() / upem)
}

#[derive(Clone, Copy)]
pub struct Txt {
    pub font: &'static str,
    pub px: f32,
}

pub fn t(font: &'static str, px: f32) -> Txt {
    Txt { font, px }
}

// ---------------- plotno ----------------
pub struct Canvas {
    pub bg: Rgb,
    pm: Pixmap,
}

fn paint(c: Rgb) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, 255);
    p.anti_alias = true;
    p
}

pub fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round().clamp(0.0, 255.0) as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

impl Canvas {
    pub fn new(bg: Rgb) -> Self {
        let mut pm = Pixmap::new(W, H).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(bg.0, bg.1, bg.2, 255));
        Canvas { bg, pm }
    }

    /// Prostokat [x0, x1) x [y0, y1) jak box() w wersji Python.
    pub fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb) {
        if let Some(r) = Rect::from_ltrb(x0, y0, x1.max(x0 + 0.01), y1.max(y0 + 0.01)) {
            self.pm.fill_rect(r, &paint(c), Transform::identity(), None);
        }
    }

    fn rrect_path(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Option<tiny_skia::Path> {
        let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let k = 0.5523 * r;
        let mut pb = PathBuilder::new();
        pb.move_to(x0 + r, y0);
        pb.line_to(x1 - r, y0);
        pb.cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
        pb.line_to(x1, y1 - r);
        pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
        pb.line_to(x0 + r, y1);
        pb.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
        pb.line_to(x0, y0 + r);
        pb.cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
        pb.close();
        pb.finish()
    }

    pub fn rrect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, c: Rgb) {
        if let Some(p) = Self::rrect_path(x0, y0, x1, y1, r) {
            self.pm.fill_path(&p, &paint(c), FillRule::Winding, Transform::identity(), None);
        }
    }

    /// Obramowanie od srodka prostokata (jak outline w PIL).
    pub fn outline(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, width: f32, c: Rgb) {
        let h = width / 2.0;
        if let Some(p) = Self::rrect_path(x0 + h, y0 + h, x1 - h, y1 - h, (r - h).max(0.0)) {
            let s = Stroke { width, ..Stroke::default() };
            self.pm.stroke_path(&p, &paint(c), &s, Transform::identity(), None);
        }
    }

    pub fn polygon(&mut self, pts: &[(f32, f32)], c: Rgb) {
        let mut pb = PathBuilder::new();
        for (i, &(x, y)) in pts.iter().enumerate() {
            if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
        }
        pb.close();
        if let Some(p) = pb.finish() {
            self.pm.fill_path(&p, &paint(c), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn polyline(&mut self, pts: &[(f32, f32)], width: f32, c: Rgb) {
        let mut pb = PathBuilder::new();
        for (i, &(x, y)) in pts.iter().enumerate() {
            if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
        }
        if let Some(p) = pb.finish() {
            let s = Stroke { width, ..Stroke::default() };
            self.pm.stroke_path(&p, &paint(c), &s, Transform::identity(), None);
        }
    }

    fn ellipse_path(cx: f32, cy: f32, r: f32) -> Option<tiny_skia::Path> {
        PathBuilder::from_circle(cx, cy, r)
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgb) {
        if let Some(p) = Self::ellipse_path(cx, cy, r) {
            self.pm.fill_path(&p, &paint(c), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, c: Rgb) {
        if let Some(p) = Self::ellipse_path(cx, cy, r - width / 2.0) {
            let s = Stroke { width, ..Stroke::default() };
            self.pm.stroke_path(&p, &paint(c), &s, Transform::identity(), None);
        }
    }

    /// Luk okregu; katy w stopniach, 0 = godzina 3, zgodnie z ruchem wskazowek (jak arc w PIL).
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, width: f32, c: Rgb) {
        let pts: Vec<(f32, f32)> = (0..=24)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / 24.0).to_radians();
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.polyline(&pts, width, c);
    }

    /// Grafika z grafiki.py: plusy kolorem, wyciecia kolorem tla.
    pub fn graphic(&mut self, g: Graphic, cx: f32, cy: f32, k: f32, c: Rgb) {
        for (plus, shape) in g {
            let pts: Vec<(f32, f32)> = shape.iter().map(|&(x, y)| (cx + x * k, cy - y * k)).collect();
            let col = if *plus { c } else { self.bg };
            self.polygon(&pts, col);
        }
    }

    // ---------------- tekst ----------------
    pub fn text_width(&self, s: &str, tx: Txt) -> f32 {
        let Some(f) = font(tx.font) else { return 0.0 };
        let sf = f.as_scaled(scale_for(f, tx.px));
        let mut w = 0.0;
        let mut prev = None;
        for ch in s.chars() {
            let id = sf.glyph_id(ch);
            if let Some(p) = prev { w += sf.kern(p, id); }
            w += sf.h_advance(id);
            prev = Some(id);
        }
        w
    }

    /// anchor jak w PIL: pierwsza litera l/m/r (poziomo), druga a/m (gora / srodek).
    pub fn text(&mut self, x: f32, y: f32, s: &str, tx: Txt, c: Rgb, anchor: &str) {
        let Some(f) = font(tx.font) else { return };
        let sf = f.as_scaled(scale_for(f, tx.px));
        let w = self.text_width(s, tx);
        let a = anchor.as_bytes();
        let mut pen_x = match a[0] { b'm' => x - w / 2.0, b'r' => x - w, _ => x };
        let base = match a[1] { b'm' => y + (sf.ascent() + sf.descent()) / 2.0, _ => y + sf.ascent() };
        let mut prev = None;
        let (pw, ph) = (W as i32, H as i32);
        let data = self.pm.data_mut();
        for ch in s.chars() {
            let id = sf.glyph_id(ch);
            if let Some(p) = prev { pen_x += sf.kern(p, id); }
            let g = id.with_scale_and_position(sf.scale(), point(pen_x, base));
            if let Some(og) = f.outline_glyph(g) {
                let b = og.px_bounds();
                og.draw(|gx, gy, cov| {
                    let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if px < 0 || py < 0 || px >= pw || py >= ph { return; }
                    let i = ((py * pw + px) * 4) as usize;
                    let k = cov.clamp(0.0, 1.0);
                    for (j, v) in [c.0, c.1, c.2].into_iter().enumerate() {
                        let d = data[i + j] as f32;
                        data[i + j] = (d + (v as f32 - d) * k).round() as u8;
                    }
                });
            }
            pen_x += sf.h_advance(id);
            prev = Some(id);
        }
    }

    /// Tekst przyciety z wielokropkiem do max_w pikseli.
    pub fn fit(&self, s: &str, tx: Txt, max_w: f32) -> String {
        if self.text_width(s, tx) <= max_w { return s.to_string(); }
        let mut chars: Vec<char> = s.chars().collect();
        while !chars.is_empty() && self.text_width(&(chars.iter().collect::<String>() + "..."), tx) > max_w {
            chars.pop();
        }
        chars.iter().collect::<String>().trim_end().to_string() + "..."
    }

    /// Najwiekszy rozmiar, w ktorym tekst sie miesci (ostatni, gdy zaden).
    pub fn shrink(&self, s: &str, name: &'static str, sizes: &[f32], max_w: f32) -> Txt {
        for &px in sizes {
            if self.text_width(s, t(name, px)) <= max_w { return t(name, px); }
        }
        t(name, *sizes.last().unwrap())
    }

    // ---------------- obrazy ----------------
    /// Wklejenie obrazu RGB w (x, y); opcjonalnie tylko w kole wpisanym w obraz.
    pub fn paste(&mut self, img: &RgbImage, x: i32, y: i32, round: bool) {
        let (iw, ih) = img.dimensions();
        let (cx, cy, r) = (iw as f32 / 2.0, ih as f32 / 2.0, iw.min(ih) as f32 / 2.0);
        let pw = W as i32;
        let data = self.pm.data_mut();
        for (ix, iy, p) in img.enumerate_pixels() {
            let (px, py) = (x + ix as i32, y + iy as i32);
            if px < 0 || py < 0 || px >= pw || py >= H as i32 { continue; }
            let k = if round {
                let d = ((ix as f32 + 0.5 - cx).powi(2) + (iy as f32 + 0.5 - cy).powi(2)).sqrt();
                (r - d + 0.5).clamp(0.0, 1.0)
            } else { 1.0 };
            let i = ((py * pw + px) * 4) as usize;
            for j in 0..3 {
                let d = data[i + j] as f32;
                data[i + j] = (d + (p[j] as f32 - d) * k).round() as u8;
            }
        }
    }

    pub fn cover(&mut self, img: &RgbImage, x: i32, y: i32, size: u32) {
        self.paste(&fit_square(img, size), x, y, false);
    }

    pub fn darken_line(&mut self, y: u32, k: f32) {
        let data = self.pm.data_mut();
        for x in 0..W {
            let i = ((y * W + x) * 4) as usize;
            for j in 0..3 { data[i + j] = (data[i + j] as f32 * (1.0 - k)) as u8; }
        }
    }

    pub fn rgb565(&self) -> Vec<u16> {
        self.pm.data().chunks_exact(4)
            .map(|p| ((p[0] as u16 >> 3) << 11) | ((p[1] as u16 >> 2) << 5) | (p[2] as u16 >> 3))
            .collect()
    }

    pub fn to_rgb(&self) -> RgbImage {
        let px: Vec<u8> = self.pm.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        RgbImage::from_raw(W, H, px).unwrap()
    }
}

/// Jak ImageOps.fit: wyciecie srodka do kwadratu i zmiana rozmiaru.
pub fn fit_square(img: &RgbImage, size: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    let s = w.min(h).max(1);
    let crop = image::imageops::crop_imm(img, (w - s) / 2, (h - s) / 2, s, s).to_image();
    image::imageops::resize(&crop, size, size, FilterType::Lanczos3)
}
