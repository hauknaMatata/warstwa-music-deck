//! Warstwa Music Deck - apka na Windows i Linuksa. Czyta, co teraz gra, rysuje ekran w wybranym motywie
//! i wysyla go do decka po USB; klawisze decka = poprzedni / play-pauza / nastepny.
//! Bezpieczenstwo: bez praw administratora, bez internetu, bez zbierania danych; laczy sie tylko
//! z deckiem, ktory przejdzie sprawdzenie podpisu (device.rs).
#![windows_subsystem = "windows"]

mod claude;
mod device;
mod gui;
mod lyrics;
mod graphics;
#[cfg_attr(windows, path = "media.rs")]
#[cfg_attr(not(windows), path = "media_linux.rs")]
mod media;
mod render;
mod settings;
mod themes;
mod update;
mod vendor_public;

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tray_icon::Icon;

use device::{Deck, DeckError, Event};
use settings::Settings;
use themes::{Lang, THEMES, Track};

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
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
    pub update: update::Upd,      // nowa wersja na GitHubie
    pub fw_latest: Option<update::Release>,   // najnowszy firmware na GitHubie
    pub deck_fw: Option<String>,  // firmware podlaczonego decka (None = stary, bez aktualizacji z apki)
    pub fw: update::Fw,
    pub fw_go: bool,              // klik "zaktualizuj decka"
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
    #[cfg(windows)]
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
    let mut blank_since: Option<Instant> = None;
    while !state.lock().unwrap().stop {
        std::thread::sleep(Duration::from_millis(150));
        let t = np.get();
        // przy zmianie utworu Windows na chwile nie podaje nic - nie mrugamy ekranem "nic nie gra"
        if !last.is_empty() && t.as_ref().is_none_or(|t| t.title.is_empty()) {
            if blank_since.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(3) { continue; }
        } else {
            blank_since = None;
        }
        if np.waiting_for_cover() { continue; }   // nowy utwor rysujemy raz, od razu z okladka
        let key = t.as_ref().map(|t| format!("{}|{}|{}|{}", t.title, t.artist, t.playing, t.pos as i64)).unwrap_or_default();
        if key != last {
            let mut s = state.lock().unwrap();
            s.track = t;
            s.track_ver += 1;
            last = key;
        }
    }
}

