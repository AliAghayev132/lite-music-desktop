//! YouTube linkindən musiqi yükləmə (yt-dlp + Deno). İlk istifadədə hər ikisi proqramın
//! öz qovluğuna avtomatik yüklənir. Səs YouTube-un orijinal M4A (AAC) formatında, yenidən
//! kodlanmadan saxlanılır; sonra ad, ifaçı və albom şəkli faylın içinə yazılır.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Waiting,
    Tools(String),
    Downloading(f32),
    Tagging,
    /// (yeni yüklənən, artıq kitabxanada olan)
    Done(usize, usize),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: u64,
    pub url: String,
    pub playlist: bool,
    pub title: String,
    pub status: Status,
}

pub struct Downloader {
    pub jobs: Arc<Mutex<Vec<Job>>>,
    tx: Sender<(u64, PathBuf)>,
    next: u64,
    /// Hər bitən fayldan sonra kitabxananı yeniləmək üçün siqnal.
    pub finished: Receiver<()>,
}

impl Downloader {
    pub fn new(repaint: impl Fn() + Send + 'static) -> Downloader {
        let jobs: Arc<Mutex<Vec<Job>>> = Arc::default();
        let (tx, rx) = channel::<(u64, PathBuf)>();
        let (done_tx, done_rx) = channel();
        let j = jobs.clone();
        std::thread::spawn(move || {
            // Bir işçi axın: yükləmələr ardıcıl gedir, şəbəkə və disk boğulmur
            while let Ok((id, dir)) = rx.recv() {
                worker(&j, id, &dir, &repaint, &done_tx);
                repaint();
            }
        });
        Downloader {
            jobs,
            tx,
            next: 1,
            finished: done_rx,
        }
    }

    pub fn add(&mut self, url: &str, playlist: bool, music_dir: &Path) {
        let id = self.next;
        self.next += 1;
        self.jobs.lock().unwrap().insert(
            0,
            Job {
                id,
                url: url.trim().to_string(),
                playlist,
                title: url.trim().to_string(),
                status: Status::Waiting,
            },
        );
        let _ = self.tx.send((id, music_dir.join("YouTube")));
    }

    pub fn clear_finished(&self) {
        self.jobs
            .lock()
            .unwrap()
            .retain(|j| !matches!(j.status, Status::Done(..) | Status::Failed(_)));
    }

    pub fn busy(&self) -> bool {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .any(|j| !matches!(j.status, Status::Done(..) | Status::Failed(_)))
    }
}

pub fn looks_like_url(s: &str) -> bool {
    let s = s.trim();
    (s.starts_with("http://") || s.starts_with("https://"))
        && (s.contains("youtube.com/")
            || s.contains("youtu.be/")
            || s.contains("music.youtube.com/"))
}

fn set(jobs: &Mutex<Vec<Job>>, id: u64, f: impl FnOnce(&mut Job)) {
    if let Some(j) = jobs.lock().unwrap().iter_mut().find(|j| j.id == id) {
        f(j);
    }
}

fn worker(jobs: &Mutex<Vec<Job>>, id: u64, dir: &Path, repaint: &dyn Fn(), done: &Sender<()>) {
    let url = match jobs.lock().unwrap().iter().find(|j| j.id == id) {
        Some(j) => (j.url.clone(), j.playlist),
        None => return,
    };
    let tools = match ensure_tools(&|m| {
        set(jobs, id, |j| j.status = Status::Tools(m.to_string()));
        repaint();
    }) {
        Ok(t) => t,
        Err(e) => {
            set(jobs, id, |j| j.status = Status::Failed(e));
            return;
        }
    };
    let _ = std::fs::create_dir_all(dir);
    set(jobs, id, |j| j.status = Status::Downloading(0.0));
    repaint();
    match download(&tools, &url.0, url.1, dir, &mut |ev| {
        match ev {
            Ev::Progress(p, title) => set(jobs, id, |j| {
                j.status = Status::Downloading(p);
                if !title.is_empty() {
                    j.title = title;
                }
            }),
            Ev::File => {
                let _ = done.send(());
            }
            Ev::Tagging => set(jobs, id, |j| j.status = Status::Tagging),
        }
        repaint();
    }) {
        Ok((n, e)) if n + e > 0 => set(jobs, id, |j| j.status = Status::Done(n, e)),
        Ok(_) => set(jobs, id, |j| {
            j.status = Status::Failed("Heç nə yüklənmədi / Nothing was downloaded".into())
        }),
        Err(e) => set(jobs, id, |j| j.status = Status::Failed(e)),
    }
}

