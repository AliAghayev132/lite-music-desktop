//! Proqram arxa plana (tray) düşəndə istifadə olunmayan yaddaşı OS-a qaytarmaq.
//!
//! Windows: işlək yaddaş dəstini (working set) boşaldır — Task Manager-də görünən rəqəm kiçilir;
//! lazım olan səhifələr (səs axını) dərhal geri gəlir, qalanı pəncərə açılana qədər yatır.
//! Linux (glibc): malloc-un saxladığı boş yaddaşı OS-a qaytarır.
//! macOS: malloc zonalarına "təzyiq" siqnalı göndərir.

#[cfg(windows)]
pub fn trim() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32EmptyWorkingSet(process: isize) -> i32;
    }
    // SAFETY: cari prosesin psevdo-dəstəyi həmişə etibarlıdır; funksiya yalnız səhifələri çıxarır.
    unsafe {
        K32EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn trim() {
    unsafe extern "C" {
        fn malloc_trim(pad: usize) -> i32;
    }
    // SAFETY: glibc funksiyası, heç bir göstərici qəbul etmir.
    unsafe {
        malloc_trim(0);
    }
}

#[cfg(target_os = "macos")]
pub fn trim() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    // SAFETY: null zona = bütün zonalar; goal 0 = mümkün qədər.
    unsafe {
        malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

#[cfg(not(any(windows, target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
pub fn trim() {}

