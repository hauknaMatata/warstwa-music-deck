//! Okno aplikacji (egui): podglad ekranu decka na zywo, wybor motywu, jezyk, autostart.
//! Zamkniecie okna chowa apke do zasobnika; "Zamknij" w menu ikonki konczy program.
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontFamily, FontId, Id, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, ViewportCommand, pos2, vec2,
};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::themes::{self, Lang, THEMES};
use crate::{State, Status};

pub const TITLE: &str = "Warstwa Music Deck";
pub const SIZE: [f32; 2] = [920.0, 600.0];

const BG: Color32 = Color32::from_rgb(12, 9, 18);
const PANEL: Color32 = Color32::from_rgb(22, 17, 32);
const BORDER: Color32 = Color32::from_rgb(48, 38, 66);
const PINK: Color32 = Color32::from_rgb(255, 46, 151);
const TEXT: Color32 = Color32::from_rgb(240, 236, 248);
const MUTED: Color32 = Color32::from_rgb(150, 140, 170);
const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
const AMBER: Color32 = Color32::from_rgb(251, 191, 36);
const RED: Color32 = Color32::from_rgb(248, 80, 80);

fn tr(lang: Lang, pl: &'static str, en: &'static str) -> &'static str {
    if lang == Lang::Pl { pl } else { en }
}

fn font(family: &str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(family.into()))
}

fn texture(ctx: &egui::Context, name: &str, img: &image::RgbImage) -> TextureHandle {
    let ci = ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw());
    ctx.load_texture(name, ci, TextureOptions::LINEAR)
}

/// Segoe UI z Windows (nie dolaczamy cudzych czcionek); brak -> domyslna czcionka egui.
fn setup_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let load = |f: &str| std::fs::read(format!(r"{dir}\Fonts\{f}")).ok();
    if let Some(d) = load("segoeui.ttf") {
        defs.font_data.insert("segoe".into(), Arc::new(egui::FontData::from_owned(d)));
        defs.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".into());
    }
    let base = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (name, file) in [("bold", "segoeuib.ttf"), ("black", "seguibl.ttf")] {
        let mut fam = base.clone();
        if let Some(d) = load(file) {
            defs.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(d)));
            fam.insert(0, name.into());
        }
        defs.families.insert(FontFamily::Name(name.into()), fam);
    }
    ctx.set_fonts(defs);
}

/// Przycina tekst z "..." tak, zeby miescil sie w max_w.
fn fit(p: &egui::Painter, s: &str, f: &FontId, max_w: f32) -> String {
    let w = |t: &str| p.layout_no_wrap(t.to_string(), f.clone(), TEXT).size().x;
    if w(s) <= max_w { return s.to_string(); }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t: String = chars.iter().collect::<String>() + "…";
        if w(&t) <= max_w { return t; }
    }
    String::new()
}

pub struct App {
    state: State,
    _tray: Option<TrayIcon>,
    open_item: MenuItem,
    quit_item: MenuItem,
    menu_lang: Option<Lang>,
    logo: TextureHandle,
    preview: TextureHandle,
    cards: Vec<TextureHandle>,
    preview_key: (u64, String, Lang),
    cards_key: (u64, Lang),
    cards_at: Instant,
    autostart: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, state: State, start_hidden: bool) -> App {
        let ctx = cc.egui_ctx.clone();
        setup_fonts(&ctx);
        ctx.set_visuals(egui::Visuals::dark());
        // apka ma dzialac tez schowana (przyciski z ikonki, wyjscie)
        ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        if start_hidden { ctx.send_viewport_cmd(ViewportCommand::Visible(false)); }

        let open_item = MenuItem::new("", true, None);
        let quit_item = MenuItem::new("", true, None);
        let menu = Menu::new();
        let _ = menu.append(&open_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit_item);
        let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_icon(crate::tray_icon())
            .with_tooltip(TITLE).build().map_err(|e| crate::log(&format!("tray: {e}"))).ok();

        let (c1, open_id, quit_id, st) = (ctx.clone(), open_item.id().clone(), quit_item.id().clone(), state.clone());
        MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
            if ev.id == open_id { show(&c1); }
            if ev.id == quit_id { st.lock().unwrap().stop = true; c1.request_repaint(); }
        })));
        let c2 = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show(&c2);
            }
        }));

        let black = image::RgbImage::new(themes_w(), themes_h());
        App {
            logo: {
                let l = crate::logo_image();
                ctx.load_texture("logo", ColorImage::from_rgba_unmultiplied([128, 128], l.as_raw()), TextureOptions::LINEAR)
            },
            preview: texture(&ctx, "preview", &black),
            cards: THEMES.iter().map(|(k, _, _)| texture(&ctx, k, &black)).collect(),
            preview_key: (u64::MAX, String::new(), Lang::Pl),
            cards_key: (u64::MAX, Lang::Pl),
            cards_at: Instant::now() - Duration::from_secs(10),
            autostart: crate::autostart_enabled(),
            state, _tray: tray, open_item, quit_item, menu_lang: None,
        }
    }

    /// Odswieza obrazki tylko, gdy cos sie zmienilo (utwor, motyw, jezyk).
    fn refresh(&mut self) {
        let (ver, theme, lang, track) = {
            let s = self.state.lock().unwrap();
            (s.track_ver, s.settings.theme.clone(), s.settings.lang, s.track.clone())
        };
        let key = (ver, theme.clone(), lang);
        if key != self.preview_key {
            self.preview.set(rgb(&themes::render(&theme, track.as_ref(), lang).to_rgb()), TextureOptions::LINEAR);
            self.preview_key = key;
        }
        // karty: aktualny utwor (albo przykladowy), nie czesciej niz co 2 s
        let ckey = (ver, lang);
        if ckey != self.cards_key && (self.cards_at.elapsed() > Duration::from_secs(2) || ckey.1 != self.cards_key.1) {
            let t = track.filter(|t| !t.title.is_empty()).unwrap_or_else(crate::demo_track);
            for (tex, (k, _, _)) in self.cards.iter_mut().zip(THEMES.iter()) {
                tex.set(rgb(&themes::render(k, Some(&t), lang).to_rgb()), TextureOptions::LINEAR);
            }
            self.cards_key = ckey;
            self.cards_at = Instant::now();
        }
        if self.menu_lang != Some(lang) {
            self.open_item.set_text(tr(lang, "Otwórz", "Open"));
            self.quit_item.set_text(tr(lang, "Zamknij", "Quit"));
            self.menu_lang = Some(lang);
        }
    }
}

