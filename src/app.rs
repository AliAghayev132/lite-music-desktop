//! Proqramın vəziyyəti və məntiqi: kitabxana, növbə, oynatma, taymer, şəkil keşi, saxlama.
//! Çəkmə (UI) hissəsi ui.rs-dədir.

use crate::library::{self, Scan, Track};
use crate::player::Engine;
use crate::hotkeys::{Action, Hotkeys};
use crate::state::{OnlineList, Playlist, Repeat, Saved};
use crate::stream::HttpStream;
use crate::youtube::Downloader;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
pub enum View {
    Songs,
    Albums,
    Album(String),
    Artists,
    Artist(String),
    Folders,
    Folder(String),
    Favorites,
    Playlist(usize),
    NowPlaying,
    /// Son onlayn (YouTube) pleylist və radio
    Online,
    /// Ağıllı siyahılar: 0 = ən çox dinlənən, 1 = son əlavə olunan, 2 = heç dinlənməyən
    Smart(u8),
}

#[derive(Clone, PartialEq)]
pub enum Modal {
    Eq,
    Timer,
    YouTube,
    Settings,
    NewPlaylist { name: String, add: Vec<String> },
    Rename { idx: usize, name: String },
    DeletePlaylist(usize),
    EditTags(TagEdit),
}

/// Mahnı məlumatlarının redaktəsi (ad, ifaçı, albom, nömrə, şəkil).
#[derive(Clone, PartialEq)]
pub struct TagEdit {
    pub rel: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_no: String,
    /// Yeni seçilmiş şəkil faylı
    pub new_cover: Option<PathBuf>,
    pub remove_cover: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Sleep {
    At(Instant),
    EndOfSong,
}

pub struct App {
    pub s: Saved,
    pub tracks: Vec<Track>,
    pub by_rel: HashMap<String, usize>,
    scan_rx: Option<Receiver<Scan>>,
    pub scanning: bool,
    last_scan: Instant,

    pub engine: Engine,
    /// Hazırda yüklənmiş mahnı (nisbi yol).
    pub current: Option<String>,
    /// Qarışdırmadan əvvəlki sıra — qarışdırma söndürüləndə bərpa olunur.
    orig_queue: Option<Vec<String>>,
    pub error: Option<String>,

    pub view: View,
    pub back: Vec<View>,
    pub search: String,
    pub modal: Option<Modal>,
    pub sleep: Option<Sleep>,
    pub toast: Option<(String, Instant)>,

    pub art: Art,
    pub dl: Downloader,
    pub yt_url: String,
    pub yt_playlist: bool,

    dirty: Option<Instant>,
    last_pos_save: Instant,
    pub media: Option<crate::media::Media>,
    /// Albom/ifaçı/qovluq qrupları — kitabxana dəyişəndə yenidən hesablanır.
    pub groups: Option<std::rc::Rc<crate::ui::Groups>>,
    pub tray: Option<crate::tray::Tray>,
    show_req: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub quitting: bool,
    pub hidden: bool,
    /// Gizlətmə gözləyir: əvvəl şəkillər buraxılır, bir kadr sonra pəncərə gizlənir.
    hide_in: u8,
    /// Gizləndikdən sonra yaddaşı OS-a qaytarma vaxtı.
    trim_at: Option<Instant>,

    /// Onlayn mahnılar: "yt:ID" → Track (kitabxanada yoxdur, yalnız növbədə/siyahıda)
    pub online: HashMap<String, Track>,
    /// Hazırlanan onlayn mahnı (link alınır, ilk hissə endirilir)
    stream_job: Option<StreamJob>,
    /// Alınmış səs linkləri (bir neçə saat etibarlıdır) — növbəti mahnı əvvəlcədən hazırlanır
    url_cache: HashMap<String, (String, Instant)>,
    url_tx: Sender<(String, Result<String, String>)>,
    url_rx: Receiver<(String, Result<String, String>)>,
    url_pending: HashSet<String>,
    /// Onlayn siyahıda mausun üstündə olduğu mahnı (linki qabaqcadan almaq üçün)
    hover: Option<(String, Instant, bool)>,
    /// "Sil" düyməsinə ilk basış (təsdiq üçün 3 s)
    pub online_confirm: Option<Instant>,
    /// Yeni siyahı gələndə siyahı yuxarıdan göstərilsin
    pub online_scroll_top: bool,
    /// Açılışda bərpa olunan onlayn mahnı: şəbəkəyə yalnız "Oynat" basılanda gedilir
    lazy: Option<(String, f64)>,
    /// Onlayn pleylist yüklənərkən vəziyyət mətni
    pub online_busy: Option<String>,
    online_rx: Option<Receiver<OnlineMsg>>,

    /// Musiqi qovluğunu izləyən OS xidməti (dəyişiklik olanda yenidən skan)
    watcher: Option<notify::RecommendedWatcher>,
    /// Son fayl dəyişikliyi (bir neçə dəyişiklik bir skanda birləşsin)
    fs_changed: Arc<Mutex<Option<Instant>>>,
    /// Səs normallaşdırma ölçmələri (arxa axında, bir-bir)
    gain_tx: Sender<(String, PathBuf)>,
    gain_rx: Receiver<(String, Option<f32>)>,
    gain_pending: HashSet<String>,
    lib_dirty: bool,
    /// Fasiləsiz keçid üçün əvvəlcədən yüklənmiş mahnı (növbədəki yeri, rel)
    preload: Option<(usize, String)>,
    /// Radioya qoşulma
    radio_job: Option<(String, Receiver<Result<(crate::stream::RadioStream, Option<&'static str>), String>>)>,
    /// Cari mahnının sözləri (açar: rel)
    lyrics: Option<(String, Option<Arc<crate::lyrics::Lyrics>>)>,
    /// Səs çıxışları siyahısı (Ayarlarda göstərilir)
    pub devices: Vec<String>,
    /// Onlayn bölməsində: 0 = YouTube, 1 = Radio
    pub online_tab: u8,
    /// Yeni radio formu (ad, link)
    pub radio_form: (String, String),
    /// Telefondan idarə serveri (Ayarlarda açılır)
    pub remote: Option<crate::remote::Remote>,
    pub remote_err: Option<String>,
    /// Windows tapşırıq panelindəki əvvəlki/oynat/növbəti düymələri
    taskbar: Option<crate::taskbar::Taskbar>,
    pub hotkeys: Option<Hotkeys>,
    /// Mini pleyer açıqdır
    pub mini: bool,
    /// Mini pleyerdə növbə siyahısı göstərilir
    pub mini_list: bool,
    /// Mini pleyer fokus alıb (fokus itəndə bağlanır)
    pub mini_focused: bool,
    pub mini_opened: Option<Instant>,
    /// Ayarlarda yeni qısayol yazılır: (hərəkət, yazılmış addımlar, son düymənin vaxtı)
    pub capture: Option<(Action, Vec<crate::hotkeys::Step>, Instant)>,
}

/// Windows: pəncərənin tapşırıq paneli önizləməsinə düymələr.
#[cfg(windows)]
fn make_taskbar(cc: &eframe::CreationContext<'_>) -> Option<crate::taskbar::Taskbar> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => crate::taskbar::Taskbar::new(h.hwnd.get(), &cc.egui_ctx),
        _ => None,
    }
}

#[cfg(not(windows))]
fn make_taskbar(_: &eframe::CreationContext<'_>) -> Option<crate::taskbar::Taskbar> {
    None
}

struct StreamJob {
    rel: String,
    start: f64,
    play: bool,
    rx: Receiver<Result<HttpStream, String>>,
}

enum OnlineMsg {
    Status(String),
    Done(Result<OnlineList, String>, bool),
}

/// Səs linkinin etibarlılıq müddəti (YouTube ~6 saat verir).
const URL_TTL: Duration = Duration::from_secs(4 * 3600);

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let ctx = cc.egui_ctx.clone();
        egui_extras::install_image_loaders(&ctx);
        ctx.set_fonts(crate::fonts::definitions());
        crate::theme::apply(&ctx);

        let s = Saved::load();
        crate::i18n::set(s.lang);
        let eq = crate::eq::EqShared::new(s.eq_on, s.eq_gains);
        let engine = Engine::new(eq, if s.muted { 0.0 } else { s.volume });
        let tracks = library::load_cache(&s.music_dir);
        let c2 = ctx.clone();
        let (url_tx, url_rx) = channel();
        // Səs səviyyəsi ölçən tək işçi axın
        let (gain_tx, grx) = channel::<(String, PathBuf)>();
        let (gtx, gain_rx) = channel();
        let gctx = ctx.clone();
        std::thread::spawn(move || {
            while let Ok((rel, path)) = grx.recv() {
                let g = crate::loudness::gain_for(&path);
                if gtx.send((rel, g)).is_err() {
                    break;
                }
                gctx.request_repaint();
            }
        });
        let mut app = App {
            by_rel: HashMap::new(),
            tracks,
            scan_rx: None,
            scanning: false,
            last_scan: Instant::now(),
            engine,
            current: None,
            orig_queue: None,
            error: None,
            view: View::Songs,
            back: Vec::new(),
            search: String::new(),
            modal: None,
            sleep: None,
            toast: None,
            art: Art::new(ctx.clone()),
            dl: Downloader::new(move || c2.request_repaint()),
            yt_url: String::new(),
            yt_playlist: false,
            dirty: None,
            last_pos_save: Instant::now(),
            media: crate::media::Media::new(cc),
            groups: None,
            tray: crate::tray::Tray::new(&ctx),
            show_req: crate::instance::listen(ctx.clone()),
            quitting: false,
            hidden: false,
            hide_in: 0,
            trim_at: None,
            online: HashMap::new(),
            stream_job: None,
            url_cache: HashMap::new(),
            url_tx,
            url_rx,
            url_pending: HashSet::new(),
            hover: None,
            online_confirm: None,
            online_scroll_top: false,
            lazy: None,
            online_busy: None,
            online_rx: None,
            gain_tx,
            gain_rx,
            gain_pending: HashSet::new(),
            lib_dirty: false,
            preload: None,
            radio_job: None,
            lyrics: None,
            devices: Vec::new(),
            online_tab: 0,
            radio_form: (String::new(), String::new()),
            watcher: None,
            fs_changed: Arc::new(Mutex::new(None)),
            taskbar: make_taskbar(cc),
            remote: None,
            remote_err: None,
            hotkeys: Hotkeys::new(&ctx),
            mini: false,
            mini_list: false,
            mini_focused: false,
            mini_opened: None,
            capture: None,
            s,
        };
        app.reindex();
        app.engine.set_device(app.s.output_device.clone());
        app.rebuild_online();
        app.apply_hotkeys();
        app.watch_dir();
        if app.s.remote_on {
            app.set_remote(true);
        }
        app.rescan();
        // Son mahnını bərpa et (pauzada, qaldığı yerdən)
        if let Some(rel) = app.s.queue.get(app.s.queue_pos).cloned() {
            let pos = app.s.position;
            if crate::stream::is_online(&rel) {
                // Onlayn: açılışda şəbəkəyə getmə, yalnız göstər
                if app.online.contains_key(&rel) {
                    app.current = Some(rel.clone());
                    app.lazy = Some((rel, pos));
                }
            } else if app.by_rel.contains_key(&rel) {
                app.load(&rel, pos, false);
            }
        }
        app
    }