// ---------------- watek decka ----------------
fn worker(state: State) {
    let mut rejected: HashMap<String, Instant> = HashMap::new();
    let st2 = state.clone();
    let mut on_event = move |e: Event| match e {
        Event::Prev | Event::Play | Event::Next => media::control(e),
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
    let fw = deck.firmware_version(on_event)?;
    log(&format!("firmware decka: {}", fw.as_deref().unwrap_or("stary")));
    deck.rle = fw.as_deref().is_some_and(|v| !update::newer("1.3.0", v));
    state.lock().unwrap().deck_fw = fw;
    let mut last: Option<Vec<u16>> = None;
    let mut arm_bg: Option<Vec<u16>> = None;     // tlo ramienia, ktore ma deck
    let mut spin_src: Option<Vec<u16>> = None;   // naklejka, ktora deck teraz kreci
    let mut spin_speed: Option<i16> = None;
    loop {
        let (theme, lang, to_deck, track, ver) = {
            let mut s = state.lock().unwrap();
            if s.stop { return Ok(()); }
            if s.redraw { s.redraw = false; last = None; }
            (s.settings.theme.clone(), s.settings.lang, s.lang_to_deck.take(), s.track.clone(), s.track_ver)
        };
        if let Some(l) = to_deck { deck.set_language(l == Lang::En)?; }
        let fw_go = std::mem::take(&mut state.lock().unwrap().fw_go);
        if fw_go { update_deck(state, deck, on_event)?; }
        let playing = track.as_ref().map(|t| t.playing).unwrap_or(false);
        let vinyl = themes::animated(&theme);
        // Winyl: bez ramienia i z naklejka pod katem 0 - jedno i drugie animuje sam deck
        let frame = themes::render(&theme, track.as_ref(), lang, &themes::Anim { angle: 0.0, arm: -1.0 }).rgb565();
        let crop = |x: u16, y: u16, w: u16, h: u16| -> Vec<u16> {
            (0..h as usize).flat_map(|r| {
                let start = (y as usize + r) * render::W as usize + x as usize;
                frame[start..start + w as usize].to_vec()
            }).collect()
        };
        let want_spin = vinyl.then(|| { let (x, y, d) = themes::VINYL_LABEL; crop(x, y, d, d) });
        let want_arm = vinyl.then(|| { let (x, y, w, h) = themes::VINYL_ARM; crop(x, y, w, h) });
        if want_arm != arm_bg {
            let (x, y, w, h) = if want_arm.is_some() { themes::VINYL_ARM } else { (0, 0, 0, 0) };
            deck.set_arm(x, y, w, h, want_arm.as_deref().unwrap_or(&[]), on_event)?;
            arm_bg = want_arm;
        }
        if want_spin != spin_src {
            let (x, y, d) = if want_spin.is_some() { themes::VINYL_LABEL } else { (0, 0, 0) };
            deck.set_spinner(x, y, d, want_spin.as_deref().unwrap_or(&[]), on_event)?;
            spin_src = want_spin;
        }
        let speed = if vinyl && playing { 120 } else { 0 };   // gra = plyta sie kreci, igla na plycie
        if Some(speed) != spin_speed {
            deck.spin_speed(speed)?;
            spin_speed = Some(speed);
        }
        let sent = Instant::now();
        // jeden prostokat na klatke: deck pokazuje go w calosci naraz, bez rwania na pasy
        let rect = device::dirty(&frame, last.as_deref());
        let any = rect.is_some();
        if let Some(rect) = rect { deck.send(&frame, rect, on_event)?; }
        if any && themes::live(&theme) { lyrics::note_send(sent.elapsed().as_millis() as u32 + 30); }
        last = Some(frame);
        let waits = if themes::live(&theme) { 5 } else { 25 };   // tekst piosenki: co 0,1 s, reszta do 0,5 s
        for _ in 0..waits {                       // nowa klatka od razu po zmianie
            deck.poll(on_event)?;
            std::thread::sleep(Duration::from_millis(20));
            let s = state.lock().unwrap();
            if s.track_ver != ver || s.redraw || s.lang_to_deck.is_some() || s.stop { break; }
        }
    }
}

/// Pobiera podpisany firmware i wysyla go na deck. Ok = nie udalo sie pobrac (sesja trwa dalej);
/// po wyslaniu zawsze Err: deck sie restartuje albo pokazal ekran startowy, worker laczy od nowa i rysuje wszystko.
fn update_deck(state: &State, deck: &mut Deck, on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
    let Some(rel) = state.lock().unwrap().fw_latest.clone() else { return Ok(()) };
    let set = |f: update::Fw| state.lock().unwrap().fw = f;
    set(update::Fw::Busy(0));
    let img = match update::fetch(&rel) {
        Ok(img) => img,
        Err(e) => { log(&format!("firmware: {e}")); set(update::Fw::Failed); return Ok(()); }
    };
    log(&format!("wysylam firmware {} ({} B)", rel.version, img.len()));
    let res = deck.update_firmware(&img, &mut |p| set(update::Fw::Busy(p)), on_event);
    match res {
        Ok(true) => { log("firmware wgrany, deck sie restartuje"); set(update::Fw::Idle); }
        Ok(false) => { log("deck odrzucil firmware"); set(update::Fw::Failed); }
        Err(e) => { set(update::Fw::Failed); return Err(e); }
    }
    Err(DeckError::Io("ponowne laczenie po aktualizacji decka".into()))
}

/// Przycisk "Zaktualizuj decka".
pub fn start_deck_update(state: &State) {
    let mut s = state.lock().unwrap();
    if !matches!(s.fw, update::Fw::Busy(_)) { s.fw = update::Fw::Busy(0); s.fw_go = true; }
}

// ---------------- autostart ----------------
#[cfg(windows)]
fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

#[cfg(windows)]
fn autostart_cmd() -> String {
    format!("\"{}\" --tray", exe())
}

#[cfg(windows)]
/// Czy apka dziala jako paczka MSIX (wersja ze Sklepu Microsoft).
fn packaged() -> bool {
    use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    let mut len = 0u32;
    unsafe { GetCurrentPackageFullName(&mut len, None) != APPMODEL_ERROR_NO_PACKAGE }
}

/// W paczce MSIX autostart idzie przez "zadanie startowe" z manifestu (wpis w Run nie dziala).
#[cfg(windows)]
const STARTUP_TASK: &str = "WarstwaStartup";

#[cfg(windows)]
fn startup_task() -> Option<windows::ApplicationModel::StartupTask> {
    windows::ApplicationModel::StartupTask::GetAsync(&windows::core::HSTRING::from(STARTUP_TASK)).ok()?.join().ok()
}

#[cfg(windows)]
/// Uruchomiona przez Windows przy starcie (MSIX) - wtedy startujemy schowani.
fn launched_at_startup() -> bool {
    use windows::ApplicationModel::Activation::ActivationKind;
    packaged() && windows::ApplicationModel::AppInstance::GetActivatedEventArgs()
        .and_then(|a| a.Kind()).map(|k| k == ActivationKind::StartupTask).unwrap_or(false)
}

#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    if packaged() {
        use windows::ApplicationModel::StartupTaskState as S;
        return startup_task().and_then(|t| t.State().ok())
            .map(|s| s == S::Enabled || s == S::EnabledByPolicy).unwrap_or(false);
    }
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    hk.open_subkey(RUN_KEY).and_then(|k| k.get_value::<String, _>(RUN_NAME))
        .map(|v| v == autostart_cmd()).unwrap_or(false)
}

