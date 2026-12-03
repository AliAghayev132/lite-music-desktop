//! Klaviaturadakı media düymələri və OS-un "indi oxunur" paneli:
//! Windows (SMTC), macOS (Control Center), Linux (MPRIS).

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

pub enum Ev {
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
    Seek(f64),
}

pub struct Media {
    controls: MediaControls,
    rx: Receiver<MediaControlEvent>,
    last: Option<(String, String, String)>,
    last_playing: Option<bool>,
}

impl Media {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Media> {
        #[cfg(windows)]
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match cc.window_handle().ok()?.as_raw() {
                RawWindowHandle::Win32(h) => Some(h.hwnd.get() as *mut std::ffi::c_void),
                _ => return None,
            }
        };
        #[cfg(not(windows))]
        let hwnd = {
            let _ = cc;
            None
        };
        // Linux: D-Bus sessiyası yoxdursa (məs. minimal WM) MPRIS-i heç başlatma
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let uid_bus = std::env::var("XDG_RUNTIME_DIR")
                .map(|d| std::path::Path::new(&d).join("bus").exists())
                .unwrap_or(false);
            if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() && !uid_bus {
                return None;
            }
        }
        let config = PlatformConfig {
            display_name: "Lite Music",
            dbus_name: "az.corestudio.litemusic",
            hwnd,
        };
        let mut controls = MediaControls::new(config).ok()?;
        let (tx, rx) = channel();
        let ctx = cc.egui_ctx.clone();
        controls
            .attach(move |e| {
                let _ = tx.send(e);
                ctx.request_repaint();
            })
            .ok()?;
        Some(Media {
            controls,
            rx,
            last: None,
            last_playing: None,
        })
    }

    pub fn poll(&mut self) -> Vec<Ev> {
        let mut out = Vec::new();
        while let Ok(e) = self.rx.try_recv() {
            out.push(match e {
                MediaControlEvent::Toggle => Ev::Toggle,
                MediaControlEvent::Play => Ev::Play,
                MediaControlEvent::Pause | MediaControlEvent::Stop => Ev::Pause,
                MediaControlEvent::Next => Ev::Next,
                MediaControlEvent::Previous => Ev::Prev,
                MediaControlEvent::SetPosition(MediaPosition(d)) => Ev::Seek(d.as_secs_f64()),
                _ => continue,
            });
        }
        out
    }

    /// Yalnız dəyişəndə OS-a göndərir.
    pub fn update(&mut self, info: Option<(String, String, String, f64)>, playing: bool, pos: f64) {
        if let Some((title, artist, album, secs)) = &info {
            let key = (title.clone(), artist.clone(), album.clone());
            if self.last.as_ref() != Some(&key) {
                let _ = self.controls.set_metadata(MediaMetadata {
                    title: Some(title),
                    artist: Some(artist).filter(|a| !a.is_empty()).map(|s| s.as_str()),
                    album: Some(album).filter(|a| !a.is_empty()).map(|s| s.as_str()),
                    duration: Some(Duration::from_secs_f64(*secs)),
                    cover_url: None,
                });
                self.last = Some(key);
                self.last_playing = None;
            }
        }
        if self.last_playing != Some(playing) {
            let progress = Some(MediaPosition(Duration::from_secs_f64(pos)));
            let _ = self.controls.set_playback(if info.is_none() {
                MediaPlayback::Stopped
            } else if playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            });
            self.last_playing = Some(playing);
        }
    }
}
