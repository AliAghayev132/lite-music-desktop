//! Windows: tapşırıq panelində pəncərənin önizləməsində "Əvvəlki / Oynat / Növbəti" düymələri.
//!
//! ITaskbarList3::ThumbBarAddButtons ilə əlavə olunur; klik pəncərəyə WM_COMMAND kimi gəlir,
//! onu tutmaq üçün pəncərə "subclass" olunur. İkonlar kodda çəkilir (fayl lazım deyil).
//! Başqa sistemlərdə heç nə etmir.

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Ev {
    Prev,
    Toggle,
    Next,
}

#[cfg(any(windows, feature = "check_win"))]
mod imp {
    use super::Ev;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::{Mutex, OnceLock};

    type Hwnd = isize;
    type Hicon = isize;

    #[repr(C)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }

    // {56FDF344-FD6D-11d0-958A-006097C9A090}
    const CLSID_TASKBAR_LIST: Guid = Guid {
        d1: 0x56FDF344,
        d2: 0xFD6D,
        d3: 0x11d0,
        d4: [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90],
    };
    // {EA1AFB91-9E28-4B86-90E9-9E9F8A5EEFAF}
    const IID_ITASKBAR_LIST3: Guid = Guid {
        d1: 0xEA1AFB91,
        d2: 0x9E28,
        d3: 0x4B86,
        d4: [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF],
    };

    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const WM_COMMAND: u32 = 0x0111;
    const THBN_CLICKED: usize = 0x1800;
    const THB_ICON: u32 = 0x2;
    const THB_TOOLTIP: u32 = 0x4;
    const THB_FLAGS: u32 = 0x8;
    const THBF_ENABLED: u32 = 0x0;

    const ID_PREV: u32 = 1;
    const ID_TOGGLE: u32 = 2;
    const ID_NEXT: u32 = 3;

    #[repr(C)]
    struct ThumbButton {
        mask: u32,
        id: u32,
        bitmap: u32,
        icon: Hicon,
        tip: [u16; 260],
        flags: u32,
    }

    #[repr(C)]
    struct IconInfo {
        is_icon: i32,
        hot_x: u32,
        hot_y: u32,
        mask: isize,
        color: isize,
    }

    type HrFn = unsafe extern "system" fn(*mut Obj) -> i32;
    type ButtonsFn = unsafe extern "system" fn(*mut Obj, Hwnd, u32, *const ThumbButton) -> i32;

    /// ITaskbarList3 virtual cədvəli (yalnız lazım olan sahələr tipli).
    #[repr(C)]
    struct Vtbl {
        query_interface: usize,
        add_ref: usize,
        release: usize,
        hr_init: HrFn,
        add_tab: usize,
        delete_tab: usize,
        activate_tab: usize,
        set_active_alt: usize,
        mark_fullscreen_window: usize,
        set_progress_value: usize,
        set_progress_state: usize,
        register_tab: usize,
        unregister_tab: usize,
        set_tab_order: usize,
        set_tab_active: usize,
        thumb_bar_add_buttons: ButtonsFn,
        thumb_bar_update_buttons: ButtonsFn,
    }

    #[repr(C)]
    struct Obj {
        vtbl: *const Vtbl,
    }

