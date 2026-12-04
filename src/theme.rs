//! Lite Music dizayn sistemi: düz, solid rənglər, künc radiusu yoxdur (Android versiyası ilə eyni).

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};

pub const SURFACE: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
pub const SURFACE2: Color32 = Color32::from_rgb(0x1F, 0x1F, 0x1F);
pub const SURFACE3: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);
pub const LINE: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);
pub const TEXT: Color32 = Color32::WHITE;
pub const TEXT2: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0xD6, 0x0A);
pub const ACCENT_DOWN: Color32 = Color32::from_rgb(0xE0, 0xBC, 0x00);
pub const ON_ACCENT: Color32 = Color32::BLACK;
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x45, 0x3A);
pub const SCRIM: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 0xB3);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();
    let v = &mut style.visuals;
    *v = egui::Visuals::dark();
    v.panel_fill = SURFACE;
    v.window_fill = SURFACE2;
    v.extreme_bg_color = SURFACE; // mətn sahələri pəncərədən tünd olsun ki, görünsün
    v.faint_bg_color = SURFACE2;
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, ON_ACCENT);
    v.hyperlink_color = ACCENT;
    v.override_text_color = Some(TEXT);
    v.slider_trailing_fill = true;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::ZERO;
        w.bg_stroke = Stroke::NONE;
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_fill = SURFACE;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = SURFACE3;
    v.widgets.inactive.weak_bg_fill = SURFACE3;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_fill = LINE;
    v.widgets.hovered.weak_bg_fill = LINE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.bg_fill = ACCENT;
    v.widgets.active.weak_bg_fill = ACCENT_DOWN;
    v.widgets.active.fg_stroke = Stroke::new(1.0, ON_ACCENT);
    v.widgets.open.bg_fill = SURFACE3;
    v.widgets.open.weak_bg_fill = SURFACE3;

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.interact_size.y = 34.0;
    style.spacing.slider_rail_height = 4.0;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = true;
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(24.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(13.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        ),
    ]
    .into();
    ctx.set_global_style(style);
}

pub fn fmt_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".into();
    }
    let s = secs as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
