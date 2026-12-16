// Ikona i opis w pliku .exe (Wlasciwosci -> Szczegoly).
fn main() {
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico").set("ProductName", "Warstwa Music Deck").set("FileDescription", "Warstwa Music Deck");
        res.compile().expect("zasoby exe");
    }
}
