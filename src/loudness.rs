//! Səs normallaşdırma: mahnılar arasında səs səviyyəsi fərqini aradan qaldırır.
//!
//! Əvvəl faylın ReplayGain teqinə baxılır. Yoxdursa (məs. YouTube-dan yüklənənlər) mahnı
//! arxa axında bir dəfə dekod olunub orta gücü ölçülür və nəticə kitabxana keşində saxlanır —
//! sonrakı dinləmələrdə heç bir iş görülmür. Yaddaşda yalnız bir neçə ədəd saxlanır.

use lofty::file::TaggedFileExt;
use lofty::prelude::ItemKey;
use rodio::Source;
use std::path::Path;

/// Hədəf səviyyə (RMS, dBFS) — təxminən −14 LUFS, axın xidmətlərinin səviyyəsi.
const TARGET_DB: f32 = -17.0;
const MAX_BOOST: f32 = 9.0;
const MAX_CUT: f32 = -15.0;

/// dB → amplitud əmsalı.
pub fn factor(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Mahnı üçün düzəliş (dB). Teq varsa dərhal, yoxdursa ölçür (bir neçə yüz ms CPU).
pub fn gain_for(path: &Path) -> Option<f32> {
    tag_gain(path).or_else(|| measure(path))
}

fn tag_gain(path: &Path) -> Option<f32> {
    let f = lofty::read_from_path(path).ok()?;
    for tag in f.tags() {
        if let Some(s) = tag.get_string(ItemKey::ReplayGainTrackGain) {
            let v: String = s
                .trim()
                .trim_end_matches("dB")
                .trim_end_matches("db")
                .trim()
                .replace(',', ".");
            if let Ok(db) = v.parse::<f32>() {
                // ReplayGain hədəfi −18 LUFS-dur; bizim hədəfə uyğunlaşdır
                return Some((db + 4.0).clamp(MAX_CUT, MAX_BOOST));
            }
        }
    }
    None
}

/// Mahnını dekod edib 400 ms-lik bloklarla orta gücü ölçür (səssiz bloklar sayılmır).
pub fn measure(path: &Path) -> Option<f32> {
    let file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut b = rodio::decoder::DecoderBuilder::new()
        .with_data(std::io::BufReader::new(file))
        .with_byte_len(len)
        .with_seekable(true);
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        b = b.with_hint(&ext.to_ascii_lowercase());
    }
    let dec = b.build().ok()?;
    let rate = dec.sample_rate().get() as usize;
    let ch = dec.channels().get() as usize;
    analyze(dec, rate * ch * 2 / 5)
}

/// Nümunə axınından düzəliş (dB). `block` = 400 ms-dəki nümunə sayı.
pub fn analyze(samples: impl Iterator<Item = f32>, block: usize) -> Option<f32> {
    let block = block.max(1);
    let (mut acc, mut n) = (0f64, 0usize);
    let mut blocks: Vec<f64> = Vec::new();
    let mut peak = 0f32;
    for s in samples {
        peak = peak.max(s.abs());
        acc += (s as f64) * (s as f64);
        n += 1;
        if n == block {
            blocks.push(acc / n as f64);
            acc = 0.0;
            n = 0;
        }
    }
    if blocks.is_empty() {
        return None;
    }
    // Mütləq qapı: −60 dBFS-dən sakit bloklar (sükut) sayılmır
    let loud: Vec<f64> = blocks.into_iter().filter(|p| *p > 1e-6).collect();
    if loud.is_empty() {
        return Some(0.0);
    }
    // Nisbi qapı: orta səviyyədən 10 dB aşağı bloklar da sayılmır (sakit girişlər)
    let mean = loud.iter().sum::<f64>() / loud.len() as f64;
    let gated: Vec<f64> = loud.iter().copied().filter(|p| *p > mean * 0.1).collect();
    let power = gated.iter().sum::<f64>() / gated.len().max(1) as f64;
    let db = 10.0 * power.log10() as f32;
    let mut gain = (TARGET_DB - db).clamp(MAX_CUT, MAX_BOOST);
    // Artırma kəsilməyə (clipping) səbəb olmasın
    if peak > 0.0 {
        let headroom = -20.0 * peak.log10();
        gain = gain.min(headroom.max(0.0));
    }
    Some((gain * 10.0).round() / 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(amp: f32, secs: usize) -> impl Iterator<Item = f32> {
        (0..44100 * secs).map(move |i| amp * (i as f32 * 440.0 * std::f32::consts::TAU / 44100.0).sin())
    }

    #[test]
    fn louder_gets_cut_quieter_gets_boost() {
        let loud = analyze(sine(0.9, 4), 17640).unwrap();
        let quiet = analyze(sine(0.05, 4), 17640).unwrap();
        assert!(loud < 0.0, "loud {loud}");
        assert!(quiet > 0.0, "quiet {quiet}");
        // sakit mahnı da kəsilmə həddini keçməsin
        assert!(quiet <= -20.0 * 0.05f32.log10());
        assert_eq!(analyze(std::iter::repeat_n(0.0, 50000), 17640), Some(0.0));
        assert!((factor(-6.0) - 0.501).abs() < 0.01);
    }

    #[test]
    fn measures_real_files() {
        let (Some(loud), Some(quiet)) = (
            measure(Path::new("/tmp/lmtest/radio-test.mp3")),
            measure(Path::new("/tmp/lmtest/quiet.m4a")),
        ) else {
            return;
        };
        assert!(quiet > loud, "quiet {quiet} loud {loud}");
    }
}
