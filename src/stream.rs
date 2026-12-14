//! YouTube-u yükləmədən dinləmək.
//!
//! - `list`: pleylist linkindən mahnı siyahısı (yt-dlp --flat-playlist, sürətlidir)
//! - `resolve`: mahnının birbaşa səs linki (M4A/AAC, format 140)
//! - `HttpStream`: həmin linki hissə-hissə (Range) yaddaşa endirən oxuyucu. Rodio/Symphonia
//!   onu fayl kimi oxuyur; diskə heç nə yazılmır. Endirilməmiş yerə keçid (seek) olsa,
//!   oxuyucu o hissə gələnə qədər gözləyir.

use crate::state::{OnlineEntry, OnlineList};
use std::io::{Read, Seek, SeekFrom};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Bir Range sorğusunun ölçüsü. YouTube böyük tək sorğuları yavaşladır.
const CHUNK: u64 = 1024 * 1024;
/// İlk sorğu kiçik: səs daha tez başlasın (YouTube-da ~16 s səs)
const FIRST: u64 = 256 * 1024;

pub fn is_online(rel: &str) -> bool {
    rel.starts_with("yt:")
}

pub fn video_id(rel: &str) -> Option<&str> {
    rel.strip_prefix("yt:")
}

pub fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

// ------------------------------------------------------------ yt-dlp

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct FlatEntry {
    id: Option<String>,
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    duration: Option<f64>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Flat {
    id: Option<String>,
    title: Option<String>,
    channel: Option<String>,
    uploader: Option<String>,
    duration: Option<f64>,
    entries: Option<Vec<FlatEntry>>,
}

fn entry(id: String, title: Option<String>, ch: Option<String>, dur: Option<f64>) -> OnlineEntry {
    let (title, artist) =
        crate::youtube::nice_title(title.as_deref().unwrap_or(&id), ch.as_deref());
    OnlineEntry {
        id,
        title,
        artist,
        secs: dur.unwrap_or(0.0),
    }
}

/// Pleylist (və ya tək video) linkindən siyahı. Bir neçə saniyə çəkir — arxa axında çağır.
pub fn list(url: &str, msg: &dyn Fn(&str)) -> Result<OnlineList, String> {
    let tools = crate::youtube::ensure_tools(msg)?;
    msg(crate::i18n::t("Siyahı alınır…", "Getting the list…"));
    let t = std::time::Instant::now();
    let mut cmd = crate::youtube::ytdlp(&tools);
    cmd.args(["--flat-playlist", "-J", "--encoding", "utf-8", "--yes-playlist"]);
    // YouTube "Mix" (list=RD…) sonsuzdur: yt-dlp yüzlərlə səhifə gəzirdi (742 mahnı ~30 s).
    // İlk 200 mahnı kifayətdir (~13 saat).
    if url.contains("list=RD") {
        cmd.args(["--lazy-playlist", "-I", ":200"]);
    }
    let out = cmd
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(last_error(&out.stderr));
    }
    let f: Flat = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let entries: Vec<OnlineEntry> = match f.entries {
        Some(list) => list
            .into_iter()
            .filter_map(|e| {
                let id = e.id?;
                // Silinmiş / gizli videolar siyahıda başlıqla qalır
                let t = e.title.clone().unwrap_or_default();
                if t == "[Deleted video]" || t == "[Private video]" {
                    return None;
                }
                Some(entry(id, e.title, e.channel.or(e.uploader), e.duration))
            })
            .collect(),
        None => f
            .id
            .clone()
            .map(|id| vec![entry(id, f.title.clone(), f.channel.clone().or(f.uploader.clone()), f.duration)])
            .unwrap_or_default(),
    };
    crate::applog::line(&format!(
        "siyahı: {} mahnı, {:.1}s",
        entries.len(),
        t.elapsed().as_secs_f32()
    ));
    if entries.is_empty() {
        return Err(crate::i18n::t("Pleylist boşdur", "The playlist is empty").into());
    }
    Ok(OnlineList {
        url: url.to_string(),
        title: f.title.unwrap_or_else(|| "YouTube".into()),
        entries,
    })
}

