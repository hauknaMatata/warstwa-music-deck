//! Warstwa Music Deck - apka na Windows. Czyta, co teraz gra, rysuje ekran w wybranym motywie
//! i wysyla go do decka po USB; klawisze decka = poprzedni / play-pauza / nastepny.
//! Bezpieczenstwo: bez praw administratora, bez internetu, bez zbierania danych; laczy sie tylko
//! z deckiem, ktory przejdzie sprawdzenie podpisu (device.rs).
#![windows_subsystem = "windows"]

mod device;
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

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIconBuilder};

use device::{Deck, DeckError, Event};
use settings::Settings;
use themes::{Lang, THEMES, Track};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "WarstwaMusicDeck";

#[derive(Clone, PartialEq)]
enum Status { Searching, Connected(String), NotGenuine }

struct Shared {
    settings: Settings,
    status: Status,
    redraw: bool,                 // przerysuj caly ekran przy nastepnej klatce
    lang_to_deck: Option<Lang>,   // jezyk do wyslania na deck
    stop: bool,
}

type State = Arc<Mutex<Shared>>;

fn log(msg: &str) {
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

fn set_lang(state: &State, lang: Lang, from_deck: bool) {
    let mut s = state.lock().unwrap();
    if s.settings.lang != lang {
        s.settings.lang = lang;
        if !from_deck { s.lang_to_deck = Some(lang); }
        s.redraw = true;
        s.settings.save();
    }
}

fn set_theme(state: &State, theme: &str) {
    let mut s = state.lock().unwrap();
    s.settings.theme = theme.to_string();
    s.redraw = true;
    s.settings.save();
}

fn set_status(state: &State, st: Status) {
    state.lock().unwrap().status = st;
}

// ---------------- watek decka ----------------
fn worker(state: State) {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let mut np = loop {
        match media::NowPlaying::new() {
            Ok(n) => break n,
            Err(e) => { log(&format!("media: {e}")); std::thread::sleep(Duration::from_secs(3)); }
        }
    };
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
            .and_then(|mut deck| session(&state, &mut deck, &mut np, &mut on_event));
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

fn session(state: &State, deck: &mut Deck, np: &mut media::NowPlaying, on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
    set_status(state, Status::Connected(deck.device_id.clone()));
    log(&format!("polaczono {}", deck.device_id));
    let en = state.lock().unwrap().settings.lang == Lang::En;
    deck.set_language(en)?;
    let mut last: Option<Vec<u16>> = None;
    loop {
        let (theme, lang, to_deck) = {
            let mut s = state.lock().unwrap();
            if s.stop { return Ok(()); }
            if s.redraw { s.redraw = false; last = None; }
            (s.settings.theme.clone(), s.settings.lang, s.lang_to_deck.take())
        };
        if let Some(l) = to_deck { deck.set_language(l == Lang::En)?; }
        let track: Option<Track> = np.get();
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

fn autostart_enabled() -> bool {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    hk.open_subkey(RUN_KEY).and_then(|k| k.get_value::<String, _>(RUN_NAME))
        .map(|v| v == format!("\"{}\"", exe())).unwrap_or(false)
}

fn set_autostart(on: bool) {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    if let Ok(k) = hk.open_subkey_with_flags(RUN_KEY, winreg::enums::KEY_SET_VALUE) {
        let _ = if on { k.set_value(RUN_NAME, &format!("\"{}\"", exe())) } else { k.delete_value(RUN_NAME) };
    }
}

// ---------------- ikonka i menu ----------------
fn tray_icon() -> Icon {
    let mut c = render::Canvas::new((10, 6, 18));
    c.graphic(graphics::SKULL, 148.0, 120.0, 8.0, (255, 46, 151));
    let img = image::imageops::crop_imm(&c.to_rgb(), 84, 56, 128, 128).to_image();
    let rgba: Vec<u8> = img.pixels().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    Icon::from_rgba(rgba, 128, 128).expect("ikona")
}

fn single_instance() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        let _ = CreateMutexW(None, false, windows::core::w!("Local\\WarstwaMusicDeck"));
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

fn status_text(st: &Status, lang: Lang) -> String {
    let pl = lang == Lang::Pl;
    match st {
        Status::Searching => if pl { "szukam decka..." } else { "looking for deck..." }.into(),
        Status::Connected(id) => format!("{} {id}", if pl { "polaczono:" } else { "connected:" }),
        Status::NotGenuine => if pl { "to nie jest oryginalny deck" } else { "not a genuine deck" }.into(),
    }
}

fn run_tray(state: State) {
    let lang0 = state.lock().unwrap().settings.lang;
    let status = MenuItem::new(status_text(&Status::Searching, lang0), false, None);
    let theme_items: Vec<(String, CheckMenuItem)> = THEMES.iter().map(|(k, pl, en)| {
        let cur = state.lock().unwrap().settings.theme == *k;
        (k.to_string(), CheckMenuItem::new(if lang0 == Lang::Pl { *pl } else { *en }, true, cur, None))
    }).collect();
    let theme_menu = Submenu::new("", true);
    for (_, it) in &theme_items { let _ = theme_menu.append(it); }
    let pl_item = CheckMenuItem::new("Polski", true, lang0 == Lang::Pl, None);
    let en_item = CheckMenuItem::new("English", true, lang0 == Lang::En, None);
    let lang_menu = Submenu::new("", true);
    let _ = lang_menu.append(&pl_item);
    let _ = lang_menu.append(&en_item);
    let auto = CheckMenuItem::new("", true, autostart_enabled(), None);
    let quit = MenuItem::new("", true, None);
    let menu = Menu::new();
    let sep1 = PredefinedMenuItem::separator();
    let sep2 = PredefinedMenuItem::separator();
    let _ = menu.append(&status);
    let _ = menu.append(&sep1);
    let _ = menu.append(&theme_menu);
    let _ = menu.append(&lang_menu);
    let _ = menu.append(&auto);
    let _ = menu.append(&sep2);
    let _ = menu.append(&quit);

    let relabel = |lang: Lang| {
        let pl = lang == Lang::Pl;
        theme_menu.set_text(if pl { "Motyw" } else { "Theme" });
        lang_menu.set_text(if pl { "Jezyk" } else { "Language" });
        auto.set_text(if pl { "Uruchamiaj z Windows" } else { "Start with Windows" });
        quit.set_text(if pl { "Zamknij" } else { "Quit" });
        for ((_, it), (_, p, e)) in theme_items.iter().zip(THEMES.iter()) { it.set_text(if pl { *p } else { *e }); }
        pl_item.set_checked(pl);
        en_item.set_checked(!pl);
    };
    relabel(lang0);

    let _tray = TrayIconBuilder::new().with_menu(Box::new(menu.clone())).with_icon(tray_icon())
        .with_tooltip("Warstwa Music Deck").build().expect("tray");
    let mut shown = (Status::Searching, lang0, state.lock().unwrap().settings.theme.clone());
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage};
    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == *quit.id() {
                state.lock().unwrap().stop = true;
                return;
            } else if ev.id == *pl_item.id() {
                set_lang(&state, Lang::Pl, false);
            } else if ev.id == *en_item.id() {
                set_lang(&state, Lang::En, false);
            } else if ev.id == *auto.id() {
                set_autostart(!autostart_enabled());
            } else if let Some((k, _)) = theme_items.iter().find(|(_, it)| ev.id == *it.id()) {
                set_theme(&state, k);
            }
        }
        let now = {
            let s = state.lock().unwrap();
            (s.status.clone(), s.settings.lang, s.settings.theme.clone())
        };
        if now != shown {
            status.set_text(status_text(&now.0, now.1));
            if now.1 != shown.1 { relabel(now.1); }
            shown = now;
        }
        // stan zaznaczen zawsze zgodny z ustawieniami (klikniecie przelacza je samo)
        for (k, it) in &theme_items { it.set_checked(*k == shown.2); }
        pl_item.set_checked(shown.1 == Lang::Pl);
        en_item.set_checked(shown.1 == Lang::En);
        auto.set_checked(autostart_enabled());
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ---------------- podglad motywow (bez decka) ----------------
fn preview(path: &str) {
    let mut cover = image::RgbImage::new(300, 300);
    for (x, y, p) in cover.enumerate_pixels_mut() {
        p.0 = [(x * 255 / 299) as u8, (y * 255 / 299) as u8, 200];
    }
    let demo = Track { title: "Nocna jazda".into(), artist: "Wykonawca Testowy".into(), cover: Some(cover),
                       playing: true, pos: 75.0, end: 220.0 };
    let long = Track { title: "Bardzo dlugi tytul utworu ktory sie nie zmiesci".into(), cover: None, playing: false, ..demo.clone_track() };
    let mut sheet = image::RgbImage::from_pixel(3 * 306, THEMES.len() as u32 * 250, image::Rgb([60, 60, 60]));
    for (j, (k, _, _)) in THEMES.iter().enumerate() {
        let views = [themes::render(k, Some(&demo), Lang::Pl), themes::render(k, Some(&long), Lang::En), themes::render(k, None, Lang::Pl)];
        for (i, v) in views.iter().enumerate() {
            image::imageops::replace(&mut sheet, &v.to_rgb(), i as i64 * 306 + 5, j as i64 * 250 + 5);
        }
    }
    sheet.save(path).expect("zapis podgladu");
}

impl Track {
    fn clone_track(&self) -> Track {
        Track { title: self.title.clone(), artist: self.artist.clone(), cover: self.cover.clone(),
                playing: self.playing, pos: self.pos, end: self.end }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--preview" {
        preview(&args[2]);
        return;
    }
    if !single_instance() { return; }
    let state: State = Arc::new(Mutex::new(Shared {
        settings: Settings::load(), status: Status::Searching, redraw: true, lang_to_deck: None, stop: false,
    }));
    let w = state.clone();
    std::thread::spawn(move || worker(w));
    run_tray(state);
}
