//! 10 zolaqlı ekvalayzer: hər zolaq bir "peaking" biquad filtridir (RBJ Audio EQ Cookbook).
//! Qazanclar atomik saxlanılır — çalarkən sürüşdürmək dərhal eşidilir, kəsilmə olmur.

use rodio::source::SeekError;
use rodio::{ChannelCount, Sample, SampleRate, Source};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const BANDS: usize = 10;
pub const FREQS: [f32; BANDS] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const MAX_DB: f32 = 12.0;
const Q: f32 = 1.1;
const MAX_CH: usize = 8;

pub const PRESETS: &[(&str, &str, &str, [f32; BANDS])] = &[
    ("flat", "Düz", "Flat", [0.0; BANDS]),
    (
        "bass",
        "Bas",
        "Bass boost",
        [6.0, 5.0, 4.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0],
    ),
    (
        "vocal",
        "Vokal",
        "Vocal",
        [-2.0, -1.5, -1.0, 0.5, 2.5, 3.5, 3.0, 1.5, 0.0, -1.0],
    ),
    (
        "rock",
        "Rok",
        "Rock",
        [4.5, 3.5, 2.0, 0.0, -1.0, -0.5, 1.5, 3.0, 4.0, 4.5],
    ),
    (
        "pop",
        "Pop",
        "Pop",
        [-1.0, 0.5, 2.0, 3.0, 3.5, 2.5, 1.0, 0.0, -0.5, -1.0],
    ),
    (
        "classic",
        "Klassik",
        "Classical",
        [3.5, 3.0, 2.0, 1.0, -0.5, -0.5, 0.0, 1.5, 2.5, 3.0],
    ),
    (
        "electro",
        "Elektron",
        "Electronic",
        [5.0, 4.0, 1.0, 0.0, -1.5, 1.0, 0.5, 1.5, 4.0, 5.0],
    ),
    (
        "treble",
        "Tiz",
        "Treble boost",
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.5, 6.0, 7.0],
    ),
];

/// UI ilə audio axını arasında paylaşılan vəziyyət.
pub struct EqShared {
    on: AtomicBool,
    gains: [AtomicU32; BANDS],
    version: AtomicU32,
}

impl EqShared {
    pub fn new(on: bool, gains: [f32; BANDS]) -> Arc<Self> {
        Arc::new(EqShared {
            on: AtomicBool::new(on),
            gains: gains.map(|g| AtomicU32::new(g.to_bits())),
            version: AtomicU32::new(1),
        })
    }
    pub fn set(&self, on: bool, gains: &[f32; BANDS]) {
        self.on.store(on, Ordering::Relaxed);
        for (a, g) in self.gains.iter().zip(gains) {
            a.store(g.clamp(-MAX_DB, MAX_DB).to_bits(), Ordering::Relaxed);
        }
        self.version.fetch_add(1, Ordering::Release);
    }
}

#[derive(Clone, Copy, Default)]
struct Coef {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

#[derive(Clone, Copy, Default)]
struct Z {
    z1: f32,
    z2: f32,
}

fn peaking(freq: f32, gain_db: f32, rate: f32) -> Coef {
    // Nyquist-ə yaxın zolaqları təhlükəsiz saxla
    let f = freq.min(rate * 0.45);
    let a = 10f32.powf(gain_db / 40.0);
    let w = 2.0 * std::f32::consts::PI * f / rate;
    let (sn, cs) = w.sin_cos();
    let alpha = sn / (2.0 * Q);
    let a0 = 1.0 + alpha / a;
    Coef {
        b0: (1.0 + alpha * a) / a0,
        b1: (-2.0 * cs) / a0,
        b2: (1.0 - alpha * a) / a0,
        a1: (-2.0 * cs) / a0,
        a2: (1.0 - alpha / a) / a0,
    }
}

pub struct Equalizer<S> {
    inner: S,
    shared: Arc<EqShared>,
    seen: u32,
    active: bool,
    coefs: [Coef; BANDS],
    /// Yalnız qazancı 0 olmayan zolaqlar hesablanır.
    used: [bool; BANDS],
    state: [[Z; BANDS]; MAX_CH],
    rate: u32,
    channels: usize,
    ch: usize,
    preamp: f32,
    counter: u32,
}

impl<S: Source> Equalizer<S> {
    pub fn new(inner: S, shared: Arc<EqShared>) -> Self {
        let rate = inner.sample_rate().get();
        let channels = inner.channels().get() as usize;
        let mut e = Equalizer {
            inner,
            shared,
            seen: 0,
            active: false,
            coefs: [Coef::default(); BANDS],
            used: [false; BANDS],
            state: [[Z::default(); BANDS]; MAX_CH],
            rate,
            channels,
            ch: 0,
            preamp: 1.0,
            counter: 0,
        };
        e.refresh();
        e
    }

