//! Musiqi qovluğunun skanı. Teqlər (ad, ifaçı, albom, müddət) lofty ilə oxunur və keşlənir:
//! növbəti açılışda yalnız yeni və ya dəyişmiş fayllar yenidən oxunur.

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::prelude::{Accessor, ItemKey};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const EXTS: &[&str] = &[
    "mp3", "m4a", "mp4", "aac", "flac", "ogg", "oga", "wav", "alac",
];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Track {
    /// Musiqi qovluğuna nisbətən yol, "/" ilə (bütün OS-larda eyni) — həm də unikal açar.
    pub rel: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_no: u32,
    pub secs: f64,
    pub mtime: u64,
    pub size: u64,
    pub has_art: bool,
    /// Kitabxanaya ilk düşdüyü vaxt (unix san.) — "Son əlavə olunanlar" üçün.
    #[serde(default)]
    pub added: u64,
    /// Səs normallaşdırma: dB (ReplayGain teqi və ya hesablanmış); None = hələ bilinmir.
    #[serde(default)]
    pub gain: Option<f32>,
}

impl Track {
    /// Axtarış: ad, ifaçı və ya albom (kiçik hərflə gələn sorğu). Ayrıca surət saxlanmır.
    pub fn matches(&self, q: &str) -> bool {
        q.is_empty()
            || contains_ci(&self.title, q)
            || contains_ci(&self.artist, q)
            || contains_ci(&self.album, q)
    }

    pub fn path(&self, root: &Path) -> PathBuf {
        // Onlayn mahnı: faylı yoxdur, "yt:ID" şəkil yükləyicisinə miniatür üçün ötürülür
        if crate::stream::is_online(&self.rel) {
            return PathBuf::from(&self.rel);
        }
        root.join(self.rel.replace('/', std::path::MAIN_SEPARATOR_STR))
    }
    /// Qovluq (nisbi); kökdəki fayllar üçün "".
    pub fn folder(&self) -> &str {
        self.rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
    }
    /// Albomu olmayan mahnılar bir "Naməlum albom"da toplanır (siyahının sonunda).
    pub fn album_key(&self) -> String {
        if self.album.is_empty() {
            UNKNOWN.to_string()
        } else {
            self.album.to_lowercase()
        }
    }
    /// İfaçı açarı; naməlum ifaçı siyahının sonunda.
    pub fn artist_key(&self) -> String {
        if self.artist.is_empty() {
            UNKNOWN.to_string()
        } else {
            self.artist.to_lowercase()
        }
    }
}

/// `q` artıq kiçik hərflədir; ASCII üçün ayırmasız, qalanı üçün to_lowercase.
fn contains_ci(hay: &str, q: &str) -> bool {
    if hay.is_ascii() && q.is_ascii() {
        let (h, n) = (hay.as_bytes(), q.as_bytes());
        return n.len() <= h.len()
            && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n));
    }
    hay.to_lowercase().contains(q)
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Sıralamada ən sonda gəlsin deyə.
pub const UNKNOWN: &str = "\u{10FFFF}";

#[derive(Default)]
pub struct Scan {
    pub tracks: Vec<Track>,
    pub changed: bool,
}

fn cache_file() -> PathBuf {
    crate::state::data_dir().join("library.json")
}

pub fn load_cache(root: &Path) -> Vec<Track> {
    #[derive(Deserialize)]
    struct C {
        root: PathBuf,
        tracks: Vec<Track>,
    }
    let Ok(b) = std::fs::read(cache_file()) else {
        return vec![];
    };
    let Ok(c) = serde_json::from_slice::<C>(&b) else {
        return vec![];
    };
    if c.root != root {
        return vec![];
    }
    let mut t = c.tracks;
    t.iter_mut().for_each(finish);
    sort(&mut t);
    t
}

pub fn save_cache(root: &Path, tracks: &[Track]) {
    #[derive(Serialize)]
    struct C<'a> {
        root: &'a Path,
        tracks: &'a [Track],
    }
    if let Ok(b) = serde_json::to_vec(&C { root, tracks }) {
        let tmp = cache_file().with_extension("tmp");
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(tmp, cache_file());
        }
    }
}