    fn reindex(&mut self) {
        self.by_rel = self
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.rel.clone(), i))
            .collect();
        self.groups = None;
    }

    pub fn track(&self, rel: &str) -> Option<&Track> {
        self.by_rel
            .get(rel)
            .map(|&i| &self.tracks[i])
            .or_else(|| self.online.get(rel))
    }

    // ------------------------------------------------------------ kitabxana

    pub fn rescan(&mut self) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        self.last_scan = Instant::now();
        let root = self.s.music_dir.clone();
        let old = self.tracks.clone();
        let (tx, rx) = channel();
        self.scan_rx = Some(rx);
        let ctx = self.art.ctx.clone();
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&root);
            let sc = library::scan(&root, &old);
            if sc.changed {
                library::save_cache(&root, &sc.tracks);
            }
            let _ = tx.send(sc);
            ctx.request_repaint();
        });
    }

    fn poll_scan(&mut self) {
        if let Some(rx) = &self.scan_rx {
            if let Ok(sc) = rx.try_recv() {
                self.scanning = false;
                self.scan_rx = None;
                if sc.changed {
                    self.tracks = sc.tracks;
                    self.reindex();
                    // İlk açılışda keş yox idisə — son mahnını indi bərpa et
                    if self.current.is_none() {
                        if let Some(rel) = self.s.queue.get(self.s.queue_pos).cloned() {
                            if self.by_rel.contains_key(&rel) {
                                let pos = self.s.position;
                                self.load(&rel, pos, false);
                            }
                        }
                    }
                    // Silinmiş faylları növbədən çıxar
                    let cur = self.current.clone();
                    let before = self.s.queue.len();
                    let keep: Vec<String> = self
                        .s
                        .queue
                        .iter()
                        .filter(|r| {
                            self.by_rel.contains_key(*r)
                                || crate::stream::is_online(r)
                                || Some(*r) == cur.as_ref()
                        })
                        .cloned()
                        .collect();
                    if keep.len() != before {
                        self.s.queue = keep;
                        self.s.queue_pos = cur
                            .and_then(|c| self.s.queue.iter().position(|r| *r == c))
                            .unwrap_or(0);
                        self.mark_dirty();
                    }
                }
            }
        }
    }

    pub fn set_music_dir(&mut self, dir: PathBuf) {
        self.engine.stop();
        self.current = None;
        self.s.music_dir = dir;
        self.s.queue.clear();
        self.s.queue_pos = 0;
        self.tracks = library::load_cache(&self.s.music_dir);
        self.reindex();
        self.art.clear();
        self.mark_dirty();
        self.watch_dir();
        self.rescan();
    }

    /// Musiqi qovluğunu OS vasitəsilə izlə: əvvəllər hər 45 s bütün qovluq gəzilirdi,
    /// indi yalnız fayl əlavə olunanda / silinəndə / dəyişəndə skan edilir.
    fn watch_dir(&mut self) {
        use notify::{EventKind, RecursiveMode, Watcher};
        self.watcher = None;
        let flag = self.fs_changed.clone();
        let ctx = self.art.ctx.clone();
        let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(ev) = res else { return };
            if matches!(ev.kind, EventKind::Access(_)) {
                return;
            }
            // Yalnız səs faylları və qovluqlar maraqlıdır (şəkil, .lrc və s. yox)
            if !ev.paths.iter().any(|p| library::is_audio(p) || p.extension().is_none()) {
                return;
            }
            *flag.lock().unwrap() = Some(Instant::now());
            ctx.request_repaint_after(Duration::from_millis(1600));
        });
        if let Ok(mut w) = w {
            if w.watch(&self.s.music_dir, RecursiveMode::Recursive).is_ok() {
                self.watcher = Some(w);
            }
        }
    }

    /// Faylları musiqi qovluğuna kopyalayır (sürüşdürüb buraxma və "Musiqi əlavə et").
    pub fn import(&mut self, files: Vec<PathBuf>) {
        let root = self.s.music_dir.clone();
        let mut n = 0;
        for f in files {
            if f.is_dir() {
                // Qovluq atılıbsa, adı ilə birlikdə köçür
                let base = f.file_name().map(PathBuf::from).unwrap_or_default();
                for e in walkdir::WalkDir::new(&f).into_iter().filter_map(Result::ok) {
                    if e.file_type().is_file() && library::is_audio(e.path()) {
                        let rel = e.path().strip_prefix(&f).unwrap_or(e.path());
                        if copy_unique(e.path(), &root.join(&base).join(rel)) {
                            n += 1;
                        }
                    }
                }
            } else if library::is_audio(&f) {
                if f.starts_with(&root) {
                    continue;
                }
                if let Some(name) = f.file_name() {
                    if copy_unique(&f, &root.join(name)) {
                        n += 1;
                    }
                }
            }
        }
        if n > 0 {
            self.notify(format!(
                "{n} {}",
                crate::i18n::t("mahnı əlavə olundu", "songs added")
            ));
            self.rescan();
        } else {
            self.notify(crate::i18n::t("Musiqi faylı tapılmadı", "No music files found").into());
        }
    }

    // ------------------------------------------------------------ oynatma

    fn load(&mut self, rel: &str, start: f64, play: bool) -> bool {
        self.lazy = None;
        self.stream_job = None;
        self.radio_job = None;
        self.preload = None;
        if crate::stream::is_radio(rel) {
            self.start_radio(rel);
            return true;
        }
        if crate::stream::is_online(rel) {
            self.engine.set_gain(1.0);
            self.start_stream(rel, start, play);
            self.started(rel);
            return true;
        }
        // Uzun fayllarda (podkast) qaldığın yerdən davam et
        let start = if start < 0.5 {
            self.s.resume.get(rel).map(|p| (p - 3.0).max(0.0)).unwrap_or(start)
        } else {
            start
        };
        let path = self
            .s
            .music_dir
            .join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        match self.engine.load(&path, start, play) {
            Ok(()) => {
                self.current = Some(rel.to_string());
                self.error = None;
                self.started(rel);
                self.update_media();
                true
            }
            Err(e) => {
                self.current = Some(rel.to_string());
                self.error = Some(e.clone());
                self.notify(format!("{}: {e}", crate::i18n::t("Oxunmadı", "Can't play")));
                false
            }
        }
    }

    /// Siyahını növbəyə qoyub `idx`-dən başlayır.
    pub fn play_list(&mut self, list: Vec<String>, idx: usize) {
        if list.is_empty() {
            return;
        }
        self.orig_queue = None;
        self.s.queue = list;
        self.s.queue_pos = idx.min(self.s.queue.len() - 1);
        if self.s.shuffle {
            self.shuffle_rest(true);
        }
        let rel = self.s.queue[self.s.queue_pos].clone();
        self.load(&rel, 0.0, true);
        self.mark_dirty();
    }

    pub fn shuffle_play(&mut self, list: Vec<String>) {
        if list.is_empty() {
            return;
        }
        self.s.shuffle = true;
        let start = fastrand::usize(..list.len());
        self.play_list(list, start);
    }

    /// Cari mahnıdan sonrakıları qarışdırır (orijinal sıra yadda qalır).
    fn shuffle_rest(&mut self, from_start: bool) {
        self.orig_queue = Some(self.s.queue.clone());
        let pos = self.s.queue_pos;
        if from_start {
            // Seçilən mahnı birinci, qalanları qarışıq
            let cur = self.s.queue.remove(pos);
            fastrand::shuffle(&mut self.s.queue);
            self.s.queue.insert(0, cur);
            self.s.queue_pos = 0;
        } else if pos + 1 < self.s.queue.len() {
            fastrand::shuffle(&mut self.s.queue[pos + 1..]);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        self.s.shuffle = !self.s.shuffle;
        if self.s.shuffle {
            self.shuffle_rest(false);
        } else if let Some(orig) = self.orig_queue.take() {
            let cur = self.current.clone();
            self.s.queue = orig;
            self.s.queue_pos = cur
                .and_then(|c| self.s.queue.iter().position(|r| *r == c))
                .unwrap_or(0);
        }
        self.mark_dirty();
    }

    pub fn cycle_repeat(&mut self) {
        self.s.repeat = match self.s.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.mark_dirty();
    }

    pub fn toggle(&mut self) {
        if let Some((rel, pos)) = self.lazy.take() {
            self.load(&rel, pos, true);
            return;
        }
        if let Some(j) = &mut self.stream_job {
            // Hələ hazırlanır: hazır olanda oynasın / oynamasın
            j.play = !j.play;
            return;
        }
        if self.engine.is_playing() {
            self.engine.pause();
        } else if self.current.is_some() && !self.engine.finished() && self.error.is_none() {
            self.engine.play();
        } else if let Some(rel) = self.s.queue.get(self.s.queue_pos).cloned() {
            self.load(&rel, 0.0, true);
        } else if !self.tracks.is_empty() {
            let all = self.tracks.iter().map(|t| t.rel.clone()).collect();
            self.play_list(all, 0);
        }
        self.update_media();
    }

    pub fn next(&mut self, auto: bool) {
        if self.s.queue.is_empty() {
            return;
        }
        if auto && self.s.repeat == Repeat::One {
            if let Some(rel) = self.current.clone() {
                self.load(&rel, 0.0, true);
            }
            return;
        }
        let mut pos = self.s.queue_pos + 1;
        if pos >= self.s.queue.len() {
            if self.s.repeat == Repeat::Off && auto {
                // Növbə bitdi: dayan, başa qayıt
                self.engine.mark_unloaded();
                self.s.queue_pos = 0;
                let rel = self.s.queue[0].clone();
                self.load(&rel, 0.0, false);
                self.mark_dirty();
                return;
            }
            pos = 0;
        }
        self.s.queue_pos = pos;
        let rel = self.s.queue[pos].clone();
        self.load(&rel, 0.0, true);
        self.mark_dirty();
    }

    pub fn prev(&mut self) {
        // 3 saniyədən çox çalıbsa — mahnının əvvəlinə
        if self.engine.position() > 3.0 || self.s.queue.is_empty() {
            self.engine.seek(0.0);
            return;
        }
        self.s.queue_pos = if self.s.queue_pos == 0 {
            self.s.queue.len() - 1
        } else {
            self.s.queue_pos - 1
        };
        let rel = self.s.queue[self.s.queue_pos].clone();
        self.load(&rel, 0.0, true);
        self.mark_dirty();
    }

    pub fn jump(&mut self, pos: usize) {
        if pos < self.s.queue.len() {
            self.s.queue_pos = pos;
            let rel = self.s.queue[pos].clone();
            self.load(&rel, 0.0, true);
            self.mark_dirty();
        }
    }

    pub fn play_next(&mut self, rels: Vec<String>) {
        if self.s.queue.is_empty() {
            self.play_list(rels, 0);
            return;
        }
        let at = (self.s.queue_pos + 1).min(self.s.queue.len());
        for (i, r) in rels.into_iter().enumerate() {
            self.s.queue.insert(at + i, r);
        }
        self.notify(crate::i18n::t("Növbəti oynanacaq", "Will play next").into());
        self.mark_dirty();
    }

    pub fn enqueue(&mut self, rels: Vec<String>) {
        let was_empty = self.s.queue.is_empty();
        self.s.queue.extend(rels);
        if was_empty && !self.s.queue.is_empty() {
            self.s.queue_pos = 0;
            let rel = self.s.queue[0].clone();
            self.load(&rel, 0.0, false);
        }
        self.notify(crate::i18n::t("Növbəyə əlavə olundu", "Added to queue").into());
        self.mark_dirty();
    }

    pub fn queue_remove(&mut self, i: usize) {
        if i >= self.s.queue.len() {
            return;
        }
        self.s.queue.remove(i);
        if i < self.s.queue_pos {
            self.s.queue_pos -= 1;
        } else if i == self.s.queue_pos {
            if self.s.queue.is_empty() {
                self.engine.stop();
                self.current = None;
                self.s.queue_pos = 0;
            } else {
                self.s.queue_pos = self.s.queue_pos.min(self.s.queue.len() - 1);
                let rel = self.s.queue[self.s.queue_pos].clone();
                let play = self.is_playing();
                self.load(&rel, 0.0, play);
            }
        }
        self.mark_dirty();
    }

    pub fn queue_move(&mut self, i: usize, up: bool) {
        let j = if up { i.wrapping_sub(1) } else { i + 1 };
        if i >= self.s.queue.len() || j >= self.s.queue.len() {
            return;
        }
        self.s.queue.swap(i, j);
        if self.s.queue_pos == i {
            self.s.queue_pos = j;
        } else if self.s.queue_pos == j {
            self.s.queue_pos = i;
        }
        self.mark_dirty();
    }

    pub fn duration(&self) -> f64 {
        self.current
            .as_deref()
            .and_then(|r| self.track(r))
            .map(|t| t.secs)
            .unwrap_or(0.0)
    }

    pub fn set_volume(&mut self, v: f32) {
        self.s.volume = v.clamp(0.0, 1.0);
        self.s.muted = false;
        self.engine.set_volume(self.s.volume);
        self.mark_dirty();
    }

    pub fn toggle_mute(&mut self) {
        self.s.muted = !self.s.muted;
        self.engine
            .set_volume(if self.s.muted { 0.0 } else { self.s.volume });
        self.mark_dirty();
    }

    pub fn apply_eq(&mut self) {
        self.engine.eq.set(self.s.eq_on, &self.s.eq_gains);
        self.mark_dirty();
    }

    // ------------------------------------------------------------ sevimlilər / pleylistlər

    pub fn is_fav(&self, rel: &str) -> bool {
        self.s.favorites.contains(rel)
    }

    pub fn toggle_fav(&mut self, rel: &str) {
        if !self.s.favorites.remove(rel) {
            self.s.favorites.insert(rel.to_string());
        }
        self.mark_dirty();
    }

    pub fn create_playlist(&mut self, name: &str, add: Vec<String>) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        if self
            .s
            .playlists
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(name))
        {
            self.notify(
                crate::i18n::t("Bu adla pleylist var", "A playlist with this name exists").into(),
            );
            return false;
        }
        self.s.playlists.push(Playlist {
            name: name.to_string(),
            tracks: add,
        });
        self.mark_dirty();
        true
    }

    pub fn add_to_playlist(&mut self, idx: usize, rels: Vec<String>) {
        let Some(p) = self.s.playlists.get_mut(idx) else {
            return;
        };
        let mut added = 0;
        for r in rels {
            if !p.tracks.contains(&r) {
                p.tracks.push(r);
                added += 1;
            }
        }
        let name = p.name.clone();
        self.notify(if added == 0 {
            crate::i18n::t("Artıq pleylistdədir", "Already in the playlist").into()
        } else {
            format!("{} → {name}", crate::i18n::t("Əlavə olundu", "Added"))
        });
        self.mark_dirty();
    }

    // ------------------------------------------------------------ məlumat redaktəsi

    pub fn begin_edit(&mut self, rel: &str) {
        let Some(t) = self.track(rel) else { return };
        self.modal = Some(Modal::EditTags(TagEdit {
            rel: rel.to_string(),
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            track_no: if t.track_no > 0 { t.track_no.to_string() } else { String::new() },
            new_cover: None,
            remove_cover: false,
        }));
    }

    /// Teqləri fayla yazır. Çalınan mahnıdırsa qısa dayandırıb eyni yerdən davam edir.
    pub fn save_tags(&mut self, e: &TagEdit) -> Result<(), String> {
        use lofty::config::WriteOptions;
        use lofty::file::TaggedFileExt;
        use lofty::picture::{MimeType, Picture, PictureType};
        use lofty::prelude::{Accessor, TagExt};
        use lofty::tag::Tag;

        let path = self.s.music_dir.join(e.rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        let is_cur = self.current.as_deref() == Some(e.rel.as_str());
        let (pos, was_playing) = (self.engine.position(), self.engine.is_playing());
        if is_cur {
            // Dekoder faylı oxuyarkən yazmayaq
            self.engine.stop();
        }
        let cover = match &e.new_cover {
            Some(p) => {
                let b = std::fs::read(p).map_err(|x| x.to_string())?;
                Some(crate::youtube::square_cover(&b).ok_or_else(|| crate::i18n::t("Şəkil oxunmadı", "Couldn't read the image").to_string())?)
            }
            None => None,
        };
        let res = (|| -> Result<(), String> {
            let mut f = lofty::read_from_path(&path).map_err(|x| x.to_string())?;
            if f.primary_tag().is_none() {
                let tt = f.primary_tag_type();
                f.insert_tag(Tag::new(tt));
            }
            let tag = f.primary_tag_mut().unwrap();
            let v = e.title.trim();
            if v.is_empty() { tag.remove_title() } else { tag.set_title(v.to_string()) }
            let v = e.artist.trim();
            if v.is_empty() { tag.remove_artist() } else { tag.set_artist(v.to_string()) }
            let v = e.album.trim();
            if v.is_empty() { tag.remove_album() } else { tag.set_album(v.to_string()) }
            match e.track_no.trim().parse::<u32>() {
                Ok(n) if n > 0 => tag.set_track(n),
                _ => tag.remove_track(),
            }
            if e.remove_cover || cover.is_some() {
                while !tag.pictures().is_empty() {
                    tag.remove_picture(0);
                }
            }
            if let Some(jpg) = cover.clone() {
                tag.push_picture(Picture::unchecked(jpg).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build());
            }
            tag.save_to_path(&path, WriteOptions::default()).map_err(|x| x.to_string())
        })();

        // Kitabxanada yenilə (fayl adı dəyişmir — pleylist və sevimlilər qorunur)
        if let Some(&i) = self.by_rel.get(&e.rel) {
            let meta = std::fs::metadata(&path).ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let mut t = library::read_track(&path, e.rel.clone(), mtime, size);
            t.added = self.tracks[i].added;
            t.gain = self.tracks[i].gain;
            self.tracks[i] = t;
            self.reindex();
            library::save_cache(&self.s.music_dir, &self.tracks);
            self.art.clear();
        }
        if is_cur {
            let rel = e.rel.clone();
            self.load(&rel, pos, was_playing);
        }
        res
    }

    // ------------------------------------------------------------ onlayn (YouTube) dinləmə

    /// Saxlanılmış onlayn pleylistdən mahnı xəritəsini qurur.
    fn rebuild_online(&mut self) {
        self.online.clear();
        self.add_radio_tracks();
        if let Some(l) = &self.s.online {
            for e in &l.entries {
                let rel = format!("yt:{}", e.id);
                self.online.insert(
                    rel.clone(),
                    Track {
                        rel,
                        title: e.title.clone(),
                        artist: e.artist.clone(),
                        album: String::new(),
                        track_no: 0,
                        secs: e.secs,
                        mtime: 0,
                        size: 0,
                        has_art: true,
                        added: 0,
                        gain: None,
                    },
                );
            }
        }
    }

    fn add_radio_tracks(&mut self) {
        for r in self.s.radios.clone() {
            let rel = format!("radio:{}", r.url);
            self.online.insert(
                rel.clone(),
                Track {
                    rel,
                    title: r.name.clone(),
                    artist: crate::i18n::t("İnternet radiosu", "Internet radio").into(),
                    album: String::new(),
                    track_no: 0,
                    secs: 0.0,
                    mtime: 0,
                    size: 0,
                    has_art: false,
                    added: 0,
                    gain: None,
                },
            );
        }
    }

    /// Onlayn siyahını sil: siyahı, növbədəki onlayn mahnılar və (çalırsa) cari onlayn mahnı.
    pub fn clear_online(&mut self) {
        self.s.online = None;
        self.online_confirm = None;
        self.prune_online_queue(&HashSet::new(), false);
        self.rebuild_online();
        self.mark_dirty();
        self.notify(crate::i18n::t("Onlayn siyahı silindi", "Online list removed").into());
    }

    /// Növbədən `keep`-də olmayan YouTube mahnılarını çıxar. `keep_current` = cari mahnı
    /// çalırsa saxla (siyahı yenilənəndə musiqi kəsilməsin).
    fn prune_online_queue(&mut self, keep: &HashSet<String>, keep_current: bool) {
        let cur = self.current.clone();
        let cur_online = cur.as_deref().map(crate::stream::is_online).unwrap_or(false);
        let drop_cur = cur_online && !keep_current && !cur.as_ref().map(|c| keep.contains(c)).unwrap_or(false);
        self.s.queue.retain(|r| {
            !crate::stream::is_online(r) || keep.contains(r) || (!drop_cur && Some(r) == cur.as_ref())
        });
        if drop_cur {
            self.stream_job = None;
            self.engine.stop();
            self.current = None;
            self.s.queue_pos = 0;
            self.update_media();
        } else {
            self.s.queue_pos = cur
                .and_then(|c| self.s.queue.iter().position(|r| *r == c))
                .unwrap_or(0);
        }
        self.online_scroll_top = true;
    }

    /// Onlayn pleylistin mahnıları sırası ilə.
    pub fn online_rels(&self) -> Vec<String> {
        self.s
            .online
            .as_ref()
            .map(|l| l.entries.iter().map(|e| format!("yt:{}", e.id)).collect())
            .unwrap_or_default()
    }

    /// YouTube pleylist (və ya video) linkini açır; `play` = hazır olanda dərhal oynat.
    pub fn open_online(&mut self, url: &str, play: bool) {
        if self.online_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.online_rx = Some(rx);
        self.online_busy = Some(crate::i18n::t("Hazırlanır…", "Preparing…").into());
        let url = url.to_string();
        let ctx = self.art.ctx.clone();
        std::thread::spawn(move || {
            let c = ctx.clone();
            let t2 = tx.clone();
            let res = crate::stream::list(&url, &move |m| {
                let _ = t2.send(OnlineMsg::Status(m.to_string()));
                c.request_repaint();
            });
            let _ = tx.send(OnlineMsg::Done(res, play));
            ctx.request_repaint();
        });
    }

    fn poll_online(&mut self) {
        let Some(rx) = &self.online_rx else { return };
        let msgs: Vec<OnlineMsg> = rx.try_iter().collect();
        for m in msgs {
            match m {
                OnlineMsg::Status(s) => self.online_busy = Some(s),
                OnlineMsg::Done(res, play) => {
                    self.online_rx = None;
                    self.online_busy = None;
                    match res {
                        Ok(list) => {
                            let n = list.entries.len();
                            // Yeni link köhnə siyahını əvəz edir: köhnə siyahının mahnıları
                            // növbədən də çıxır (çalan mahnı yalnız yeniləmədə saxlanır)
                            let keep: HashSet<String> =
                                list.entries.iter().map(|e| format!("yt:{}", e.id)).collect();
                            self.s.online = Some(list);
                            self.prune_online_queue(&keep, !play);
                            self.rebuild_online();
                            self.mark_dirty();
                            self.search.clear();
                            self.go(View::Online);
                            if play {
                                let rels = self.online_rels();
                                self.play_list(rels, 0);
                            } else {
                                // "Oynat" basılanda ilk mahnı gözlətməsin
                                let ids = self
                                    .online_rels()
                                    .iter()
                                    .take(2)
                                    .filter_map(|r| crate::stream::video_id(r).map(String::from))
                                    .collect();
                                self.prefetch_ids(ids);
                            }
                            self.notify(format!("{n} {}", crate::i18n::t("mahnı — onlayn", "songs — online")));
                        }
                        Err(e) => self.notify(format!("{}: {e}", crate::i18n::t("Açılmadı", "Couldn't open"))),
                    }
                }
            }
        }
    }

    pub fn online_loading(&self) -> bool {
        self.online_rx.is_some()
    }

    /// Onlayn mahnı hazırlanır (link alınır / ilk hissə endirilir).
    pub fn stream_loading(&self) -> bool {
        self.stream_job.is_some() || self.radio_job.is_some()
    }

    /// Düymə/OS/telefon üçün "oynayır" vəziyyəti: onlayn mahnı hələ hazırlanırsa və
    /// hazır olanda çalacaqsa, artıq "oynayır" sayılır. Əks halda ▶ görünürdü, istifadəçi
    /// (və ya Windows media idarəetməsi) ona basanda gözlənilən çalma ləğv olunurdu.
    pub fn is_playing(&self) -> bool {
        match &self.stream_job {
            Some(j) => j.play,
            None => self.engine.is_playing(),
        }
    }

    /// Yalnız "oynat" (dayandırmır): media düyməsi Play, telefon və s.
    pub fn play_on(&mut self) {
        if let Some(j) = &mut self.stream_job {
            j.play = true;
        } else if !self.engine.is_playing() {
            self.toggle();
        }
    }

    /// Yalnız "dayandır".
    pub fn pause_on(&mut self) {
        if let Some(j) = &mut self.stream_job {
            j.play = false;
        } else {
            self.engine.pause();
        }
        self.update_media();
    }

    fn cached_url(&self, id: &str) -> Option<String> {
        self.url_cache
            .get(id)
            .filter(|(_, at)| at.elapsed() < URL_TTL)
            .map(|(u, _)| u.clone())
    }

    fn start_stream(&mut self, rel: &str, start: f64, play: bool) {
        self.engine.stop();
        self.current = Some(rel.to_string());
        self.error = None;
        let Some(id) = crate::stream::video_id(rel).map(String::from) else { return };
        let cached = self.cached_url(&id);
        let (tx, rx) = channel();
        self.stream_job = Some(StreamJob {
            rel: rel.to_string(),
            start,
            play,
            rx,
        });
        let ctx = self.art.ctx.clone();
        let utx = self.url_tx.clone();
        std::thread::spawn(move || {
            let res = (|| {
                // Keşdəki link köhnəlibsə (403), yenisini al
                if let Some(u) = cached {
                    if let Ok(s) = HttpStream::open(&u) {
                        return Ok(s);
                    }
                }
                // Link artıq qabaqcadan alınırsa — ikinci yt-dlp başlatma, onu gözlə
                if let Some(u) = crate::stream::wait_prefetched(&id, Duration::from_secs(20)) {
                    if let Ok(s) = HttpStream::open(&u) {
                        let _ = utx.send((id.clone(), Ok(u)));
                        return Ok(s);
                    }
                }
                let (u, s) = crate::stream::resolve_open(&id)?;
                let _ = utx.send((id.clone(), Ok(u)));
                Ok(s)
            })();
            let _ = tx.send(res);
            ctx.request_repaint();
        });
        self.update_media();
    }

    fn poll_stream(&mut self) {
        while let Ok((id, res)) = self.url_rx.try_recv() {
            self.url_pending.remove(&id);
            if let Ok(u) = res {
                self.url_cache.insert(id, (u, Instant::now()));
            }
        }
        let Some(j) = &self.stream_job else { return };
        let Ok(res) = j.rx.try_recv() else { return };
        let j = self.stream_job.take().unwrap();
        if self.current.as_deref() != Some(j.rel.as_str()) {
            return;
        }
        match res.and_then(|s| self.engine.load_stream(s, j.start, j.play)) {
            Ok(()) => {
                self.error = None;
                self.prefetch_next();
            }
            Err(e) => {
                self.error = Some(e.clone());
                self.notify(format!("{}: {e}", crate::i18n::t("Oxunmadı", "Can't play")));
            }
        }
        self.update_media();
    }

    /// Növbəti bir neçə onlayn mahnının linkini əvvəlcədən al (keçid gözləməsin).
    /// Hamısı bir yt-dlp çağırışında alınır.
    fn prefetch_next(&mut self) {
        let from = self.s.queue_pos + 1;
        let ids: Vec<String> = self
            .s
            .queue
            .iter()
            .skip(from)
            .take(6)
            .filter_map(|r| crate::stream::video_id(r).map(String::from))
            .collect();
        self.prefetch_ids(ids);
    }

    /// Siyahıda mahnının üstündə ~0.35 s dayananda linkini qabaqcadan al:
    /// klikləyəndə yt-dlp gözlənilmir.
    pub fn hover_prefetch(&mut self, rel: &str) {
        let Some(id) = crate::stream::video_id(rel).map(String::from) else { return };
        match &mut self.hover {
            Some((r, t, done)) if r == rel => {
                if !*done && t.elapsed() >= Duration::from_millis(350) {
                    *done = true;
                    self.prefetch_ids(vec![id]);
                }
            }
            _ => self.hover = Some((rel.to_string(), Instant::now(), false)),
        }
    }

    fn prefetch_ids(&mut self, ids: Vec<String>) {
        let ids: Vec<String> = ids
            .into_iter()
            .filter(|id| self.cached_url(id).is_none() && !self.url_pending.contains(id))
            .collect();
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            self.url_pending.insert(id.clone());
        }
        let tx = self.url_tx.clone();
        let ctx = self.art.ctx.clone();
        std::thread::spawn(move || {
            crate::stream::resolve_many(&ids, |id, r| {
                let _ = tx.send((id, r));
                ctx.request_repaint();
            });
        });
    }

    /// Onlayn mahnını kitabxanaya yüklə (M4A).
    pub fn download_online(&mut self, rels: &[String]) {
        let dir = self.s.music_dir.clone();
        for r in rels {
            if let Some(id) = crate::stream::video_id(r) {
                self.dl.add(&crate::stream::watch_url(id), false, &dir);
            }
        }
        self.notify(crate::i18n::t("Yükləmə başladı", "Download started").into());
    }

    // ------------------------------------------------------------ mahnı başlayanda

    /// Yeni mahnı başladı: dinlənmə sayı, səs normallaşdırma, sözlər.
    fn started(&mut self, rel: &str) {
        *self.s.plays.entry(rel.to_string()).or_insert(0) += 1;
        self.apply_gain();
        // Növbəti yerli mahnının səviyyəsini də əvvəlcədən ölç
        if let Some(next) = self.s.queue.get(self.s.queue_pos + 1).cloned() {
            self.want_gain(&next);
        }
    }

    /// Cari mahnıya normallaşdırma əmsalını tətbiq et (bilinmirsə ölçməyə göndər).
    pub fn apply_gain(&mut self) {
        let Some(rel) = self.current.clone() else { return };
        let g = if self.s.normalize && !crate::stream::is_online(&rel) && !crate::stream::is_radio(&rel) {
            match self.track(&rel).and_then(|t| t.gain) {
                Some(db) => crate::loudness::factor(db),
                None => {
                    self.want_gain(&rel);
                    1.0
                }
            }
        } else {
            1.0
        };
        self.engine.set_gain(g);
    }

    fn want_gain(&mut self, rel: &str) {
        if !self.s.normalize || crate::stream::is_online(rel) || crate::stream::is_radio(rel) {
            return;
        }
        let Some(t) = self.by_rel.get(rel).map(|&i| &self.tracks[i]) else { return };
        if t.gain.is_some() || !self.gain_pending.insert(rel.to_string()) {
            return;
        }
        let _ = self.gain_tx.send((rel.to_string(), t.path(&self.s.music_dir)));
    }

    fn poll_gain(&mut self) {
        while let Ok((rel, g)) = self.gain_rx.try_recv() {
            self.gain_pending.remove(&rel);
            if let Some(&i) = self.by_rel.get(&rel) {
                // Ölçülə bilmədisə 0 dB yaz ki, hər dəfə yenidən cəhd etməsin
                self.tracks[i].gain = Some(g.unwrap_or(0.0));
                self.lib_dirty = true;
                self.mark_dirty();
            }
            if self.current.as_deref() == Some(rel.as_str()) {
                self.apply_gain();
            }
        }
    }

    /// Fasiləsiz keçid: cari mahnının son 2 saniyəsində növbətini oyunçuya əlavə et.
    fn maybe_preload(&mut self) {
        if !self.s.gapless || self.preload.is_some() || !self.engine.is_playing() {
            return;
        }
        if self.sleep == Some(Sleep::EndOfSong) {
            return;
        }
        let dur = self.duration();
        if dur <= 0.0 || dur - self.engine.position() > 2.0 {
            return;
        }
        let Some(cur) = self.current.clone() else { return };
        if crate::stream::is_online(&cur) || crate::stream::is_radio(&cur) {
            return;
        }
        let n = self.s.queue.len();
        let pos = if self.s.repeat == Repeat::One {
            self.s.queue_pos
        } else if self.s.queue_pos + 1 < n {
            self.s.queue_pos + 1
        } else if self.s.repeat == Repeat::All && n > 0 {
            0
        } else {
            return;
        };
        let rel = self.s.queue[pos].clone();
        let Some(t) = self.by_rel.get(&rel).map(|&i| &self.tracks[i]) else { return };
        let path = t.path(&self.s.music_dir);
        if self.engine.preload(&path).is_ok() && self.engine.is_preloaded() {
            self.preload = Some((pos, rel));
        }
    }

    /// Uzun fayllar (20 dəq+) üçün qaldığın yeri yadda saxla.
    fn save_resume(&mut self) {
        let Some(rel) = self.current.clone() else { return };
        let dur = self.duration();
        if dur < 20.0 * 60.0 || crate::stream::is_online(&rel) || crate::stream::is_radio(&rel) {
            return;
        }
        let pos = self.engine.position();
        if pos > 30.0 && dur - pos > 30.0 {
            self.s.resume.insert(rel, pos);
        }
    }

    /// Mahnı sona çatdı: qaldığı yer silinsin.
    fn finish_resume_of_current(&mut self) {
        if let Some(rel) = &self.current {
            if self.s.resume.remove(rel).is_some() {
                self.mark_dirty();
            }
        }
    }

    // ------------------------------------------------------------ radio

    fn start_radio(&mut self, rel: &str) {
        self.engine.stop();
        self.engine.set_gain(1.0);
        self.current = Some(rel.to_string());
        self.error = None;
        let Some(url) = crate::stream::radio_url(rel).map(String::from) else { return };
        let (tx, rx) = channel();
        self.radio_job = Some((rel.to_string(), rx));
        let ctx = self.art.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::stream::RadioStream::open(&url));
            ctx.request_repaint();
        });
        *self.s.plays.entry(rel.to_string()).or_insert(0) += 1;
        self.update_media();
    }

    fn poll_radio(&mut self) {
        let Some((rel, rx)) = &self.radio_job else { return };
        let Ok(res) = rx.try_recv() else { return };
        let rel = rel.clone();
        self.radio_job = None;
        if self.current.as_deref() != Some(rel.as_str()) {
            return;
        }
        match res.and_then(|(s, hint)| self.engine.load_radio(s, hint)) {
            Ok(()) => self.error = None,
            Err(e) => {
                self.error = Some(e.clone());
                self.notify(format!("{}: {e}", crate::i18n::t("Radio açılmadı", "Couldn't open the radio")));
            }
        }
        self.update_media();
    }

    pub fn add_radio(&mut self, name: &str, url: &str) {
        let url = url.trim().to_string();
        if url.is_empty() || self.s.radios.iter().any(|r| r.url == url) {
            return;
        }
        let name = if name.trim().is_empty() { url.clone() } else { name.trim().to_string() };
        self.s.radios.push(crate::state::Radio { name, url });
        self.rebuild_online();
        self.mark_dirty();
    }

    pub fn remove_radio(&mut self, url: &str) {
        self.s.radios.retain(|r| r.url != url);
        self.rebuild_online();
        self.mark_dirty();
    }

    pub fn radio_rels(&self) -> Vec<String> {
        self.s.radios.iter().map(|r| format!("radio:{}", r.url)).collect()
    }

    // ------------------------------------------------------------ sözlər

    /// Mahnının sözləri (fayldan bir dəfə oxunur, cari mahnı üçün saxlanır).
    pub fn lyrics_for(&mut self, rel: &str) -> Option<Arc<crate::lyrics::Lyrics>> {
        if let Some((r, l)) = &self.lyrics {
            if r == rel {
                return l.clone();
            }
        }
        let l = self
            .by_rel
            .get(rel)
            .map(|&i| self.tracks[i].path(&self.s.music_dir))
            .and_then(|p| crate::lyrics::load(&p))
            .map(Arc::new);
        self.lyrics = Some((rel.to_string(), l.clone()));
        l
    }

    // ------------------------------------------------------------ səs çıxışı

    pub fn refresh_devices(&mut self) {
        self.devices = crate::player::output_devices();
    }

    pub fn set_output(&mut self, name: Option<String>) {
        let pos = self.engine.position();
        let playing = self.engine.is_playing();
        self.s.output_device = name.clone();
        self.engine.set_device(name);
        self.mark_dirty();
        if let Some(rel) = self.current.clone() {
            if !crate::stream::is_radio(&rel) {
                self.load(&rel, pos, playing);
            } else if playing {
                self.load(&rel, 0.0, true);
            }
        }
    }

    // ------------------------------------------------------------ M3U

    /// Pleylisti M3U faylı kimi yaz (mütləq yollarla — başqa pleyerlər də açır).
    pub fn export_m3u(&mut self, idx: usize, file: &Path) {
        let Some(pl) = self.s.playlists.get(idx) else { return };
        let mut out = String::from("#EXTM3U\n");
        for rel in &pl.tracks {
            if let Some(t) = self.track(rel) {
                let who = if t.artist.is_empty() { t.title.clone() } else { format!("{} - {}", t.artist, t.title) };
                out.push_str(&format!("#EXTINF:{},{}\n{}\n", t.secs.round() as i64, who, t.path(&self.s.music_dir).display()));
            }
        }
        match std::fs::write(file, out) {
            Ok(()) => self.notify(crate::i18n::t("Pleylist ixrac olundu", "Playlist exported").into()),
            Err(e) => self.notify(e.to_string()),
        }
    }

    /// M3U faylından pleylist yarat: kitabxanadakı mahnılar yolu və ya adı ilə tapılır.
    pub fn import_m3u(&mut self, file: &Path) {
        let Ok(bytes) = std::fs::read(file) else { return };
        let text = String::from_utf8_lossy(&bytes);
        let base = file.parent().map(Path::to_path_buf).unwrap_or_default();
        let root = self.s.music_dir.clone();
        let by_name: HashMap<String, String> = self
            .tracks
            .iter()
            .filter_map(|t| t.rel.rsplit('/').next().map(|n| (n.to_lowercase(), t.rel.clone())))
            .collect();
        let mut rels = Vec::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let p = PathBuf::from(line.replace(['\\', '/'], std::path::MAIN_SEPARATOR_STR));
            let p = if p.is_absolute() { p } else { base.join(p) };
            let rel = p
                .strip_prefix(&root)
                .ok()
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .filter(|r| self.by_rel.contains_key(r))
                .or_else(|| {
                    p.file_name()
                        .and_then(|n| by_name.get(&n.to_string_lossy().to_lowercase()).cloned())
                });
            if let Some(r) = rel {
                rels.push(r);
            }
        }
        if rels.is_empty() {
            self.notify(crate::i18n::t("Kitabxanada uyğun mahnı tapılmadı", "No matching songs in the library").into());
            return;
        }
        let name = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "M3U".into());
        let n = rels.len();
        self.s.playlists.push(Playlist { name, tracks: rels });
        self.mark_dirty();
        self.notify(format!("{n} {}", crate::i18n::t("mahnı idxal olundu", "songs imported")));
    }

    // ------------------------------------------------------------ telefondan idarə

    pub fn set_remote(&mut self, on: bool) {
        self.remote = None;
        self.remote_err = None;
        self.s.remote_on = on;
        self.mark_dirty();
        if !on {
            return;
        }
        if self.s.remote_pin.len() != 6 {
            self.s.remote_pin = crate::remote::new_pin();
        }
        match crate::remote::Remote::start(self.s.remote_pin.clone(), self.s.remote_tokens.clone(), self.art.ctx.clone()) {
            Ok(r) => self.remote = Some(r),
            Err(e) => self.remote_err = Some(e),
        }
    }

    pub fn new_remote_pin(&mut self) {
        self.s.remote_pin = crate::remote::new_pin();
        if let Some(r) = &self.remote {
            r.set_pin(self.s.remote_pin.clone());
        }
        self.mark_dirty();
    }

    pub fn forget_phones(&mut self) {
        self.s.remote_tokens.clear();
        if let Some(r) = &self.remote {
            r.clear_tokens();
        }
        self.mark_dirty();
    }

    fn poll_remote(&mut self) {
        let Some(r) = &self.remote else { return };
        let paired = r.take_paired();
        let jobs: Vec<crate::remote::Job> = r.rx.try_iter().collect();
        if let Some(t) = paired {
            self.s.remote_tokens = t;
            self.mark_dirty();
            self.notify(crate::i18n::t("Telefon qoşuldu", "Phone paired").into());
        }
        for job in jobs {
            let resp = self.remote_reply(job.req);
            let _ = job.reply.send(resp);
        }
    }

    fn remote_reply(&mut self, req: crate::remote::Req) -> crate::remote::Resp {
        use crate::remote::{Cmd, Req, Resp};
        use serde_json::json;
        let tr_json = |t: &Track| json!({"r": t.rel, "t": t.title, "a": t.artist, "al": t.album, "d": t.secs.round()});
        match req {
            Req::State => {
                let t = self.current.as_deref().and_then(|r| self.track(r)).cloned();
                Resp::Json(
                    json!({
                        "name": crate::remote::host_name(),
                        "track": t.as_ref().map(tr_json),
                        "playing": self.is_playing(),
                        "loading": self.stream_loading(),
                        "pos": (self.engine.position() * 10.0).round() / 10.0,
                        "dur": self.duration().round(),
                        "vol": self.s.volume,
                        "muted": self.s.muted,
                        "shuffle": self.s.shuffle,
                        "repeat": match self.s.repeat { Repeat::Off => 0, Repeat::All => 1, Repeat::One => 2 },
                        "qpos": self.s.queue_pos,
                        "qlen": self.s.queue.len(),
                        "lib": self.tracks.len(),
                        "live": self.current.as_deref().map(crate::stream::is_radio).unwrap_or(false),
                    })
                    .to_string(),
                )
            }
            Req::Tracks => Resp::Json(serde_json::Value::Array(self.tracks.iter().map(tr_json).collect()).to_string()),
            Req::Queue => Resp::Json(
                serde_json::Value::Array(
                    self.s
                        .queue
                        .iter()
                        .map(|r| match self.track(r) {
                            Some(t) => tr_json(t),
                            None => json!({"r": r, "t": r, "a": "", "al": "", "d": 0}),
                        })
                        .collect(),
                )
                .to_string(),
            ),
            Req::Art(rel) => Resp::Art(
                self.by_rel
                    .get(&rel)
                    .map(|&i| (self.tracks[i].clone(), self.s.music_dir.clone())),
            ),
            Req::Cmd(c) => {
                match c {
                    Cmd::Toggle => self.toggle(),
                    Cmd::Next => self.next(false),
                    Cmd::Prev => self.prev(),
                    Cmd::Seek { v } => self.engine.seek(v),
                    Cmd::Vol { v } => self.set_volume(v),
                    Cmd::Mute => self.toggle_mute(),
                    Cmd::Shuffle => self.toggle_shuffle(),
                    Cmd::Repeat => self.cycle_repeat(),
                    Cmd::Play { rels, i } => {
                        let rels: Vec<String> = rels.into_iter().filter(|r| self.track(r).is_some()).collect();
                        self.play_list(rels, i);
                    }
                    Cmd::Jump { i } => {
                        if i < self.s.queue.len() {
                            self.jump(i);
                        }
                    }
                }
                self.art.ctx.request_repaint();
                Resp::Json("{\"ok\":true}".into())
            }
        }
    }

    // ------------------------------------------------------------ qlobal qısayollar, mini pleyer

    pub fn apply_hotkeys(&mut self) {
        let on = self.s.hotkeys_on;
        let list: Vec<_> = Action::ALL
            .iter()
            .map(|&a| (a, crate::hotkeys::binding_for(&self.s.hotkeys, a)))
            .filter(|_| on)
            .collect();
        if let Some(h) = &mut self.hotkeys {
            h.set(list);
        }
    }

    pub fn do_action(&mut self, a: Action, ctx: &egui::Context) {
        match a {
            Action::Mini => self.toggle_mini(ctx),
            Action::Toggle => self.toggle(),
            Action::Next => self.next(false),
            Action::Prev => self.prev(),
            Action::VolUp => self.set_volume(self.s.volume + 0.05),
            Action::VolDown => self.set_volume(self.s.volume - 0.05),
            Action::Mute => self.toggle_mute(),
            Action::Show => self.show_window(ctx),
        }
        ctx.request_repaint();
    }

    pub fn toggle_mini(&mut self, ctx: &egui::Context) {
        self.mini = !self.mini;
        self.mini_focused = false;
        self.mini_opened = self.mini.then(Instant::now);
        if self.mini && self.hidden {
            // Əsas pəncərə gizlidirsə də kadr çəkilsin ki, mini pəncərə yaransın
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
        ctx.request_repaint();
    }

    // ------------------------------------------------------------ köməkçilər

    pub fn notify(&mut self, s: String) {
        self.toast = Some((s, Instant::now()));
    }

    pub fn mark_dirty(&mut self) {
        if self.dirty.is_none() {
            self.dirty = Some(Instant::now());
        }
    }

    pub fn save_now(&mut self) {
        if self.lib_dirty {
            self.lib_dirty = false;
            library::save_cache(&self.s.music_dir, &self.tracks);
        }
        // Onlayn mahnı hələ başlamayıbsa, yadda saxlanan mövqe itməsin
        self.s.position = match (&self.lazy, &self.stream_job) {
            (Some((_, p)), _) => *p,
            (_, Some(j)) => j.start,
            _ => self.engine.position(),
        };
        self.s.save();
        self.dirty = None;
    }

    pub fn go(&mut self, v: View) {
        if self.view != v {
            self.back.push(std::mem::replace(&mut self.view, v));
            if self.back.len() > 30 {
                self.back.remove(0);
            }
        }
    }

    pub fn go_back(&mut self) {
        if let Some(v) = self.back.pop() {
            self.view = v;
        }
    }

    pub fn reveal(&self, rel: &str) {
        let path = self
            .s
            .music_dir
            .join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        reveal_path(&path);
    }

    pub fn update_media(&mut self) {
        let playing = self.is_playing();
        let pos = self.engine.position();
        let info = self
            .current
            .as_deref()
            .and_then(|r| self.track(r))
            .map(|t| (t.title.clone(), t.artist.clone(), t.album.clone(), t.secs));
        if let Some(m) = &mut self.media {
            m.update(info, playing, pos);
        }
    }

    pub fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        self.hide_in = 0;
        self.art.paused = false;
        self.trim_at = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    pub fn quit(&mut self, ctx: &egui::Context) {
        self.quitting = true;
        self.save_now();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Pəncərə bağlananda: tray varsa ora düş (musiqi davam edir), yoxsa çıx.
    fn handle_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.tray.is_some() && self.s.close_to_tray && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // Şəkilləri burax; GPU-dakı teksturlar yalnız çəkiliş zamanı silinir,
            // ona görə pəncərəni bir-iki kadr sonra gizlədirik.
            self.art.release();
            self.hide_in = 2;
            ctx.request_repaint();
            self.save_now();
        } else {
            self.save_now();
        }
    }

    /// Hər kadrda: skan nəticəsi, mahnının bitməsi, taymer, saxlama, media düymələri.
    pub fn tick(&mut self, ctx: &egui::Context) {
        self.handle_close(ctx);
        if self.hide_in > 0 {
            self.hide_in -= 1;
            if self.hide_in == 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.hidden = true;
                self.trim_at = Some(Instant::now() + Duration::from_secs(2));
            } else {
                ctx.request_repaint();
            }
        }
        if let Some(t) = self.trim_at {
            if Instant::now() >= t {
                self.trim_at = None;
                crate::memory::trim();
            } else {
                ctx.request_repaint_after(t - Instant::now());
            }
        }
        if self.show_req.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.show_window(ctx);
        }
        let tray_events = self.tray.as_ref().map(|t| t.poll()).unwrap_or_default();
        for ev in tray_events {
            match ev {
                crate::tray::Ev::Show => self.show_window(ctx),
                crate::tray::Ev::Toggle => self.toggle(),
                crate::tray::Ev::Next => self.next(false),
                crate::tray::Ev::Prev => self.prev(),
                crate::tray::Ev::Quit => self.quit(ctx),
            }
        }
        if self.tray.is_some() {
            let playing = self.is_playing();
            let tip = self.current.as_deref().and_then(|r| self.track(r)).map(|t| {
                if t.artist.is_empty() { t.title.clone() } else { format!("{} — {}", t.title, t.artist) }
            });
            if let Some(tr) = &mut self.tray {
                tr.set_playing(playing);
                if let Some(tip) = tip {
                    tr.set_tooltip(&tip);
                }
            }
        }
        self.poll_scan();
        self.poll_online();
        self.poll_stream();
        self.poll_radio();
        self.poll_gain();
        self.poll_remote();
        if let Some(tb) = &self.taskbar {
            tb.set_playing(self.is_playing());
            for e in tb.poll() {
                match e {
                    crate::taskbar::Ev::Prev => self.prev(),
                    crate::taskbar::Ev::Toggle => self.toggle(),
                    crate::taskbar::Ev::Next => self.next(false),
                }
            }
        }
        let acts = self.hotkeys.as_mut().map(|h| h.poll()).unwrap_or_default();
        for a in acts {
            self.do_action(a, ctx);
        }
        if self.mini && self.hidden {
            // Əsas pəncərə tray-dədirsə, eframe onu çəkmir və içindəki mini pəncərə də
            // yenilənmir — hər kadrda çəkilişi xüsusi istə ki, mini pleyer itməsin/donmasın.
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
        if let Some(until) = self.hotkeys.as_ref().and_then(|h| h.pending_until()) {
            ctx.request_repaint_after(until.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
        self.art.poll();
        while self.dl.finished.try_recv().is_ok() {
            self.scanning = false;
            self.scan_rx = None;
            self.rescan();
        }

        // Fasiləsiz keçid: əvvəlcədən yüklənmiş mahnıya keçildi
        if self.engine.take_advanced() {
            if let Some((pos, rel)) = self.preload.take() {
                self.finish_resume_of_current();
                let pos = self.s.queue.iter().position(|r| *r == rel).unwrap_or(pos);
                self.s.queue_pos = pos;
                self.current = Some(rel.clone());
                self.started(&rel);
                self.update_media();
                self.mark_dirty();
            }
        }
        self.maybe_preload();
        if self.engine.finished()
            && self.current.as_deref().map(crate::stream::is_radio).unwrap_or(false)
        {
            self.engine.mark_unloaded();
            self.error = Some(crate::i18n::t("Radio bağlantısı kəsildi", "Radio connection lost").into());
            self.update_media();
        } else if self.engine.finished() {
            self.finish_resume_of_current();
            if self.sleep == Some(Sleep::EndOfSong) {
                self.sleep = None;
                self.engine.mark_unloaded();
                if let Some(rel) = self.current.clone() {
                    self.load(&rel, 0.0, false);
                }
            } else {
                self.next(true);
            }
        }
        if let Some(Sleep::At(t)) = self.sleep {
            if Instant::now() >= t {
                self.sleep = None;
                self.engine.pause();
                self.update_media();
            }
        }

        if let Some(m) = &mut self.media {
            for ev in m.poll() {
                match ev {
                    crate::media::Ev::Toggle => {
                        crate::applog::line("media: Toggle");
                        self.toggle()
                    }
                    crate::media::Ev::Play => {
                        crate::applog::line("media: Play");
                        self.play_on()
                    }
                    crate::media::Ev::Pause => {
                        crate::applog::line("media: Pause");
                        self.pause_on()
                    }
                    crate::media::Ev::Next => self.next(false),
                    crate::media::Ev::Prev => self.prev(),
                    crate::media::Ev::Seek(s) => self.engine.seek(s),
                }
            }
        }

        // Qovluqda dəyişiklik: son hadisədən 1.5 s sonra bir dəfə skan et.
        // İzləyici yoxdursa (şəbəkə diski və s.) köhnə üsul: arabir yoxla.
        let fs = *self.fs_changed.lock().unwrap();
        let due = match fs {
            Some(t) => t.elapsed() > Duration::from_millis(1500),
            None => {
                self.watcher.is_none() && self.last_scan.elapsed() > Duration::from_secs(60)
                    || self.last_scan.elapsed() > Duration::from_secs(15 * 60)
            }
        };
        if due && !self.scanning {
            *self.fs_changed.lock().unwrap() = None;
            self.rescan();
        }
        if let Some(d) = self.dirty {
            if d.elapsed() > Duration::from_millis(800) {
                self.save_now();
            }
        }
        if self.engine.is_playing() && self.last_pos_save.elapsed() > Duration::from_secs(10) {
            self.last_pos_save = Instant::now();
            self.save_resume();
            self.mark_dirty();
        }

        // Çalarkən saniyədə bir neçə dəfə yenilə; boş vaxt CPU işlətmə
        if self.engine.is_playing()
            || self.scanning
            || self.dl.busy()
            || self.sleep.is_some()
            || self.stream_job.is_some()
            || self.online_rx.is_some()
            || self.mini
        {
            // Pəncərə fokusda deyilsə (arxa planda çalır) saniyədə bir dəfə kifayətdir
            let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
            let busy = self.scanning || self.dl.busy() || self.stream_job.is_some() || self.online_rx.is_some();
            let ms = if focused || busy || self.mini { 250 } else { 1000 };
            ctx.request_repaint_after(Duration::from_millis(ms));
        } else {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
    }
}

fn copy_unique(src: &Path, dst: &Path) -> bool {
    if let Some(p) = dst.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let mut target = dst.to_path_buf();
    if target.exists() {
        // Eyni fayl artıq varsa (eyni ölçü) — köçürmə
        if std::fs::metadata(src).map(|m| m.len()).ok()
            == std::fs::metadata(&target).map(|m| m.len()).ok()
        {
            return false;
        }
        let stem = dst
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let ext = dst
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut i = 2;
        while target.exists() {
            target = dst.with_file_name(format!("{stem} ({i}).{ext}"));
            i += 1;
        }
    }
    std::fs::copy(src, &target).is_ok()
}

pub fn reveal_path(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

// ------------------------------------------------------------ albom şəkilləri

/// Şəkillər arxa axında oxunub kiçildilir; yalnız görünən olanlar yüklənir, sayı məhduddur.
///
/// RAM üçün iki ölçü var: siyahı sətirləri (≤60 px) üçün kiçik, albom plitələri üçün orta.
/// Hər ölçünün öz limiti var; dolanda ən çoxdan istifadə olunmayan şəkil atılır (LRU).
pub struct Art {
    pub ctx: egui::Context,
    thumbs: HashMap<String, (Option<TextureHandle>, u64)>,
    tick: u64,
    /// Pəncərə gizlidir/gizlənir: yeni şəkil yükləmə.
    pub paused: bool,
    pending: HashSet<String>,
    req: Sender<ArtReq>,
    res: Receiver<(String, Option<ColorImage>)>,
    big: Option<(String, Option<TextureHandle>)>,
}

struct ArtReq {
    key: String,
    path: PathBuf,
    size: u32,
    /// Diskdəki kiçik şəkil keşinin adı (None = keşləmə)
    disk: Option<String>,
}

/// Siyahı sətirləri, alt panel, növbə (ekranda 34–60 px; 1.5x miqyasda da kəskin qalır).
const SMALL: u32 = 96;
/// Albom/ifaçı plitələri (ekranda 140–168 px).
const MEDIUM: u32 = 176;
const BIG: u32 = 640;
const MAX_SMALL: usize = 240; // ən çox ~9 MB
const MAX_MEDIUM: usize = 48; // ən çox ~6 MB

impl Art {
    fn new(ctx: egui::Context) -> Art {
        let (req, rx) = channel::<ArtReq>();
        let (tx, res) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let dir = thumb_dir();
            while let Ok(r) = rx.recv() {
                let img = load_art(&r, &dir);
                if tx.send((r.key, img)).is_err() {
                    break;
                }
                c.request_repaint();
            }
        });
        Art {
            ctx,
            thumbs: HashMap::new(),
            tick: 0,
            paused: false,
            pending: HashSet::new(),
            req,
            res,
            big: None,
        }
    }

    pub fn clear(&mut self) {
        self.thumbs.clear();
        self.pending.clear();
        self.big = None;
    }

    /// Pəncərə gizlənəndə: bütün şəkilləri burax (yenidən açılanda diskdən oxunur).
    pub fn release(&mut self) {
        self.paused = true;
        self.clear();
        self.thumbs.shrink_to_fit();
    }

    fn poll(&mut self) {
        while let Ok((key, img)) = self.res.try_recv() {
            self.pending.remove(&key);
            if self.paused {
                continue;
            }
            let tex = img.map(|i| self.ctx.load_texture(&key, i, TextureOptions::LINEAR));
            if let Some(k) = key.strip_prefix("big:") {
                if self.big.as_ref().map(|b| b.0 == k).unwrap_or(false) {
                    self.big = Some((k.to_string(), tex));
                }
                continue;
            }
            self.tick += 1;
            let medium = key.starts_with("m:");
            self.thumbs.insert(key, (tex, self.tick));
            self.evict(medium);
        }
    }

    /// Limit aşılıbsa, həmin ölçüdən ən köhnə istifadə olunanı at.
    fn evict(&mut self, medium: bool) {
        let max = if medium { MAX_MEDIUM } else { MAX_SMALL };
        let prefix = if medium { "m:" } else { "s:" };
        let mut n = self.thumbs.keys().filter(|k| k.starts_with(prefix)).count();
        while n > max {
            let oldest = self
                .thumbs
                .iter()
                .filter(|(k, _)| k.starts_with(prefix))
                .min_by_key(|(_, v)| v.1)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    self.thumbs.remove(&k);
                    n -= 1;
                }
                None => break,
            }
        }
    }

    /// Kiçik şəkil (siyahı sətirləri, alt panel). Albom üzrə bir şəkil paylaşılır.
    pub fn thumb(&mut self, root: &Path, t: &Track) -> Option<TextureHandle> {
        self.get(root, t, false)
    }

    /// Orta ölçülü şəkil (albom/ifaçı plitələri).
    pub fn thumb_m(&mut self, root: &Path, t: &Track) -> Option<TextureHandle> {
        self.get(root, t, true)
    }

    fn get(&mut self, root: &Path, t: &Track, medium: bool) -> Option<TextureHandle> {
        // Eyni albomun şəkilli mahnıları bir şəkli paylaşır; şəkilsiz mahnı ayrıca yoxlanır
        // (qovluqdakı cover.jpg üçün) və albomun keşini "şəkil yoxdur" ilə korlamır.
        let base = if t.album.is_empty() || !t.has_art {
            t.rel.clone()
        } else {
            t.album_key()
        };
        if self.paused {
            return None;
        }
        let key = format!("{}{base}", if medium { "m:" } else { "s:" });
        self.tick += 1;
        if let Some(v) = self.thumbs.get_mut(&key) {
            v.1 = self.tick;
            return v.0.clone();
        }
        if !self.pending.contains(&key) {
            self.pending.insert(key.clone());
            let size = if medium { MEDIUM } else { SMALL };
            // Diskdəki keş: fayl dəyişəndə (ölçü/vaxt) adı da dəyişir
            let disk = Some(format!("{:016x}-{size}", fnv(&format!("{key}|{}|{}", t.size, t.mtime))));
            let _ = self.req.send(ArtReq {
                key,
                path: t.path(root),
                size,
                disk,
            });
        }
        None
    }

    /// Böyük üz qabığı — yalnız "İndi oxunur" ekranı açıq olanda istənir və tək saxlanılır.
    pub fn big(&mut self, root: &Path, rel: &str) -> Option<TextureHandle> {
        if self.paused {
            return None;
        }
        match &self.big {
            Some((r, tex)) if r == rel => tex.clone(),
            _ => {
                self.big = Some((rel.to_string(), None));
                let path = if crate::stream::is_online(rel) {
                    PathBuf::from(rel)
                } else {
                    root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
                };
                let _ = self.req.send(ArtReq {
                    key: format!("big:{rel}"),
                    path,
                    size: BIG,
                    disk: None,
                });
                None
            }
        }
    }
}

