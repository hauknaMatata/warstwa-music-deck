//! Warstwa Music Deck - apka na Windows. Czyta, co teraz gra, rysuje ekran w wybranym motywie
//! i wysyla go do decka po USB; klawisze decka = poprzedni / play-pauza / nastepny.
//! Bezpieczenstwo: bez praw administratora, bez internetu, bez zbierania danych; laczy sie tylko
//! z deckiem, ktory przejdzie sprawdzenie podpisu (device.rs).
#![windows_subsystem = "windows"]

mod device;
mod gui;
mod graphics;
mod media;
mod render;
mod settings;
mod themes;
mod vendor_public;

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tray_icon::Icon;

use device::{Deck, DeckError, Event};
use settings::Settings;
use themes::{Lang, THEMES, Track};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "WarstwaMusicDeck";

#[derive(Clone, PartialEq)]
pub enum Status { Searching, Connected(String), NotGenuine }

pub struct Shared {
    settings: Settings,
    status: Status,
    redraw: bool,                 // przerysuj caly ekran przy nastepnej klatce
    lang_to_deck: Option<Lang>,   // jezyk do wyslania na deck
    stop: bool,
    track: Option<Track>,         // co teraz gra (watek media)
    track_ver: u64,               // rosnie przy kazdej zmianie utworu/pozycji
}

pub type State = Arc<Mutex<Shared>>;

