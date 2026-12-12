//! Səs mühərriki: rodio + symphonia (mp3, m4a/aac, flac, ogg, wav, alac) + ekvalayzer.

use crate::eq::{EqShared, Equalizer};
use rodio::decoder::DecoderBuilder;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub struct Engine {
    sink: Option<MixerDeviceSink>,
    player: Option<Player>,
    pub eq: Arc<EqShared>,
    loaded: bool,
    volume: f32,
    /// Səs normallaşdırma əmsalı (1.0 = dəyişiklik yoxdur)
    gain: f32,
    /// Seçilmiş səs çıxışı (None = sistemin defoltu)
    device: Option<String>,
    /// Fasiləsiz keçid: növbəti mahnı artıq oyunçunun növbəsindədir
    preloaded: bool,
    /// Onlayn mahnı: geri/irəli keçid üçün endirmənin bir oxuyucusu saxlanılır
    stream: Option<crate::stream::HttpStream>,
}

/// Sistemdəki səs çıxışlarının adları.
pub fn output_devices() -> Vec<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let host = rodio::cpal::default_host();
    let mut v: Vec<String> = host
        .output_devices()
        .map(|it| {
            it.filter_map(|d| d.description().ok().map(|x| x.name().to_string()))
                .collect()
        })
        .unwrap_or_default();
    v.dedup();
    v
}

impl Engine {
    pub fn new(eq: Arc<EqShared>, volume: f32) -> Engine {
        Engine {
            sink: None,
            player: None,
            eq,
            loaded: false,
            volume,
            gain: 1.0,
            device: None,
            preloaded: false,
            stream: None,
        }
    }

    /// Səs çıxışını dəyiş (None = defolt). Çalan mahnı yenidən yüklənməlidir.
    pub fn set_device(&mut self, name: Option<String>) {
        if self.device != name {
            self.device = name;
            self.player = None;
            self.sink = None;
            self.loaded = false;
            self.preloaded = false;
        }
    }

    fn open_sink(&self) -> Result<MixerDeviceSink, rodio::DeviceSinkError> {
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        if let Some(name) = &self.device {
            let host = rodio::cpal::default_host();
            let dev = host.output_devices().ok().and_then(|mut it| {
                it.find(|d| d.description().map(|x| x.name() == name).unwrap_or(false))
            });
            // Cihaz çıxarılıbsa (qulaqlıq) defolta düş
            if let Some(d) = dev {
                if let Ok(s) = DeviceSinkBuilder::from_device(d).and_then(|b| b.open_stream()) {
                    return Ok(s);
                }
            }
        }
        DeviceSinkBuilder::open_default_sink()
    }

    /// Səs cihazını lazım olanda açır (proqram səssiz açılsın, cihaz yoxdursa çökməsin).
    fn ensure(&mut self) -> Result<&Player, String> {
        if self.player.is_none() {
            let mut sink = self.open_sink().map_err(|e| {
                format!("{} ({e})", crate::i18n::t("Səs cihazı açılmadı — qulaqlıq/dinamik qoşuludur?", "Couldn't open the audio device — are speakers/headphones connected?"))
            })?;
            sink.log_on_drop(false);
            let p = Player::connect_new(sink.mixer());
            p.set_volume(self.volume * self.gain);
            self.sink = Some(sink);
            self.player = Some(p);
        }
        Ok(self.player.as_ref().unwrap())
    }

    pub fn load(&mut self, path: &Path, start: f64, play: bool) -> Result<(), String> {
        self.stream = None;
        let dec = open_file(path)?;
        self.start(dec, start, play)
    }

    /// Fasiləsiz keçid: növbəti faylı cari mahnının arxasına əlavə et.
    pub fn preload(&mut self, path: &Path) -> Result<(), String> {
        if !self.loaded || self.preloaded {
            return Ok(());
        }
        let dec = open_file(path)?;
        let eq = self.eq.clone();
        if let Some(p) = &self.player {
            p.append(Equalizer::new(dec, eq));
            self.preloaded = true;
        }
        Ok(())
    }

    /// Əvvəlcədən yüklənmiş mahnıya keçildimi? (bir dəfə true qaytarır)
    pub fn take_advanced(&mut self) -> bool {
        if self.preloaded && self.player.as_ref().map(|p| p.len() == 1).unwrap_or(false) {
            self.preloaded = false;
            return true;
        }
        false
    }

    pub fn is_preloaded(&self) -> bool {
        self.preloaded
    }

    /// İnternet radiosu: sonu olmayan axın (geri/irəli çəkmək olmur).
    pub fn load_radio(&mut self, s: crate::stream::RadioStream, hint: Option<&str>) -> Result<(), String> {
        self.stream = None;
        let mut b = DecoderBuilder::new().with_data(s).with_seekable(false);
        if let Some(h) = hint {
            b = b.with_hint(h);
        }
        let dec = b.build().map_err(|e| e.to_string())?;
        self.start(dec, 0.0, true)
    }