pub fn is_audio(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Qovluğu gəzir; keşdəki eyni mtime+ölçülü faylları yenidən oxumur.
pub fn scan(root: &Path, old: &[Track]) -> Scan {
    let prev: HashMap<&str, &Track> = old.iter().map(|t| (t.rel.as_str(), t)).collect();
    let mut out = Vec::with_capacity(old.len());
    let mut changed = false;
    for e in walkdir::WalkDir::new(root)
        .follow_links(true)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !e.file_type().is_file() || !is_audio(e.path()) {
            continue;
        }
        let Ok(rel) = e.path().strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let meta = e.metadata().ok();
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Some(t) = prev.get(rel.as_str()) {
            if t.mtime == mtime && t.size == size {
                out.push((*t).clone());
                continue;
            }
        }
        changed = true;
        let mut t = read_track(e.path(), rel, mtime, size);
        // Teqi dəyişmiş fayl: "əlavə olunma" vaxtı və səs səviyyəsi qalır
        if let Some(p) = prev.get(t.rel.as_str()) {
            t.added = p.added;
            t.gain = t.gain.or(p.gain);
        }
        out.push(t);
    }
    if out.len() != old.len() {
        changed = true;
    }
    out.iter_mut().for_each(finish);
    sort(&mut out);
    Scan {
        tracks: out,
        changed,
    }
}

fn sort(t: &mut [Track]) {
    t.sort_by_cached_key(|t| t.title.to_lowercase());
}

fn finish(t: &mut Track) {
    // fayl adlarından gələn ikiqat boşluqları sıx
    if t.title.contains("  ") {
        t.title = t.title.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    // köhnə keşdə "added" yoxdur — faylın vaxtı ilə doldur
    if t.added == 0 {
        t.added = t.mtime;
    }
}

pub fn read_track(path: &Path, rel: String, mtime: u64, size: u64) -> Track {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut t = Track {
        rel,
        title: stem.clone(),
        artist: String::new(),
        album: String::new(),
        track_no: 0,
        secs: 0.0,
        mtime,
        size,
        has_art: false,
        added: now_secs(),
        gain: None,
    };
    if let Ok(f) = lofty::read_from_path(path) {
        t.secs = f.properties().duration().as_secs_f64();
        if let Some(tag) = f.primary_tag().or_else(|| f.first_tag()) {
            if let Some(v) = tag.title().filter(|s| !s.trim().is_empty()) {
                t.title = v.trim().to_string();
            }
            if let Some(v) = tag.artist().filter(|s| !s.trim().is_empty()) {
                t.artist = v.trim().to_string();
            } else if let Some(v) = tag
                .get_string(ItemKey::AlbumArtist)
                .filter(|s| !s.trim().is_empty())
            {
                t.artist = v.trim().to_string();
            }
            if let Some(v) = tag.album().filter(|s| !s.trim().is_empty()) {
                t.album = v.trim().to_string();
            }
            t.track_no = tag.track().unwrap_or(0);
            t.has_art = !tag.pictures().is_empty();
        }
    }
    // Teqi olmayan "İfaçı - Ad.mp3" adlarından ifaçını ayır
    if t.artist.is_empty() && t.title == stem {
        if let Some((a, b)) = stem.split_once(" - ") {
            t.artist = a.trim().to_string();
            t.title = b.trim().to_string();
        }
    }
    t
}

/// Albom şəkli: əvvəl fayldakı şəkil, yoxdursa qovluqdakı cover.jpg / folder.jpg.
pub fn read_art(path: &Path) -> Option<Vec<u8>> {
    if let Ok(f) = lofty::read_from_path(path) {
        for tag in f.tags() {
            if let Some(p) = tag.pictures().first() {
                return Some(p.data().to_vec());
            }
        }
    }
    let dir = path.parent()?;
    for n in [
        "cover.jpg",
        "cover.png",
        "folder.jpg",
        "folder.png",
        "Cover.jpg",
        "Folder.jpg",
        "front.jpg",
    ] {
        if let Ok(b) = std::fs::read(dir.join(n)) {
            return Some(b);
        }
    }
    None
}
