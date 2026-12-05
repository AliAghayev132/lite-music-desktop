//! Sistem şriftləri: hər OS-un öz UI şrifti (native görünüş) + bold variant +
//! kiril/ərəb/CJK mahnı adları üçün ehtiyat şriftlər. Proqramın içinə şrift qoymuruq (ölçü kiçik qalır).
//!
//! Şrift faylları oxunub kopyalanmır, yaddaşa "map" olunur: OS yalnız lazım olan hissələri
//! (istifadə olunan hərflərin cədvəlləri) oxuyur və bu səhifələr proqramın şəxsi RAM-ına sayılmır.
//! Əvvəllər CJK/emoji şriftləri tam oxunurdu — Windows-da ~50 MB boşuna RAM.

use eframe::egui::{FontData, FontDefinitions, FontFamily};
use eframe::epaint::text::Blob;
use std::sync::Arc;

pub const BOLD: &str = "bold";

fn candidates() -> (
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
) {
    if cfg!(windows) {
        (
            &["C:\\Windows\\Fonts\\segoeui.ttf"],
            &[
                "C:\\Windows\\Fonts\\segoeuib.ttf",
                "C:\\Windows\\Fonts\\seguisb.ttf",
            ],
            &[
                "C:\\Windows\\Fonts\\seguisym.ttf",
                "C:\\Windows\\Fonts\\msyh.ttc",
                "C:\\Windows\\Fonts\\YuGothR.ttc",
                "C:\\Windows\\Fonts\\malgun.ttf",
                "C:\\Windows\\Fonts\\arial.ttf",
                "C:\\Windows\\Fonts\\seguiemj.ttf",
            ],
        )
    } else if cfg!(target_os = "macos") {
        (
            &[
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/Library/Fonts/Arial.ttf",
            ],
            &[
                "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
                "/Library/Fonts/Arial Bold.ttf",
            ],
            &[
                "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
                "/Library/Fonts/Arial Unicode.ttf",
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
                "/System/Library/Fonts/AppleSDGothicNeo.ttc",
            ],
        )
    } else {
        (
            &[
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/opentype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
            ],
            &[
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/opentype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            ],
            &[
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ],
        )
    }
}

/// Faylı yaddaşa map edir (kopyalamadan). Map alınmasa, adi oxumaya düşür.
fn map(path: &str) -> Option<FontData> {
    // Sınaq: exe adında "oldfonts" varsa köhnə üsul (tam oxu) — müqayisə üçün.
    if std::env::current_exe()
        .map(|e| e.to_string_lossy().to_lowercase().contains("oldfonts"))
        .unwrap_or(false)
    {
        return Some(FontData::from_owned(std::fs::read(path).ok()?));
    }
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: sistem şriftləri proqram işləyərkən dəyişdirilmir; Windows map olunmuş faylı kilidləyir.
    let blob: Blob = match unsafe { memmap2::Mmap::map(&file) } {
        Ok(m) => Arc::new(m),
        Err(_) => Arc::new(std::fs::read(path).ok()?),
    };
    Some(FontData::from_blob(blob, 0))
}

fn load(paths: &[&str]) -> Option<FontData> {
    paths.iter().find_map(|p| map(p))
}

pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let (regular, bold, fallbacks) = candidates();

    // Adi mətn: sistem şrifti birinci, egui-nin öz şriftləri (emoji daxil) ehtiyat kimi qalır
    if let Some(f) = load(regular) {
        fonts.font_data.insert("sys".into(), Arc::new(f));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "sys".into());
    }
    for (i, path) in fallbacks.iter().enumerate() {
        if let Some(f) = map(path) {
            let name = format!("fb{i}");
            fonts.font_data.insert(name.clone(), Arc::new(f));
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .push(name);
        }
    }

    // Bold ailəsi: sistem bold şrifti, sonra adi ailə (çatışmayan simvollar üçün)
    let mut bold_family = Vec::new();
    if let Some(f) = load(bold) {
        fonts.font_data.insert("sysbold".into(), Arc::new(f));
        bold_family.push("sysbold".to_string());
    }
    bold_family.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_family);
    fonts
}
