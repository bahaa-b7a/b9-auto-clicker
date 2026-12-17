//! Which app owns a window: exe path and name, title, icon, friendly name.
//! Also lists the running apps for the "Add app" picker.

use std::collections::HashSet;

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumChildWindows, EnumWindows, GetAncestor, GetCursorPos, GetIconInfo, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, PrivateExtractIconsW, WindowFromPoint, GA_ROOT, GWL_EXSTYLE, GW_OWNER, HICON, ICONINFO,
    WS_EX_TOOLWINDOW,
};

use super::{from_wide, own_pid, wide};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppInfo {
    pub pid: u32,
    /// Full image path, e.g. C:\Games\Roblox\RobloxPlayerBeta.exe
    pub path: String,
    /// Lower-case file name, the profile match key.
    pub exe: String,
    pub title: String,
}

pub fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: plain query; a stale hwnd just yields 0.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

pub fn window_title(hwnd: HWND) -> String {
    // SAFETY: buffer sized from the length query.
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

pub fn process_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: limited query right is enough for the image name; handle closed below.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

pub fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase()
}

/// UWP apps live inside ApplicationFrameHost.exe; the real app is a child window
/// owned by another process. Find that process.
fn uwp_child_pid(hwnd: HWND, host_pid: u32) -> Option<u32> {
    struct Ctx {
        host: u32,
        found: u32,
    }
    unsafe extern "system" fn cb(child: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp as *mut Ctx);
        let pid = window_pid(child);
        if pid != 0 && pid != ctx.host {
            ctx.found = pid;
            return 0;
        }
        1
    }
    let mut ctx = Ctx { host: host_pid, found: 0 };
    // SAFETY: ctx outlives the synchronous enumeration.
    unsafe { EnumChildWindows(hwnd, Some(cb), &mut ctx as *mut Ctx as LPARAM) };
    (ctx.found != 0).then_some(ctx.found)
}

/// Resolves the app behind a top-level window.
pub fn app_for_window(hwnd: HWND) -> Option<AppInfo> {
    if hwnd.is_null() {
        return None;
    }
    let mut pid = window_pid(hwnd);
    let mut path = process_path(pid)?;
    if exe_name(&path) == "applicationframehost.exe" {
        if let Some(child) = uwp_child_pid(hwnd, pid) {
            if let Some(p) = process_path(child) {
                pid = child;
                path = p;
            }
        }
    }
    Some(AppInfo { pid, exe: exe_name(&path), path, title: window_title(hwnd) })
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: writes one u32.
    let hr = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as *mut _, 4) };
    hr == 0 && cloaked != 0
}

/// Visible, titled, top-level app windows, one per exe, B9 itself excluded.
pub fn running_apps() -> Vec<AppInfo> {
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let list = &mut *(lp as *mut Vec<HWND>);
        if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
            return 1;
        }
        if GetWindowTextLengthW(hwnd) == 0 || is_cloaked(hwnd) {
            return 1;
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        if IsIconic(hwnd) == 0 && (r.right - r.left < 40 || r.bottom - r.top < 40) {
            return 1;
        }
        list.push(hwnd);
        1
    }
    let mut hwnds: Vec<HWND> = Vec::new();
    // SAFETY: the vec outlives the synchronous enumeration.
    unsafe { EnumWindows(Some(cb), &mut hwnds as *mut Vec<HWND> as LPARAM) };

    let me = own_pid();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for h in hwnds {
        if let Some(a) = app_for_window(h) {
            if a.pid == me || a.exe == "explorer.exe" && a.title == "Program Manager" {
                continue;
            }
            if seen.insert(a.exe.clone()) {
                out.push(a);
            }
        }
    }
    out
}

/// The top-level window under the mouse cursor (used by the crosshair picker).
pub fn app_under_cursor() -> Option<AppInfo> {
    // SAFETY: plain queries.
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut p) == 0 {
            return None;
        }
        let w = WindowFromPoint(p);
        if w.is_null() {
            return None;
        }
        let root = GetAncestor(w, GA_ROOT);
        app_for_window(if root.is_null() { w } else { root })
    }
}

