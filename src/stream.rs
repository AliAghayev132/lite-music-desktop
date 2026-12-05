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
    let out = crate::youtube::ytdlp(&tools)
        .args(["--flat-playlist", "-J", "--encoding", "utf-8", "--yes-playlist"])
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
pub fn resolve(id: &str) -> Result<String, String> {
    let tools = crate::youtube::ensure_tools(&|_| {})?;
    let out = crate::youtube::ytdlp(&tools)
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
        let (first, len) = get_range(url, 0, CHUNK - 1)?;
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
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let body = body.clone();
                std::thread::spawn(move || {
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
}