#[cfg(windows)]
pub fn set_autostart(on: bool) {
    if packaged() {
        if let Some(t) = startup_task() {
            let _ = if on { t.RequestEnableAsync().and_then(|op| op.join()).map(|_| ()) } else { t.Disable() };
        }
        return;
    }
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    if let Ok(k) = hk.open_subkey_with_flags(RUN_KEY, winreg::enums::KEY_SET_VALUE) {
        let _ = if on { k.set_value(RUN_NAME, &autostart_cmd()) } else { k.delete_value(RUN_NAME) };
    }
}

// Linux: autostart = plik .desktop w ~/.config/autostart (standard XDG, dziala w GNOME/KDE/XFCE)
#[cfg(not(windows))]
fn autostart_file() -> std::path::PathBuf {
    settings::config_home().join("autostart").join("warstwa-music-deck.desktop")
}

/// AppImage podaje swoja sciezke w $APPIMAGE (current_exe wskazuje do tymczasowego montowania).
#[cfg(not(windows))]
pub fn exe_path() -> String {
    std::env::var("APPIMAGE").ok().filter(|p| !p.is_empty())
        .or_else(|| std::env::current_exe().ok().map(|p| p.display().to_string())).unwrap_or_default()
}

#[cfg(not(windows))]
fn autostart_entry() -> String {
    format!("[Desktop Entry]\nType=Application\nName=Warstwa Music Deck\nExec=\"{}\" --tray\nIcon=warstwa-music-deck\nX-GNOME-Autostart-enabled=true\n",
            exe_path().replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(not(windows))]
fn launched_at_startup() -> bool { false }

#[cfg(not(windows))]
pub fn autostart_enabled() -> bool {
    std::fs::read_to_string(autostart_file()).is_ok_and(|s| s == autostart_entry())
}

#[cfg(not(windows))]
pub fn set_autostart(on: bool) {
    let f = autostart_file();
    if on {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(&f, autostart_entry());
    } else {
        let _ = std::fs::remove_file(&f);
    }
}

// ---------------- ikonka ----------------
/// Ikona Warstwa 128x128 (RGBA) - okno, zasobnik, naglowek apki.
pub fn logo_image() -> image::RgbaImage {
    warstwa_icon(128)
}

pub fn tray_icon() -> Icon {
    Icon::from_rgba(logo_image().into_raw(), 128, 128).expect("ikona")
}

/// Druga kopia apki nie startuje - zamiast tego pokazuje okno pierwszej.
#[cfg(windows)]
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

/// Linux: blokada pliku; druga kopia po prostu sie nie uruchamia.
#[cfg(not(windows))]
fn single_instance() -> bool {
    let dir = settings::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let Ok(f) = std::fs::File::create(dir.join("instance.lock")) else { return true };
    if f.try_lock().is_err() { return false; }
    std::mem::forget(f);              // blokada trzyma sie do konca procesu
    true
}

// ---- logo Warstwa (jak na warstwa.online): trzy paski, dolny kobaltowy ----
const W_LIGHT: [u8; 3] = [0xec, 0xed, 0xe8];
const W_DARK: [u8; 3] = [0x1f, 0x23, 0x28];
const W_COBALT: [u8; 3] = [0x27, 0x41, 0xc9];

/// Zaokraglony prostokat z wygladzaniem (4x4 probki na piksel).
fn rrect(img: &mut image::RgbImage, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 3]) {
    let inside = |px: f32, py: f32| {
        let qx = if px < x + r { x + r - px } else if px > x + w - r { px - (x + w - r) } else { 0.0 };
        let qy = if py < y + r { y + r - py } else if py > y + h - r { py - (y + h - r) } else { 0.0 };
        px >= x && px <= x + w && py >= y && py <= y + h && qx * qx + qy * qy <= r * r
    };
    for py in (y.floor() as i64).max(0)..((y + h).ceil() as i64).min(img.height() as i64) {
        for px in (x.floor() as i64).max(0)..((x + w).ceil() as i64).min(img.width() as i64) {
            let n = (0..16).filter(|k| inside(px as f32 + (k % 4) as f32 / 4.0 + 0.125, py as f32 + (k / 4) as f32 / 4.0 + 0.125)).count();
            if n == 0 { continue; }
            let a = n as f32 / 16.0;
            let p = img.get_pixel_mut(px as u32, py as u32);
            for ch in 0..3 { p.0[ch] = (p.0[ch] as f32 * (1.0 - a) + c[ch] as f32 * a).round() as u8; }
        }
    }
}

