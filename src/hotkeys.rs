//! Qlobal qısayollar: proqram fokusda olmasa da (başqa proqramdayken, tray-də) işləyir.
//!
//! Qısayol bir və ya iki addımlı ola bilər:
//!   "Ctrl+Alt+Right"  — adi qısayol
//!   "Ctrl+M, L"       — akkord: Ctrl+M bas, sonra 1.5 s içində L (Ctrl basılı qala da bilər)
//! İkinci addımın düyməsi yalnız birinci addımdan sonra qısa müddətə qeydiyyata alınır,
//! ona görə adi yazıya mane olmur.

use crate::i18n::t;
use eframe::egui;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const CHORD_WINDOW: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Action {
    Mini,
    Toggle,
    Next,
    Prev,
    VolUp,
    VolDown,
    Mute,
    Show,
}

impl Action {
    pub const ALL: [Action; 8] = [
        Action::Mini,
        Action::Toggle,
        Action::Next,
        Action::Prev,
        Action::VolUp,
        Action::VolDown,
        Action::Mute,
        Action::Show,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Action::Mini => "mini",
            Action::Toggle => "toggle",
            Action::Next => "next",
            Action::Prev => "prev",
            Action::VolUp => "vol_up",
            Action::VolDown => "vol_down",
            Action::Mute => "mute",
            Action::Show => "show",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::Mini => t("Mini pleyer", "Mini player"),
            Action::Toggle => t("Oynat / Pauza", "Play / Pause"),
            Action::Next => t("Növbəti mahnı", "Next song"),
            Action::Prev => t("Əvvəlki mahnı", "Previous song"),
            Action::VolUp => t("Səsi artır", "Volume up"),
            Action::VolDown => t("Səsi azalt", "Volume down"),
            Action::Mute => t("Səssiz", "Mute"),
            Action::Show => t("Lite Music-i aç", "Show Lite Music"),
        }
    }

    pub fn default_binding(self) -> &'static str {
        match self {
            Action::Mini => "Ctrl+M, L",
            Action::Toggle => "Ctrl+Alt+Space",
            Action::Next => "Ctrl+Alt+Right",
            Action::Prev => "Ctrl+Alt+Left",
            Action::VolUp => "Ctrl+Alt+Up",
            Action::VolDown => "Ctrl+Alt+Down",
            Action::Mute => "",
            Action::Show => "",
        }
    }
}

// ------------------------------------------------------------ addım / yazı formatı

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Step {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Windows düyməsi / macOS Cmd
    pub meta: bool,
    pub key: Code,
}

impl Step {
    fn mods(&self) -> Modifiers {
        let mut m = Modifiers::empty();
        if self.ctrl {
            m |= Modifiers::CONTROL;
        }
        if self.alt {
            m |= Modifiers::ALT;
        }
        if self.shift {
            m |= Modifiers::SHIFT;
        }
        if self.meta {
            m |= Modifiers::META;
        }
        m
    }

    fn hotkey(&self) -> HotKey {
        HotKey::new(Some(self.mods()), self.key)
    }

    fn has_mods(&self) -> bool {
        self.ctrl || self.alt || self.shift || self.meta
    }

    fn format(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.alt {
            s.push_str(if cfg!(target_os = "macos") { "Option+" } else { "Alt+" });
        }
        if self.shift {
            s.push_str("Shift+");
        }
        if self.meta {
            s.push_str(if cfg!(target_os = "macos") { "Cmd+" } else { "Win+" });
        }
        s.push_str(key_name(self.key).unwrap_or("?"));
        s
    }
}

/// Qısayol: 0 addım = söndürülüb, 1 = adi, 2 = akkord.
pub type Binding = Vec<Step>;

pub fn format(b: &Binding) -> String {
    b.iter().map(Step::format).collect::<Vec<_>>().join(", ")
}

/// "Ctrl+M, L" → addımlar. Yanlış yazıda None.
pub fn parse(s: &str) -> Option<Binding> {
    let s = s.trim();
    if s.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for part in s.split(',') {
        let mut step = Step {
            ctrl: false,
            alt: false,
            shift: false,
            meta: false,
            key: Code::Unidentified,
        };
        let tokens: Vec<&str> = part.split('+').map(str::trim).collect();
        let (last, mods) = tokens.split_last()?;
        for m in mods {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => step.ctrl = true,
                "alt" | "option" => step.alt = true,
                "shift" => step.shift = true,
                "win" | "super" | "meta" | "cmd" | "command" => step.meta = true,
                _ => return None,
            }
        }
        step.key = key_code(last)?;
        out.push(step);
    }
    (out.len() <= 2).then_some(out)
}

/// Ayarlarda saxlanılan və ya defolt qısayol.
pub fn binding_for(saved: &std::collections::BTreeMap<String, String>, a: Action) -> Binding {
    saved
        .get(a.id())
        .and_then(|s| parse(s))
        .or_else(|| parse(a.default_binding()))
        .unwrap_or_default()
}

