//! Mahnı sözləri: mahnının yanındakı `.lrc` faylı (sinxron) və ya faylın içindəki sözlər.
//!
//! LRC: `[01:23.45] sətir` — bir sətirdə bir neçə vaxt ola bilər; `[offset:+250]` dəstəklənir.
//! Vaxtsız mətn də göstərilir (sadəcə sürüşmür).

use lofty::file::TaggedFileExt;
use lofty::prelude::ItemKey;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Lyrics {
    /// (başlama saniyəsi, sətir). Sinxron deyilsə vaxtlar None-dur.
    pub lines: Vec<(Option<f64>, String)>,
    pub synced: bool,
}

impl Lyrics {
    /// `pos` saniyəsində oxunan sətrin indeksi.
    pub fn current(&self, pos: f64) -> Option<usize> {
        if !self.synced {
            return None;
        }
        let mut cur = None;
        for (i, (t, _)) in self.lines.iter().enumerate() {
            match t {
                Some(t) if *t <= pos + 0.15 => cur = Some(i),
                Some(_) => break,
                None => {}
            }
        }
        cur
    }
}

/// Əvvəl yanındakı .lrc (eyni ad), sonra faylın içindəki sözlər.
pub fn load(path: &Path) -> Option<Lyrics> {
    for ext in ["lrc", "LRC", "txt"] {
        if let Ok(b) = std::fs::read(path.with_extension(ext)) {
            let text = String::from_utf8_lossy(&b);
            if let Some(l) = parse(&text) {
                return Some(l);
            }
        }
    }
    let f = lofty::read_from_path(path).ok()?;
    for tag in f.tags() {
        if let Some(s) = tag.get_string(ItemKey::Lyrics) {
            if let Some(l) = parse(s) {
                return Some(l);
            }
        }
    }
    None
}

pub fn parse(text: &str) -> Option<Lyrics> {
    let mut offset = 0.0;
    let mut timed: Vec<(f64, String)> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    for raw in text.lines() {
        let mut line = raw.trim();
        let mut times = Vec::new();
        // Sətrin əvvəlindəki bütün [..] teqləri
        while let Some(rest) = line.strip_prefix('[') {
            let Some(end) = rest.find(']') else { break };
            let tag = &rest[..end];
            line = rest[end + 1..].trim_start();
            if let Some(t) = parse_time(tag) {
                times.push(t);
            } else if let Some(v) = tag.strip_prefix("offset:") {
                // müsbət offset = sözlər daha tez
                offset = v.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
            }
            // [ar:], [ti:] və s. — keç
        }
        if !times.is_empty() {
            for t in times {
                timed.push((t, line.to_string()));
            }
        } else if !line.is_empty() || !plain.is_empty() {
            plain.push(line.to_string());
        }
    }
    if !timed.is_empty() {
        timed.sort_by(|a, b| a.0.total_cmp(&b.0));
        return Some(Lyrics {
            lines: timed
                .into_iter()
                .map(|(t, s)| (Some((t - offset).max(0.0)), s))
                .collect(),
            synced: true,
        });
    }
    while plain.last().is_some_and(|l| l.is_empty()) {
        plain.pop();
    }
    if plain.is_empty() {
        return None;
    }
    Some(Lyrics {
        lines: plain.into_iter().map(|s| (None, s)).collect(),
        synced: false,
    })
}

/// "mm:ss", "mm:ss.xx", "mm:ss:xx", "h:mm:ss.xx"
fn parse_time(tag: &str) -> Option<f64> {
    let parts: Vec<&str> = tag.split(':').collect();
    if parts.len() < 2 || !parts[0].chars().all(|c| c.is_ascii_digit()) || parts[0].is_empty() {
        return None;
    }
    let nums: Option<Vec<f64>> = parts
        .iter()
        .map(|p| p.trim().replace(',', ".").parse::<f64>().ok())
        .collect();
    let n = nums?;
    Some(match n.len() {
        2 => n[0] * 60.0 + n[1],
        // mm:ss:xx (sentisaniyə) və ya h:mm:ss
        3 if n[2] < 100.0 && parts[2].len() == 2 && n[1] < 60.0 && n[0] < 100.0 && parts[0].len() <= 2 && !parts[1].contains('.') => {
            n[0] * 60.0 + n[1] + n[2] / 100.0
        }
        3 => n[0] * 3600.0 + n[1] * 60.0 + n[2],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc() {
        let l = parse("[ti:Mahnı]\n[ar:İfaçı]\n[offset:500]\n[00:10.50]Birinci\n[00:05.00][00:20.00]Nəqərat\n\n[01:02.25]Son").unwrap();
        assert!(l.synced);
        let times: Vec<f64> = l.lines.iter().map(|x| x.0.unwrap()).collect();
        assert_eq!(times, vec![4.5, 10.0, 19.5, 61.75]);
        assert_eq!(l.lines[0].1, "Nəqərat");
        assert_eq!(l.current(0.0), None);
        assert_eq!(l.current(11.0), Some(1));
        assert_eq!(l.current(100.0), Some(3));
    }

    #[test]
    fn plain_text() {
        let l = parse("\nSətir bir\nSətir iki\n\n").unwrap();
        assert!(!l.synced);
        assert_eq!(l.lines.len(), 2);
        assert!(parse("   \n").is_none());
    }

    #[test]
    fn time_formats() {
        assert_eq!(parse_time("01:02.5"), Some(62.5));
        assert_eq!(parse_time("01:02:50"), Some(62.5));
        assert_eq!(parse_time("ar:x"), None);
    }
}