/// Znak Warstwa (viewBox 24x20) w punkcie (x, y), skala s.
fn warstwa_mark(img: &mut image::RgbImage, x: f32, y: f32, s: f32, light: [u8; 3]) {
    rrect(img, x + 6.0 * s, y, 12.0 * s, 5.0 * s, 1.5 * s, light);
    rrect(img, x + 3.0 * s, y + 7.5 * s, 18.0 * s, 5.0 * s, 1.5 * s, light);
    rrect(img, x, y + 15.0 * s, 24.0 * s, 5.0 * s, 1.5 * s, W_COBALT);
}

/// Ikona Warstwa (jak favicon strony): ciemny kwadrat z paskami.
fn warstwa_icon(size: u32) -> image::RgbaImage {
    let k = size as f32 / 32.0;
    let mut img = image::RgbImage::from_pixel(size, size, image::Rgb([255, 255, 255]));
    rrect(&mut img, 0.0, 0.0, 32.0 * k, 32.0 * k, 7.0 * k, W_DARK);
    warstwa_mark(&mut img, 4.0 * k, 7.0 * k, k, W_LIGHT);
    // biale tlo poza zaokragleniem -> przezroczyste
    let mut mask = image::RgbImage::new(size, size);
    rrect(&mut mask, 0.0, 0.0, 32.0 * k, 32.0 * k, 7.0 * k, [255, 255, 255]);
    image::RgbaImage::from_fn(size, size, |x, y| {
        let p = img.get_pixel(x, y).0;
        image::Rgba([p[0], p[1], p[2], mask.get_pixel(x, y).0[0]])
    })
}

