//! Sistem şriftləri: hər OS-un öz UI şrifti (native görünüş) + bold variant +
//! kiril/ərəb/CJK mahnı adları üçün ehtiyat şriftlər. Proqramın içinə şrift qoymuruq (ölçü kiçik qalır).

use eframe::egui::{FontData, FontDefinitions, FontFamily};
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

fn load(paths: &[&str]) -> Option<Vec<u8>> {
    paths.iter().find_map(|p| std::fs::read(p).ok())
}

pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let (regular, bold, fallbacks) = candidates();

    // Adi mətn: sistem şrifti birinci, egui-nin öz şriftləri (emoji daxil) ehtiyat kimi qalır
    if let Some(b) = load(regular) {
        fonts
            .font_data
            .insert("sys".into(), Arc::new(FontData::from_owned(b)));
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "sys".into());
    }
    for (i, path) in fallbacks.iter().enumerate() {
        if let Ok(b) = std::fs::read(path) {
            let name = format!("fb{i}");
            fonts
                .font_data
                .insert(name.clone(), Arc::new(FontData::from_owned(b)));
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .push(name);
        }
    }

    // Bold ailəsi: sistem bold şrifti, sonra adi ailə (çatışmayan simvollar üçün)
    let mut bold_family = Vec::new();
    if let Some(b) = load(bold) {
        fonts
            .font_data
            .insert("sysbold".into(), Arc::new(FontData::from_owned(b)));
        bold_family.push("sysbold".to_string());
    }
    bold_family.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_family);
    fonts
}
