//! Polaczenie z deckiem po USB: wykrycie, sprawdzenie autentycznosci, wysylanie obrazu, klawisze.
//! Protokol ten sam co w app/device.py (wersja Python) i firmware/warstwa_deck.ino:
//!   apka -> deck: "WA"+32 B wyzwania | "WF"+x,y,w,h (u16 LE)+piksele RGB565 LE w kawalkach | "WL"+'P'/'E'
//!   deck -> apka: 'A'/'B'/'C' klawisze, 'P'/'E' jezyk, 'K' potwierdzenie kawalka,
//!                 "WA"+pub(65)+n+cert(n)+m+podpis(m)
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};
use serialport::{SerialPort, SerialPortType};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

use crate::render::{H, W};

pub const BAUD: u32 = 2_000_000;              // to samo w firmware
pub const CHUNK: usize = 1024;                 // pikseli; to samo w firmware
const CERT_PREFIX: &[u8] = b"WARSTWA-DEV-v1";
const AUTH_PREFIX: &[u8] = b"WARSTWA-AUTH-v1";
const USB_VIDS: [u16; 1] = [0x1A86];            // uklad USB decka (CH9102 / CH340)

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event { Prev, Play, Next, LangPl, LangEn }

fn event(b: u8) -> Option<Event> {
    match b {
        b'A' => Some(Event::Prev), b'B' => Some(Event::Play), b'C' => Some(Event::Next),
        b'P' => Some(Event::LangPl), b'E' => Some(Event::LangEn), _ => None,
    }
}

