//! Tək nüsxə: proqram ikinci dəfə açılanda yeni pəncərə açılmır,
//! əvvəlki nüsxəyə "göstər" siqnalı gedir və o önə çıxır.
//! Lokal TCP portu (yalnız 127.0.0.1) ilə; port başqa proqramındırsa, el sıxma
//! uyğun gəlmir və proqram adi qaydada açılır.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PORT: u16 = 47_913;
const HELLO: &[u8] = b"LITEMUSIC-SHOW\n";
const ACK: &[u8] = b"LITEMUSIC-OK\n";

static LISTENER: Mutex<Option<TcpListener>> = Mutex::new(None);

fn addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], PORT))
}

/// true → bu birinci nüsxədir, davam et. false → başqa nüsxə önə çıxarıldı, çıx.
pub fn acquire() -> bool {
    match TcpListener::bind(addr()) {
        Ok(l) => {
            *LISTENER.lock().unwrap() = Some(l);
            true
        }
        Err(e) => {
            if signal_existing() {
                false
            } else {
                // Port tutulub, amma cavab verən Lite Music yoxdur (donub və ya başqa proqram):
                // səssizcə çıxmaq əvəzinə adi qaydada açılırıq.
                crate::applog::line(&format!("tək nüsxə portu: {e}; köhnə nüsxə cavab vermədi, yenə açılır"));
                true
            }
        }
    }
}

fn signal_existing() -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&addr(), Duration::from_millis(500)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(3500)));
    if s.write_all(HELLO).is_err() {
        return false;
    }
    let mut buf = [0u8; 13];
    s.read_exact(&mut buf).is_ok() && buf == ACK
}

/// Birinci nüsxədə: siqnal gələndə `show` bayrağını qaldır və proqramı oyat.
pub fn listen(ctx: eframe::egui::Context) -> Arc<AtomicBool> {
    let show = Arc::new(AtomicBool::new(false));
    if let Some(l) = LISTENER.lock().unwrap().take() {
        let flag = show.clone();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
                let mut buf = [0u8; 15];
                if s.read_exact(&mut buf).is_ok() && buf == HELLO {
                    flag.store(true, Ordering::SeqCst);
                    ctx.request_repaint();
                    // Yalnız pəncərə həqiqətən siqnalı götürəndə təsdiq et: proqram donubsa,
                    // yeni nüsxə gözləyib boş yerə çıxmasın.
                    let t = std::time::Instant::now();
                    while flag.load(Ordering::SeqCst) && t.elapsed() < Duration::from_millis(3000) {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    if !flag.load(Ordering::SeqCst) {
                        let _ = s.write_all(ACK);
                    }
                }
            }
        });
    }
    show
}