fn themes_w() -> u32 { crate::render::W as u32 }
fn themes_h() -> u32 { crate::render::H as u32 }

fn rgb(img: &image::RgbImage) -> ColorImage {
    ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw())
}

fn show(ctx: &egui::Context) {
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}

fn label(p: &egui::Painter, x: f32, y: f32, s: &str) {
    p.text(pos2(x, y), Align2::LEFT_TOP, s, font("bold", 12.0), MUTED);
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.state.lock().unwrap().stop {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        self.refresh();

        let (status, theme, lang) = {
            let s = self.state.lock().unwrap();
            (s.status.clone(), s.settings.theme.clone(), s.settings.lang)
        };
        let o = ui.max_rect().min;
        let at = |x: f32, y: f32| o + vec2(x, y);
        let p = ui.painter().clone();
        p.rect_filled(ui.max_rect(), 0.0, BG);

        // ---- naglowek ----
        egui::Image::from_texture(&self.logo)
            .paint_at(ui, Rect::from_min_size(at(24.0, 16.0), vec2(40.0, 40.0)));
        let r = p.text(at(76.0, 36.0), Align2::LEFT_CENTER, "WARSTWA", font("black", 24.0), TEXT);
        p.text(pos2(r.right() + 10.0, r.center().y + 2.0), Align2::LEFT_CENTER, "music deck", FontId::proportional(16.0), PINK);

        let (dot, st) = match &status {
            Status::Searching => (AMBER, tr(lang, "Szukam decka…", "Looking for deck…").to_string()),
            Status::Connected(id) => (GREEN, format!("{} · {id}", tr(lang, "Połączono", "Connected"))),
            Status::NotGenuine => (RED, tr(lang, "To nie jest oryginalny deck", "Not a genuine deck").to_string()),
        };
        let sf = FontId::proportional(14.0);
        let tw = p.layout_no_wrap(st.clone(), sf.clone(), TEXT).size().x;
        let pill = Rect::from_min_size(at(SIZE[0] - 24.0 - tw - 44.0, 18.0), vec2(tw + 44.0, 36.0));
        p.rect_filled(pill, 18.0, PANEL);
        p.rect_stroke(pill, 18.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        p.circle_filled(pos2(pill.left() + 20.0, pill.center().y), 5.0, dot);
        p.circle_filled(pos2(pill.left() + 20.0, pill.center().y), 9.0, dot.gamma_multiply(0.2));
        p.text(pos2(pill.left() + 34.0, pill.center().y), Align2::LEFT_CENTER, st, sf, TEXT);

        // ---- podglad decka ----
        let card = Rect::from_min_size(at(24.0, 76.0), vec2(460.0, 476.0));
        p.rect_filled(card, 18.0, PANEL);
        p.rect_stroke(card, 18.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        label(&p, card.left() + 22.0, card.top() + 18.0, tr(lang, "NA EKRANIE DECKA", "ON THE DECK SCREEN"));
        let scr = Rect::from_min_size(pos2(card.left() + 23.0, card.top() + 46.0), vec2(414.0, 336.0));
        p.rect_filled(scr.expand(8.0), 16.0, Color32::BLACK);
        p.rect_stroke(scr.expand(8.0), 16.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        egui::Image::from_texture(&self.preview).corner_radius(8.0).paint_at(ui, scr);

        let track = self.state.lock().unwrap().track.clone();
        let (title, artist) = match &track {
            Some(t) if !t.title.is_empty() => (t.title.clone(), t.artist.clone()),
            _ => (tr(lang, "Nic nie gra", "Nothing playing").to_string(),
                  tr(lang, "Włącz Spotify, YouTube Music albo Apple Music", "Start Spotify, YouTube Music or Apple Music").to_string()),
        };
        let tf = font("bold", 18.0);
        let af = FontId::proportional(14.0);
        p.text(pos2(card.left() + 22.0, scr.bottom() + 24.0), Align2::LEFT_TOP, fit(&p, &title, &tf, 416.0), tf, TEXT);
        p.text(pos2(card.left() + 22.0, scr.bottom() + 48.0), Align2::LEFT_TOP, fit(&p, &artist, &af, 416.0), af, MUTED);

        // ---- motywy ----
        let x0 = 508.0;
        label(&p, o.x + x0, o.y + 80.0, tr(lang, "MOTYW", "THEME"));
        let (cw, th) = (120.0, 97.0);
        for (i, (k, pl, en)) in THEMES.iter().enumerate() {
            let r = Rect::from_min_size(at(x0 + (i % 3) as f32 * (cw + 14.0), 104.0 + (i / 3) as f32 * 142.0), vec2(cw, th + 32.0));
            let resp = ui.interact(r, Id::new(("theme", *k)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let sel = theme == *k;
            p.rect_filled(r, 12.0, PANEL);
            egui::Image::from_texture(&self.cards[i])
                .corner_radius(CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 })
                .paint_at(ui, Rect::from_min_size(r.min, vec2(cw, th)));
            let border = if sel { Stroke::new(2.0, PINK) } else if resp.hovered() { Stroke::new(1.5, MUTED) } else { Stroke::new(1.0, BORDER) };
            p.rect_stroke(r, 12.0, border, StrokeKind::Inside);
            let name = if lang == Lang::Pl { *pl } else { *en };
            p.text(pos2(r.center().x, r.bottom() - 16.0), Align2::CENTER_CENTER, name,
                   if sel { font("bold", 14.0) } else { FontId::proportional(14.0) }, if sel { PINK } else { TEXT });
            if resp.clicked() { crate::set_theme(&self.state, k); }
        }

        // ---- jezyk ----
        label(&p, o.x + x0, o.y + 394.0, tr(lang, "JĘZYK", "LANGUAGE"));
        let seg = Rect::from_min_size(at(x0, 418.0), vec2(388.0, 44.0));
        p.rect_filled(seg, 12.0, PANEL);
        p.rect_stroke(seg, 12.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        for (i, (l, name)) in [(Lang::Pl, "Polski"), (Lang::En, "English")].into_iter().enumerate() {
            let half = Rect::from_min_size(seg.min + vec2(i as f32 * 194.0, 0.0), vec2(194.0, 44.0)).shrink(4.0);
            let resp = ui.interact(half, Id::new(("lang", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let sel = lang == l;
            if sel { p.rect_filled(half, 9.0, PINK); } else if resp.hovered() { p.rect_filled(half, 9.0, BORDER); }
            p.text(half.center(), Align2::CENTER_CENTER, name, font("bold", 14.0), if sel { Color32::WHITE } else { MUTED });
            if resp.clicked() { crate::set_lang(&self.state, l, false); }
        }

        // ---- autostart ----
        let row = Rect::from_min_size(at(x0, 478.0), vec2(388.0, 56.0));
        let resp = ui.interact(row, Id::new("autostart"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        p.rect_filled(row, 12.0, if resp.hovered() { Color32::from_rgb(28, 22, 40) } else { PANEL });
        p.rect_stroke(row, 12.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        p.text(pos2(row.left() + 18.0, row.center().y), Align2::LEFT_CENTER,
               tr(lang, "Uruchamiaj razem z Windows", "Start with Windows"), FontId::proportional(15.0), TEXT);
        let sw = Rect::from_center_size(pos2(row.right() - 40.0, row.center().y), vec2(44.0, 24.0));
        p.rect_filled(sw, 12.0, if self.autostart { PINK } else { BORDER });
        let kx = if self.autostart { sw.right() - 12.0 } else { sw.left() + 12.0 };
        p.circle_filled(pos2(kx, sw.center().y), 9.0, Color32::WHITE);
        if resp.clicked() {
            crate::set_autostart(!self.autostart);
            self.autostart = crate::autostart_enabled();
        }

        // ---- stopka ----
        p.text(at(24.0, 576.0), Align2::LEFT_CENTER,
               format!("v{} · {}", env!("CARGO_PKG_VERSION"),
                       tr(lang, "klawisze decka: poprzedni · pauza · następny", "deck keys: previous · pause · next")),
               FontId::proportional(12.0), MUTED);
        p.text(at(SIZE[0] - 24.0, 576.0), Align2::RIGHT_CENTER,
               tr(lang, "Zamknięcie okna chowa apkę obok zegara", "Closing the window keeps it next to the clock"),
               FontId::proportional(12.0), MUTED);
    }
}