#[derive(Debug)]
pub enum DeckError { NotGenuine(&'static str), Io(String) }

impl From<std::io::Error> for DeckError {
    fn from(e: std::io::Error) -> Self { DeckError::Io(e.to_string()) }
}
impl From<serialport::Error> for DeckError {
    fn from(e: serialport::Error) -> Self { DeckError::Io(e.to_string()) }
}

/// True tylko gdy klucz decka podpisal sprzedawca ORAZ deck podpisal nasze wyzwanie.
pub fn verify_identity(vendor_pub: &[u8], challenge: &[u8], dev_pub: &[u8], cert: &[u8], sig: &[u8]) -> bool {
    let ok = || -> Option<()> {
        let vendor = VerifyingKey::from_sec1_bytes(vendor_pub).ok()?;
        let dev = VerifyingKey::from_sec1_bytes(dev_pub).ok()?;
        let cert = Signature::from_der(cert).ok()?;
        let sig = Signature::from_der(sig).ok()?;
        vendor.verify(&[CERT_PREFIX, dev_pub].concat(), &cert).ok()?;
        dev.verify(&[AUTH_PREFIX, challenge].concat(), &sig).ok()
    };
    ok().is_some()
}

pub fn candidate_ports() -> Vec<String> {
    serialport::available_ports().unwrap_or_default().into_iter()
        .filter(|p| matches!(&p.port_type, SerialPortType::UsbPort(u) if USB_VIDS.contains(&u.vid)))
        .map(|p| p.port_name)
        .collect()
}

pub struct Deck {
    port: Box<dyn SerialPort>,
    pub device_id: String,
    pub rle: bool,                 // firmware >= 1.3.0 przyjmuje klatki skompresowane ("WZ")
}

impl Deck {
    /// Otwiera port, restartuje deck i sprawdza autentycznosc.
    pub fn open(name: &str, vendor_pub: &[u8], on_event: &mut dyn FnMut(Event)) -> Result<Deck, DeckError> {
        let mut port = serialport::new(name, BAUD).timeout(Duration::from_secs(1)).dtr_on_open(false).open()?;
        port.write_request_to_send(true)?;     // czysty restart ESP32 (EN przez RTS)
        std::thread::sleep(Duration::from_millis(100));
        port.write_request_to_send(false)?;
        std::thread::sleep(Duration::from_secs(3));
        port.clear(serialport::ClearBuffer::Input)?;
        let mut d = Deck { port, device_id: String::new(), rle: false };
        d.authenticate(vendor_pub, on_event)?;
        Ok(d)
    }

    fn read_exact(&mut self, n: usize) -> Result<Vec<u8>, DeckError> {
        let mut buf = vec![0u8; n];
        self.port.read_exact(&mut buf).map_err(|_| DeckError::Io("deck nie odpowiada".into()))?;
        Ok(buf)
    }

    fn authenticate(&mut self, vendor_pub: &[u8], on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
        let mut ch = [0u8; 32];
        getrandom::fill(&mut ch).map_err(|e| DeckError::Io(e.to_string()))?;
        self.port.write_all(b"WA")?;
        self.port.write_all(&ch)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut prev = 0u8;
        loop {                                   // szukamy "WA"; po drodze moga przyjsc klawisze
            if Instant::now() > deadline { return Err(DeckError::NotGenuine("brak odpowiedzi na wyzwanie")); }
            let mut b = [0u8; 1];
            match self.port.read(&mut b) {
                Ok(1) => {}
                _ => continue,
            }
            if prev == b'W' && b[0] == b'A' { break; }
            if b[0] != b'W' { if let Some(e) = event(b[0]) { on_event(e); } }
            prev = b[0];
        }
        let pub_ = self.read_exact(65)?;
        let n = self.read_exact(1)?[0] as usize;
        let cert = self.read_exact(n)?;
        let m = self.read_exact(1)?[0] as usize;
        let sig = self.read_exact(m)?;
        if !verify_identity(vendor_pub, &ch, &pub_, &cert, &sig) {
            return Err(DeckError::NotGenuine("to nie jest oryginalny Warstwa Music Deck"));
        }
        self.device_id = format!("WD-{:02X}{:02X}{:02X}", pub_[1], pub_[2], pub_[3]);
        Ok(())
    }

    pub fn set_language(&mut self, en: bool) -> Result<(), DeckError> {
        self.port.write_all(if en { b"WLE" } else { b"WLP" })?;
        Ok(())
    }

    /// Wysyla prostokat (x, y, w, h) z klatki RGB565 (W x H).
    pub fn send(&mut self, frame: &[u16], rect: (u16, u16, u16, u16), on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
        let (x, y, w, h) = rect;
        let mut data = Vec::with_capacity(w as usize * h as usize * 2);
        for row in y..y + h {
            let start = row as usize * W as usize + x as usize;
            for px in &frame[start..start + w as usize] { data.extend_from_slice(&px.to_le_bytes()); }
        }
        if self.rle {
            let packed = rle(&data);
            if packed.len() < data.len() {   // plaskie tlo = kilka razy mniej bajtow przez kabel
                let mut head = b"WZ".to_vec();
                for v in [x, y, w, h] { head.extend_from_slice(&v.to_le_bytes()); }
                head.extend_from_slice(&((packed.len() / 4) as u32).to_le_bytes());
                return self.send_pixels(&head, &packed, on_event);
            }
        }
        let mut head = b"WF".to_vec();
        for v in [x, y, w, h] { head.extend_from_slice(&v.to_le_bytes()); }
        self.send_pixels(&head, &data, on_event)
    }

    /// Naklejka plyty d x d w (x, y), ktora deck sam obraca; d = 0 wylacza.
    pub fn set_spinner(&mut self, x: u16, y: u16, d: u16, px: &[u16], on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
        let mut head = b"WR".to_vec();
        for v in [x, y, d] { head.extend_from_slice(&v.to_le_bytes()); }
        let data: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
        self.send_pixels(&head, &data, on_event)
    }

    /// Tlo obszaru ramienia (x, y, w, h); deck rysuje na nim ramie sam. w = 0 wylacza.
    pub fn set_arm(&mut self, x: u16, y: u16, w: u16, h: u16, px: &[u16], on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
        let mut head = b"WM".to_vec();
        for v in [x, y, w, h] { head.extend_from_slice(&v.to_le_bytes()); }
        let data: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
        self.send_pixels(&head, &data, on_event)
    }

    /// Predkosc obrotu naklejki w stopniach na sekunde (0 = stoi).
    pub fn spin_speed(&mut self, deg_per_s: i16) -> Result<(), DeckError> {
        let mut m = b"WS".to_vec();
        m.extend_from_slice(&deg_per_s.to_le_bytes());
        self.port.write_all(&m)?;
        Ok(())
    }

    fn send_pixels(&mut self, head: &[u8], data: &[u8], on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
        self.port.write_all(head)?;
        for chunk in data.chunks(CHUNK * 2) {
            self.port.write_all(chunk)?;
            loop {                               // czekamy na 'K'; po drodze moga przyjsc klawisze
                let b = self.read_exact(1)?[0];
                if b == b'K' { break; }
                if let Some(e) = event(b) { on_event(e); }
            }
        }
        Ok(())
    }

    /// Wersja firmware decka; None = stary firmware bez tej komendy (nie umie sie aktualizowac przez apke).
    pub fn firmware_version(&mut self, on_event: &mut dyn FnMut(Event)) -> Result<Option<String>, DeckError> {
        self.port.write_all(b"WV")?;
        loop {
            let Ok(b) = self.read_exact(1) else { return Ok(None) };   // brak odpowiedzi w 1 s
            if b[0] == b'V' { break; }
            if let Some(e) = event(b[0]) { on_event(e); }
        }
        let n = self.read_exact(1)?[0] as usize;
        Ok(Some(String::from_utf8_lossy(&self.read_exact(n)?).into_owned()))
    }

    /// Wysyla nowy firmware ("WU"); deck rysuje pasek postepu i sam sie restartuje. Ok(false) = deck odrzucil obraz.
    pub fn update_firmware(&mut self, img: &[u8], progress: &mut dyn FnMut(u8), on_event: &mut dyn FnMut(Event)) -> Result<bool, DeckError> {
        let mut head = b"WU".to_vec();
        head.extend_from_slice(&(img.len() as u32).to_le_bytes());
        self.port.write_all(&head)?;
        let mut sent = 0;
        for chunk in img.chunks(CHUNK * 2) {
            self.port.write_all(chunk)?;
            self.wait_for(b"K", on_event)?;
            sent += chunk.len();
            progress((sent * 100 / img.len()) as u8);
        }
        Ok(self.wait_for(b"DX", on_event)? == b'D')
    }

    /// Czeka (do 10 s - zapis do pamieci trwa) na jeden z bajtow; klawisze po drodze obsluguje.
    fn wait_for(&mut self, want: &[u8], on_event: &mut dyn FnMut(Event)) -> Result<u8, DeckError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match self.read_exact(1) {
                Ok(b) if want.contains(&b[0]) => return Ok(b[0]),
                Ok(b) => { if let Some(e) = event(b[0]) { on_event(e); } }
                Err(e) if Instant::now() > deadline => return Err(e),
                Err(_) => {}
            }
        }
    }

