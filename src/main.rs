#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod applog;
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
    applog::init();
    applog::line("start");
    if !instance::acquire() {
        applog::line("artıq açıq nüsxə önə çıxarıldı, çıxılır");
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
    let r = eframe::run_native(
        "Lite Music",
        opts,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    );
    match &r {
        Ok(()) => applog::line("çıxış"),
        Err(e) => {
            applog::line(&format!("pəncərə açılmadı: {e}"));
            applog::fatal(&format!(
                "Lite Music pəncərəni aça bilmədi.\n\n{e}\n\n\
                 Çox vaxt səbəb köhnə və ya quraşdırılmamış video kart drayveridir (OpenGL 2+ lazımdır). \
                 Video kart drayverini yeniləyin.\n\nLog: {}",
                applog::path().display()
            ));
        }
    }
    r
}

