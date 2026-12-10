//! Saxlanılan məlumat: ayarlar, pleylistlər, sevimlilər, növbə. Hamısı bir JSON faylında.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Lang {
    #[default]
    Az,
    En,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Playlist {
    pub name: String,
    /// Musiqi qovluğuna nisbətən yollar (qovluq köçürülsə də işləsin deyə).
    pub tracks: Vec<String>,
}

/// YouTube pleylistindən bir mahnı (yükləmədən dinləmək üçün).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct OnlineEntry {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub secs: f64,
}

/// İnternet radiosu stansiyası.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Radio {
    pub name: String,
    pub url: String,
}

/// Son dinlənilən onlayn pleylist (açılanda bərpa olunur).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct OnlineList {
    pub url: String,
    pub title: String,
    pub entries: Vec<OnlineEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Saved {
    pub music_dir: PathBuf,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub lang: Lang,
    pub eq_on: bool,
    pub eq_gains: [f32; crate::eq::BANDS],
    pub eq_preset: String,
    pub favorites: BTreeSet<String>,
    pub playlists: Vec<Playlist>,
    /// Son növbə (nisbi yollar), cari indeks və mövqe — açılanda bərpa olunur.
    pub queue: Vec<String>,
    pub queue_pos: usize,
    pub position: f64,
    pub show_queue: bool,
    /// Pəncərəni bağlayanda tray-ə düş (Windows/macOS)
    pub close_to_tray: bool,
    /// Son onlayn (YouTube) pleylist
    pub online: Option<OnlineList>,
    /// Qlobal qısayollar: hərəkət → "Ctrl+M, L" kimi yazı ("" = söndürülüb, yoxdursa defolt)
    pub hotkeys: BTreeMap<String, String>,
    pub hotkeys_on: bool,
    /// Səs normallaşdırma (mahnılar arasında eyni səs səviyyəsi)
    pub normalize: bool,
    /// Fasiləsiz keçid (növbəti mahnı əvvəlcədən hazırlanır)
    pub gapless: bool,
    /// Neçə dəfə dinlənilib (ağıllı siyahılar üçün)
    pub plays: BTreeMap<String, u32>,
    /// Uzun fayllarda (podkast, audiokitab) qaldığın yer
    pub resume: BTreeMap<String, f64>,
    /// Səs çıxışı (None = sistemin defoltu)
    pub output_device: Option<String>,
    pub radios: Vec<Radio>,
    /// "İndi oxunur" ekranında sözləri göstər
    pub show_lyrics: bool,
    /// Telefondan idarə (yerli şəbəkə)
    pub remote_on: bool,
    /// Cütləşmə kodu (6 rəqəm)
    pub remote_pin: String,
    /// Cütləşmiş telefonların açarları
    pub remote_tokens: Vec<String>,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            music_dir: default_music_dir(),
            volume: 0.8,
            muted: false,
            shuffle: false,
            repeat: Repeat::Off,
            lang: if sys_lang_is_az() { Lang::Az } else { Lang::En },
            eq_on: false,
            eq_gains: [0.0; crate::eq::BANDS],
            eq_preset: "flat".into(),
            favorites: BTreeSet::new(),
            playlists: Vec::new(),
            queue: Vec::new(),
            queue_pos: 0,
            position: 0.0,
            show_queue: true,
            close_to_tray: true,
            online: None,
            hotkeys: BTreeMap::new(),
            hotkeys_on: true,
            normalize: true,
            gapless: true,
            plays: BTreeMap::new(),
            resume: BTreeMap::new(),
            output_device: None,
            radios: vec![
                Radio {
                    name: "Radio Paradise".into(),
                    url: "https://stream.radioparadise.com/aac-128".into(),
                },
                Radio {
                    name: "SomaFM Groove Salad".into(),
                    url: "https://ice1.somafm.com/groovesalad-128-mp3".into(),
                },
            ],
            show_lyrics: true,
            remote_on: false,
            remote_pin: String::new(),
            remote_tokens: Vec::new(),
        }
    }
}

fn sys_lang_is_az() -> bool {
    ["LANG", "LC_ALL", "LANGUAGE"].iter().any(|k| {
        std::env::var(k)
            .map(|v| v.starts_with("az"))
            .unwrap_or(false)
    })
}

pub fn default_music_dir() -> PathBuf {
    let base = directories::UserDirs::new()
        .and_then(|u| u.audio_dir().map(Path::to_path_buf))
        .or_else(|| directories::UserDirs::new().map(|u| u.home_dir().join("Music")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Lite Music")
}

pub fn data_dir() -> PathBuf {
    let d = directories::ProjectDirs::from("az", "CoreStudio", "Lite Music")
        .map(|p| p.data_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("lite-music"));
    let _ = std::fs::create_dir_all(&d);
    d
}

fn file() -> PathBuf {
    data_dir().join("state.json")
}

impl Saved {
    pub fn load() -> Saved {
        let s: Saved = std::fs::read(file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let _ = std::fs::create_dir_all(&s.music_dir);
        s
    }

    /// Atomik yazma: yarımçıq fayl qalmasın.
    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let tmp = file().with_extension("tmp");
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(&tmp, file());
            }
        }
    }
}