/// Grafiki kreatora instalacji (Inno Setup): duza 164x314, mala 55x55 (BMP) i ikona instalatora.
fn installer_art(dir: &str) {
    let bg = image::Rgb(W_LIGHT);
    let mut c = render::Canvas::new((W_LIGHT[0], W_LIGHT[1], W_LIGHT[2]));
    c.text(148.0, 150.0, "warstwa", render::t("segoeuisl.ttf", 38.0), (W_DARK[0], W_DARK[1], W_DARK[2]), "mm");
    c.text(148.0, 184.0, "music deck", render::t("segoeui.ttf", 17.0), (W_COBALT[0], W_COBALT[1], W_COBALT[2]), "mm");
    let mut big = image::RgbImage::from_pixel(164, 314, bg);
    image::imageops::replace(&mut big, &image::imageops::crop_imm(&c.to_rgb(), 66, 0, 164, 240).to_image(), 0, 60);
    warstwa_mark(&mut big, 82.0 - 48.0, 96.0, 4.0, W_DARK);
    big.save(format!("{dir}/wizard.bmp")).expect("wizard.bmp");

    let small = warstwa_icon(55);
    let mut sm = image::RgbImage::from_pixel(55, 55, image::Rgb([255, 255, 255]));
    for (x, y, p) in small.enumerate_pixels() {
        let a = p.0[3] as f32 / 255.0;
        let q = sm.get_pixel_mut(x, y);
        for ch in 0..3 { q.0[ch] = (p.0[ch] as f32 * a + q.0[ch] as f32 * (1.0 - a)) as u8; }
    }
    sm.save(format!("{dir}/wizard_small.bmp")).expect("wizard_small.bmp");

    use image::codecs::ico::{IcoEncoder, IcoFrame};
    let frames: Vec<IcoFrame> = [256u32, 48, 32, 16].iter().map(|&n| {
        IcoFrame::as_png(warstwa_icon(n).as_raw(), n, n, image::ExtendedColorType::Rgba8).expect("ico")
    }).collect();
    let f = std::fs::File::create(format!("{dir}/warstwa.ico")).expect("warstwa.ico");
    IcoEncoder::new(f).encode_images(&frames).expect("warstwa.ico");

    // ikony paczki MSIX (Sklep Microsoft)
    let store = format!("{dir}/store");
    std::fs::create_dir_all(&store).expect("store");
    for (name, size, icon) in [("Square44x44Logo", 44u32, 44u32), ("StoreLogo", 50, 50), ("Square150x150Logo", 150, 110),
                               ("Square44x44Logo.targetsize-256_altform-unplated", 256, 256)] {
        let mut img = image::RgbaImage::new(size, size);
        let off = ((size - icon) / 2) as i64;
        image::imageops::replace(&mut img, &warstwa_icon(icon), off, off);
        img.save(format!("{store}/{name}.png")).expect("ikona sklepu");
    }
}

// ---------------- podglad motywow (bez decka) ----------------
fn preview(path: &str) {
    let demo = demo_track();
    let long = Track { title: "Bardzo dlugi tytul utworu ktory sie nie zmiesci".into(), cover: None, playing: false, ..demo.clone() };
    let mut sheet = image::RgbImage::from_pixel(3 * 306, THEMES.len() as u32 * 250, image::Rgb([60, 60, 60]));
    for (j, (k, _, _)) in THEMES.iter().enumerate() {
        let (on, off) = (themes::Anim::on(), themes::Anim::default());
        let views = [themes::render(k, Some(&demo), Lang::Pl, &on), themes::render(k, Some(&long), Lang::En, &off),
                     themes::render(k, None, Lang::Pl, &off)];
        for (i, v) in views.iter().enumerate() {
            image::imageops::replace(&mut sheet, &v.to_rgb(), i as i64 * 306 + 5, j as i64 * 250 + 5);
        }
    }
    sheet.save(path).expect("zapis podgladu");
    // motyw Claude we wszystkich stanach: pracuje, wedkuje, kawa, spi
    use claude::Scene::*;
    let mut moods = image::RgbImage::from_pixel(5 * 306, 250, image::Rgb([60, 60, 60]));
    let lim = claude::Limits { five_hour: Some(23.0), week: Some(91.0) };
    for (i, sc) in [Laptop, Fishing, Coffee, Dance, Sleep].into_iter().enumerate() {
        image::imageops::replace(&mut moods, &claude::render_at(Some(&demo), Lang::Pl, sc, lim, 3).to_rgb(), i as i64 * 306 + 5, 5);
    }
    moods.save(path.replace(".png", "_claude.png")).expect("zapis podgladu Claude");
    // motywy z tekstem: przykladowe linijki (bez sieci), aktualna linijka w polowie
    let lines = std::sync::Arc::new(lyrics::parse_lrc("[01:05.00] Jade przez miasto nocą\n[01:11.00] Światła migają za szybą\n[01:16.00] Głośniej, jeszcze głośniej\n[01:20.00] Cały świat gra ze mną\n[01:25.00] Nie zatrzymuj się"));
    let found = lyrics::Lyr::Found(lines);
    let mut ly = image::RgbImage::from_pixel(4 * 306, 250, image::Rgb([60, 60, 60]));
    let views = [lyrics::ipod(Some(&demo), &found, 72.0, Lang::Pl), lyrics::ipod(Some(&demo), &found, 76.6, Lang::Pl),
                 lyrics::apple(Some(&demo), &found, 75.0, Lang::Pl), lyrics::apple(Some(&demo), &lyrics::Lyr::Pending, 75.0, Lang::Pl)];
    for (i, v) in views.iter().enumerate() {
        image::imageops::replace(&mut ly, &v.to_rgb(), i as i64 * 306 + 5, 5);
    }
    ly.save(path.replace(".png", "_tekst.png")).expect("zapis podgladu tekstu");
}