    pub fn poll(&mut self, on_event: &mut dyn FnMut(Event)) -> Result<(), DeckError> {
        let n = self.port.bytes_to_read()? as usize;
        if n > 0 {
            for b in self.read_exact(n)? { if let Some(e) = event(b) { on_event(e); } }
        }
        Ok(())
    }
}

/// Najmniejszy prostokat obejmujacy zmienione piksele (None = bez zmian).
pub fn dirty(new: &[u16], old: Option<&[u16]>) -> Option<(u16, u16, u16, u16)> {
    let Some(old) = old else { return Some((0, 0, W as u16, H as u16)) };
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, (a, b)) in new.iter().zip(old).enumerate() {
        if a != b {
            let (x, y) = (i % W as usize, i / W as usize);
            x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y);
        }
    }
    (x0 != usize::MAX).then(|| (x0 as u16, y0 as u16, (x1 - x0 + 1) as u16, (y1 - y0 + 1) as u16))
}


/// Piksele (RGB565 LE) -> pary (ile u16 LE, kolor u16 LE).
fn rle(px: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut it = px.chunks_exact(2).map(|p| [p[0], p[1]]).peekable();
    while let Some(c) = it.next() {
        let mut n: u16 = 1;
        while n < u16::MAX && it.peek() == Some(&c) { it.next(); n += 1; }
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rle_pairs() {
        let px: Vec<u8> = [7u16, 7, 7, 9].iter().flat_map(|p| p.to_le_bytes()).collect();
        assert_eq!(rle(&px), vec![3, 0, 7, 0, 1, 0, 9, 0]);
    }
    #[test]
    fn dirty_rect() {
        let a = vec![0u16; (W * H) as usize];
        let mut b = a.clone();
        assert_eq!(dirty(&a, None), Some((0, 0, W as u16, H as u16)));
        assert_eq!(dirty(&a, Some(&a)), None);
        b[10 * W as usize + 5] = 1;
        b[20 * W as usize + 9] = 1;
        assert_eq!(dirty(&b, Some(&a)), Some((5, 10, 5, 11)));
    }
    #[test]
    fn rejects_garbage_identity() {
        assert!(!verify_identity(&[4; 65], &[0; 32], &[4; 65], &[0; 8], &[0; 8]));
    }
}