/// Telefon üçün albom şəkli (JPEG baytları). Disk keşindən gəlir, yoxdursa hazırlanıb yazılır.
pub fn art_jpeg(t: &Track, root: &Path, size: u32) -> Option<Vec<u8>> {
    let dir = crate::state::data_dir().join("thumbs");
    let _ = std::fs::create_dir_all(&dir);
    let name = format!("{:016x}-{size}", fnv(&format!("remote|{}|{}|{}", t.rel, t.size, t.mtime)));
    let file = dir.join(format!("{name}.jpg"));
    if let Ok(b) = std::fs::read(&file) {
        return Some(b);
    }
    let r = ArtReq {
        key: String::new(),
        path: t.path(root),
        size,
        disk: Some(name),
    };
    load_art(&r, &dir)?;
    std::fs::read(&file).ok()
}

fn thumb_dir() -> PathBuf {
    let d = crate::state::data_dir().join("thumbs");
    let _ = std::fs::create_dir_all(&d);
    // Keş çox böyüyübsə (köhnə fayllar), sıfırla
    if std::fs::read_dir(&d).map(|r| r.count() > 6000).unwrap_or(false) {
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(&d);
    }
    d
}

/// Sabit (versiyadan asılı olmayan) qısa hash — keş faylının adı üçün.
fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Şəkli yüklə: əvvəl disk keşi (kiçik JPEG), yoxdursa mənbədən oxu, kiçilt və keşə yaz.
fn load_art(r: &ArtReq, dir: &Path) -> Option<ColorImage> {
    let cached = r.disk.as_ref().map(|n| dir.join(format!("{n}.jpg")));
    if let Some(f) = &cached {
        if let Ok(b) = std::fs::read(f) {
            if let Some(img) = decode(&b, r.size) {
                return Some(img);
            }
        }
    }
    let bytes = match r.path.to_str().and_then(crate::stream::video_id) {
        Some(id) => crate::youtube::fetch_thumb(id),
        None => library::read_art(&r.path),
    }?;
    let rgba = decode_rgba(&bytes, r.size)?;
    if let Some(f) = &cached {
        let rgb = image::DynamicImage::ImageRgba8(rgba.clone()).to_rgb8();
        let mut out = Vec::new();
        if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86)
            .encode_image(&rgb)
            .is_ok()
        {
            let tmp = f.with_extension("tmp");
            if std::fs::write(&tmp, &out).is_ok() {
                let _ = std::fs::rename(tmp, f);
            }
        }
    }
    let (w, h) = rgba.dimensions();
    Some(ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw()))
}