// ------------------------------------------------------------------ alətlər

pub struct Tools {
    ytdlp: PathBuf,
    deno: Option<PathBuf>,
}

fn tools_dir() -> PathBuf {
    let d = crate::state::data_dir().join("tools");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn ytdlp_asset() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else if cfg!(target_arch = "aarch64") {
        "yt-dlp_linux_aarch64"
    } else {
        "yt-dlp_linux"
    }
}

fn deno_target() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        _ => return None,
    })
}

fn fetch(url: &str, progress: &dyn Fn(u64, u64)) -> Result<Vec<u8>, String> {
    let resp = ureq::get(url)
        .header("User-Agent", "LiteMusic")
        .call()
        .map_err(|e| e.to_string())?;
    let total: u64 = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut r = resp.into_body().into_reader();
    let mut out = Vec::with_capacity(total as usize);
    let mut buf = vec![0u8; 256 * 1024];
    let mut last = 0u64;
    loop {
        let n = r.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() as u64 - last > 1_000_000 {
            last = out.len() as u64;
            progress(last, total);
        }
    }
    Ok(out)
}

fn write_exec(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("download");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn mb(n: u64) -> String {
    format!("{:.0} MB", n as f64 / 1_048_576.0)
}

pub fn ensure_tools(msg: &dyn Fn(&str)) -> Result<Tools, String> {
    // Yükləyici və onlayn dinləmə eyni anda çağıra bilər — alətlər bir dəfə endirilsin
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tools_dir();
    let mut ytdlp = dir.join(exe("yt-dlp"));
    // Windows: açılmış (yt-dlp_win.zip) versiya — tək fayllı exe hər işə salmada özünü
    // %TEMP%-ə açır və bu hər mahnıya bir neçə saniyə əlavə edirdi.
    if cfg!(windows) {
        if let Some(p) = unpacked_ytdlp(&dir) {
            if stale(&dir.join("yt-dlp-win.checked")) {
                mark_checked(&dir.join("yt-dlp-win.checked"));
                install_unpacked_bg(dir.clone());
            }
            return Ok(Tools { ytdlp: p, deno: ensure_deno(&dir, msg)? });
        }
        if !ytdlp.exists() {
            msg("yt-dlp…");
            if install_unpacked(&dir).is_ok() {
                if let Some(p) = unpacked_ytdlp(&dir) {
                    mark_checked(&dir.join("yt-dlp-win.checked"));
                    return Ok(Tools { ytdlp: p, deno: ensure_deno(&dir, msg)? });
                }
            }
        } else {
            // Köhnə tək fayllı exe hələlik işləsin, açılmış versiya arxa planda gəlsin
            install_unpacked_bg(dir.clone());
        }
        ytdlp = dir.join(exe("yt-dlp"));
    }
    if !ytdlp.exists() {
        msg("yt-dlp…");
        let url = format!(
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/{}",
            ytdlp_asset()
        );
        let b = fetch(&url, &|d, t| msg(&format!("yt-dlp {} / {}", mb(d), mb(t))))?;
        write_exec(&ytdlp, &b)?;
    } else if stale(&dir.join("yt-dlp.checked")) {
        for leftover in ["yt-dlp.exe.new", "yt-dlp.exe.old"] {
            let _ = std::fs::remove_file(dir.join(leftover));
        }
        // YouTube tez-tez dəyişir: həftədə bir dəfə yt-dlp-ni yenilə — arxa planda,
        // mahnının başlamasını gözlətmədən
        mark_checked(&dir.join("yt-dlp.checked"));
        static UPDATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !UPDATING.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let y = ytdlp.clone();
            std::thread::spawn(move || {
                let _ = hidden(Command::new(&y).arg("-U")).output();
            });
        }
    }
    let deno = ensure_deno(&dir, msg)?;
    Ok(Tools { ytdlp, deno })
}

fn unpacked_ytdlp(dir: &Path) -> Option<PathBuf> {
    let p = dir.join("yt-dlp-win").join("yt-dlp.exe");
    p.exists().then_some(p)
}