    type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, co_init: u32) -> i32;
        fn CoCreateInstance(
            clsid: *const Guid,
            outer: *mut c_void,
            ctx: u32,
            iid: *const Guid,
            out: *mut *mut c_void,
        ) -> i32;
    }
    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(hwnd: Hwnd, proc_: SubclassProc, id: usize, data: usize) -> i32;
        fn DefSubclassProc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn CreateIconIndirect(info: *const IconInfo) -> Hicon;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateBitmap(w: i32, h: i32, planes: u32, bpp: u32, bits: *const c_void) -> isize;
        fn DeleteObject(h: isize) -> i32;
    }

    struct State {
        obj: *mut Obj,
        hwnd: Hwnd,
        created_msg: u32,
        added: bool,
        playing: bool,
        icons: [Hicon; 4], // prev, play, pause, next
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }
    static TX: OnceLock<Mutex<Sender<Ev>>> = OnceLock::new();
    static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

    pub struct Taskbar {
        rx: Receiver<Ev>,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn button(id: u32, icon: Hicon, tip: &str) -> ThumbButton {
        let mut b = ThumbButton {
            mask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            id,
            bitmap: 0,
            icon,
            tip: [0; 260],
            flags: THBF_ENABLED,
        };
        for (i, c) in tip.encode_utf16().take(259).enumerate() {
            b.tip[i] = c;
        }
        b
    }

    fn buttons(st: &State) -> [ThumbButton; 3] {
        let t = crate::i18n::t;
        [
            button(ID_PREV, st.icons[0], t("Əvvəlki", "Previous")),
            if st.playing {
                button(ID_TOGGLE, st.icons[2], t("Pauza", "Pause"))
            } else {
                button(ID_TOGGLE, st.icons[1], t("Oynat", "Play"))
            },
            button(ID_NEXT, st.icons[3], t("Növbəti", "Next")),
        ]
    }

    /// Düymələri əlavə et (tapşırıq paneli düyməsi hələ yoxdursa sonra yenidən cəhd olunur).
    fn try_add(st: &mut State) {
        if st.added || st.obj.is_null() {
            return;
        }
        let b = buttons(st);
        // SAFETY: obj etibarlı ITaskbarList3-dür; massiv 3 elementlidir.
        let hr = unsafe { ((*(*st.obj).vtbl).thumb_bar_add_buttons)(st.obj, st.hwnd, 3, b.as_ptr()) };
        st.added = hr >= 0;
    }

    unsafe extern "system" fn subclass(hwnd: Hwnd, msg: u32, w: usize, l: isize, _id: usize, _data: usize) -> isize {
        if msg == WM_COMMAND && (w >> 16) & 0xFFFF == THBN_CLICKED {
            let ev = match (w & 0xFFFF) as u32 {
                ID_PREV => Some(Ev::Prev),
                ID_TOGGLE => Some(Ev::Toggle),
                ID_NEXT => Some(Ev::Next),
                _ => None,
            };
            if let (Some(ev), Some(tx)) = (ev, TX.get()) {
                let _ = tx.lock().unwrap().send(ev);
                if let Some(c) = CTX.get() {
                    c.request_repaint();
                }
                return 0;
            }
        }
        // try_borrow: düymə əlavə edəndə/yeniləyəndə Windows bu pəncərəyə dərhal mesaj
        // göndərir və vəziyyət həmin an artıq tutulmuş olur. Belə halda sadəcə keçirik —
        // əvvəlki versiyada bu "RefCell already borrowed" çöküşü idi.
        STATE.with(|s| {
            if let Some(st) = s.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                if msg == st.created_msg && msg != 0 {
                    // Explorer yenidən başlayanda da düymələri bərpa et
                    st.added = false;
                    try_add(st);
                }
            }
        });
        // SAFETY: standart ötürmə
        unsafe { DefSubclassProc(hwnd, msg, w, l) }
    }

    /// 32×32 ağ ikon: formalar 0..1 koordinatlarında, kənarlar hamarlanır (4×4 nümunə).
    fn make_icon(shapes: &[&[(f32, f32)]]) -> Hicon {
        const N: usize = 32;
        let inside = |x: f32, y: f32| -> bool {
            shapes.iter().any(|poly| {
                let mut c = false;
                let n = poly.len();
                for i in 0..n {
                    let (xi, yi) = poly[i];
                    let (xj, yj) = poly[(i + n - 1) % n];
                    if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                        c = !c;
                    }
                }
                c
            })
        };
        let mut px = vec![0u8; N * N * 4];
        for yy in 0..N {
            for xx in 0..N {
                let mut hit = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let x = (xx as f32 + (sx as f32 + 0.5) / 4.0) / N as f32;
                        let y = (yy as f32 + (sy as f32 + 0.5) / 4.0) / N as f32;
                        if inside(x, y) {
                            hit += 1;
                        }
                    }
                }
                let a = (hit * 255 / 16) as u8;
                let i = (yy * N + xx) * 4;
                // BGRA, ön-vurulmuş ağ
                px[i] = a;
                px[i + 1] = a;
                px[i + 2] = a;
                px[i + 3] = a;
            }
        }
        let mask = vec![0u8; N * N / 8];
        // SAFETY: bitmaplər ikona köçürülür, sonra silinir.
        unsafe {
            let color = CreateBitmap(N as i32, N as i32, 1, 32, px.as_ptr() as *const c_void);
            let m = CreateBitmap(N as i32, N as i32, 1, 1, mask.as_ptr() as *const c_void);
            let info = IconInfo {
                is_icon: 1,
                hot_x: 0,
                hot_y: 0,
                mask: m,
                color,
            };
            let icon = CreateIconIndirect(&info);
            DeleteObject(color);
            DeleteObject(m);
            icon
        }
    }

    fn icons() -> [Hicon; 4] {
        let prev_bar: &[(f32, f32)] = &[(0.22, 0.24), (0.32, 0.24), (0.32, 0.76), (0.22, 0.76)];
        let prev_tri: &[(f32, f32)] = &[(0.78, 0.24), (0.78, 0.76), (0.35, 0.5)];
        let play: &[(f32, f32)] = &[(0.32, 0.2), (0.32, 0.8), (0.8, 0.5)];
        let p1: &[(f32, f32)] = &[(0.27, 0.22), (0.42, 0.22), (0.42, 0.78), (0.27, 0.78)];
        let p2: &[(f32, f32)] = &[(0.58, 0.22), (0.73, 0.22), (0.73, 0.78), (0.58, 0.78)];
        let next_bar: &[(f32, f32)] = &[(0.68, 0.24), (0.78, 0.24), (0.78, 0.76), (0.68, 0.76)];
        let next_tri: &[(f32, f32)] = &[(0.22, 0.24), (0.22, 0.76), (0.65, 0.5)];
        [
            make_icon(&[prev_bar, prev_tri]),
            make_icon(&[play]),
            make_icon(&[p1, p2]),
            make_icon(&[next_bar, next_tri]),
        ]
    }

    impl Taskbar {
        pub fn new(hwnd: isize, ctx: &eframe::egui::Context) -> Option<Taskbar> {
            let (tx, rx) = channel();
            TX.set(Mutex::new(tx)).ok()?;
            let _ = CTX.set(ctx.clone());
            let mut obj: *mut c_void = std::ptr::null_mut();
            // SAFETY: standart COM başlatma; winit artıq başladıbsa xəta qaytarır — problem deyil.
            unsafe {
                CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
                let hr = CoCreateInstance(
                    &CLSID_TASKBAR_LIST,
                    std::ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_ITASKBAR_LIST3,
                    &mut obj,
                );
                if hr < 0 || obj.is_null() {
                    return None;
                }
                let o = obj as *mut Obj;
                if ((*(*o).vtbl).hr_init)(o) < 0 {
                    return None;
                }
                let name = wide("TaskbarButtonCreated");
                let mut st = State {
                    obj: o,
                    hwnd,
                    created_msg: RegisterWindowMessageW(name.as_ptr()),
                    added: false,
                    playing: false,
                    icons: icons(),
                };
                SetWindowSubclass(hwnd, subclass, 0x4C4D, 0);
                try_add(&mut st);
                STATE.with(|s| {
                    if let Ok(mut g) = s.try_borrow_mut() {
                        *g = Some(st);
                    }
                });
            }
            Some(Taskbar { rx })
        }

        pub fn poll(&self) -> Vec<Ev> {
            // Düymələr hələ əlavə olunmayıbsa (pəncərə gec göründü) yenidən cəhd et
            STATE.with(|s| {
                if let Some(st) = s.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    try_add(st);
                }
            });
            self.rx.try_iter().collect()
        }

        pub fn set_playing(&self, playing: bool) {
            STATE.with(|s| {
                if let Some(st) = s.try_borrow_mut().ok().as_deref_mut().and_then(|o| o.as_mut()) {
                    if st.playing == playing {
                        return;
                    }
                    st.playing = playing;
                    if st.added {
                        let b = buttons(st);
                        // SAFETY: obj etibarlıdır
                        unsafe {
                            ((*(*st.obj).vtbl).thumb_bar_update_buttons)(st.obj, st.hwnd, 3, b.as_ptr());
                        }
                    }
                }
            });
        }
    }
}

#[cfg(not(any(windows, feature = "check_win")))]
mod imp {
    use super::Ev;
    pub struct Taskbar;
    impl Taskbar {
        pub fn poll(&self) -> Vec<Ev> {
            Vec::new()
        }
        pub fn set_playing(&self, _: bool) {}
    }
}

pub use imp::Taskbar;
