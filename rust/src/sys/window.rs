//! Window manipulation done straight through Win32: showing, hiding, topmost,
//! taskbar presence, focus stealing (with permission), monitor work areas.

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
    HWND_NOTOPMOST, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    fn from(r: RECT) -> Self {
        Self { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
}

pub fn hwnd(raw: isize) -> HWND {
    raw as HWND
}

pub fn is_visible(h: HWND) -> bool {
    !h.is_null() && unsafe { IsWindowVisible(h) } != 0
}

pub fn hide(h: HWND) {
    unsafe { ShowWindow(h, SW_HIDE) };
}

pub fn show_no_activate(h: HWND) {
    unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) };
}

pub fn window_rect(h: HWND) -> Option<Rect> {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    (unsafe { GetWindowRect(h, &mut r) } != 0).then(|| Rect::from(r))
}

pub fn set_rect(h: HWND, r: Rect, topmost: bool) {
    let after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { SetWindowPos(h, after, r.x, r.y, r.w, r.h, SWP_NOACTIVATE) };
}

pub fn set_pos(h: HWND, x: i32, y: i32) {
    unsafe { SetWindowPos(h, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

pub fn set_topmost(h: HWND, on: bool) {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe { SetWindowPos(h, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

/// Tool windows have no taskbar button. Only takes effect while the window is hidden.
pub fn set_tool_window(h: HWND, tool: bool) {
    unsafe {
        let mut ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if tool {
            ex = (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
        } else {
            ex = (ex & !WS_EX_TOOLWINDOW) | WS_EX_APPWINDOW;
        }
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex as isize);
        SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
}

/// 1 = never round, 2 = round (Windows 11; ignored elsewhere).
pub fn set_corner_preference(h: HWND, pref: i32) {
    unsafe {
        DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &pref as *const i32 as *const _, 4);
    }
}

/// Shows, restores and focuses a window. B9 is allowed to take the foreground when
/// the second launch called AllowSetForegroundWindow, or when the user clicked the
/// tray icon; the AttachThreadInput path covers the remaining cases.
pub fn bring_to_front(h: HWND) {
    if h.is_null() {
        return;
    }
    unsafe {
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        } else {
            ShowWindow(h, SW_SHOW);
        }
        if SetForegroundWindow(h) != 0 && GetForegroundWindow() == h {
            return;
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, std::ptr::null_mut());
        let me = GetCurrentThreadId();
        if fg_thread != 0 && fg_thread != me {
            AttachThreadInput(me, fg_thread, 1);
            BringWindowToTop(h);
            SetForegroundWindow(h);
            AttachThreadInput(me, fg_thread, 0);
        } else {
            BringWindowToTop(h);
            SetForegroundWindow(h);
        }
    }
}

pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

fn monitor_work(mon: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<Rect> {
    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    (unsafe { GetMonitorInfoW(mon, &mut mi) } != 0).then(|| Rect::from(mi.rcWork))
}

pub fn work_area_of_window(h: HWND) -> Option<Rect> {
    monitor_work(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) })
}

pub fn work_area_at(x: i32, y: i32) -> Option<Rect> {
    monitor_work(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) })
}

/// Keeps a rectangle fully inside the work area of the monitor it mostly sits on.
pub fn clamp_to_work(r: Rect) -> Rect {
    let Some(wa) = work_area_at(r.x + r.w / 2, r.y + r.h / 2) else { return r };
    let w = r.w.min(wa.w);
    let h = r.h.min(wa.h);
    let x = r.x.clamp(wa.x, wa.right() - w);
    let y = r.y.clamp(wa.y, wa.bottom() - h);
    Rect { x, y, w, h }
}

/// A native popup menu at the cursor. Returns the chosen id, or 0.
pub fn popup_menu(owner: HWND, items: &[(usize, &str)]) -> usize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, PostMessageW, TrackPopupMenu, MF_SEPARATOR, MF_STRING, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, WM_NULL,
    };
    unsafe {
        let menu = CreatePopupMenu();
        for (id, text) in items {
            if *id == 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            } else {
                let t = super::wide(text);
                AppendMenuW(menu, MF_STRING, *id, t.as_ptr());
            }
        }
        let (x, y) = cursor_pos();
        SetForegroundWindow(owner);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, owner, std::ptr::null()) as usize;
        PostMessageW(owner, WM_NULL, 0, 0);
        DestroyMenu(menu);
        cmd
    }
}