/// Przykladowy utwor do podgladu motywow, gdy nic nie gra.
pub fn demo_track() -> Track {
    let mut cover = image::RgbImage::new(300, 300);
    for (x, y, p) in cover.enumerate_pixels_mut() {
        p.0 = [(x * 255 / 299) as u8, (y * 255 / 299) as u8, 200];
    }
    Track { title: "Nocna jazda".into(), artist: "Warstwa".into(), cover: Some(cover), playing: true, pos: 75.0, end: 220.0, at: Instant::now() }
}

/// Przycisk "Aktualizuj": pobiera i uruchamia instalator w tle.
pub fn start_update(state: &State) {
    let r = {
        let mut s = state.lock().unwrap();
        let (update::Upd::Available(r) | update::Upd::Failed(r)) = s.update.clone() else { return };
        s.update = update::Upd::Busy;
        r
    };
    let st = state.clone();
    std::thread::spawn(move || {
        if let Err(e) = update::install(&r) {
            log(&format!("aktualizacja nieudana: {e}"));
            // zablokowane przez Windows: ponawianie nic nie da, zostaje pobranie reczne
            st.lock().unwrap().update = if update::blocked_by_windows(&e) { update::Upd::Blocked } else { update::Upd::Failed(r) };
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 2 && args[1] == "--statusline" { claude::statusline(); return; }
    if args.len() == 3 && args[1] == "--preview" { preview(&args[2]); return; }
    if args.len() == 3 && args[1] == "--installer-art" { installer_art(&args[2]); return; }
    if !single_instance() { return; }
    let state: State = Arc::new(Mutex::new(Shared {
        settings: Settings::load(), status: Status::Searching, redraw: true, lang_to_deck: None, stop: false,
        track: None, track_ver: 0, update: update::Upd::None,
        fw_latest: None, deck_fw: None, fw: update::Fw::Idle, fw_go: false,
    }));
    let (m, w) = (state.clone(), state.clone());
    std::thread::spawn(move || media_worker(m));
    std::thread::spawn(move || worker(w));
    let u = state.clone();
    std::thread::spawn(move || loop {
        if let Some(f) = update::check_firmware() { u.lock().unwrap().fw_latest = Some(f); }
        if let Some(r) = update::check() {
            let fresh = {
                let mut s = u.lock().unwrap();
                let fresh = s.update == update::Upd::None;
                if fresh { log(&format!("jest nowa wersja {}", r.version)); s.update = update::Upd::Available(r.clone()); }
                fresh
            };
            // sama sie aktualizuje; raz na wersje, zeby zepsute wydanie nie krecilo instalatorem w kolko (potem przycisk)
            if fresh && update::first_try(&r.version) { start_update(&u); }
        }
        std::thread::sleep(Duration::from_secs(3600));
    });

    let logo = logo_image();
    let icon = eframe::egui::IconData {
        rgba: logo.into_raw(), width: 128, height: 128,
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title(gui::TITLE).with_inner_size(gui::SIZE)
            .with_resizable(false).with_maximize_button(false).with_icon(icon),
        ..Default::default()
    };
    let hidden = args.iter().any(|a| a == "--tray") || launched_at_startup();
    let st = state.clone();
    if let Err(e) = eframe::run_native(gui::TITLE, options, Box::new(move |cc| Ok(Box::new(gui::App::new(cc, st, hidden))))) {
        log(&format!("okno: {e}"));
    }
    state.lock().unwrap().stop = true;
}
