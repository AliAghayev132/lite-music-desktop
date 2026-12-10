//! Telefondan idarə: eyni Wi-Fi şəbəkəsində Lite Music (Android) bu kompüteri idarə edir.
//!
//! - UDP 47921: telefon "LITEMUSIC?" yayımlayır, kompüter "LITEMUSIC|ad|port" cavab verir.
//! - HTTP 47920: JSON API. İlk dəfə telefon Ayarlarda görünən 6 rəqəmli kodu daxil edir,
//!   kompüter ona açar (token) verir; sonrakı bütün sorğular bu açarla gəlir.
//! - Varsayılan olaraq söndürülüb; yalnız yerli şəbəkə ünvanlarından gələn sorğular qəbul olunur.
//!
//! Server ayrı axındadır; proqramın vəziyyəti isə yalnız əsas axında oxunur/dəyişir, ona görə
//! sorğular kanal ilə əsas axına ötürülür və cavab gözlənilir.

use std::collections::VecDeque;
use std::io::Read;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const HTTP_PORT: u16 = 47920;
pub const UDP_PORT: u16 = 47921;

/// Əsas axına gedən sorğu.
pub enum Req {
    State,
    Tracks,
    Queue,
    /// Albom şəkli: (rel, ölçü) → əsas axın Track və kökü qaytarır, şəkli server axını hazırlayır
    Art(String),
    Cmd(Cmd),
}

#[derive(serde::Deserialize, Debug)]
#[serde(tag = "c", rename_all = "lowercase")]
pub enum Cmd {
    Toggle,
    Next,
    Prev,
    Seek { v: f64 },
    Vol { v: f32 },
    Mute,
    Shuffle,
    Repeat,
    Play { rels: Vec<String>, i: usize },
    Jump { i: usize },
}

pub enum Resp {
    Json(String),
    Art(Option<(crate::library::Track, std::path::PathBuf)>),
}

pub struct Job {
    pub req: Req,
    pub reply: Sender<Resp>,
}

/// Server və əsas axının paylaşdığı vəziyyət.
struct Shared {
    pin: String,
    tokens: Vec<String>,
    /// Səhv kod cəhdləri (vaxt) — kobud güc hücumuna qarşı
    fails: VecDeque<Instant>,
    /// Yeni cütləşmə oldu — Ayarlarda yadda saxlanmalıdır
    paired: bool,
}

pub struct Remote {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    pub rx: Receiver<Job>,
    pub port: u16,
}

fn random_hex(n: usize) -> String {
    (0..n).map(|_| format!("{:x}", fastrand::u8(0..16))).collect()
}

pub fn new_pin() -> String {
    format!("{:06}", fastrand::u32(0..1_000_000))
}

/// Yalnız yerli şəbəkə (və bu kompüter) ünvanlarına icazə.
fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        IpAddr::V6(v) => {
            v.is_loopback()
                || (v.segments()[0] & 0xfe00) == 0xfc00
                || (v.segments()[0] & 0xffc0) == 0xfe80
                || v.to_ipv4_mapped().map(|m| m.is_private() || m.is_loopback()).unwrap_or(false)
        }
    }
}

/// Kompüterin adı (telefonda göstərmək üçün).
pub fn host_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Lite Music PC".into())
}

/// Bu kompüterin yerli IP ünvanı (Ayarlarda göstərilir). Heç nə göndərilmir.
pub fn local_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.255.255:9").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_unspecified())
}

