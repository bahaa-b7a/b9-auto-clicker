//! Sleeps until a QPC deadline with sub-millisecond accuracy.
//!
//! A high-resolution waitable timer (Win10 1803+) covers everything except the
//! final SPIN_MARGIN_US microseconds, which are spun. The wait is a
//! WaitForMultipleObjects over [timer, wake], so a trigger press during a wait
//! interrupts it immediately instead of queueing behind the next deadline.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CancelWaitableTimer, CreateWaitableTimerExW, SetWaitableTimer, WaitForMultipleObjects,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};

use super::clock;

/// Final stretch spent spinning. 500 us keeps jitter well under 0.1 ms.
const SPIN_MARGIN_US: f64 = 500.0;

pub struct PrecisionWaiter {
    timer: HANDLE,
    handles: [HANDLE; 2],
    spin_margin: i64,
    high_res: bool,
}

// SAFETY: the handles are kernel objects; the waiter is owned and used by one thread.
unsafe impl Send for PrecisionWaiter {}

impl PrecisionWaiter {
    pub fn new(wake: HANDLE) -> Self {
        // SAFETY: plain kernel object creation; null name and attributes.
        let mut timer = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        let high_res = !timer.is_null();
        if !high_res {
            // SAFETY: as above, without the high-resolution flag.
            timer = unsafe { CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, TIMER_ALL_ACCESS) };
        }
        Self {
            timer,
            handles: [timer, wake],
            spin_margin: (clock::freq() as f64 * (SPIN_MARGIN_US / 1_000_000.0)) as i64,
            high_res,
        }
    }

    pub fn is_high_resolution(&self) -> bool {
        self.high_res
    }

    /// Blocks until `target` (a QPC timestamp). Returns true if the wake event cut it short.
    pub fn wait_until(&self, target: i64) -> bool {
        if !self.timer.is_null() {
            let remaining = target - clock::now() - self.spin_margin;
            if remaining > 0 {
                // negative due time == relative, in 100 ns units
                let due: i64 = -((remaining as i128 * 10_000_000 / clock::freq() as i128) as i64);
                // SAFETY: valid timer handle, no completion routine.
                let armed = due < 0 && unsafe { SetWaitableTimer(self.timer, &due, 0, None, std::ptr::null(), 0) } != 0;
                if armed {
                    // SAFETY: two valid handles.
                    let r = unsafe { WaitForMultipleObjects(2, self.handles.as_ptr(), 0, INFINITE) };
                    if r == WAIT_OBJECT_0 + 1 {
                        // SAFETY: valid timer handle.
                        unsafe { CancelWaitableTimer(self.timer) };
                        return true;
                    }
                }
            }
        }
        while clock::now() < target {
            for _ in 0..24 {
                std::hint::spin_loop();
            }
        }
        false
    }
}

impl Drop for PrecisionWaiter {
    fn drop(&mut self) {
        if !self.timer.is_null() {
            // SAFETY: we own the handle.
            unsafe {
                CancelWaitableTimer(self.timer);
                CloseHandle(self.timer);
            }
        }
    }
}
