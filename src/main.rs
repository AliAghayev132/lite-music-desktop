#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod eq;
mod fonts;
mod i18n;
mod icons;
mod instance;
mod library;
mod media;
mod memory;
mod player;
mod state;
mod theme;
mod tray;
mod ui;
mod youtube;

fn main() -> eframe::Result {
    // Artıq açıqdırsa, o pəncərəni önə çıxar və çıx
    if !memory::memtest() && !instance::acquire() {
        return Ok(());
    }
    memory::start_logger();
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
    #[allow(unused_mut)]
    let mut opts = eframe::NativeOptions {
        viewport,
        persist_window: true,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    #[cfg(feature = "wgpu")]
    pick_renderer(&mut opts);
    eframe::run_native(
        "Lite Music",
        opts,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

/// Sınaq üçün: exe adında "wgpu" varsa wgpu renderi; "dx12"/"vulkan"/"gl" backend-i seçir.
/// Məs. "Lite Music wgpu dx12.exe". Ən az RAM işlədən variant sonra default olacaq.
#[cfg(feature = "wgpu")]
fn pick_renderer(opts: &mut eframe::NativeOptions) {
    let name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    if !name.contains("wgpu") {
        return;
    }
    opts.renderer = eframe::Renderer::Wgpu;
    let backend = if name.contains("dx12") {
        Some("dx12")
    } else if name.contains("vulkan") {
        Some("vulkan")
    } else if name.contains(" gl") {
        Some("gl")
    } else {
        None
    };
    // SAFETY: hələ heç bir axın başlamayıb.
    unsafe {
        if let Some(b) = backend {
            std::env::set_var("WGPU_BACKEND", b);
        }
        std::env::set_var("WGPU_POWER_PREF", "low");
    }
}