/// yt-dlp_win.zip-i endir və tools/yt-dlp-win qovluğuna aç. Yalnız yeni versiya varsa.
fn install_unpacked(dir: &Path) -> Result<(), String> {
    let latest = ureq::get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .header("User-Agent", "LiteMusic")
        .call()
        .ok()
        .and_then(|r| r.into_body().read_to_string().ok())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v["tag_name"].as_str().map(String::from));
    let ver_file = dir.join("yt-dlp-win").join("VERSION");
    if let (Some(l), Ok(cur)) = (&latest, std::fs::read_to_string(&ver_file)) {
        if cur.trim() == l && unpacked_ytdlp(dir).is_some() {
            return Ok(());
        }
    }
    let zip = fetch(
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_win.zip",
        &|_, _| {},
    )?;
    install_zip(dir, zip, latest.as_deref())
}

fn install_zip(dir: &Path, zip: Vec<u8>, latest: Option<&str>) -> Result<(), String> {
    let tmp = dir.join("yt-dlp-win.tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    zip::ZipArchive::new(std::io::Cursor::new(zip))
        .and_then(|mut a| a.extract(&tmp))
        .map_err(|e| e.to_string())?;
    // yt-dlp.exe kökdə və ya bir alt qovluqda ola bilər
    let root = if tmp.join("yt-dlp.exe").exists() {
        tmp.clone()
    } else {
        std::fs::read_dir(&tmp)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.join("yt-dlp.exe").exists())
            .ok_or("yt-dlp.exe not in zip")?
    };
    if let Some(l) = latest {
        let _ = std::fs::write(root.join("VERSION"), l);
    }
    let dst = dir.join("yt-dlp-win");
    let old = dir.join("yt-dlp-win.old");
    let _ = std::fs::remove_dir_all(&old);
    if dst.exists() {
        // İşləyən yt-dlp varsa Windows qovluğu dəyişməyə icazə vermir — növbəti dəfə
        std::fs::rename(&dst, &old).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&root, &dst).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

fn install_unpacked_bg(dir: PathBuf) {
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if BUSY.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = install_unpacked(&dir) {
            crate::applog::line(&format!("yt-dlp_win yenilənmədi: {e}"));
        }
        BUSY.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

/// YouTube indi JS mühərriki tələb edir — Deno (tək fayl)
fn ensure_deno(dir: &Path, msg: &dyn Fn(&str)) -> Result<Option<PathBuf>, String> {
    let deno_path = dir.join(exe("deno"));
    let mut deno = None;
    if deno_path.exists() {
        deno = Some(deno_path);
    } else if let Some(sys) = which("deno") {
        deno = Some(sys);
    } else if let Some(target) = deno_target() {
        msg("Deno…");
        let url =
            format!("https://github.com/denoland/deno/releases/latest/download/deno-{target}.zip");
        let zip = fetch(&url, &|d, t| msg(&format!("Deno {} / {}", mb(d), mb(t))))?;
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| e.to_string())?;
        let mut f = a.by_name(&exe("deno")).map_err(|e| e.to_string())?;
        let mut b = Vec::new();
        f.read_to_end(&mut b).map_err(|e| e.to_string())?;
        write_exec(&deno_path, &b)?;
        deno = Some(deno_path);
    }
    Ok(deno)
}

/// Son yoxlamadan 7 gün keçibmi. Vaxt faylın İÇİNDƏ saxlanılır: Windows boş faylı yenidən
/// yazanda onun tarixini dəyişmir, ona görə əvvəlki versiyalar yt-dlp -U-nu hər mahnıda
/// işə salırdı (həm gecikmə, həm də exe dəyişdirilərkən link alınmaması).
fn stale(marker: &Path) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let last = std::fs::read_to_string(marker)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok());
    match last {
        Some(t) => now.saturating_sub(t) > 7 * 86400,
        None => {
            // Köhnə (boş) marker və ya yoxdur: indidən say, dərhal yeniləmə
            let _ = std::fs::write(marker, now.to_string());
            false
        }
    }
}

fn mark_checked(marker: &Path) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = std::fs::write(marker, now.to_string());
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|p| p.join(exe(name)))
        .find(|p| p.is_file())
}