/// Mahnının birbaşa səs linki (bir neçə saat etibarlıdır).
/// Sürətli yol: yalnız android_vr müştərisi, veb-səhifə və konfiqurasiya endirilmir
/// (JavaScript/Deno lazım olmur). Bəzi videolarda alınmır — onda adi yola keçilir.
const FAST_ARGS: [&str; 2] = [
    "--extractor-args",
    "youtube:player_client=android_vr;player_skip=webpage,configs",
];
static FAST_FAILS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Sürətli yol ardıcıl 3 dəfə alınmasa, bu sessiyada daha sınanmır (vaxt itirməsin).
pub fn fast_enabled() -> bool {
    FAST_FAILS.load(std::sync::atomic::Ordering::Relaxed) < 3
}

pub fn fast_result(ok: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if ok {
        FAST_FAILS.store(0, Relaxed);
    } else {
        FAST_FAILS.fetch_add(1, Relaxed);
    }
}

fn resolve_with(id: &str, fast: bool) -> Result<String, String> {
    let tools = crate::youtube::ensure_tools(&|_| {})?;
    let mut cmd = crate::youtube::ytdlp(&tools);
    if fast {
        cmd.args(FAST_ARGS);
    }
    let out = cmd
        .args([
            "-f",
            "140/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]",
            "-g",
            "--no-playlist",
            "--encoding",
            "utf-8",
        ])
        .arg(watch_url(id))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(last_error(&out.stderr));
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("http"))
        .map(String::from)
        .ok_or_else(|| crate::i18n::t("Səs linki tapılmadı", "No audio link found").into())
}

/// Linki al və dərhal aç. Əvvəl sürətli yol, alınmasa (və ya link açılmasa) adi yol.
/// Hər mərhələnin vaxtı loga yazılır.
pub fn resolve_open(id: &str) -> Result<(String, HttpStream), String> {
    let t = std::time::Instant::now();
    if fast_enabled() {
        if let Ok(u) = resolve_with(id, true) {
            let r = t.elapsed();
            if let Ok(s) = HttpStream::open(&u) {
                fast_result(true);
                crate::applog::line(&format!(
                    "onlayn {id}: link {:.1}s (sürətli), açılış {:.1}s",
                    r.as_secs_f32(),
                    (t.elapsed() - r).as_secs_f32()
                ));
                return Ok((u, s));
            }
        }
        fast_result(false);
    }
    let t2 = std::time::Instant::now();
    let u = resolve_with(id, false)?;
    let r = t2.elapsed();
    let s = HttpStream::open(&u)?;
    crate::applog::line(&format!(
        "onlayn {id}: link {:.1}s (adi; sürətli cəhd {:.1}s), açılış {:.1}s",
        r.as_secs_f32(),
        (t2 - t).as_secs_f32(),
        (t2.elapsed() - r).as_secs_f32()
    ));
    Ok((u, s))
}

/// Qabaqcadan alınmaqda olan linklər. Play basılanda link hələ alınırsa, ikinci yt-dlp
/// prosesi başlatmaq əvəzinə həmin nəticə gözlənilir (paralel proseslər bir-birini yavaşladırdı).
static PENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());
static READY: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static READY_CV: Condvar = Condvar::new();

fn finish_pending(id: &str, url: Option<&str>) {
    if let Ok(mut p) = PENDING.lock() {
        p.retain(|x| x != id);
    }
    if let Ok(mut r) = READY.lock() {
        if let Some(u) = url {
            r.retain(|(x, _)| x != id);
            r.push((id.to_string(), u.to_string()));
            let n = r.len();
            if n > 64 {
                r.drain(..n - 64);
            }
        }
    }
    READY_CV.notify_all();
}

