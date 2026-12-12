//! Kiçik log faylı (data qovluğunda lite-music.log) və ciddi xətada pəncərəli mesaj.
//! Windows-da proqram konsolsuz işləyir, ona görə açılmayanda səbəb burada görünür.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
const MAX: u64 = 256 * 1024;

pub fn path() -> PathBuf {
    crate::state::data_dir().join("lite-music.log")
}

/// Başlanğıcda: fayl böyükdürsə sıfırla, panic hook qur.
pub fn init() {
    let p = path();
    if std::fs::metadata(&p).map(|m| m.len() > MAX).unwrap_or(false) {
        let _ = std::fs::remove_file(&p);
    }
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {info}");
        line(&msg);
        fatal(&format!(
            "Lite Music gözlənilməz xəta ilə dayandı.\n\n{info}\n\nLog: {}",
            path().display()
        ));
    }));
}

pub fn line(s: &str) {
    let _g = LOCK.lock();
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path()) {
        let _ = writeln!(f, "[{t}] v{} {s}", env!("CARGO_PKG_VERSION"));
    }
}

/// İstifadəçiyə görünən xəta (Windows-da mesaj pəncərəsi, digərlərində stderr).
pub fn fatal(msg: &str) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let w = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (t, c) = (w(msg), w("Lite Music"));
        // MB_OK | MB_ICONERROR | MB_SETFOREGROUND
        unsafe { MessageBoxW(0, t.as_ptr(), c.as_ptr(), 0x10 | 0x10000) };
    }
    #[cfg(not(windows))]
    eprintln!("{msg}");
}