macro_rules! keys {
    ($( $name:literal => $code:ident, $egui:ident; )*) => {
        const KEYS: &[(&str, Code, egui::Key)] = &[ $( ($name, Code::$code, egui::Key::$egui), )* ];
    };
}

keys! {
    "A" => KeyA, A; "B" => KeyB, B; "C" => KeyC, C; "D" => KeyD, D; "E" => KeyE, E;
    "F" => KeyF, F; "G" => KeyG, G; "H" => KeyH, H; "I" => KeyI, I; "J" => KeyJ, J;
    "K" => KeyK, K; "L" => KeyL, L; "M" => KeyM, M; "N" => KeyN, N; "O" => KeyO, O;
    "P" => KeyP, P; "Q" => KeyQ, Q; "R" => KeyR, R; "S" => KeyS, S; "T" => KeyT, T;
    "U" => KeyU, U; "V" => KeyV, V; "W" => KeyW, W; "X" => KeyX, X; "Y" => KeyY, Y;
    "Z" => KeyZ, Z;
    "0" => Digit0, Num0; "1" => Digit1, Num1; "2" => Digit2, Num2; "3" => Digit3, Num3;
    "4" => Digit4, Num4; "5" => Digit5, Num5; "6" => Digit6, Num6; "7" => Digit7, Num7;
    "8" => Digit8, Num8; "9" => Digit9, Num9;
    "F1" => F1, F1; "F2" => F2, F2; "F3" => F3, F3; "F4" => F4, F4; "F5" => F5, F5;
    "F6" => F6, F6; "F7" => F7, F7; "F8" => F8, F8; "F9" => F9, F9; "F10" => F10, F10;
    "F11" => F11, F11; "F12" => F12, F12;
    "Space" => Space, Space; "Enter" => Enter, Enter; "Tab" => Tab, Tab;
    "Backspace" => Backspace, Backspace; "Insert" => Insert, Insert; "Delete" => Delete, Delete;
    "Home" => Home, Home; "End" => End, End; "PageUp" => PageUp, PageUp; "PageDown" => PageDown, PageDown;
    "Up" => ArrowUp, ArrowUp; "Down" => ArrowDown, ArrowDown;
    "Left" => ArrowLeft, ArrowLeft; "Right" => ArrowRight, ArrowRight;
    "," => Comma, Comma; "." => Period, Period; "-" => Minus, Minus; "=" => Equal, Equals;
    "/" => Slash, Slash; "\\" => Backslash, Backslash; ";" => Semicolon, Semicolon;
    "'" => Quote, Quote; "[" => BracketLeft, OpenBracket; "]" => BracketRight, CloseBracket;
    "`" => Backquote, Backtick;
}

fn key_name(c: Code) -> Option<&'static str> {
    KEYS.iter().find(|k| k.1 == c).map(|k| k.0)
}

fn key_code(name: &str) -> Option<Code> {
    KEYS.iter()
        .find(|k| k.0.eq_ignore_ascii_case(name))
        .map(|k| k.1)
}

/// Düymə hazırda basılıdırmı (yalnız Windows; digərlərində false).
#[cfg(windows)]
fn key_down(c: Code) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
    }
    let vk = match key_name(c) {
        Some(n) if n.len() == 1 && n.as_bytes()[0].is_ascii_alphanumeric() => n.as_bytes()[0] as i32,
        Some(n) if n.starts_with('F') && n.len() > 1 => match n[1..].parse::<i32>() {
            Ok(i) if (1..=12).contains(&i) => 0x6F + i,
            _ => return false,
        },
        _ => return false,
    };
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
fn key_down(_: Code) -> bool {
    false
}

/// Ayarlarda yeni qısayolu yazmaq üçün: egui düyməsi + modifikatorlar → addım.
pub fn step_from_egui(key: egui::Key, m: egui::Modifiers) -> Option<Step> {
    let code = KEYS.iter().find(|k| k.2 == key)?.1;
    Some(Step {
        ctrl: m.ctrl || (m.command && !cfg!(target_os = "macos")),
        alt: m.alt,
        shift: m.shift,
        meta: m.mac_cmd,
        key: code,
    })
}

// ------------------------------------------------------------ qeydiyyat və hadisələr

struct Pending {
    until: Instant,
    /// Bu akkord üçün müvəqqəti qeydiyyata alınmış düymələr (sonra silinir)
    temp: Vec<HotKey>,
    map: HashMap<u32, Action>,
}

pub struct Hotkeys {
    mgr: GlobalHotKeyManager,
    rx: Receiver<u32>,
    registered: Vec<HotKey>,
    single: HashMap<u32, Action>,
    chords: HashMap<u32, Vec<(Step, Step, Action)>>,
    pending: Option<Pending>,
    bindings: Vec<(Action, Binding)>,
    suspended: bool,
    /// Qeydiyyatdan keçməyən qısayollar (başqa proqram tutub və s.)
    pub errors: Vec<String>,
}