fn decode(bytes: &[u8], size: u32) -> Option<ColorImage> {
    let rgba = decode_rgba(bytes, size)?;
    let (w, h) = rgba.dimensions();
    Some(ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw()))
}

/// Kvadrat kəsik + kiçiltmə. JPEG birbaşa 1/2…1/8 ölçüdə açılır: 3000×3000 üz qabığı
/// əvvəllər ~36 MB müvəqqəti yaddaş tuturdu, indi ~1–2 MB.
fn decode_rgba(bytes: &[u8], size: u32) -> Option<image::RgbaImage> {
    let img = if bytes.starts_with(&[0xFF, 0xD8]) {
        decode_jpeg_scaled(bytes, size).or_else(|| image::load_from_memory(bytes).ok())?
    } else {
        image::load_from_memory(bytes).ok()?
    };
    let (w, h) = (img.width(), img.height());
    let side = w.min(h);
    let img = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let img = if side > size {
        img.resize_exact(size, size, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    Some(img.to_rgba8())
}

fn decode_jpeg_scaled(bytes: &[u8], size: u32) -> Option<image::DynamicImage> {
    use jpeg_decoder::{Decoder, PixelFormat};
    let mut d = Decoder::new(std::io::Cursor::new(bytes));
    d.read_info().ok()?;
    let info = d.info()?;
    let (w, h) = (info.width as u32, info.height as u32);
    let short = w.min(h).max(1);
    // Kiçik tərəf ən azı `size` qalsın
    let rw = (w * size).div_ceil(short).min(w) as u16;
    let rh = (h * size).div_ceil(short).min(h) as u16;
    let (ow, oh) = d.scale(rw.max(1), rh.max(1)).ok()?;
    let px = d.decode().ok()?;
    let info = d.info()?;
    let (ow, oh) = (ow as u32, oh as u32);
    match info.pixel_format {
        PixelFormat::RGB24 => image::RgbImage::from_raw(ow, oh, px).map(image::DynamicImage::ImageRgb8),
        PixelFormat::L8 => image::GrayImage::from_raw(ow, oh, px).map(image::DynamicImage::ImageLuma8),
        _ => None, // CMYK və s. — adi yola düş
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_cover_decoded_small() {
        // 3000×2000 JPEG → kvadrat 96 px; kiçik ölçüdə açılmalıdır
        let img = image::RgbImage::from_fn(3000, 2000, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 80)
            .encode_image(&img)
            .unwrap();
        let scaled = decode_jpeg_scaled(&jpg, 96).unwrap();
        assert!(scaled.width() <= 3000 / 8 + 1 && scaled.height() >= 96, "{}x{}", scaled.width(), scaled.height());
        let out = decode_rgba(&jpg, 96).unwrap();
        assert_eq!(out.dimensions(), (96, 96));
        // PNG adi yolla
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(300, 200))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(decode_rgba(&png, 96).unwrap().dimensions(), (96, 96));
    }
}
