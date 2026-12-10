//! Lite Music-in öz vektor ikonları (Android res/drawable/i_*.xml ilə eyni path-lər).
//! SVG kimi yüklənir, ağ çəkilir və istənilən rəngə boyanır.

use eframe::egui::{self, Color32, ImageSource};

macro_rules! icon {
    ($name:ident, $d:expr) => {
        icon!($name, $d, "nonzero");
    };
    ($name:ident, $d:expr, $rule:expr) => {
        pub const $name: (&str, &str, &str) = (stringify!($name), $d, $rule);
    };
}

icon!(PLAY, "M7,4v16l13,-8z");
icon!(PAUSE, "M6,4h4v16H6z M14,4h4v16h-4z");
icon!(NEXT, "M5,4v16l10,-8z M16,4h3v16h-3z");
icon!(PREV, "M19,4v16L9,12z M5,4h3v16H5z");
icon!(SHUFFLE, "M2,6h4.5l10,11H19v-2.5l3.5,3.5L19,21.5V19h-3.4l-10,-11H2z M2,16h3.6l2.4,-2.6l1.35,1.5L6.4,18H2z M19,5V2.5L22.5,6L19,9.5V7h-2.6l-2.4,2.6l-1.35,-1.5l2.95,-3.1z");
icon!(
    REPEAT,
    "M4,7h12V4l5,4.5L16,13V10H6v5H4z M20,17H8v3l-5,-4.5L8,11v3h10V9h2z"
);
icon!(
    REPEAT_ONE,
    "M4,7h12V4l5,4.5L16,13V10H6v5H4z M20,17H8v3l-5,-4.5L8,11v3h10V9h2z M11.2,10.6h1.8v3.4h-1.8z"
);
icon!(
    HEART,
    "M12,21L3.2,12.2A5,5 0 0,1 12,5.6A5,5 0 0,1 20.8,12.2z"
);
icon!(HEART_LINE, "M12,21L3.2,12.2A5,5 0 0,1 12,5.6A5,5 0 0,1 20.8,12.2z M12,18.2L18.9,11.3A3,3 0 0,0 13.6,8.1L12,9.9L10.4,8.1A3,3 0 0,0 5.1,11.3z", "evenodd");
icon!(
    QUEUE,
    "M3,5h14v2H3z M3,11h14v2H3z M3,17h9v2H3z M15,15v6l5,-3z"
);
icon!(
    TIMER,
    "M2,12a10,10 0 1,0 20,0a10,10 0 1,0 -20,0z M11,6h2v6.4l4,2.4l-1,1.7l-5,-3z",
    "evenodd"
);
icon!(
    EQ,
    "M5,3h2v18H5z M3,14h6v3H3z M11,3h2v18h-2z M9,6h6v3H9z M17,3h2v18h-2z M15,11h6v3h-6z"
);
icon!(
    NOTE,
    "M9,3h12v13a3,3 0 1,1 -2,-2.83V7h-8v11a3,3 0 1,1 -2,-2.83z"
);
icon!(
    ALBUM,
    "M2,12a10,10 0 1,0 20,0a10,10 0 1,0 -20,0z M9.5,12a2.5,2.5 0 1,0 5,0a2.5,2.5 0 1,0 -5,0z",
    "evenodd"
);
icon!(
    PERSON,
    "M7.5,7a4.5,4.5 0 1,0 9,0a4.5,4.5 0 1,0 -9,0z M3,22a9,8 0 0,1 18,0z"
);
icon!(FOLDER, "M2,5h7l2,2h11v13H2z");
icon!(
    CLOSE,
    "M5,6.5L6.5,5L12,10.5L17.5,5L19,6.5L13.5,12L19,17.5L17.5,19L12,13.5L6.5,19L5,17.5L10.5,12z"
);
icon!(BACK, "M15.5,4L7.5,12l8,8l1.5,-1.5L10.5,12L17,5.5z");
icon!(DOWN, "M5,8l7,7l7,-7l-1.5,-1.5L12,12L6.5,6.5z");
icon!(UP, "M5,16l7,-7l7,7l-1.5,1.5L12,12L6.5,17.5z");
icon!(
    PLAYLIST,
    "M3,5h14v2H3z M3,10h14v2H3z M3,15h8v2H3z M17,14h2v-3h2v3h2v2h-2v3h-2v-3h-2z"
);
icon!(PLUS, "M11,4h2v7h7v2h-7v7h-2v-7H4v-2h7z");
icon!(SEARCH, "M3,10a7,7 0 1,0 14,0a7,7 0 1,0 -14,0z M5.5,10a4.5,4.5 0 1,0 9,0a4.5,4.5 0 1,0 -9,0z M15,16.5l1.5,-1.5l5.5,5.5l-1.5,1.5z", "evenodd");
icon!(
    DOWNLOAD,
    "M11,3h2v10l3.5,-3.5l1.5,1.5L12,17L6,11l1.5,-1.5L11,13z M4,19h16v2H4z"
);
icon!(SETTINGS, "M10,2h4l0.6,2.6a8,8 0 0,1 1.9,1.1l2.5,-0.9l2,3.5l-2,1.7a8,8 0 0,1 0,2.2l2,1.7l-2,3.5l-2.5,-0.9a8,8 0 0,1 -1.9,1.1L14,22h-4l-0.6,-2.6a8,8 0 0,1 -1.9,-1.1l-2.5,0.9l-2,-3.5l2,-1.7a8,8 0 0,1 0,-2.2l-2,-1.7l2,-3.5l2.5,0.9a8,8 0 0,1 1.9,-1.1z M9,12a3,3 0 1,0 6,0a3,3 0 1,0 -6,0z", "evenodd");
icon!(
    VOLUME,
    "M3,9h4l5,-5v16l-5,-5H3z M14,7.5a6,6 0 0,1 0,9l1.4,1.4a8,8 0 0,0 0,-11.8z"
);
icon!(MUTE, "M3,9h4l5,-5v16l-5,-5H3z M15,9.4l1.4,-1.4l2.6,2.6l2.6,-2.6l1.4,1.4L20.4,12l2.6,2.6l-1.4,1.4L19,13.4l-2.6,2.6L15,14.6l2.6,-2.6z");
icon!(
    ADD_FILE,
    "M5,2h9l5,5v15H5z M7,4v16h10V8h-4V4z M11,10h2v3h3v2h-3v3h-2v-3H8v-2h3z",
    "evenodd"
);
icon!(MORE, "M10,5a2,2 0 1,0 4,0a2,2 0 1,0 -4,0z M10,12a2,2 0 1,0 4,0a2,2 0 1,0 -4,0z M10,19a2,2 0 1,0 4,0a2,2 0 1,0 -4,0z");
icon!(ONLINE, "M6.5,19a4.5,4.5 0 0,1 -0.6,-8.96A6,6 0 0,1 17.6,9.1A5,5 0 0,1 18,19z");
icon!(MINI, "M2,4h20v16H2z M4,6v12h16V6z M11,11h8v6h-8z", "evenodd");
icon!(CHART, "M4,20h4V10H4z M10,20h4V4h-4z M16,20h4V13h-4z");
icon!(RADIO, "M3,8 L17,3 L17.7,4.9 L9.5,8 H21 V21 H3z M5,10 v9 h14 v-9z M9,12 a2.5,2.5 0 1,0 0.01,0z M14,12h3v1.5h-3z M14,15h3v1.5h-3z", "evenodd");
icon!(TRASH, "M8,3h8v2h5v2H3V5h5z M5,8h14l-1,13H6z");

pub type Icon = (&'static str, &'static str, &'static str);

/// İkonu egui şəkli kimi qaytarır (ağ rəngdə; `.tint()` ilə boyanır).
pub fn source(icon: Icon) -> ImageSource<'static> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;
    thread_local! {
        static CACHE: RefCell<HashMap<&'static str, (Arc<str>, Arc<[u8]>)>> = RefCell::new(HashMap::new());
    }
    let (name, d, rule) = icon;
    let (uri, bytes) = CACHE.with(|c| {
        c.borrow_mut()
            .entry(name)
            .or_insert_with(|| {
                let svg = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="48" height="48"><path fill="#ffffff" fill-rule="{rule}" d="{d}"/></svg>"##
                );
                (Arc::from(format!("bytes://lm/{name}.svg")), Arc::from(svg.into_bytes()))
            })
            .clone()
    });
    ImageSource::Bytes {
        uri: std::borrow::Cow::Owned(uri.to_string()),
        bytes: egui::load::Bytes::Shared(bytes),
    }
}

pub fn image(icon: Icon, size: f32, color: Color32) -> egui::Image<'static> {
    egui::Image::new(source(icon))
        .fit_to_exact_size(egui::vec2(size, size))
        .tint(color)
}
