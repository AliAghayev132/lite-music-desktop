//! Sistem tray (Windows: sağ aşağı künc, macOS: yuxarı menyu zolağı).
//! Pəncərə bağlananda proqram buraya düşür və musiqi çalmağa davam edir.

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub enum Ev {
    Show,
    Toggle,
    Next,
    Prev,
    Quit,
}

#[cfg(any(windows, target_os = "macos"))]
mod imp {
    use super::Ev;
    use crate::i18n::t;
    use eframe::egui;
    use std::sync::mpsc::{channel, Receiver};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct Tray {
        _icon: TrayIcon,
        toggle: MenuItem,
        rx: Receiver<Ev>,
        playing: Option<bool>,
    }

    impl Tray {
        pub fn new(ctx: &egui::Context) -> Option<Tray> {
            let img = image::load_from_memory(include_bytes!("../assets/icon-256.png")).ok()?;
            let img = img.resize_exact(64, 64, image::imageops::FilterType::Triangle).to_rgba8();
            let icon = tray_icon::Icon::from_rgba(img.into_raw(), 64, 64).ok()?;

            let show = MenuItem::new(t("Lite Music-i aç", "Open Lite Music"), true, None);
            let toggle = MenuItem::new(t("Oynat", "Play"), true, None);
            let next = MenuItem::new(t("Növbəti", "Next"), true, None);
            let prev = MenuItem::new(t("Əvvəlki", "Previous"), true, None);
            let quit = MenuItem::new(t("Çıxış", "Quit"), true, None);
            let menu = Menu::new();
            menu.append(&show).ok()?;
            menu.append(&PredefinedMenuItem::separator()).ok()?;
            menu.append(&toggle).ok()?;
            menu.append(&next).ok()?;
            menu.append(&prev).ok()?;
            menu.append(&PredefinedMenuItem::separator()).ok()?;
            menu.append(&quit).ok()?;

            let (tx, rx) = channel();
            let ids = [
                (show.id().clone(), 0u8),
                (toggle.id().clone(), 1),
                (next.id().clone(), 2),
                (prev.id().clone(), 3),
                (quit.id().clone(), 4),
            ];
            let (c1, t1) = (ctx.clone(), tx.clone());
            let handler: std::sync::Arc<dyn Fn(MenuEvent) + Send + Sync + 'static> = std::sync::Arc::new(move |e: MenuEvent| {
                if let Some((_, k)) = ids.iter().find(|(id, _)| *id == e.id) {
                    let _ = t1.send(match k {
                        0 => Ev::Show,
                        1 => Ev::Toggle,
                        2 => Ev::Next,
                        3 => Ev::Prev,
                        _ => Ev::Quit,
                    });
                    // Pəncərə gizlidirsə də proqram oyansın
                    c1.request_repaint();
                }
            });
            MenuEvent::set_event_handler(Some(handler));
            let c2 = ctx.clone();
            TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
                let show = match e {
                    TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => true,
                    TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => true,
                    _ => false,
                };
                if show {
                    let _ = tx.send(Ev::Show);
                    c2.request_repaint();
                }
            }));

            let icon = TrayIconBuilder::new()
                .with_icon(icon)
                .with_tooltip("Lite Music")
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
                .ok()?;
            Some(Tray { _icon: icon, toggle, rx, playing: None })
        }

        pub fn poll(&self) -> Vec<Ev> {
            self.rx.try_iter().collect()
        }

        /// "Oynat" / "Pauza" yazısını vəziyyətə uyğun saxla.
        pub fn set_playing(&mut self, playing: bool) {
            if self.playing != Some(playing) {
                self.toggle.set_text(if playing { t("Pauza", "Pause") } else { t("Oynat", "Play") });
                self.playing = Some(playing);
            }
        }

        pub fn set_tooltip(&self, s: &str) {
            let _ = self._icon.set_tooltip(Some(s));
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::Ev;
    /// Linux-da tray yoxdur: pəncərəni bağlamaq proqramı bağlayır.
    pub struct Tray;
    impl Tray {
        pub fn new(_: &eframe::egui::Context) -> Option<Tray> {
            None
        }
        pub fn poll(&self) -> Vec<Ev> {
            Vec::new()
        }
        pub fn set_playing(&mut self, _: bool) {}
        pub fn set_tooltip(&self, _: &str) {}
    }
}

pub use imp::Tray;
