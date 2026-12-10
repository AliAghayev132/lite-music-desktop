# Lite Music — Desktop

Sadə, sürətli və tamamilə native musiqi pleyeri — **Windows, macOS və Linux** üçün.
[Lite Music](https://github.com/AliAghayev132/lite-music) (Android) ilə eyni dizayn.

## Necə işləyir

Musiqilərini **bir qovluğa** at — proqram onları avtomatik tapır, ad, ifaçı, albom və albom şəkli ilə göstərir.
Standart qovluq: `Musiqi/Lite Music` (Ayarlar-dan dəyişmək olar).
Faylları pəncərəyə sürüşdürüb buraxanda da həmin qovluğa köçürülür.

## Özəlliklər

- Mahnılar, Albomlar, İfaçılar, Qovluqlar, Sevimlilər
- Öz pleylistlərin: yarat, adını dəyiş, sil, mahnıları yuxarı/aşağı daşı
- Axtarış (mahnı, ifaçı, albom)
- Növbə: növbəti oynat, növbəyə əlavə et, sıranı dəyiş, çıxar
- Qarışıq oynatma, təkrar (söndür / hamısı / bir mahnı)
- 10 zolaqlı ekvalayzer + hazır rejimlər (Bas, Vokal, Rok, Pop…)
- Yuxu taymeri (dəqiqə ilə və ya "bu mahnı bitəndə")
- **YouTube linkindən yükləmə** — orijinal keyfiyyətdə M4A, ad/ifaçı/üz qabığı avtomatik yazılır; pleylist linkləri də
- **YouTube pleylistini yükləmədən dinləmə** (Onlayn bölməsi) — son dinlədiyin pleylist yadda qalır
- **Mini pleyer** — istənilən proqramın üstündə, ekranın yuxarı ortasında (defolt: Ctrl+M, sonra L)
- **Qlobal qısayollar** — proqram fokusda olmasa da: oynat/pauza, növbəti/əvvəlki, səs; Ayarlarda dəyişdirilir (Windows, macOS, Linux/X11)
- **Sinxron mahnı sözləri** (.lrc faylı və ya fayldakı sözlər)
- **Səs normallaşdırma**, **fasiləsiz keçid**, səs çıxışını seçmək
- **Ağıllı siyahılar**: ən çox dinlənən, son əlavə olunan, heç dinlənməyən
- **İnternet radiosu**, M3U idxal/ixrac, uzun fayllarda qaldığın yerdən davam
- Windows tapşırıq panelində əvvəlki / oynat / növbəti düymələri
- **Telefondan idarə**: eyni Wi-Fi-da Android Lite Music ilə (Ayarlar → Telefondan idarə, 6 rəqəmli kodla cütləşmə)
- Klaviatura media düymələri və OS-un "indi oxunur" paneli (Windows, macOS, Linux/MPRIS)
- Mahnı məlumatlarını redaktə: ad, ifaçı, albom, nömrə, üz qabığı (sağ klik → Məlumatları redaktə et)
- Pəncərəni bağlayanda musiqi arxa planda çalmağa davam edir — sağ aşağıdakı ikondan (tray) açılır və ya tam bağlanır (Windows, macOS)
- Proqram yalnız bir dəfə açılır: ikinci dəfə açanda mövcud pəncərə önə çıxır
- Son mahnı və mövqe yadda qalır
- Azərbaycanca / English
- Formatlar: MP3, M4A/AAC, FLAC, ALAC, OGG Vorbis, WAV

## Yükləmə

[Releases](../../releases) bölməsindən:

| Sistem | Fayl |
|---|---|
| Windows 10/11 | `LiteMusic-windows-x64.zip` → içindəki `Lite Music.exe` (quraşdırma lazım deyil) |
| macOS 11+ (Intel və Apple Silicon) | `LiteMusic-macos-universal.dmg` (və ya `.zip`) → Lite Music-i Applications-a sürüşdür |
| Linux | `LiteMusic-linux-x64.AppImage` (və ya `.tar.gz`) |

> Proqram imzalanmayıb. **Windows**: "SmartScreen" çıxsa → *More info → Run anyway*.
> **macOS**: ilk dəfə sağ klik → *Open* (və ya System Settings → Privacy & Security → *Open Anyway*).

YouTube yükləmə ilk dəfə istifadə olunanda [yt-dlp](https://github.com/yt-dlp/yt-dlp) və [Deno](https://deno.com) proqramın öz qovluğuna avtomatik yüklənir (bir dəfəlik, ~90 MB). yt-dlp həftədə bir özünü yeniləyir.
Yalnız yükləmək hüququn olan məzmunu yüklə.

## Qısayollar

| Düymə | Əməl |
|---|---|
| Space | Oynat / Pauza |
| Ctrl + → / ← | Növbəti / Əvvəlki |
| → / ← | 5 saniyə irəli / geri |
| Ctrl + F | Axtarış |
| Esc | Geri / Bağla |

## Mənbədən yığmaq

Rust (stable) lazımdır. Linux-da: `libasound2-dev libxkbcommon-dev libdbus-1-dev`.

```sh
cargo build --release
```

Texnologiya: Rust · [egui](https://github.com/emilk/egui) (OpenGL) · [rodio](https://github.com/RustAudio/rodio) + Symphonia · [lofty](https://github.com/Serial-ATA/lofty-rs) · [souvlaki](https://github.com/Sinono3/souvlaki).

---

**English:** Lite Music is a small native music player for Windows, macOS and Linux. Drop your music into one folder and it shows up automatically. It has albums, artists, folders and favorites; playlists; a queue; shuffle and repeat; a 10-band EQ; a sleep timer; and media keys. It can also download audio from a YouTube link as M4A, with tags and cover art filled in. Get it from [Releases](../../releases).

MIT © 2026 CoreStudio
