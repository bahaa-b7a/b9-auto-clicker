//! QueryPerformanceCounter, the one clock every timing decision in B9 runs on.

use std::sync::OnceLock;

use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

static FREQ: OnceLock<i64> = OnceLock::new();

#[inline]
pub fn now() -> i64 {
    let mut t = 0i64;
    // SAFETY: writes one i64.
    unsafe { QueryPerformanceCounter(&mut t) };
    t
}

#[inline]
pub fn freq() -> i64 {
    *FREQ.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: writes one i64.
        unsafe { QueryPerformanceFrequency(&mut f) };
        if f <= 0 {
            10_000_000
        } else {
            f
        }
    })
}

/// Ticks for `ms` milliseconds.
#[inline]
pub fn ms(ms: f64) -> i64 {
    (freq() as f64 * ms / 1000.0) as i64
}