impl Remote {
    pub fn start(pin: String, tokens: Vec<String>, ctx: eframe::egui::Context) -> Result<Remote, String> {
        // Port məşğuldursa növbətiləri yoxla
        let mut server = None;
        let mut port = HTTP_PORT;
        for p in HTTP_PORT..HTTP_PORT + 10 {
            if let Ok(s) = tiny_http::Server::http(("0.0.0.0", p)) {
                server = Some(s);
                port = p;
                break;
            }
        }
        let server = Arc::new(server.ok_or("port")?);
        let shared = Arc::new(Mutex::new(Shared {
            pin,
            tokens,
            fails: VecDeque::new(),
            paired: false,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel::<Job>();

        // HTTP
        {
            let server = server.clone();
            let shared = shared.clone();
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let Ok(Some(rq)) = server.recv_timeout(Duration::from_millis(500)) else {
                        continue;
                    };
                    // Hər sorğu öz axınında (şəkil hazırlamaq vaxt ala bilər)
                    let shared = shared.clone();
                    let tx = tx.clone();
                    let ctx = ctx.clone();
                    std::thread::spawn(move || handle(rq, &shared, &tx, &ctx));
                }
            });
        }

        // UDP kəşf
        {
            let stop = stop.clone();
            let name = host_name();
            std::thread::spawn(move || {
                let Ok(sock) = UdpSocket::bind(("0.0.0.0", UDP_PORT)) else { return };
                let _ = sock.set_read_timeout(Some(Duration::from_millis(500)));
                let mut buf = [0u8; 64];
                while !stop.load(Ordering::Relaxed) {
                    let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
                    if !is_local(from.ip()) || &buf[..n.min(10)] != b"LITEMUSIC?" {
                        continue;
                    }
                    let reply = format!("LITEMUSIC|{name}|{port}");
                    let _ = sock.send_to(reply.as_bytes(), from);
                }
            });
        }

        Ok(Remote {
            shared,
            stop,
            rx,
            port,
        })
    }

    pub fn set_pin(&self, pin: String) {
        self.shared.lock().unwrap().pin = pin;
    }

    /// Yeni cütləşmə olubsa açarlar siyahısı (yadda saxlamaq üçün).
    pub fn take_paired(&self) -> Option<Vec<String>> {
        let mut s = self.shared.lock().unwrap();
        if s.paired {
            s.paired = false;
            Some(s.tokens.clone())
        } else {
            None
        }
    }

