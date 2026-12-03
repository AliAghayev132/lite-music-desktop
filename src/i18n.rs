//! Azərbaycanca / English mətnlər (Lite Music Android ilə eyni ifadələr).

use crate::state::Lang;
use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

pub fn set(lang: Lang) {
    EN.store(lang == Lang::En, Ordering::Relaxed);
}

/// t("az mətn", "english text")
#[inline]
pub fn t(az: &'static str, en: &'static str) -> &'static str {
    if EN.load(Ordering::Relaxed) {
        en
    } else {
        az
    }
}