/// Bu mahnının linki qabaqcadan alınırsa, hazır olana qədər (ən çox `max`) gözlə.
pub fn wait_prefetched(id: &str, max: Duration) -> Option<String> {
    let t = std::time::Instant::now();
    let mut r = READY.lock().ok()?;
    loop {
        if let Some((_, u)) = r.iter().find(|(x, _)| x == id) {
            return Some(u.clone());
        }
        let pending = PENDING.lock().map(|p| p.iter().any(|x| x == id)).unwrap_or(false);
        let left = max.checked_sub(t.elapsed())?;
        if !pending {
            return None;
        }
        r = READY_CV.wait_timeout(r, left.min(Duration::from_millis(250))).ok()?.0;
    }
}

/// Bir neçə mahnının linkini bir yt-dlp çağırışında al (hər işə salma Windows-da 1-3 s çəkir).
/// yt-dlp onları sıra ilə həll edir; hər link hazır olan kimi `each` çağırılır — növbəti
/// mahnı bütün dəstənin bitməsini gözləmir.
pub fn resolve_many(ids: &[String], each: impl Fn(String, Result<String, String>)) {
    use std::io::BufRead;
    if let Ok(mut p) = PENDING.lock() {
        p.extend(ids.iter().cloned());
    }
    let mut left: Vec<String> = ids.to_vec();
    let run = |left: &mut Vec<String>| -> Result<(), String> {
        let tools = crate::youtube::ensure_tools(&|_| {})?;
        let t = std::time::Instant::now();
        let mut base = crate::youtube::ytdlp(&tools);
        if fast_enabled() {
            base.args(FAST_ARGS);
        }
        let mut child = base
            .args([
                "-f",
                "140/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]",
                "--no-playlist",
                "--ignore-errors",
                "--encoding",
                "utf-8",
                "-O",
                "%(id)s %(url)s",
            ])
            .args(ids.iter().map(|id| watch_url(id)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(out) = child.stdout.take() {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if let Some((id, u)) = line.trim().split_once(' ') {
                    if u.starts_with("http") {
                        finish_pending(id, Some(u));
                        crate::applog::line(&format!(
                            "qabaqcadan {id}: {:.1}s",
                            t.elapsed().as_secs_f32()
                        ));
                        left.retain(|x| x != id);
                        each(id.to_string(), Ok(u.to_string()));
                    }
                }
            }
        }
        let _ = child.wait();
        Ok(())
    };
    let err = run(&mut left).err().unwrap_or_else(|| "no url".into());
    for id in left {
        finish_pending(&id, None);
        each(id, Err(err.clone()));
    }
}

fn last_error(stderr: &[u8]) -> String {
    let s = String::from_utf8_lossy(stderr);
    s.lines()
        .rev()
        .find(|l| l.contains("ERROR"))
        .or_else(|| s.lines().rev().find(|l| !l.trim().is_empty()))
        .unwrap_or("yt-dlp")
        .trim_start_matches("ERROR: ")
        .to_string()
}

// ------------------------------------------------------------ HTTP oxuyucu

struct Buf {
    data: Vec<u8>,
    done: bool,
    error: Option<String>,
}

struct Shared {
    buf: Mutex<Buf>,
    cv: Condvar,
    cancel: AtomicBool,
    /// Eyni endirməni oxuyan HttpStream sayı (sonuncu bağlananda endirmə dayanır)
    handles: std::sync::atomic::AtomicUsize,
}

/// Arxa axında endirilən səs faylı; `Read + Seek` kimi dekoderə verilir.
pub struct HttpStream {
    shared: Arc<Shared>,
    len: u64,
    pos: u64,
}

impl HttpStream {
    /// İlk hissəni endirir (ölçünü öyrənmək üçün), qalanını arxa axına verir.
    pub fn open(url: &str) -> Result<HttpStream, String> {
        let (first, len) = get_range(url, 0, FIRST - 1)?;
        let shared = Arc::new(Shared {
            buf: Mutex::new(Buf {
                done: first.len() as u64 >= len,
                data: {
                    let mut v = Vec::with_capacity(len as usize);
                    v.extend_from_slice(&first);
                    v
                },
                error: None,
            }),
            cv: Condvar::new(),
            cancel: AtomicBool::new(false),
            handles: std::sync::atomic::AtomicUsize::new(1),
        });
        let s = shared.clone();
        let url = url.to_string();
        std::thread::spawn(move || fill(&s, &url, len));
        Ok(HttpStream {
            shared,
            len,
            pos: 0,
        })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    /// Eyni endirmənin yeni oxuyucusu (başdan). Geri/irəli keçid üçün dekoder yenidən qurulur,
    /// artıq endirilmiş hissə yenidən endirilmir.
    pub fn reopen(&self) -> HttpStream {
        self.shared.handles.fetch_add(1, Ordering::SeqCst);
        HttpStream {
            shared: self.shared.clone(),
            len: self.len,
            pos: 0,
        }
    }
}

fn fill(s: &Shared, url: &str, len: u64) {
    loop {
        if s.cancel.load(Ordering::Relaxed) {
            return;
        }
        let have = {
            let b = s.buf.lock().unwrap();
            if b.done {
                return;
            }
            b.data.len() as u64
        };
        let end = (have + CHUNK - 1).min(len - 1);
        // Şəbəkə xətasında bir neçə dəfə təkrar yoxla
        let mut res = Err(String::new());
        for attempt in 0..3 {
            res = get_range(url, have, end).map(|r| r.0);
            if res.is_ok() || s.cancel.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(400 * (attempt + 1)));
        }
        let mut b = s.buf.lock().unwrap();
        match res {
            Ok(bytes) if !bytes.is_empty() => {
                b.data.extend_from_slice(&bytes);
                if b.data.len() as u64 >= len {
                    b.done = true;
                }
            }
            Ok(_) => b.done = true,
            Err(e) => {
                b.error = Some(e);
                b.done = true;
            }
        }
        s.cv.notify_all();
        if b.done {
            return;
        }
    }
}

/// [start, end] baytlarını endirir; (məlumat, faylın tam ölçüsü).
fn get_range(url: &str, start: u64, end: u64) -> Result<(Vec<u8>, u64), String> {
    let resp = ureq::get(url)
        .header("Range", &format!("bytes={start}-{end}"))
        .header("User-Agent", "Mozilla/5.0")
        .call()
        .map_err(|e| e.to_string())?;
    if resp.status().as_u16() == 200 && start > 0 {
        return Err("server ignored Range".into());
    }
    let total = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .or_else(|| {
            resp.headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
        })
        .ok_or("no length")?;
    let mut data = Vec::with_capacity((end - start + 1) as usize);
    resp.into_body()
        .into_reader()
        .take(end - start + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    Ok((data, total))
}

impl Read for HttpStream {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.len || out.is_empty() {
            return Ok(0);
        }
        let mut b = self.shared.buf.lock().unwrap();
        // Lazım olan hissə endirilənə qədər gözlə
        while (b.data.len() as u64) <= self.pos && !b.done {
            b = self.shared.cv.wait(b).unwrap();
        }
        let have = b.data.len() as u64;
        if have <= self.pos {
            return match &b.error {
                Some(e) => Err(std::io::Error::other(e.clone())),
                None => Ok(0),
            };
        }
        let n = ((have - self.pos) as usize).min(out.len());
        let p = self.pos as usize;
        out[..n].copy_from_slice(&b.data[p..p + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for HttpStream {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let p = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::End(d) => self.len as i64 + d,
            SeekFrom::Current(d) => self.pos as i64 + d,
        };
        if p < 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "seek before start",
            ));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

impl Drop for HttpStream {
    fn drop(&mut self) {
        if self.shared.handles.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.shared.cancel.store(true, Ordering::Relaxed);
            self.shared.cv.notify_all();
        }
    }
}

// ------------------------------------------------------------ internet radiosu

/// Radio stansiyası "radio:<url>" kimi növbədə saxlanır.
pub fn is_radio(rel: &str) -> bool {
    rel.starts_with("radio:")
}

pub fn radio_url(rel: &str) -> Option<&str> {
    rel.strip_prefix("radio:")
}

/// Bufer limiti: radio saatlarla çalsa da yaddaş artmır.
const RADIO_BUF: usize = 512 * 1024;

struct RadioBuf {
    data: std::collections::VecDeque<u8>,
    done: bool,
    error: Option<String>,
}

struct RadioShared {
    buf: Mutex<RadioBuf>,
    cv: Condvar,
    cancel: AtomicBool,
}

/// Sonu olmayan axın (Read). Geri çəkmək olmur; yaddaş sabitdir.
pub struct RadioStream {
    shared: Arc<RadioShared>,
    pos: u64,
}

impl RadioStream {
    /// Stansiyaya qoşulur; (axın, dekoder üçün format işarəsi).
    pub fn open(url: &str) -> Result<(RadioStream, Option<&'static str>), String> {
        let url = resolve_playlist(url)?;
        let resp = ureq::get(&url)
            .header("User-Agent", "LiteMusic/1.0")
            .header("Icy-MetaData", "0")
            .call()
            .map_err(|e| e.to_string())?;
        let ctype = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let hint = if ctype.contains("aac") {
            Some("aac")
        } else if ctype.contains("ogg") {
            Some("ogg")
        } else if ctype.contains("flac") {
            Some("flac")
        } else if ctype.contains("mpeg") || ctype.contains("mp3") {
            Some("mp3")
        } else {
            None
        };
        let shared = Arc::new(RadioShared {
            buf: Mutex::new(RadioBuf {
                data: std::collections::VecDeque::with_capacity(RADIO_BUF),
                done: false,
                error: None,
            }),
            cv: Condvar::new(),
            cancel: AtomicBool::new(false),
        });
        let sh = shared.clone();
        let mut reader = resp.into_body().into_reader();
        std::thread::spawn(move || {
            let mut chunk = vec![0u8; 16 * 1024];
            loop {
                if sh.cancel.load(Ordering::Relaxed) {
                    return;
                }
                let r = reader.read(&mut chunk);
                let mut b = sh.buf.lock().unwrap();
                match r {
                    Ok(0) => b.done = true,
                    Ok(n) => {
                        // Bufer dolubsa oxuyucunu gözlə
                        while b.data.len() + n > RADIO_BUF && !sh.cancel.load(Ordering::Relaxed) {
                            b = sh.cv.wait(b).unwrap();
                        }
                        b.data.extend(&chunk[..n]);
                    }
                    Err(e) => {
                        b.error = Some(e.to_string());
                        b.done = true;
                    }
                }
                sh.cv.notify_all();
                if b.done {
                    return;
                }
            }
        });
        Ok((RadioStream { shared, pos: 0 }, hint))
    }
}

/// .pls / .m3u linkləri: içindəki ilk axın linkini götür.
fn resolve_playlist(url: &str) -> Result<String, String> {
    let lower = url.to_ascii_lowercase();
    let path = lower.split('?').next().unwrap_or("");
    if !(path.ends_with(".pls") || path.ends_with(".m3u") || path.ends_with(".m3u8")) {
        return Ok(url.to_string());
    }
    let text = ureq::get(url)
        .call()
        .map_err(|e| e.to_string())?
        .into_body()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    text.lines()
        .map(str::trim)
        .find_map(|l| {
            let l = l.split_once('=').filter(|(k, _)| k.to_ascii_lowercase().starts_with("file")).map(|(_, v)| v).unwrap_or(l);
            l.starts_with("http").then(|| l.to_string())
        })
        .ok_or_else(|| crate::i18n::t("Pleylistdə axın linki yoxdur", "No stream link in the playlist").into())
}

impl Read for RadioStream {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let mut b = self.shared.buf.lock().unwrap();
        while b.data.is_empty() && !b.done {
            b = self.shared.cv.wait(b).unwrap();
        }
        if b.data.is_empty() {
            return match &b.error {
                Some(e) => Err(std::io::Error::other(e.clone())),
                None => Ok(0),
            };
        }
        let n = b.data.len().min(out.len());
        for (i, v) in b.data.drain(..n).enumerate() {
            out[i] = v;
        }
        self.pos += n as u64;
        self.shared.cv.notify_all();
        Ok(n)
    }
}

impl Seek for RadioStream {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        // Yalnız "harada yam?" sualı dəstəklənir
        match to {
            SeekFrom::Current(0) => Ok(self.pos),
            _ => Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "radio stream")),
        }
    }
}

