#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod eq;
mod fonts;
mod hotkeys;
mod i18n;
mod icons;
mod instance;
mod library;
mod loudness;
mod lyrics;
mod media;
mod memory;
mod player;
mod remote;
mod state;
mod stream;
mod taskbar;
mod theme;
mod tray;
mod ui;
mod youtube;

fn main() -> eframe::Result {
    // Artıq açıqdırsa, o pəncərəni önə çıxar və çıx
    if !instance::acquire() {
        return Ok(());
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).ok();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Lite Music")
        .with_app_id("az.corestudio.litemusic")
        .with_inner_size([1200.0, 780.0])
        .with_min_inner_size([860.0, 560.0])
        .with_drag_and_drop(true);
    if let Some(i) = icon {
        viewport = viewport.with_icon(std::sync::Arc::new(i));
    }
    // OpenGL: Windows-da ölçdük — wgpu (DX12/Vulkan) ~470 MB, OpenGL ~55 MB şəxsi yaddaş.
    let opts = eframe::NativeOptions {
        viewport,
        persist_window: true,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Lite Music",
        opts,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

