//! The shell thread: a hidden window that owns the tray icon, receives the
//! "show yourself" message from a second launch, and follows the foreground window.

use std::sync::atomic::{AtomicU32, Ordering::*};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, ChangeWindowMessageFilterEx, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyMenu, DispatchMessageW, FindWindowW, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetSystemMetrics, LoadImageW, PostMessageW, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow,
    SetTimer, TrackPopupMenu, TranslateMessage, ASFW_ANY, EVENT_SYSTEM_FOREGROUND, HICON, IMAGE_ICON, MF_SEPARATOR,
    LR_SHARED, MF_STRING, MSG, MSGFLT_ALLOW, SM_CXSMICON, SM_CYSMICON, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    WINEVENT_OUTOFCONTEXT, WM_APP, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW,
    WS_EX_TOOLWINDOW,
};

use crate::core::engine::ChannelId;
use crate::profiles::ProfileKey;
use crate::state::{Shared, SHOW_MAIN, SHOW_MINI};
use crate::sys::wide;

pub const CLASS: &str = "ProjectB9.Shell.v10";
const SHOW_MSG_NAME: &str = "ProjectB9.Show.v10";
const WM_TRAY: u32 = WM_APP + 1;
const TRAY_ID: u32 = 1;
const TIMER_TIP: usize = 1;

const ID_OPEN: usize = 10;
const ID_MINI: usize = 11;
const ID_STOP: usize = 12;
const ID_EXIT: usize = 13;

static SHARED: OnceLock<&'static Shared> = OnceLock::new();
static SHOW_MSG: AtomicU32 = AtomicU32::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static mut LAST_TIP: [u16; 128] = [0; 128];

fn show_msg() -> u32 {
    let v = SHOW_MSG.load(Relaxed);
    if v != 0 {
        return v;
    }
    let name = wide(SHOW_MSG_NAME);
    let v = unsafe { RegisterWindowMessageW(name.as_ptr()) };
    SHOW_MSG.store(v, Relaxed);
    v
}

/// The shell window of an already-running B9, if any. Works across integrity levels.
pub fn find_running() -> Option<HWND> {
    let class = wide(CLASS);
    let h = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    (!h.is_null()).then_some(h)
}

/// Second launch: let the running copy take the foreground, then ask it to show.
pub fn signal_running(h: HWND) {
    unsafe {
        AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(h, show_msg(), 0, 0);
    }
}

pub fn start(shared: &'static Shared) {
    let _ = SHARED.set(shared);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("B9.Shell".into())
        .spawn(move || run(shared, tx))
        .expect("spawning the shell thread failed");
    let _ = rx.recv_timeout(std::time::Duration::from_secs(3));
}

fn run(shared: &'static Shared, ready: std::sync::mpsc::Sender<()>) {
    let class = wide(CLASS);
    let title = wide("Project B9");
    // SAFETY: class registration, window creation and the message loop all on this thread.
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        // a real (never shown) top-level window: message-only windows miss TaskbarCreated
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        shared.shell_hwnd.store(hwnd as isize, Release);

        // B9 normally runs elevated; these let a normal-rights launch and Explorer reach it.
        let tc = wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(tc.as_ptr()), Relaxed);
        for m in [show_msg(), TASKBAR_CREATED.load(Relaxed), WM_TRAY] {
            ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, std::ptr::null_mut());
        }

        add_tray(hwnd);
        SetTimer(hwnd, TIMER_TIP, 700, None);
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        let _ = ready.send(());

        shared.on_foreground(GetForegroundWindow());

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && id_object == 0 && !hwnd.is_null() {
        if let Some(s) = SHARED.get() {
            s.on_foreground(hwnd);
        }
    }
}

fn small_icon() -> HICON {
    // SAFETY: icon resource 1 is embedded by build.rs.
    unsafe {
        LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            1 as _,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED, // one cached handle, so re-adding the icon never leaks
        ) as HICON
    }
}

fn nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = TRAY_ID;
    n
}