    fn refresh(&mut self) {
        self.seen = self.shared.version.load(Ordering::Acquire);
        self.active = self.shared.on.load(Ordering::Relaxed);
        let mut max_boost = 0f32;
        for i in 0..BANDS {
            let g = f32::from_bits(self.shared.gains[i].load(Ordering::Relaxed));
            self.used[i] = g.abs() > 0.05;
            if self.used[i] {
                self.coefs[i] = peaking(FREQS[i], g, self.rate as f32);
            }
            max_boost = max_boost.max(g);
        }
        // Gücləndirmədə kəsilmə (clipping) olmasın deyə ümumi səviyyəni bir az endir
        self.preamp = 10f32.powf(-(max_boost * 0.6) / 20.0);
        if !self.used.iter().any(|u| *u) {
            self.active = false;
        }
    }
}

impl<S: Source> Iterator for Equalizer<S> {
    type Item = Sample;

    #[inline]
    fn next(&mut self) -> Option<Sample> {
        let x = self.inner.next()?;
        // Hər ~2048 nümunədə bir dəyişikliyi və format dəyişməsini yoxla
        self.counter = self.counter.wrapping_add(1);
        if self.counter & 2047 == 0 && self.ch == 0 {
            let rate = self.inner.sample_rate().get();
            let chans = self.inner.channels().get() as usize;
            if rate != self.rate || chans != self.channels {
                self.rate = rate;
                self.channels = chans;
                self.state = [[Z::default(); BANDS]; MAX_CH];
                self.refresh();
            } else if self.shared.version.load(Ordering::Relaxed) != self.seen {
                self.refresh();
            }
        }
        let ch = self.ch;
        self.ch += 1;
        if self.ch >= self.channels {
            self.ch = 0;
        }
        if !self.active || ch >= MAX_CH {
            return Some(x);
        }
        let mut y = x as f32 * self.preamp;
        let st = &mut self.state[ch];
        for i in 0..BANDS {
            if !self.used[i] {
                continue;
            }
            let c = &self.coefs[i];
            let z = &mut st[i];
            // Transposed Direct Form II
            let out = c.b0 * y + z.z1;
            z.z1 = c.b1 * y - c.a1 * out + z.z2;
            z.z2 = c.b2 * y - c.a2 * out;
            y = out;
        }
        Some(y.clamp(-1.0, 1.0) as Sample)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S: Source> Source for Equalizer<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.state = [[Z::default(); BANDS]; MAX_CH];
        self.ch = 0;
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::decoder::DecoderBuilder;
    use std::io::BufReader;

    fn open(path: &str) -> rodio::Decoder<BufReader<std::fs::File>> {
        let f = std::fs::File::open(path).unwrap();
        let len = f.metadata().unwrap().len();
        let ext = path.rsplit('.').next().unwrap().to_string();
        DecoderBuilder::new()
            .with_data(BufReader::new(f))
            .with_byte_len(len)
            .with_seekable(true)
            .with_hint(&ext)
            .build()
            .unwrap()
    }

    /// Test faylları: /tmp/lmtest/music (yoxdursa test keçilir).
    #[test]
    fn decode_eq_seek() {
        for p in [
            "/tmp/lmtest/music/The Midnight - Night Drive.mp3",
            "/tmp/lmtest/music/The Midnight - Sunset.m4a",
        ] {
            if !std::path::Path::new(p).exists() {
                return;
            }
            let shared = EqShared::new(true, PRESETS[1].3);
            let dec = open(p);
            let rate = dec.sample_rate().get() as f64;
            let ch = dec.channels().get() as f64;
            let dur = dec.total_duration().map(|d| d.as_secs_f64());
            let mut eq = Equalizer::new(dec, shared.clone());
            let mut n = 0usize;
            let mut peak = 0f32;
            for s in eq.by_ref().take(48000 * 2) {
                assert!(s.is_finite());
                peak = peak.max(s.abs());
                n += 1;
            }
            // canlı dəyişiklik + irəli/geri axtarış
            shared.set(true, &PRESETS[3].3);
            eq.try_seek(Duration::from_secs(10)).expect("seek");
            let rest = eq.by_ref().count();
            let secs_left = rest as f64 / rate / ch;
            println!(
                "{p}: rate={rate} ch={ch} dur={dur:?} peak={peak:.3} after-seek={secs_left:.2}s"
            );
            assert!(peak > 0.05 && peak <= 1.0);
            let total = dur.unwrap();
            assert!(
                (secs_left - (total - 10.0)).abs() < 1.0,
                "seek landed wrong: {secs_left} vs {}",
                total - 10.0
            );
        }
    }
}
