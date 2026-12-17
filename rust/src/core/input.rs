//! Zero-allocation SendInput wrapper. Every injected event carries a signature in
//! dwExtraInfo so the raw-input listener can ignore B9's own synthetic input, which
//! is what makes trigger == injected-key feedback loops impossible.

use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
};

/// Marker stamped into dwExtraInfo; Raw Input reports it back as ExtraInformation.
pub const SIGNATURE: u32 = 0xB9B9_0009;

static FAILURES: AtomicU64 = AtomicU64::new(0);

pub fn failures() -> u64 {
    FAILURES.load(Ordering::Relaxed)
}

pub const LEFT_DOWN: u32 = MOUSEEVENTF_LEFTDOWN;
pub const LEFT_UP: u32 = MOUSEEVENTF_LEFTUP;
pub const RIGHT_DOWN: u32 = MOUSEEVENTF_RIGHTDOWN;
pub const RIGHT_UP: u32 = MOUSEEVENTF_RIGHTUP;

#[inline]
pub fn mouse(flags: u32) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: SIGNATURE as usize },
        },
    };
    send(&input);
}

#[inline]
pub fn key(vk: u16, scan: u16, extended: bool, up: bool) {
    let mut flags = 0;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: SIGNATURE as usize },
        },
    };
    send(&input);
}

#[inline]
fn send(input: &INPUT) {
    // SAFETY: one fully initialised INPUT, correct cbSize.
    let sent = unsafe { SendInput(1, input, std::mem::size_of::<INPUT>() as i32) };
    if sent == 0 {
        FAILURES.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn scan_code_of(vk: u16) -> u16 {
    // SAFETY: plain value query.
    unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 }
}

pub fn is_extended_key(vk: u16) -> bool {
    matches!(
        vk,
        0x21..=0x28      // PgUp / PgDn / End / Home / arrows
        | 0x2D | 0x2E    // Insert / Delete
        | 0x6F           // NumPad divide
        | 0x90           // NumLock
        | 0xA3 | 0xA5    // RCtrl / RAlt
    )
}