impl Drop for RadioStream {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
        self.shared.cv.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    /// Range dəstəkləyən kiçik test serveri.
    fn serve(body: Vec<u8>) -> String {
        serve_slow(body, 0)
    }

    /// Hər sorğuya `delay_ms` gecikmə (yavaş şəbəkə).
    fn serve_slow(body: Vec<u8>, delay_ms: u64) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let body = body.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(delay_ms));
                    let mut req = [0u8; 4096];
                    let n = s.read(&mut req).unwrap_or(0);
                    let req = String::from_utf8_lossy(&req[..n]).to_lowercase();
                    let (a, b) = req
                        .lines()
                        .find_map(|l| l.strip_prefix("range: bytes="))
                        .and_then(|r| r.split_once('-'))
                        .map(|(a, b)| (a.trim().parse::<usize>().unwrap(), b.trim().parse::<usize>().unwrap()))
                        .unwrap_or((0, body.len() - 1));
                    let b = b.min(body.len() - 1);
                    let part = &body[a..=b];
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {a}-{b}/{}\r\nConnection: close\r\n\r\n",
                        part.len(),
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes());
                    let _ = s.write_all(part);
                });
            }
        });
        format!("http://{addr}/a.m4a")
    }

    #[test]
    fn reads_and_seeks_across_chunks() {
        let body: Vec<u8> = (0..(CHUNK as usize * 3 + 12345)).map(|i| (i % 251) as u8).collect();
        let url = serve(body.clone());
        let mut s = HttpStream::open(&url).unwrap();
        assert_eq!(s.len(), body.len() as u64);
        // sona yaxın yerə keç — endirilənə qədər gözləməlidir
        s.seek(SeekFrom::End(-100)).unwrap();
        let mut tail = Vec::new();
        s.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, body[body.len() - 100..]);
        s.seek(SeekFrom::Start(0)).unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        assert_eq!(all, body);
    }

    #[test]
    fn radio_stream_reads_continuously() {
        // 2 MB "radio" axını: bufer 512 KB-dan böyük olmamalı, bütün baytlar gəlməli
        use std::net::TcpListener;
        let body: Vec<u8> = (0..2_000_000).map(|i| (i % 253) as u8).collect();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let b2 = body.clone();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = s.read(&mut req);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(&b2);
        });
        let (mut r, hint) = RadioStream::open(&format!("http://{addr}/live")).unwrap();
        assert_eq!(hint, Some("mp3"));
        std::thread::sleep(Duration::from_millis(300));
        assert!(r.shared.buf.lock().unwrap().data.len() <= RADIO_BUF);
        let mut got = Vec::new();
        r.read_to_end(&mut got).unwrap();
        assert_eq!(got, body);
        assert!(r.seek(SeekFrom::Start(0)).is_err());
        assert_eq!(r.seek(SeekFrom::Current(0)).unwrap(), body.len() as u64);
    }

    #[test]
    fn decodes_mp3_radio() {
        use std::net::TcpListener;
        let Ok(body) = std::fs::read("/tmp/lmtest/radio-test.mp3") else { return };
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut req = [0u8; 2048];
            let _ = s.read(&mut req);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\n\r\n");
            let _ = s.write_all(&body);
        });
        let (r, hint) = RadioStream::open(&format!("http://{addr}/stream")).unwrap();
        let mut b = rodio::decoder::DecoderBuilder::new().with_data(r).with_seekable(false);
        if let Some(h) = hint {
            b = b.with_hint(h);
        }
        let dec = b.build().unwrap();
        let n = dec.take(44100 * 2).count();
        assert!(n > 40000, "decoded {n}");
    }

    #[test]
    fn decodes_m4a_from_stream() {
        // Test mahnısı varsa: HTTP üzərindən dekoder qurulub səs çıxmalıdır
        let Ok(bytes) = std::fs::read("/tmp/lmtest/stream-test.m4a") else {
            return;
        };
        let url = serve(bytes);
        let s = HttpStream::open(&url).unwrap();
        let len = s.len();
        let dec = rodio::decoder::DecoderBuilder::new()
            .with_data(s)
            .with_byte_len(len)
            .with_hint("m4a")
            .with_seekable(true)
            .build()
            .unwrap();
        let mut dec = dec;
        let n = (&mut dec).take(44100).count();
        assert!(n > 1000, "decoded {n} samples");
        // Fragmentli MP4-də (YouTube formatı) irəli keçid: endirilməmiş hissəni gözləməlidir
        use rodio::Source;
        dec.try_seek(Duration::from_secs(120)).unwrap();
        let n = (&mut dec).take(44100).count();
        assert!(n > 1000, "after seek decoded {n} samples");
    }

    #[test]
    #[ignore]
    fn startup_time_fragmented() {
        for f in ["/tmp/lmtest/frag.m4a", "/tmp/lmtest/stream-test.m4a", "/tmp/lmtest/plain.m4a"] {
            let Ok(body) = std::fs::read(f) else { continue };
            for seekable in [true, false] {
                let url = serve_slow(body.clone(), 700);
                let t = std::time::Instant::now();
                let s = HttpStream::open(&url).unwrap();
                let len = s.len();
                let d = rodio::decoder::DecoderBuilder::new()
                    .with_data(s)
                    .with_byte_len(len)
                    .with_hint("m4a")
                    .with_seekable(seekable)
                    .build();
                println!("{f} seekable={seekable}: {:?} ok={}", t.elapsed(), d.is_ok());
            }
        }
    }

    #[test]
    fn fragmented_m4a_starts_early_and_seeks_by_reopen() {
        use rodio::Source;
        let Ok(body) = std::fs::read("/tmp/lmtest/frag.m4a") else { return };
        // Hər sorğu 300 ms: tam fayl ~4 sorğudur
        let url = serve_slow(body, 300);
        let t = std::time::Instant::now();
        let s = HttpStream::open(&url).unwrap();
        let keep = s.reopen();
        let dec = rodio::decoder::DecoderBuilder::new()
            .with_data(s)
            .with_byte_len(keep.len())
            .with_hint("m4a")
            .with_seekable(false)
            .build()
            .unwrap();
        let first: Vec<_> = dec.take(4410).collect();
        assert_eq!(first.len(), 4410);
        // Yalnız ilk hissə endirilib dekoder başlamalıdır (tam fayl üçün ~1.2 s+ lazım olardı)
        assert!(t.elapsed() < Duration::from_millis(900), "{:?}", t.elapsed());
        // irəli keçid, sonra geri — hər dəfə yeni dekoder eyni endirmə üzərində
        for secs in [180u64, 30, 200, 5] {
            let mut d = rodio::decoder::DecoderBuilder::new()
                .with_data(keep.reopen())
                .with_byte_len(keep.len())
                .with_hint("m4a")
                .with_seekable(false)
                .build()
                .unwrap();
            d.try_seek(Duration::from_secs(secs)).unwrap();
            let n = d.by_ref().take(44100).count();
            assert_eq!(n, 44100, "seek {secs}");
        }
    }
}