/// The exe's own icon as straight RGBA pixels, or None.
pub fn exe_icon_rgba(path: &str, size: i32) -> Option<(usize, usize, Vec<u8>)> {
    if path.is_empty() {
        return None;
    }
    let wpath = wide(path);
    let mut icon: HICON = std::ptr::null_mut();
    let mut id = 0u32;
    // SAFETY: asks for exactly one icon at the given size.
    let n = unsafe { PrivateExtractIconsW(wpath.as_ptr(), 0, size, size, &mut icon, &mut id, 1, 0) };
    if n == 0 || n == u32::MAX || icon.is_null() {
        return None;
    }
    let out = hicon_to_rgba(icon, size);
    // SAFETY: we own the icon.
    unsafe { DestroyIcon(icon) };
    out
}

pub fn hicon_to_rgba(icon: HICON, size: i32) -> Option<(usize, usize, Vec<u8>)> {
    // SAFETY: standard GetIconInfo + GetDIBits; every GDI object is released.
    unsafe {
        let mut info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            return None;
        }
        let w = size as usize;
        let h = size as usize;
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut px = vec![0u8; w * h * 4];
        let dc = GetDC(std::ptr::null_mut());
        let lines = GetDIBits(dc, info.hbmColor, 0, size as u32, px.as_mut_ptr() as *mut _, &mut bmi, DIB_RGB_COLORS);

        // icons without an alpha channel: build alpha from the mask
        let has_alpha = px.chunks_exact(4).any(|p| p[3] != 0);
        if !has_alpha && !info.hbmMask.is_null() {
            let mut mask = vec![0u8; w * h * 4];
            GetDIBits(dc, info.hbmMask, 0, size as u32, mask.as_mut_ptr() as *mut _, &mut bmi, DIB_RGB_COLORS);
            for (p, m) in px.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                p[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        ReleaseDC(std::ptr::null_mut(), dc);
        if !info.hbmColor.is_null() {
            DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_null() {
            DeleteObject(info.hbmMask);
        }
        if lines == 0 {
            return None;
        }
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2); // BGRA -> RGBA
        }
        Some((w, h, px))
    }
}

/// FileDescription from the exe's version resource ("Roblox Game Client").
pub fn file_description(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let wpath = wide(path);
    // SAFETY: buffer sized by GetFileVersionInfoSizeW; pointers from VerQueryValueW
    // point into that buffer, which outlives their use.
    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(wpath.as_ptr(), &mut handle);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wpath.as_ptr(), 0, size, data.as_mut_ptr() as *mut _) == 0 {
            return None;
        }
        // first translation entry
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let q = wide("\\VarFileInfo\\Translation");
        let (lang, cp) = if VerQueryValueW(data.as_ptr() as *const _, q.as_ptr(), &mut ptr, &mut len) != 0 && len >= 4 {
            let t = ptr as *const u16;
            (*t, *t.add(1))
        } else {
            (0x0409, 0x04B0)
        };
        let key = wide(&format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\FileDescription"));
        if VerQueryValueW(data.as_ptr() as *const _, key.as_ptr(), &mut ptr, &mut len) == 0 || len == 0 {
            return None;
        }
        let slice = std::slice::from_raw_parts(ptr as *const u16, len as usize);
        let s = from_wide(slice).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

/// Opens the standard "choose a program" dialog on its own thread and returns the
/// picked path through the channel (None if cancelled). Never blocks the UI.
pub fn browse_exe(owner: isize) -> std::sync::mpsc::Receiver<Option<String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("B9.Browse".into())
        .spawn(move || {
            let _ = tx.send(open_dialog(owner));
        })
        .ok();
    rx
}

fn open_dialog(owner: isize) -> Option<String> {
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    };
    let filter: Vec<u16> = "Programs (*.exe)\0*.exe\0All files (*.*)\0*.*\0\0".encode_utf16().collect();
    let title = wide("Choose the app B9 should follow");
    let mut file = vec![0u16; 1024];
    // SAFETY: every pointer in the struct outlives the modal call.
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner as HWND;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT | OFN_EXPLORER;
        let ok = GetOpenFileNameW(&mut ofn) != 0;
        CoUninitialize();
        ok.then(|| from_wide(&file)).filter(|s| !s.is_empty())
    }
}