    pub fn clear_tokens(&self) {
        self.shared.lock().unwrap().tokens.clear();
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn header(name: &str, value: &str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()).unwrap()
}

fn respond(rq: tiny_http::Request, code: u16, ctype: &str, body: Vec<u8>) {
    let r = tiny_http::Response::from_data(body)
        .with_status_code(code)
        .with_header(header("Content-Type", ctype))
        .with_header(header("Cache-Control", "no-store"));
    let _ = rq.respond(r);
}

fn json(rq: tiny_http::Request, code: u16, body: String) {
    respond(rq, code, "application/json; charset=utf-8", body.into_bytes());
}

fn query(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match h {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Əsas axından cavab al (2 s gözlə).
fn ask(tx: &Sender<Job>, ctx: &eframe::egui::Context, req: Req) -> Option<Resp> {
    let (rtx, rrx) = channel();
    tx.send(Job { req, reply: rtx }).ok()?;
    ctx.request_repaint();
    rrx.recv_timeout(Duration::from_secs(3)).ok()
}

fn handle(mut rq: tiny_http::Request, shared: &Arc<Mutex<Shared>>, tx: &Sender<Job>, ctx: &eframe::egui::Context) {
    let from = rq.remote_addr().map(SocketAddr::ip);
    if !from.map(is_local).unwrap_or(false) {
        return respond(rq, 403, "text/plain", b"local network only".to_vec());
    }
    let url = rq.url().to_string();
    let path = url.split('?').next().unwrap_or("").to_string();
    let method = rq.method().clone();

    // Kəşf yoxlaması (açarsız): kim olduğunu bil
    if path == "/api/hello" {
        return json(rq, 200, format!("{{\"app\":\"litemusic\",\"name\":{}}}", serde_json::to_string(&host_name()).unwrap()));
    }

    // Cütləşmə: kodu yoxla, açar ver
    if path == "/api/pair" && method == tiny_http::Method::Post {
        let mut body = String::new();
        let _ = rq.as_reader().take(4096).read_to_string(&mut body);
        let pin = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("pin").and_then(|p| p.as_str()).map(String::from))
            .unwrap_or_default();
        let mut s = shared.lock().unwrap();
        while s.fails.front().map(|t| t.elapsed() > Duration::from_secs(60)).unwrap_or(false) {
            s.fails.pop_front();
        }
        if s.fails.len() >= 5 {
            drop(s);
            return json(rq, 429, "{\"error\":\"too many attempts\"}".into());
        }
        if pin.trim() != s.pin || s.pin.is_empty() {
            s.fails.push_back(Instant::now());
            drop(s);
            return json(rq, 401, "{\"error\":\"wrong pin\"}".into());
        }
        let token = random_hex(32);
        s.tokens.push(token.clone());
        // ən çox 8 telefon yadda qalsın
        let n = s.tokens.len();
        if n > 8 {
            s.tokens.drain(..n - 8);
        }
        s.paired = true;
        drop(s);
        ctx.request_repaint();
        return json(rq, 200, format!("{{\"token\":\"{token}\",\"name\":{}}}", serde_json::to_string(&host_name()).unwrap()));
    }

    // Qalan hər şey açar tələb edir
    let token = rq
        .headers()
        .iter()
        .find(|h| h.field.equiv("X-Lite-Token"))
        .map(|h| h.value.as_str().to_string())
        .unwrap_or_default();
    if token.is_empty() || !shared.lock().unwrap().tokens.iter().any(|t| *t == token) {
        return json(rq, 401, "{\"error\":\"pair first\"}".into());
    }

    let req = match (method, path.as_str()) {
        (tiny_http::Method::Get, "/api/state") => Req::State,
        (tiny_http::Method::Get, "/api/tracks") => Req::Tracks,
        (tiny_http::Method::Get, "/api/queue") => Req::Queue,
        (tiny_http::Method::Get, "/api/art") => {
            let rel = query(&url, "r").unwrap_or_default();
            let size = query(&url, "s").and_then(|s| s.parse().ok()).unwrap_or(256u32).clamp(48, 640);
            let _ = size;
            Req::Art(rel)
        }
        (tiny_http::Method::Post, "/api/cmd") => {
            let mut body = String::new();
            let _ = rq.as_reader().take(1 << 20).read_to_string(&mut body);
            match serde_json::from_str::<Cmd>(&body) {
                Ok(c) => Req::Cmd(c),
                Err(e) => return json(rq, 400, format!("{{\"error\":{}}}", serde_json::to_string(&e.to_string()).unwrap())),
            }
        }
        _ => return json(rq, 404, "{\"error\":\"not found\"}".into()),
    };
    match ask(tx, ctx, req) {
        Some(Resp::Json(s)) => json(rq, 200, s),
        Some(Resp::Art(Some((t, root)))) => match crate::app::art_jpeg(&t, &root, size_of(&url)) {
            Some(b) => respond(rq, 200, "image/jpeg", b),
            None => respond(rq, 404, "text/plain", Vec::new()),
        },
        Some(Resp::Art(None)) => respond(rq, 404, "text/plain", Vec::new()),
        None => json(rq, 503, "{\"error\":\"busy\"}".into()),
    }
}

fn size_of(url: &str) -> u32 {
    query(url, "s").and_then(|s| s.parse().ok()).unwrap_or(256u32).clamp(48, 640)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding_and_locality() {
        assert_eq!(percent_decode("Kino%20-%20%D0%9A%D1%83.mp3"), "Kino - Ку.mp3");
        assert_eq!(query("/api/art?r=a%2Fb.mp3&s=96", "r").unwrap(), "a/b.mp3");
        assert!(is_local("192.168.1.5".parse().unwrap()));
        assert!(is_local("10.0.0.2".parse().unwrap()));
        assert!(is_local("127.0.0.1".parse().unwrap()));
        assert!(!is_local("8.8.8.8".parse().unwrap()));
        assert!(serde_json::from_str::<Cmd>(r#"{"c":"seek","v":12.5}"#).is_ok());
        assert!(serde_json::from_str::<Cmd>(r#"{"c":"play","rels":["a.mp3"],"i":0}"#).is_ok());
        assert!(serde_json::from_str::<Cmd>(r#"{"c":"rm"}"#).is_err());
    }
}