    /// Onlayn mahnı: arxa axında endirilən M4A axını (diskə yazılmır).
    ///
    /// Dekoder "irəli-geri keçilməz" axın kimi qurulur: belə olanda Symphonia yalnız başlığı
    /// oxuyub dərhal çalmağa başlayır. "Keçilən" qurulsa, YouTube-un fraqmentli M4A faylının
    /// bütün hissələrini gəzir — yəni mahnı tam endirilənə qədər səs çıxmır.
    /// Geri/irəli keçid üçün dekoder eyni (yaddaşdakı) endirmə üzərində yenidən qurulur.
    pub fn load_stream(
        &mut self,
        s: crate::stream::HttpStream,
        start: f64,
        play: bool,
    ) -> Result<(), String> {
        self.stream = None;
        let keep = s.reopen();
        let dec = match stream_decoder(s, false) {
            Ok(d) => d,
            // Başlığı sonda olan nadir fayllar: köhnə üsul (tam endirmə gözlənilir)
            Err(_) => stream_decoder(keep.reopen(), true)?,
        };
        self.start(dec, start, play)?;
        self.stream = Some(keep);
        Ok(())
    }

    fn start<R>(&mut self, dec: rodio::Decoder<R>, start: f64, play: bool) -> Result<(), String>
    where
        R: std::io::Read + std::io::Seek + Send + Sync + 'static,
    {
        let eq = self.eq.clone();
        self.preloaded = false;
        let p = match self.ensure() {
            Ok(p) => p,
            Err(e) => {
                // Cihaz itibsə (qulaqlıq çıxarıldı və s.) bir dəfə yenidən aç
                self.player = None;
                self.sink = None;
                return Err(e);
            }
        };
        p.clear();
        p.append(Equalizer::new(dec, eq));
        if start > 0.5 {
            let _ = p.try_seek(Duration::from_secs_f64(start));
        }
        if play {
            p.play();
        } else {
            p.pause();
        }
        self.loaded = true;
        Ok(())
    }

    pub fn play(&mut self) {
        if let Some(p) = &self.player {
            p.play();
        }
    }
    pub fn pause(&mut self) {
        if let Some(p) = &self.player {
            p.pause();
        }
    }
    pub fn is_playing(&self) -> bool {
        self.loaded
            && self
                .player
                .as_ref()
                .map(|p| !p.is_paused() && !p.empty())
                .unwrap_or(false)
    }
    pub fn stop(&mut self) {
        self.stream = None;
        if let Some(p) = &self.player {
            p.clear();
        }
        self.loaded = false;
        self.preloaded = false;
    }
    pub fn seek(&mut self, secs: f64) {
        if let Some(h) = &self.stream {
            let playing = self.is_playing();
            if let Ok(dec) = stream_decoder(h.reopen(), false) {
                let _ = self.start(dec, secs.max(0.0), playing);
            }
            return;
        }
        if let Some(p) = &self.player {
            let _ = p.try_seek(Duration::from_secs_f64(secs.max(0.0)));
        }
    }
    pub fn position(&self) -> f64 {
        self.player
            .as_ref()
            .filter(|_| self.loaded)
            .map(|p| p.get_pos().as_secs_f64())
            .unwrap_or(0.0)
    }
    pub fn set_volume(&mut self, v: f32) {
        self.volume = v;
        if let Some(p) = &self.player {
            p.set_volume(v * self.gain);
        }
    }
    /// Səs normallaşdırma əmsalı (amplitud).
    pub fn set_gain(&mut self, g: f32) {
        self.gain = g;
        if let Some(p) = &self.player {
            p.set_volume(self.volume * g);
        }
    }
    /// Mahnı öz-özünə bitdimi (növbətiyə keçmək üçün).
    pub fn finished(&self) -> bool {
        self.loaded && self.player.as_ref().map(|p| p.empty()).unwrap_or(false)
    }
    pub fn mark_unloaded(&mut self) {
        self.loaded = false;
    }
}

fn open_file(path: &Path) -> Result<rodio::Decoder<BufReader<File>>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut b = DecoderBuilder::new()
        .with_data(BufReader::new(file))
        .with_byte_len(len)
        .with_seekable(true);
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        b = b.with_hint(&ext.to_ascii_lowercase());
    }
    b.build().map_err(|e| e.to_string())
}

fn stream_decoder(
    s: crate::stream::HttpStream,
    seekable: bool,
) -> Result<rodio::Decoder<crate::stream::HttpStream>, String> {
    let len = s.len();
    DecoderBuilder::new()
        .with_data(s)
        .with_byte_len(len)
        .with_hint("m4a")
        .with_mime_type("audio/mp4")
        .with_seekable(seekable)
        .build()
        .map_err(|e| e.to_string())
}
