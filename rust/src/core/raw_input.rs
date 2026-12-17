//! Global trigger detection on Raw Input (WM_INPUT) instead of WH_KEYBOARD_LL /
//! WH_MOUSE_LL. A low-level hook puts B9 inside the synchronous delivery path of
//! every input event on the machine; Raw Input observes the same events passively
//! with zero added latency. The listener owns a dedicated thread with its own hidden
//! window and message loop, independent of the UI thread.

use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering::*};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRegisteredRawInputDevices, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW, RegisterClassExW, SetTimer, MSG,
    RI_KEY_BREAK, WM_APP, WM_TIMER,
    RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP, RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP,
    RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP, RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_UP,
    RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP, WM_INPUT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use super::controller::Controller;
use super::hotkey::BindKind;
use super::input::SIGNATURE;
use crate::sys::wide;

static CTL: OnceLock<&'static Controller> = OnceLock::new();

/// Synthetic events from B9 itself that the listener saw and ignored (self-test).
pub static FILTERED: AtomicU64 = AtomicU64::new(0);

/// Raw-thread-only key state, used to swallow keyboard auto-repeat.
static mut KEY_DOWN: [bool; 256] = [false; 256];

/// The listener's hidden window, so other threads can ask it to re-register.
static RAW_HWND: AtomicIsize = AtomicIsize::new(0);

/// Times the registration had to be taken back from another window in this process.
pub static REASSERTED: AtomicU64 = AtomicU64::new(0);

const WM_REASSERT: u32 = WM_APP + 0x39;
const WATCHDOG_TIMER: usize = 0xB9;

/// Asks the listener to make sure the raw-input registration still points at it.
/// Windows keeps one raw-input target per device class per process and the last
/// call wins, so winit (inside eframe) silently steals it when its event loop starts.
pub fn reassert() {
    let h = RAW_HWND.load(Acquire);
    if h != 0 {
        // SAFETY: posting to our own window; harmless if it is gone.
        unsafe { PostMessageW(h as HWND, WM_REASSERT, 0, 0) };
    }
}

fn register(hwnd: HWND) -> bool {
    let devices = [
        RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x06, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd }, // keyboard
        RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x02, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd }, // mouse
    ];
    // SAFETY: two initialised device descriptors.
    !hwnd.is_null()
        && unsafe { RegisterRawInputDevices(devices.as_ptr(), 2, std::mem::size_of::<RAWINPUTDEVICE>() as u32) } != 0
}

/// Ok(()) when both usages target `hwnd` as an input sink, else a description of who has them.
fn registration_ok(hwnd: HWND) -> Result<(), String> {
    let cb = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
    let mut n: u32 = 0;
    // SAFETY: a null buffer asks for the count only.
    unsafe { GetRegisteredRawInputDevices(std::ptr::null_mut(), &mut n, cb) };
    let mut list: Vec<RAWINPUTDEVICE> = vec![unsafe { std::mem::zeroed() }; n.max(1) as usize];
    // SAFETY: buffer holds `n` descriptors.
    let got = unsafe { GetRegisteredRawInputDevices(list.as_mut_ptr(), &mut n, cb) };
    if got == u32::MAX {
        return Err("GetRegisteredRawInputDevices failed".into());
    }
    list.truncate(got as usize);
    let mut problems = Vec::new();
    for usage in [0x06u16, 0x02] {
        match list.iter().find(|d| d.usUsagePage == 0x01 && d.usUsage == usage) {
            Some(d) if d.hwndTarget == hwnd && d.dwFlags & RIDEV_INPUTSINK != 0 => {}
            Some(d) => problems.push(format!("usage {usage:#x} -> hwnd {:?} flags {:#x}", d.hwndTarget, d.dwFlags)),
            None => problems.push(format!("usage {usage:#x} not registered")),
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("; ")) }
}

/// Takes the registration back if something else in the process replaced it.
fn ensure_registered(ctl: &Controller, hwnd: HWND) {
    if let Err(who) = registration_ok(hwnd) {
        let ok = register(hwnd);
        // the first takeover (winit starting its event loop) happens on every launch; log only later ones
        if REASSERTED.fetch_add(1, Relaxed) > 0 || !ok {
            crate::log::warn("RawInput", &format!("registration replaced ({who}); re-registered: {ok}"));
        }
        ctl.raw_healthy.store(ok && registration_ok(hwnd).is_ok(), Release);
    }
}

/// Releases that never arrived (secure desktop, lock screen) leave a key marked
/// down, which would swallow its next press and keep a hold channel running.
fn resync_keys(ctl: &Controller) {
    for vk in 1..256usize {
        // SAFETY: only this thread touches KEY_DOWN.
        let down = unsafe { *std::ptr::addr_of!(KEY_DOWN[vk]) };
        // SAFETY: plain key-state query.
        if down && unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 == 0 {
            unsafe { *std::ptr::addr_of_mut!(KEY_DOWN[vk]) = false };
            ctl.on_trigger(BindKind::Key, vk as u16, false);
        }
    }
}

