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

/// (işlək dəst, şəxsi/commit, pik işlək dəst) baytla — ölçmə üçün.
#[cfg(windows)]
pub fn stats() -> Option<(usize, usize, usize)> {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_ws: usize,
        ws: usize,
        qpp_peak: usize,
        qpp: usize,
        qnp_peak: usize,
        qnp: usize,
        pagefile: usize,
        pagefile_peak: usize,
        private: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, c: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters {
        cb: std::mem::size_of::<Counters>() as u32,
        ..Default::default()
    };
    // SAFETY: c düzgün ölçülü PROCESS_MEMORY_COUNTERS_EX strukturudur.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    (ok != 0).then_some((c.ws, c.private, c.peak_ws))
}

#[cfg(not(windows))]
pub fn stats() -> Option<(usize, usize, usize)> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb = |k: &str| -> Option<usize> {
        s.lines()
            .find(|l| l.starts_with(k))?
            .split_whitespace()
            .nth(1)?
            .parse::<usize>()
            .ok()
            .map(|v| v * 1024)
    };
    Some((kb("VmRSS:")?, kb("RssAnon:")?, kb("VmHWM:")?))
}

/// Sınaq rejimi: exe adında "memtest" var.
pub fn memtest() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .map(|s| s.contains("memtest"))
        .unwrap_or(false)
}

/// Exe adında "memtest" varsa, exe-nin yanına hər 5 saniyədən bir yaddaş ölçüsünü yazır.
pub fn start_logger() {
    let Ok(exe) = std::env::current_exe() else { return };
    let stem = exe
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !stem.contains("memtest") {
        return;
    }
    let log = exe.with_extension("mem.log");
    std::thread::spawn(move || {
        use std::io::Write;
        let t0 = std::time::Instant::now();
        let mut f = match std::fs::File::create(&log) {
            Ok(f) => f,
            Err(_) => return,
        };
        let _ = writeln!(f, "secs\tworking_set_MB\tprivate_MB\tpeak_ws_MB");
        loop {
            if let Some((ws, private, peak)) = stats() {
                let mb = |b: usize| b as f64 / 1048576.0;
                let _ = writeln!(
                    f,
                    "{}\t{:.1}\t{:.1}\t{:.1}",
                    t0.elapsed().as_secs(),
                    mb(ws),
                    mb(private),
                    mb(peak)
                );
                let _ = f.flush();
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    });
}
