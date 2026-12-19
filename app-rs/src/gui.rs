//! Okno aplikacji (egui): podglad ekranu decka na zywo, wybor motywu, jezyk, autostart.
//! Zamkniecie okna chowa apke do zasobnika (Windows); "Zamknij" w menu ikonki konczy program.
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

/// Kolory wygladu: ciemny (czern + niebieski) albo jasny (biel + niebieski), niebieski jak warstwa.online.
#[derive(Clone, Copy)]
struct Pal { bg: Color32, panel: Color32, hover: Color32, border: Color32, text: Color32, muted: Color32, accent: Color32 }

const DARK: Pal = Pal {
    bg: Color32::from_rgb(8, 9, 12), panel: Color32::from_rgb(18, 20, 26), hover: Color32::from_rgb(26, 29, 38),
    border: Color32::from_rgb(38, 42, 54), text: Color32::from_rgb(236, 237, 232), muted: Color32::from_rgb(138, 144, 160),
    accent: Color32::from_rgb(74, 102, 240),
};
const LIGHT: Pal = Pal {
    bg: Color32::from_rgb(244, 245, 247), panel: Color32::WHITE, hover: Color32::from_rgb(236, 239, 250),
    border: Color32::from_rgb(222, 225, 232), text: Color32::from_rgb(31, 35, 40), muted: Color32::from_rgb(107, 114, 128),
    accent: Color32::from_rgb(39, 65, 201),
};
const TEXT: Color32 = Color32::from_rgb(236, 237, 232);   // tylko do mierzenia tekstu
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
    let load = crate::render::font_data;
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
    tray: Option<(TrayIcon, MenuItem, MenuItem)>,
    menu_lang: Option<Lang>,
    logo: TextureHandle,
    preview: TextureHandle,
    cards: Vec<TextureHandle>,
    preview_key: (u64, String, Lang, themes::Anim),
    anim: themes::Anim,
    anim_at: Instant,
    animating: bool,
    cards_key: (u64, Lang),
    cards_at: Instant,
    autostart: bool,
    claude_linked: bool,
    claude_msg: Option<(String, Instant)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, state: State, start_hidden: bool) -> App {
        let ctx = cc.egui_ctx.clone();
        setup_fonts(&ctx);
        ctx.set_visuals(egui::Visuals::dark());
        // apka ma dzialac tez schowana (przyciski z ikonki, wyjscie)
        ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        let tray = build_tray(&ctx, &state);
        // Linux: nie kazdy pulpit pokazuje ikonki (GNOME bez rozszerzenia), wiec start z --tray tylko minimalizuje
        if start_hidden { ctx.send_viewport_cmd(if cfg!(windows) { ViewportCommand::Visible(false) } else { ViewportCommand::Minimized(true) }); }

        let black = image::RgbImage::new(themes_w(), themes_h());
        App {
            logo: {
                let l = crate::logo_image();
                ctx.load_texture("logo", ColorImage::from_rgba_unmultiplied([128, 128], l.as_raw()), TextureOptions::LINEAR)
            },
            preview: texture(&ctx, "preview", &black),
            cards: THEMES.iter().map(|(k, _, _)| texture(&ctx, k, &black)).collect(),
            preview_key: (u64::MAX, String::new(), Lang::Pl, themes::Anim::default()),
            anim: themes::Anim::default(),
            anim_at: Instant::now(),
            animating: false,
            cards_key: (u64::MAX, Lang::Pl),
            cards_at: Instant::now() - Duration::from_secs(10),
            autostart: crate::autostart_enabled(),
            claude_linked: crate::claude::linked(),
            claude_msg: None,
            tray, menu_lang: None, state,
        }
    }

    /// Odswieza obrazki tylko, gdy cos sie zmienilo (utwor, motyw, jezyk).
    fn refresh(&mut self) {
        let (ver, theme, lang, track) = {
            let s = self.state.lock().unwrap();
            (s.track_ver, s.settings.theme.clone(), s.settings.lang, s.track.clone())
        };
        let playing = track.as_ref().map(|t| t.playing).unwrap_or(false);
        self.animating = self.anim.step(playing, self.anim_at.elapsed().as_secs_f32()) && themes::animated(&theme);
        self.anim_at = Instant::now();
        let key = (ver, theme.clone(), lang, if themes::animated(&theme) { self.anim } else { themes::Anim::default() });
        if key != self.preview_key || theme == "claude" || themes::live(&theme) {   // Claude: scena zalezy od czasu i stanu Claude
            self.preview.set(rgb(&themes::render(&theme, track.as_ref(), lang, &self.anim).to_rgb()), TextureOptions::LINEAR);
            self.preview_key = key;
        }
        // karty: aktualny utwor (albo przykladowy), nie czesciej niz co 2 s
        let ckey = (ver, lang);
        if ckey != self.cards_key && (self.cards_at.elapsed() > Duration::from_secs(2) || ckey.1 != self.cards_key.1) {
            let t = track.filter(|t| !t.title.is_empty()).unwrap_or_else(crate::demo_track);
            for (tex, (k, _, _)) in self.cards.iter_mut().zip(THEMES.iter()) {
                tex.set(rgb(&themes::render(k, Some(&t), lang, &themes::Anim::on()).to_rgb()), TextureOptions::LINEAR);
            }
            self.cards_key = ckey;
            self.cards_at = Instant::now();
        }
        if self.menu_lang != Some(lang) {
            if let Some((_, open, quit)) = &self.tray {
                open.set_text(tr(lang, "Otwórz", "Open"));
                quit.set_text(tr(lang, "Zamknij", "Quit"));
            }
            self.menu_lang = Some(lang);
        }
    }

    /// Zamkniecie okna chowa apke do zasobnika tylko na Windows. Na Linuksie konczy apke, bo nie kazdy
    /// pulpit pokazuje ikonki i schowanej apki nie daloby sie otworzyc.
    fn hide_on_close(&self) -> bool { cfg!(windows) && self.tray.is_some() }
}