pub fn start(ctl: &'static Controller) {
    let _ = CTL.set(ctl);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("B9.RawInput".into())
        .spawn(move || {
            // SAFETY: adjusts this thread only.
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
            pump(ctl, tx);
        })
        .expect("spawning the raw-input thread failed");
    let _ = rx.recv_timeout(std::time::Duration::from_secs(3));
}

fn pump(ctl: &'static Controller, ready: std::sync::mpsc::Sender<()>) {
    let class = wide("ProjectB9.RawInput");
    // SAFETY: standard window-class registration and creation on this thread.
    let hwnd = unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        )
    };

    RAW_HWND.store(hwnd as isize, Release);
    let ok = register(hwnd);
    if ok {
        // SAFETY: a periodic timer on our own window (watchdog + key resync).
        unsafe { SetTimer(hwnd, WATCHDOG_TIMER, 1000, None) };
        ctl.raw_healthy.store(true, Release);
    } else {
        let err = std::io::Error::last_os_error();
        let msg = format!("RegisterRawInputDevices failed ({err})");
        crate::log::warn("RawInput", &msg);
        *ctl.fault.lock().unwrap() = Some(msg);
    }
    let _ = ready.send(());

    // SAFETY: standard message loop.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        if let Some(ctl) = CTL.get() {
            on_raw_input(ctl, lparam as HRAWINPUT);
        }
    } else if msg == WM_REASSERT || (msg == WM_TIMER && wparam == WATCHDOG_TIMER) {
        if let Some(ctl) = CTL.get() {
            ensure_registered(ctl, hwnd);
            if msg == WM_TIMER {
                resync_keys(ctl);
            }
        }
        return 0;
    }
    // WM_INPUT must still reach DefWindowProc for cleanup
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[inline]
fn on_raw_input(ctl: &Controller, h: HRAWINPUT) {
    let mut raw: RAWINPUT = unsafe { std::mem::zeroed() };
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    // SAFETY: buffer is a RAWINPUT, size given.
    let got = unsafe {
        GetRawInputData(
            h,
            RID_INPUT,
            &mut raw as *mut RAWINPUT as *mut _,
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if got == u32::MAX {
        return;
    }

    if raw.header.dwType == RIM_TYPEKEYBOARD {
        // SAFETY: dwType says the union holds a keyboard record.
        let kb = unsafe { raw.data.keyboard };
        if kb.ExtraInformation == SIGNATURE {
            FILTERED.fetch_add(1, Relaxed);
            return; // our own synthetic key
        }
        let vk = kb.VKey;
        if vk == 0 || vk >= 256 {
            return;
        }
        let down = (kb.Flags as u32 & RI_KEY_BREAK) == 0;
        // SAFETY: only this thread touches KEY_DOWN.
        unsafe {
            let slot = &mut *std::ptr::addr_of_mut!(KEY_DOWN[vk as usize]);
            if *slot == down {
                return; // swallow auto-repeat
            }
            *slot = down;
        }
        ctl.on_trigger(BindKind::Key, vk, down);
    } else if raw.header.dwType == RIM_TYPEMOUSE {
        // SAFETY: dwType says the union holds a mouse record.
        let m = unsafe { raw.data.mouse };
        if m.ulExtraInformation == SIGNATURE {
            FILTERED.fetch_add(1, Relaxed);
            return; // our own synthetic click
        }
        // SAFETY: button flags live in the anonymous union.
        let btn = unsafe { m.Anonymous.Anonymous.usButtonFlags } as u32;
        if btn == 0 {
            return;
        }
        if btn & RI_MOUSE_LEFT_BUTTON_DOWN != 0 {
            ctl.on_mouse_button(true, true);
        } else if btn & RI_MOUSE_LEFT_BUTTON_UP != 0 {
            ctl.on_mouse_button(true, false);
        }
        if btn & RI_MOUSE_RIGHT_BUTTON_DOWN != 0 {
            ctl.on_mouse_button(false, true);
        } else if btn & RI_MOUSE_RIGHT_BUTTON_UP != 0 {
            ctl.on_mouse_button(false, false);
        }
        if btn & RI_MOUSE_MIDDLE_BUTTON_DOWN != 0 {
            ctl.on_trigger(BindKind::MouseMiddle, 0, true);
        } else if btn & RI_MOUSE_MIDDLE_BUTTON_UP != 0 {
            ctl.on_trigger(BindKind::MouseMiddle, 0, false);
        }
        if btn & RI_MOUSE_BUTTON_4_DOWN != 0 {
            ctl.on_trigger(BindKind::MouseX1, 0, true);
        } else if btn & RI_MOUSE_BUTTON_4_UP != 0 {
            ctl.on_trigger(BindKind::MouseX1, 0, false);
        }
        if btn & RI_MOUSE_BUTTON_5_DOWN != 0 {
            ctl.on_trigger(BindKind::MouseX2, 0, true);
        } else if btn & RI_MOUSE_BUTTON_5_UP != 0 {
            ctl.on_trigger(BindKind::MouseX2, 0, false);
        }
    }
}