fn add_tray(hwnd: HWND) {
    let mut n = nid(hwnd);
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = small_icon();
    write_tip(&mut n.szTip, "Project B9");
    unsafe { Shell_NotifyIconW(NIM_ADD, &n) };
}

pub fn remove_tray(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let n = nid(hwnd as HWND);
    unsafe { Shell_NotifyIconW(NIM_DELETE, &n) };
}

fn write_tip(dst: &mut [u16; 128], s: &str) {
    let mut i = 0;
    for c in s.encode_utf16() {
        if i >= 127 {
            break;
        }
        dst[i] = c;
        i += 1;
    }
    dst[i] = 0;
}

fn tooltip(s: &Shared) -> String {
    let a = s.active();
    let name = match a.key {
        ProfileKey::Global => "Global".to_string(),
        ProfileKey::Off => "off in this app".to_string(),
        ProfileKey::App(id) => s.store.lock().unwrap().app(id).map(|p| p.name.clone()).unwrap_or_default(),
    };
    let e = s.ctl.engine;
    let mut parts = Vec::new();
    for (id, label) in [(ChannelId::Left, "L"), (ChannelId::Right, "R"), (ChannelId::Key, "K")] {
        if e.is_active(id) {
            parts.push(format!("{label} {:.0}/s", e.measured_rate(id)));
        }
    }
    let state = if !parts.is_empty() {
        parts.join(" · ")
    } else if s.ctl.mult.any_armed() {
        format!("multiplier ×{}", s.ctl.mult.armed_multiplier())
    } else {
        "idle".to_string()
    };
    format!("Project B9 · {name} · {state}")
}

fn update_tip(hwnd: HWND) {
    let Some(s) = SHARED.get() else { return };
    let mut n = nid(hwnd);
    n.uFlags = NIF_TIP;
    write_tip(&mut n.szTip, &tooltip(s));
    // SAFETY: LAST_TIP is only touched on this thread.
    unsafe {
        let last = &mut *std::ptr::addr_of_mut!(LAST_TIP);
        if *last == n.szTip {
            return;
        }
        *last = n.szTip;
        Shell_NotifyIconW(NIM_MODIFY, &n);
    }
}

/// Opens the main window (second launch, tray click). The UI thread does the work:
/// eframe still runs `App::logic` for a hidden window when asked to repaint.
fn open_main(s: &Shared) {
    s.post(SHOW_MAIN);
}

fn tray_menu(hwnd: HWND) {
    let Some(s) = SHARED.get() else { return };
    unsafe {
        let menu = CreatePopupMenu();
        let items: [(usize, &str); 4] =
            [(ID_OPEN, "Open B9"), (ID_MINI, "Mini mode"), (ID_STOP, "Stop all channels"), (ID_EXIT, "Exit")];
        for (i, (id, text)) in items.iter().enumerate() {
            if i == 2 || i == 3 {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
            let t = wide(text);
            AppendMenuW(menu, MF_STRING, *id, t.as_ptr());
        }
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd); // otherwise the menu will not close on an outside click
        let cmd =
            TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, 0, hwnd, std::ptr::null())
                as usize;
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        match cmd {
            ID_OPEN => open_main(s),
            ID_MINI => s.post(SHOW_MINI),
            ID_STOP => s.ctl.stop_all(),
            ID_EXIT => s.exit(),
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(s) = SHARED.get() {
        if msg == show_msg() {
            open_main(s);
            return 0;
        }
        if msg == TASKBAR_CREATED.load(Relaxed) && msg != 0 {
            add_tray(hwnd);
            // the re-added icon has the bare tip; forget the last one so the next tick restores it
            // SAFETY: LAST_TIP is only touched on this thread.
            unsafe { (*std::ptr::addr_of_mut!(LAST_TIP))[0] = 0 };
            return 0;
        }
        match msg {
            WM_TRAY => {
                match lparam as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => open_main(s),
                    WM_RBUTTONUP => tray_menu(hwnd),
                    _ => {}
                }
                return 0;
            }
            WM_TIMER if wparam == TIMER_TIP => {
                update_tip(hwnd);
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