/// Windows-da qara konsol pəncərəsi açılmasın.
fn hidden(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// yt-dlp əmri: konsolsuz, JS mühərriki (Deno) ilə.
pub fn ytdlp(t: &Tools) -> Command {
    let mut cmd = Command::new(&t.ytdlp);
    hidden(&mut cmd);
    if let Some(d) = &t.deno {
        cmd.arg("--js-runtimes").arg(format!("deno:{}", d.display()));
    }
    cmd
}

const TITLE_JUNK: [&str; 9] = [
    "(Official Video)",
    "(Official Music Video)",
    "(Official Audio)",
    "[Official Video]",
    "(Lyrics)",
    "(Audio)",
    "(Lyric Video)",
    "[Official Audio]",
    "(Official Lyric Video)",
];

fn strip_junk(title: &str) -> String {
    let mut t = title.to_string();
    for j in TITLE_JUNK {
        t = t.replace(j, "");
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Video başlığı + kanal → (mahnının adı, ifaçı). "İfaçı - Ad" başlıqları ayrılır.
pub fn nice_title(raw: &str, channel: Option<&str>) -> (String, String) {
    let mut artist = channel.map(clean_artist).unwrap_or_default();
    let mut title = raw.to_string();
    if let Some((a, b)) = raw.split_once(" - ") {
        artist = a.trim().to_string();
        title = b.trim().to_string();
    }
    (strip_junk(&title), artist)
}

/// YouTube miniatürü (onlayn mahnıların üz qabığı üçün).
pub fn fetch_thumb(id: &str) -> Option<Vec<u8>> {
    fetch(&format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"), &|_, _| {}).ok()
}

// ------------------------------------------------------------------ yükləmə

enum Ev {
    Progress(f32, String),
    File,
    Tagging,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Info {
    filepath: Option<String>,
    title: Option<String>,
    track: Option<String>,
    artist: Option<String>,
    creator: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    album: Option<String>,
    thumbnail: Option<String>,
    id: Option<String>,
}

fn download(
    t: &Tools,
    url: &str,
    playlist: bool,
    dir: &Path,
    ev: &mut dyn FnMut(Ev),
) -> Result<(usize, usize), String> {
    let mut cmd = ytdlp(t);
    cmd.args([
        "-f",
        "140/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]",
        if playlist { "--yes-playlist" } else { "--no-playlist" },
        "--no-overwrites",
        "--encoding",
        "utf-8",
        "--windows-filenames",
        "--newline",
        "--progress",
        "--progress-template",
        "download:LMP %(progress._percent)s|%(info.title)s",
        "--print",
        "after_move:LMJ %(.{filepath,title,track,artist,creator,uploader,channel,album,thumbnail,id})j",
        // Yükləmədən əvvəl son fayl adı — artıq varsa ona toxunmuruq
        "--print",
        "video:LMF %(filename)s",
        "-P",
    ]);
    cmd.arg(dir).args(["-o", "%(title).150B.%(ext)s"]).arg(url);
    let mut child = hidden(&mut cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stderr = child.stderr.take().unwrap();
    let errs = std::thread::spawn(move || {
        let mut last = Vec::new();
        let mut r = BufReader::new(stderr);
        let mut raw = Vec::new();
        while matches!(r.read_until(b'\n', &mut raw), Ok(n) if n > 0) {
            let l = String::from_utf8_lossy(&raw).trim().to_string();
            if l.starts_with("ERROR") {
                last.push(l);
            }
            raw.clear();
        }
        last
    });
    let mut count = 0;
    let mut already = 0;
    let mut existing = std::collections::HashSet::new();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut raw = Vec::new();
    loop {
        raw.clear();
        // Bir səhv bayt oxumanı dayandırmasın deyə xam oxu + itkisiz çevirmə
        match out.read_until(b'\n', &mut raw) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&raw);
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some(rest) = line.strip_prefix("LMP ") {
            let (pct, title) = rest.split_once('|').unwrap_or((rest, ""));
            let p = pct
                .trim()
                .trim_end_matches('%')
                .trim()
                .parse::<f32>()
                .unwrap_or(0.0)
                .clamp(0.0, 100.0);
            ev(Ev::Progress(p / 100.0, title.to_string()));
        } else if let Some(f) = line.strip_prefix("LMF ") {
            if Path::new(f.trim()).exists() {
                existing.insert(PathBuf::from(f.trim()));
            }
        } else if let Some(js) = line.strip_prefix("LMJ ") {
            if let Ok(info) = serde_json::from_str::<Info>(js) {
                let fp = info.filepath.as_deref().map(Path::new);
                if fp.map(|p| existing.contains(p)).unwrap_or(false) {
                    // Artıq yüklənib: faylı yenidən yazmırıq (çalınırsa kəsilməsin)
                    already += 1;
                } else {
                    ev(Ev::Tagging);
                    if let Some(fp) = fp {
                        let _ = tag(fp, &info);
                    }
                    count += 1;
                    ev(Ev::File);
                }
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let errs = errs.join().unwrap_or_default();
    if !status.success() && count == 0 && already == 0 {
        let msg = errs
            .last()
            .cloned()
            .unwrap_or_else(|| format!("yt-dlp: {status}"));
        return Err(msg.trim_start_matches("ERROR: ").to_string());
    }
    Ok((count, already))
}

/// " - Topic" kanalları (YouTube Music) və "VEVO" sonluqları ifaçı adından təmizlənir.
fn clean_artist(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_suffix(" - Topic").unwrap_or(s);
    let s = s.strip_suffix("VEVO").unwrap_or(s);
    s.trim().to_string()
}

fn tag(path: &Path, info: &Info) -> Result<(), String> {
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::prelude::{Accessor, TagExt};
    use lofty::tag::Tag;

    let mut f = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let tt = f.primary_tag_type();
    if f.primary_tag().is_none() {
        f.insert_tag(Tag::new(tt));
    }
    let tag = f.primary_tag_mut().unwrap();

    let mut title = info
        .track
        .clone()
        .or_else(|| info.title.clone())
        .unwrap_or_default();
    let mut artist = info
        .artist
        .clone()
        .or_else(|| info.creator.clone())
        .or_else(|| {
            info.uploader
                .clone()
                .or_else(|| info.channel.clone())
                .map(|s| clean_artist(&s))
        })
        .unwrap_or_default();
    // "İfaçı - Ad" başlıqlarını ayır (rəsmi ifaçı yoxdursa)
    if info.artist.is_none() && info.track.is_none() {
        if let Some((a, b)) = title.split_once(" - ") {
            artist = a.trim().to_string();
            title = b.trim().to_string();
        }
    }
    // "(Official Video)" kimi əlavələri sil
    let title = strip_junk(&title);
    if !title.is_empty() {
        tag.set_title(title);
    }
    if !artist.is_empty() {
        tag.set_artist(artist);
    }
    if let Some(a) = info.album.clone().filter(|a| !a.is_empty()) {
        tag.set_album(a);
    }

    // Albom şəkli: əvvəl kvadrat YouTube Music üz qabığı, sonra adi miniatür (ortası kəsilir)
    let thumb_urls: Vec<String> = info
        .id
        .iter()
        .map(|id| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"))
        .chain(info.thumbnail.clone())
        .collect();
    for u in thumb_urls.iter().rev() {
        if let Ok(bytes) = fetch(u, &|_, _| {}) {
            if let Some(jpg) = square_cover(&bytes) {
                // Köhnə şəkilləri sil — təkrar yükləmədə ikinci şəkil yığılmasın
                while !tag.pictures().is_empty() {
                    tag.remove_picture(0);
                }
                tag.push_picture(
                    Picture::unchecked(jpg)
                        .pic_type(PictureType::CoverFront)
                        .mime_type(MimeType::Jpeg)
                        .build(),
                );
                break;
            }
        }
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(|e| e.to_string())
}

/// Kənarlardakı demək olar qara sətir/sütunları atır (hər tərəfdən ən çox 25%).
fn content_box(img: &image::DynamicImage) -> (u32, u32, u32, u32) {
    let g = img.to_luma8();
    let (w, h) = g.dimensions();
    let dark_row = |y: u32| {
        let (mut sum, mut max) = (0u32, 0u8);
        for x in (0..w).step_by(2) {
            let v = g.get_pixel(x, y)[0];
            sum += v as u32;
            max = max.max(v);
        }
        sum / w.div_ceil(2) < 18 && max < 60
    };
    let dark_col = |x: u32| {
        let (mut sum, mut max) = (0u32, 0u8);
        for y in (0..h).step_by(2) {
            let v = g.get_pixel(x, y)[0];
            sum += v as u32;
            max = max.max(v);
        }
        sum / h.div_ceil(2) < 18 && max < 60
    };
    let (mut y0, mut y1, mut x0, mut x1) = (0, h, 0, w);
    while y0 < h / 4 && dark_row(y0) {
        y0 += 1;
    }
    while y1 > h - h / 4 && dark_row(y1 - 1) {
        y1 -= 1;
    }
    while x0 < w / 4 && dark_col(x0) {
        x0 += 1;
    }
    while x1 > w - w / 4 && dark_col(x1 - 1) {
        x1 -= 1;
    }
    (x0, y0, x1, y1)
}

pub fn square_cover(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    if img.width() < 50 || img.height() < 50 {
        return None;
    }
    // Miniatürün içindəki qara zolaqları (letterbox) kəs
    let (x0, y0, x1, y1) = content_box(&img);
    let img = img.crop_imm(x0, y0, x1 - x0, y1 - y0);
    let (w, h) = (img.width(), img.height());
    // hqdefault-da yuxarı/aşağı qara zolaqlar olur — onları da kəsən mərkəzi kvadrat
    let side = w.min(h).min((w as f32 * 0.5625) as u32);
    let img = img
        .crop_imm((w - side) / 2, (h - side) / 2, side, side)
        .resize(600, 600, image::imageops::FilterType::Triangle);
    let mut out = std::io::Cursor::new(Vec::new());
    img.to_rgb8()
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_cover() {
        let src = "/tmp/lmtest/music/The Midnight - Sunset.m4a";
        if !Path::new(src).exists() {
            return;
        }
        let tmp = std::env::temp_dir().join("lm_yt_test.m4a");
        std::fs::copy(src, &tmp).unwrap();
        let info = Info {
            title: Some("Aygün Kazımova - Gəl (Official Video)".into()),
            uploader: Some("AygunKazimovaVEVO".into()),
            ..Default::default()
        };
        tag(&tmp, &info).unwrap();
        let t = crate::library::read_track(&tmp, "x".into(), 0, 0);
        assert_eq!(t.title, "Gəl");
        assert_eq!(t.artist, "Aygün Kazımova");

        let info2 = Info {
            title: Some("Sakit gecə".into()),
            channel: Some("Röya - Topic".into()),
            ..Default::default()
        };
        tag(&tmp, &info2).unwrap();
        let t = crate::library::read_track(&tmp, "x".into(), 0, 0);
        assert_eq!(
            (t.title.as_str(), t.artist.as_str()),
            ("Sakit gecə", "Röya")
        );

        // 16:9 miniatür → 600x600 kvadrat JPEG
        let img =
            image::RgbImage::from_fn(1280, 720, |x, _| image::Rgb([(x % 255) as u8, 80, 120]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let jpg = square_cover(png.get_ref()).unwrap();
        let back = image::load_from_memory(&jpg).unwrap();
        assert_eq!((back.width(), back.height()), (600, 600));
        let _ = std::fs::remove_file(tmp);
    }

    #[test]
    fn trims_letterbox() {
        // 640x480 miniatür: yuxarı/aşağı 60px qara, ortada 16:9 şəkil
        let img = image::RgbImage::from_fn(640, 480, |x, y| {
            if !(60..420).contains(&y) { image::Rgb([0, 0, 0]) } else { image::Rgb([200, (x % 200) as u8, 90]) }
        });
        let d = image::DynamicImage::ImageRgb8(img);
        assert_eq!(content_box(&d), (0, 60, 640, 420));
        let mut png = std::io::Cursor::new(Vec::new());
        d.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let out = image::load_from_memory(&square_cover(png.get_ref()).unwrap()).unwrap().to_luma8();
        // nəticədə qara zolaq qalmamalıdır
        let top: u32 = (0..600).map(|x| out.get_pixel(x, 2)[0] as u32).sum::<u32>() / 600;
        assert!(top > 60, "top row still dark: {top}");
    }
}

#[cfg(test)]
mod unpacked_tests {
    #[test]
    fn installs_zip_and_replaces_old() {
        let Ok(zip) = std::fs::read("/tmp/ytzip/y.zip") else { return };
        let d = std::env::temp_dir().join("lm-ytwin-test");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        super::install_zip(&d, zip.clone(), Some("v1")).unwrap();
        assert!(super::unpacked_ytdlp(&d).is_some());
        assert!(d.join("yt-dlp-win/_internal").is_dir());
        super::install_zip(&d, zip, Some("v2")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("yt-dlp-win/VERSION")).unwrap(), "v2");
        assert!(!d.join("yt-dlp-win.tmp").exists() && !d.join("yt-dlp-win.old").exists());
    }
}