pub fn log(msg: &str) {
    let dir = settings::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("warstwa.log");
    if std::fs::metadata(&path).map(|m| m.len() > 256_000).unwrap_or(false) {
        let _ = std::fs::rename(&path, dir.join("warstwa.log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let _ = writeln!(f, "{t} {msg}");
    }
}

fn press(vk: u16) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, keybd_event};
    unsafe {
        keybd_event(vk as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(vk as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

pub fn set_lang(state: &State, lang: Lang, from_deck: bool) {
    let mut s = state.lock().unwrap();
    if s.settings.lang != lang {
        s.settings.lang = lang;
        if !from_deck { s.lang_to_deck = Some(lang); }
        s.redraw = true;
        s.settings.save();
    }
}

pub fn set_theme(state: &State, theme: &str) {
    let mut s = state.lock().unwrap();
    s.settings.theme = theme.to_string();
    s.redraw = true;
    s.settings.save();
}

fn set_status(state: &State, st: Status) {
    state.lock().unwrap().status = st;
}

// ---------------- watek "co teraz gra" ----------------
fn media_worker(state: State) {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let mut np = loop {
        match media::NowPlaying::new() {
            Ok(n) => break n,
            Err(e) => { log(&format!("media: {e}")); std::thread::sleep(Duration::from_secs(3)); }
        }
    };
    let mut last = String::new();
    while !state.lock().unwrap().stop {
        let t = np.get();
        let key = t.as_ref().map(|t| format!("{}|{}|{}|{}", t.title, t.artist, t.playing, t.pos as i64)).unwrap_or_default();
        if key != last {
            let mut s = state.lock().unwrap();
            s.track = t;
            s.track_ver += 1;
            last = key;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

// ---------------- watek decka ----------------
fn worker(state: State) {
    let mut rejected: HashMap<String, Instant> = HashMap::new();
    let st2 = state.clone();
    let mut on_event = move |e: Event| match e {
        Event::Prev => press(0xB1),
        Event::Play => press(0xB3),
        Event::Next => press(0xB0),
        Event::LangPl => set_lang(&st2, Lang::Pl, true),
        Event::LangEn => set_lang(&st2, Lang::En, true),
    };
    while !state.lock().unwrap().stop {
        let ports: Vec<String> = device::candidate_ports().into_iter()
            .filter(|p| rejected.get(p).map(|t| t.elapsed() > Duration::from_secs(30)).unwrap_or(true))
            .collect();
        let Some(port) = ports.first().cloned() else {
            set_status(&state, Status::Searching);
            std::thread::sleep(Duration::from_secs(3));
            continue;
        };
        let res = Deck::open(&port, &vendor_public::VENDOR_PUBLIC_KEY, &mut on_event)
            .and_then(|mut deck| session(&state, &mut deck, &mut on_event));
        match res {
            Err(DeckError::NotGenuine(why)) => {
                rejected.insert(port.clone(), Instant::now());
                set_status(&state, Status::NotGenuine);
                log(&format!("{port}: {why}"));
            }
            Err(DeckError::Io(e)) => {
                set_status(&state, Status::Searching);
                log(&format!("{port}: {e} - ponawiam"));
                std::thread::sleep(Duration::from_secs(3));
            }
            Ok(()) => {}
        }
    }
}

fn session(state: &State, deck: &mut Deck, on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
    set_status(state, Status::Connected(deck.device_id.clone()));
    log(&format!("polaczono {}", deck.device_id));
    let en = state.lock().unwrap().settings.lang == Lang::En;
    deck.set_language(en)?;
    let mut last: Option<Vec<u16>> = None;
    loop {
        let (theme, lang, to_deck, track) = {
            let mut s = state.lock().unwrap();
            if s.stop { return Ok(()); }
            if s.redraw { s.redraw = false; last = None; }
            (s.settings.theme.clone(), s.settings.lang, s.lang_to_deck.take(), s.track.clone())
        };
        if let Some(l) = to_deck { deck.set_language(l == Lang::En)?; }
        let frame = themes::render(&theme, track.as_ref(), lang).rgb565();
        if let Some(rect) = device::dirty(&frame, last.as_deref()) {
            deck.send(&frame, rect, on_event)?;
            last = Some(frame);
        }
        for _ in 0..10 {                         // 0.5 s do nastepnej klatki, klawisze co 50 ms
            deck.poll(on_event)?;
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

// ---------------- autostart ----------------
fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

fn autostart_cmd() -> String {
    format!("\"{}\" --tray", exe())
}

pub fn autostart_enabled() -> bool {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    hk.open_subkey(RUN_KEY).and_then(|k| k.get_value::<String, _>(RUN_NAME))
        .map(|v| v == autostart_cmd()).unwrap_or(false)
}

pub fn set_autostart(on: bool) {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    if let Ok(k) = hk.open_subkey_with_flags(RUN_KEY, winreg::enums::KEY_SET_VALUE) {
        let _ = if on { k.set_value(RUN_NAME, &autostart_cmd()) } else { k.delete_value(RUN_NAME) };
    }
}

// ---------------- ikonka ----------------
/// Czaszka na ciemnym tle, 128x128 - ikonka okna, zasobnika i grafika instalatora.
pub fn logo_image() -> image::RgbImage {
    let mut c = render::Canvas::new((10, 6, 18));
    c.graphic(graphics::SKULL, 148.0, 120.0, 8.0, (255, 46, 151));
    image::imageops::crop_imm(&c.to_rgb(), 84, 56, 128, 128).to_image()
}

pub fn tray_icon() -> Icon {
    let rgba: Vec<u8> = logo_image().pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    Icon::from_rgba(rgba, 128, 128).expect("ikona")
}

/// Druga kopia apki nie startuje - zamiast tego pokazuje okno pierwszej.
fn single_instance() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow};
    unsafe {
        let _ = CreateMutexW(None, false, windows::core::w!("Local\\WarstwaMusicDeck"));
        if GetLastError() != ERROR_ALREADY_EXISTS { return true; }
        if let Ok(h) = FindWindowW(windows::core::PCWSTR::null(), &windows::core::HSTRING::from(gui::TITLE)) {
            let _ = ShowWindow(h, SW_SHOW);
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
        false
    }
}

/// Grafiki kreatora instalacji (Inno Setup): duza 164x314 i mala 55x55, BMP.
fn installer_art(dir: &str) {
    let mut c = render::Canvas::new((12, 9, 18));
    c.graphic(graphics::SKULL, 148.0, 92.0, 5.0, (255, 46, 151));
    c.text(148.0, 178.0, "WARSTWA", render::t("impact.ttf", 34.0), (240, 236, 248), "mm");
    c.text(148.0, 208.0, "music deck", render::t("segoeui.ttf", 18.0), (255, 46, 151), "mm");
    let mut big = image::RgbImage::from_pixel(164, 314, image::Rgb([12, 9, 18]));
    image::imageops::replace(&mut big, &image::imageops::crop_imm(&c.to_rgb(), 66, 0, 164, 240).to_image(), 0, 30);
    big.save(format!("{dir}/wizard.bmp")).expect("wizard.bmp");
    image::imageops::resize(&logo_image(), 55, 55, image::imageops::FilterType::Lanczos3)
        .save(format!("{dir}/wizard_small.bmp")).expect("wizard_small.bmp");
}

// ---------------- podglad motywow (bez decka) ----------------
fn preview(path: &str) {
    let demo = demo_track();
    let long = Track { title: "Bardzo dlugi tytul utworu ktory sie nie zmiesci".into(), cover: None, playing: false, ..demo.clone() };
    let mut sheet = image::RgbImage::from_pixel(3 * 306, THEMES.len() as u32 * 250, image::Rgb([60, 60, 60]));
    for (j, (k, _, _)) in THEMES.iter().enumerate() {
        let views = [themes::render(k, Some(&demo), Lang::Pl), themes::render(k, Some(&long), Lang::En), themes::render(k, None, Lang::Pl)];
        for (i, v) in views.iter().enumerate() {
            image::imageops::replace(&mut sheet, &v.to_rgb(), i as i64 * 306 + 5, j as i64 * 250 + 5);
        }
    }
    sheet.save(path).expect("zapis podgladu");
}

/// Przykladowy utwor do podgladu motywow, gdy nic nie gra.
pub fn demo_track() -> Track {
    let mut cover = image::RgbImage::new(300, 300);
    for (x, y, p) in cover.enumerate_pixels_mut() {
        p.0 = [(x * 255 / 299) as u8, (y * 255 / 299) as u8, 200];
    }
    Track { title: "Nocna jazda".into(), artist: "Warstwa".into(), cover: Some(cover), playing: true, pos: 75.0, end: 220.0 }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--preview" { preview(&args[2]); return; }
    if args.len() == 3 && args[1] == "--installer-art" { installer_art(&args[2]); return; }
    if !single_instance() { return; }
    let state: State = Arc::new(Mutex::new(Shared {
        settings: Settings::load(), status: Status::Searching, redraw: true, lang_to_deck: None, stop: false,
        track: None, track_ver: 0,
    }));
    let (m, w) = (state.clone(), state.clone());
    std::thread::spawn(move || media_worker(m));
    std::thread::spawn(move || worker(w));

    let logo = logo_image();
    let icon = eframe::egui::IconData {
        rgba: logo.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect(), width: 128, height: 128,
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title(gui::TITLE).with_inner_size(gui::SIZE)
            .with_resizable(false).with_maximize_button(false).with_icon(icon),
        ..Default::default()
    };
    let hidden = args.iter().any(|a| a == "--tray");
    let st = state.clone();
    if let Err(e) = eframe::run_native(gui::TITLE, options, Box::new(move |cc| Ok(Box::new(gui::App::new(cc, st, hidden))))) {
        log(&format!("okno: {e}"));
    }
    state.lock().unwrap().stop = true;
}