impl Hotkeys {
    /// Wayland və ya sistem icazə vermirsə None — proqram qısayolsuz işləyir.
    pub fn new(ctx: &egui::Context) -> Option<Hotkeys> {
        let mgr = GlobalHotKeyManager::new().ok()?;
        let (tx, rx) = channel();
        let c = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state == HotKeyState::Pressed {
                let _ = tx.send(e.id);
                c.request_repaint();
            }
        }));
        Some(Hotkeys {
            mgr,
            rx,
            registered: Vec::new(),
            single: HashMap::new(),
            chords: HashMap::new(),
            pending: None,
            bindings: Vec::new(),
            suspended: false,
            errors: Vec::new(),
        })
    }

    pub fn set(&mut self, bindings: Vec<(Action, Binding)>) {
        self.bindings = bindings;
        if !self.suspended {
            self.register_all();
        }
    }

    /// Ayarlarda yeni qısayol yazılarkən qlobal qısayollar düyməni "udmasın".
    pub fn suspend(&mut self, on: bool) {
        if on == self.suspended {
            return;
        }
        self.suspended = on;
        if on {
            self.unregister_all();
        } else {
            self.register_all();
        }
    }

    fn unregister_all(&mut self) {
        self.clear_pending();
        for hk in self.registered.drain(..) {
            let _ = self.mgr.unregister(hk);
        }
        self.single.clear();
        self.chords.clear();
    }

    fn register_all(&mut self) {
        self.unregister_all();
        self.errors.clear();
        for (a, b) in self.bindings.clone() {
            let Some(first) = b.first() else { continue };
            let hk = first.hotkey();
            if !self.registered.contains(&hk) {
                if let Err(e) = self.mgr.register(hk) {
                    self.errors.push(format!("{} ({}): {e}", a.label(), format(&b)));
                    continue;
                }
                self.registered.push(hk);
            }
            if b.len() == 1 {
                self.single.insert(hk.id(), a);
            } else {
                self.chords.entry(hk.id()).or_default().push((*first, b[1], a));
            }
        }
    }

    fn clear_pending(&mut self) {
        if let Some(p) = self.pending.take() {
            for hk in p.temp {
                let _ = self.mgr.unregister(hk);
            }
        }
    }

    /// Akkordun ikinci addımını gözləməyə başla.
    fn start_chord(&mut self, list: Vec<(Step, Step, Action)>) {
        self.clear_pending();
        let mut p = Pending {
            until: Instant::now() + CHORD_WINDOW,
            temp: Vec::new(),
            map: HashMap::new(),
        };
        for (first, second, a) in list {
            // İkinci düymə həm təkbaşına (L), həm də birincinin modifikatorları basılı (Ctrl+L) qəbul olunur
            let mut variants = vec![second];
            if !second.has_mods() && first.has_mods() {
                variants.push(Step {
                    key: second.key,
                    ..first
                });
            }
            for v in variants {
                let hk = v.hotkey();
                if !self.registered.contains(&hk) && !p.temp.contains(&hk) {
                    if self.mgr.register(hk).is_err() {
                        continue;
                    }
                    p.temp.push(hk);
                }
                p.map.insert(hk.id(), a);
            }
        }
        self.pending = Some(p);
    }

    /// Hər kadrda: basılan qısayollara uyğun hərəkətlər.
    pub fn poll(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        if self
            .pending
            .as_ref()
            .map(|p| Instant::now() > p.until)
            .unwrap_or(false)
        {
            self.clear_pending();
        }
        let ids: Vec<u32> = self.rx.try_iter().collect();
        for id in ids {
            if self.suspended {
                continue;
            }
            if let Some(a) = self.pending.as_ref().and_then(|p| p.map.get(&id).copied()) {
                self.clear_pending();
                out.push(a);
                continue;
            }
            if let Some(a) = self.single.get(&id) {
                out.push(*a);
            }
            if let Some(list) = self.chords.get(&id).cloned() {
                // İkinci düymə artıq basılıdırsa (çox tez basılıb), gözləmədən işə sal
                if let Some(a) = list.iter().find(|(_, second, _)| key_down(second.key)).map(|x| x.2) {
                    self.clear_pending();
                    out.push(a);
                    continue;
                }
                self.start_chord(list);
            }
        }
        out
    }

    /// Akkord gözlənilirsə, nə vaxta qədər (kadrı vaxtında oyatmaq üçün).
    pub fn pending_until(&self) -> Option<Instant> {
        self.pending.as_ref().map(|p| p.until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format() {
        let b = parse("Ctrl+M, L").unwrap();
        assert_eq!(b.len(), 2);
        assert!(b[0].ctrl && b[0].key == Code::KeyM);
        assert!(!b[1].has_mods() && b[1].key == Code::KeyL);
        assert_eq!(format(&b), "Ctrl+M, L");
        let b = parse("ctrl + alt + right").unwrap();
        assert_eq!(b.len(), 1);
        assert!(b[0].ctrl && b[0].alt && b[0].key == Code::ArrowRight);
        assert_eq!(parse("").unwrap().len(), 0);
        assert!(parse("Ctrl+Nope").is_none());
        assert!(parse("Hyper+A").is_none());
        assert!(parse("A, B, C").is_none());
        for a in Action::ALL {
            assert!(parse(a.default_binding()).is_some(), "{a:?}");
        }
    }
}