/// Ikonka w zasobniku z menu Otworz / Zamknij (napisy ustawia refresh wg jezyka).
fn build_tray(ctx: &egui::Context, state: &State) -> Option<(TrayIcon, MenuItem, MenuItem)> {
    let open_item = MenuItem::new("", true, None);
    let quit_item = MenuItem::new("", true, None);
    let menu = Menu::new();
    let _ = menu.append(&open_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit_item);
    let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_icon(crate::tray_icon())
        .with_tooltip(TITLE).build().map_err(|e| crate::log(&format!("tray: {e}"))).ok()?;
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
    Some((tray, open_item, quit_item))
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

fn label(p: &egui::Painter, x: f32, y: f32, s: &str, c: Color32) {
    p.text(pos2(x, y), Align2::LEFT_TOP, s, font("bold", 12.0), c);
}

/// Przelacznik z dwoch opcji (jezyk, wyglad). Zwraca indeks kliknietej opcji.
fn segmented(ui: &egui::Ui, p: &egui::Painter, pal: &Pal, rect: Rect, id: &str, opts: [&str; 2], sel: usize) -> Option<usize> {
    p.rect_filled(rect, 12.0, pal.panel);
    p.rect_stroke(rect, 12.0, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    let hw = rect.width() / 2.0;
    let mut clicked = None;
    for (i, name) in opts.iter().enumerate() {
        let half = Rect::from_min_size(rect.min + vec2(i as f32 * hw, 0.0), vec2(hw, rect.height())).shrink(4.0);
        let resp = ui.interact(half, Id::new((id, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if i == sel { p.rect_filled(half, 9.0, pal.accent); } else if resp.hovered() { p.rect_filled(half, 9.0, pal.hover); }
        p.text(half.center(), Align2::CENTER_CENTER, *name, font("bold", 14.0), if i == sel { Color32::WHITE } else { pal.muted });
        if resp.clicked() { clicked = Some(i); }
    }
    clicked
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.state.lock().unwrap().stop {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.hide_on_close() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        self.refresh();
        ctx.request_repaint_after(Duration::from_millis(if self.animating { 16 } else { 250 }));

        let (status, theme, lang, light) = {
            let s = self.state.lock().unwrap();
            (s.status.clone(), s.settings.theme.clone(), s.settings.lang, s.settings.light)
        };
        let pal = if light { LIGHT } else { DARK };
        let o = ui.max_rect().min;
        let at = |x: f32, y: f32| o + vec2(x, y);
        let p = ui.painter().clone();
        p.rect_filled(ui.max_rect(), 0.0, pal.bg);
        let card_stroke = Stroke::new(1.0, pal.border);

        // ---- naglowek ----
        egui::Image::from_texture(&self.logo).paint_at(ui, Rect::from_min_size(at(24.0, 16.0), vec2(40.0, 40.0)));
        let r = p.text(at(76.0, 36.0), Align2::LEFT_CENTER, "WARSTWA", font("black", 24.0), pal.text);
        p.text(pos2(r.right() + 10.0, r.center().y + 2.0), Align2::LEFT_CENTER, "music deck", FontId::proportional(16.0), pal.accent);

        let (dot, st) = match &status {
            Status::Searching => (AMBER, tr(lang, "Szukam decka…", "Looking for deck…").to_string()),
            Status::Connected(id) => (GREEN, format!("{} · {id}", tr(lang, "Połączono", "Connected"))),
            Status::NotGenuine => (RED, tr(lang, "To nie jest oryginalny deck", "Not a genuine deck").to_string()),
        };
        let sf = FontId::proportional(14.0);
        let tw = p.layout_no_wrap(st.clone(), sf.clone(), TEXT).size().x;
        let pill = Rect::from_min_size(at(SIZE[0] - 24.0 - tw - 44.0, 18.0), vec2(tw + 44.0, 36.0));
        p.rect_filled(pill, 18.0, pal.panel);
        p.rect_stroke(pill, 18.0, card_stroke, StrokeKind::Inside);
        p.circle_filled(pos2(pill.left() + 20.0, pill.center().y), 9.0, dot.gamma_multiply(0.2));
        p.circle_filled(pos2(pill.left() + 20.0, pill.center().y), 5.0, dot);
        p.text(pos2(pill.left() + 34.0, pill.center().y), Align2::LEFT_CENTER, st, sf, pal.text);

        // ---- aktualizacje: apki i firmware decka (tylko gdy na GitHubie jest nowsza wersja) ----
        use crate::update::{Fw, Upd, newer};
        let (upd, fw, fw_latest, deck_fw) = {
            let s = self.state.lock().unwrap();
            (s.update.clone(), s.fw.clone(), s.fw_latest.clone(), s.deck_fw.clone())
        };
        // (id, tekst, w toku, blad, akcja)
        let mut buttons: Vec<(&str, String, bool, bool, fn(&crate::State))> = Vec::new();
        match &upd {
            Upd::None => {}
            Upd::Available(r) => buttons.push(("update", format!("{} v{}", tr(lang, "Aktualizuj do", "Update to"), r.version), false, false, crate::start_update)),
            Upd::Busy => buttons.push(("update", tr(lang, "Pobieram aktualizację…", "Downloading update…").into(), true, false, crate::start_update)),
            Upd::Failed(_) => buttons.push(("update", tr(lang, "Nie udało się — spróbuj ponownie", "Update failed — try again").into(), false, true, crate::start_update)),
            Upd::Blocked => buttons.push(("update", tr(lang, "Windows zablokował aktualizację — pobierz ręcznie", "Windows blocked the update — download manually").into(), false, true, crate::update::open_releases)),
        }
        let connected = matches!(status, Status::Connected(_));
        match (&fw, &fw_latest, &deck_fw) {
            (Fw::Busy(p), _, _) => buttons.push(("fw", format!("{} {p}%", tr(lang, "Aktualizuję decka…", "Updating deck…")), true, false, crate::start_deck_update)),
            (Fw::Failed, _, _) if connected => buttons.push(("fw", tr(lang, "Aktualizacja decka nieudana — ponów", "Deck update failed — retry").into(), false, true, crate::start_deck_update)),
            (_, Some(r), Some(cur)) if connected && newer(&r.version, cur) =>
                buttons.push(("fw", format!("{} v{}", tr(lang, "Nowy firmware — zaktualizuj decka do", "New firmware — update deck to"), r.version), false, false, crate::start_deck_update)),
            _ => {}
        }
        let mut right = pill.left() - 12.0;
        for (id, text, busy, failed, action) in buttons {
            let bf = font("bold", 14.0);
            let bw = p.layout_no_wrap(text.clone(), bf.clone(), TEXT).size().x + 32.0;
            let br = Rect::from_min_size(pos2(right - bw, pill.top()), vec2(bw, 36.0));
            right = br.left() - 10.0;
            let resp = ui.interact(br, Id::new(id), if busy { Sense::hover() } else { Sense::click() });
            let fill = if failed { RED } else { pal.accent };
            p.rect_filled(br, 18.0, if resp.hovered() && !busy { fill.gamma_multiply(0.85) } else { fill });
            p.text(br.center(), Align2::CENTER_CENTER, text, bf, Color32::WHITE);
            if resp.on_hover_cursor(if busy { CursorIcon::Progress } else { CursorIcon::PointingHand }).clicked() {
                action(&self.state);
            }
        }

        // ---- podglad decka ----
        let card = Rect::from_min_size(at(24.0, 76.0), vec2(460.0, 476.0));
        p.rect_filled(card, 18.0, pal.panel);
        p.rect_stroke(card, 18.0, card_stroke, StrokeKind::Inside);
        label(&p, card.left() + 22.0, card.top() + 18.0, tr(lang, "NA EKRANIE DECKA", "ON THE DECK SCREEN"), pal.muted);
        let scr = Rect::from_min_size(pos2(card.left() + 23.0, card.top() + 46.0), vec2(414.0, 336.0));
        p.rect_filled(scr.expand(8.0), 16.0, Color32::from_rgb(10, 10, 12));
        p.rect_stroke(scr.expand(8.0), 16.0, Stroke::new(1.0, Color32::from_rgb(40, 42, 50)), StrokeKind::Inside);
        egui::Image::from_texture(&self.preview).corner_radius(8.0).paint_at(ui, scr);

        let track = self.state.lock().unwrap().track.clone();
        let (title, artist) = match &track {
            Some(t) if !t.title.is_empty() => (t.title.clone(), t.artist.clone()),
            _ => (tr(lang, "Nic nie gra", "Nothing playing").to_string(),
                  if cfg!(windows) { tr(lang, "Włącz Spotify, YouTube Music albo Apple Music", "Start Spotify, YouTube Music or Apple Music") }
                  else { tr(lang, "Włącz Spotify, YouTube Music albo inny odtwarzacz", "Start Spotify, YouTube Music or another player") }.to_string()),
        };
        let tf = font("bold", 18.0);
        let af = FontId::proportional(14.0);
        p.text(pos2(card.left() + 22.0, scr.bottom() + 24.0), Align2::LEFT_TOP, fit(&p, &title, &tf, 416.0), tf, pal.text);
        p.text(pos2(card.left() + 22.0, scr.bottom() + 48.0), Align2::LEFT_TOP, fit(&p, &artist, &af, 416.0), af, pal.muted);

        // ---- motywy ----
        let x0 = 508.0;
        label(&p, o.x + x0, o.y + 80.0, tr(lang, "MOTYW EKRANU", "SCREEN THEME"), pal.muted);
        let (cw, gap) = (71.2, 8.0);               // 5 kolumn na szerokosci 388 px
        let th = cw * 240.0 / 296.0;               // proporcje ekranu decka
        for (i, (k, pl, en)) in THEMES.iter().enumerate() {
            let r = Rect::from_min_size(at(x0 + (i % 5) as f32 * (cw + gap), 104.0 + (i / 5) as f32 * (th + 26.0 + 10.0)), vec2(cw, th + 26.0));
            let resp = ui.interact(r, Id::new(("theme", *k)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let sel = theme == *k;
            p.rect_filled(r, 12.0, if resp.hovered() && !sel { pal.hover } else { pal.panel });
            egui::Image::from_texture(&self.cards[i])
                .corner_radius(CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 })
                .paint_at(ui, Rect::from_min_size(r.min, vec2(cw, th)));
            let border = if sel { Stroke::new(2.0, pal.accent) } else if resp.hovered() { Stroke::new(1.5, pal.muted) } else { card_stroke };
            p.rect_stroke(r, 12.0, border, StrokeKind::Inside);
            let name = if lang == Lang::Pl { *pl } else { *en };
            p.text(pos2(r.center().x, r.bottom() - 13.0), Align2::CENTER_CENTER, name,
                   if sel { font("bold", 11.5) } else { FontId::proportional(11.5) }, if sel { pal.accent } else { pal.text });
            if resp.clicked() { crate::set_theme(&self.state, k); }
        }

        // ---- plan Claude: limity z paska stanu Claude Code ----
        let row = Rect::from_min_size(at(x0, 302.0), vec2(388.0, 48.0));
        let resp = ui.interact(row, Id::new("claude"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        p.rect_filled(row, 12.0, if resp.hovered() { pal.hover } else { pal.panel });
        p.rect_stroke(row, 12.0, card_stroke, StrokeKind::Inside);
        let (_, lim) = crate::claude::status();
        let info = match (&self.claude_msg, self.claude_linked, lim.five_hour, lim.week) {
            (Some((m, at)), _, _, _) if at.elapsed() < Duration::from_secs(6) => m.clone(),
            (_, false, _, _) => tr(lang, "Połącz plan Claude (limity na decku)", "Connect Claude plan (limits on deck)").into(),
            (_, true, None, None) => tr(lang, "Plan Claude: czekam na Claude Code…", "Claude plan: waiting for Claude Code…").into(),
            (_, true, h, w) => {
                let f = |p: Option<f64>| p.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "–".into());
                format!("Claude · 5 h {} · {} {}", f(h), tr(lang, "tydzień", "week"), f(w))
            }
        };
        let cf = FontId::proportional(14.0);
        p.text(pos2(row.left() + 18.0, row.center().y), Align2::LEFT_CENTER, fit(&p, &info, &cf, 300.0), cf, pal.text);
        let sw = Rect::from_center_size(pos2(row.right() - 40.0, row.center().y), vec2(44.0, 24.0));
        p.rect_filled(sw, 12.0, if self.claude_linked { pal.accent } else { pal.border });
        let kx = if self.claude_linked { sw.right() - 12.0 } else { sw.left() + 12.0 };
        p.circle_filled(pos2(kx, sw.center().y), 9.0, Color32::WHITE);
        if resp.clicked() {
            if let Err(e) = crate::claude::link(!self.claude_linked) { self.claude_msg = Some((e, Instant::now())); }
            self.claude_linked = crate::claude::linked();
        }

        // ---- jezyk i wyglad ----
        let half = 187.0;
        label(&p, o.x + x0, o.y + 394.0, tr(lang, "JĘZYK", "LANGUAGE"), pal.muted);
        label(&p, o.x + x0 + half + 14.0, o.y + 394.0, tr(lang, "WYGLĄD APKI", "APP LOOK"), pal.muted);
        let lr = Rect::from_min_size(at(x0, 418.0), vec2(half, 44.0));
        if let Some(i) = segmented(ui, &p, &pal, lr, "lang", ["Polski", "English"], if lang == Lang::Pl { 0 } else { 1 }) {
            crate::set_lang(&self.state, if i == 0 { Lang::Pl } else { Lang::En }, false);
        }
        let ar = Rect::from_min_size(at(x0 + half + 14.0, 418.0), vec2(half, 44.0));
        if let Some(i) = segmented(ui, &p, &pal, ar, "look", [tr(lang, "Ciemny", "Dark"), tr(lang, "Jasny", "Light")], light as usize) {
            let mut s = self.state.lock().unwrap();
            s.settings.light = i == 1;
            s.settings.save();
        }

        // ---- autostart ----
        let row = Rect::from_min_size(at(x0, 478.0), vec2(388.0, 56.0));
        let resp = ui.interact(row, Id::new("autostart"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        p.rect_filled(row, 12.0, if resp.hovered() { pal.hover } else { pal.panel });
        p.rect_stroke(row, 12.0, card_stroke, StrokeKind::Inside);
        p.text(pos2(row.left() + 18.0, row.center().y), Align2::LEFT_CENTER,
               if cfg!(windows) { tr(lang, "Uruchamiaj razem z Windows", "Start with Windows") }
               else { tr(lang, "Uruchamiaj po zalogowaniu", "Start after login") }, FontId::proportional(15.0), pal.text);
        let sw = Rect::from_center_size(pos2(row.right() - 40.0, row.center().y), vec2(44.0, 24.0));
        p.rect_filled(sw, 12.0, if self.autostart { pal.accent } else { pal.border });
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
               FontId::proportional(12.0), pal.muted);
        p.text(at(SIZE[0] - 24.0, 576.0), Align2::RIGHT_CENTER,
               if cfg!(windows) { tr(lang, "Zamknięcie okna chowa apkę obok zegara", "Closing the window keeps it next to the clock") }
               else { tr(lang, "Zamknięcie okna wyłącza apkę", "Closing the window quits the app") },
               FontId::proportional(12.0), pal.muted);
    }
}
