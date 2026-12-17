//! State shared by the UI thread and the shell thread (tray + focus tracking).
//! Lock order, when both are needed: `store` first, then `active`.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering::*};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::HWND;

use crate::core::controller::Controller;
use crate::profiles::{ProfileKey, Store};
use crate::sys::apps::{self, AppInfo};
use crate::sys::{self, window};

pub const SHOW_MAIN: u32 = 1;
pub const SHOW_MINI: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Main = 0,
    Mini = 1,
    Tray = 2,
}

#[derive(Clone, Debug)]
pub struct Active {
    /// The profile the hot path is running right now.
    pub key: ProfileKey,
    /// The last app (not B9) that had the focus; this is what B9 follows.
    pub app: Option<AppInfo>,
    /// B9's own window has the focus (the profile above stays loaded, but stopped).
    pub b9_focused: bool,
}

pub struct Shared {
    pub ctl: &'static Controller,
    pub store: Mutex<Store>,
    pub active: Mutex<Active>,
    /// Serialises every "which profile is live" decision (shell thread and UI thread),
    /// so a resolve and its apply can never interleave with another. Lock order:
    /// follow_lock, then store, then active.
    follow_lock: Mutex<()>,
    pub main_hwnd: AtomicIsize,
    pub shell_hwnd: AtomicIsize,
    pub elevated: bool,
    mode: AtomicU8,
    pending: AtomicU32,
    /// Bumps whenever `active` changes, so the UI can react cheaply.
    pub generation: AtomicU64,
    ctx: OnceLock<egui::Context>,
    exiting: AtomicBool,
}

impl Shared {
    pub fn new(ctl: &'static Controller, store: Store, elevated: bool) -> &'static Shared {
        ctl.apply_profile(&store.global);
        Box::leak(Box::new(Shared {
            ctl,
            store: Mutex::new(store),
            active: Mutex::new(Active { key: ProfileKey::Global, app: None, b9_focused: false }),
            follow_lock: Mutex::new(()),
            main_hwnd: AtomicIsize::new(0),
            shell_hwnd: AtomicIsize::new(0),
            elevated,
            mode: AtomicU8::new(Mode::Main as u8),
            pending: AtomicU32::new(0),
            generation: AtomicU64::new(1),
            ctx: OnceLock::new(),
            exiting: AtomicBool::new(false),
        }))
    }

    pub fn set_ctx(&self, ctx: egui::Context) {
        let _ = self.ctx.set(ctx.clone());
        self.ctl.set_repaint_ctx(ctx);
    }
    pub fn repaint(&self) {
        if let Some(c) = self.ctx.get() {
            c.request_repaint();
        }
    }

    pub fn main(&self) -> HWND {
        window::hwnd(self.main_hwnd.load(Acquire))
    }
    pub fn mode(&self) -> Mode {
        match self.mode.load(Acquire) {
            1 => Mode::Mini,
            2 => Mode::Tray,
            _ => Mode::Main,
        }
    }
    pub fn set_mode(&self, m: Mode) {
        self.mode.store(m as u8, Release);
    }

    /// Asks the UI thread to do something on its next frame.
    pub fn post(&self, flag: u32) {
        self.pending.fetch_or(flag, AcqRel);
        self.repaint();
    }
    pub fn take_pending(&self) -> u32 {
        self.pending.swap(0, AcqRel)
    }

    pub fn active(&self) -> Active {
        self.active.lock().unwrap().clone()
    }

    fn changed(&self) {
        self.generation.fetch_add(1, AcqRel);
        self.repaint();
    }

    /// Shell thread: the foreground window changed.
    pub fn on_foreground(&self, hwnd: HWND) {
        if hwnd.is_null() {
            return; // focus is between windows; keep the current choice
        }
        let _g = self.follow_lock.lock().unwrap();
        let Some(app) = apps::app_for_window(hwnd) else {
            // a process B9 cannot inspect (another user, protected): treat it as an app
            // with no profile, so whatever ran in the previous app stops
            self.ctl.stop_all();
            self.follow(None, false);
            return;
        };
        if app.pid == sys::own_pid() {
            let mut a = self.active.lock().unwrap();
            if !a.b9_focused {
                a.b9_focused = true;
                drop(a);
                // focus left the app B9 was following: stop, keep the profile loaded
                self.ctl.stop_all();
                self.changed();
            }
            return;
        }
        let left_app = {
            let a = self.active.lock().unwrap();
            a.app.as_ref().is_none_or(|x| x.pid != app.pid || x.exe != app.exe)
        };
        if left_app {
            self.ctl.stop_all();
        }
        self.follow(Some(app), false);
    }

    /// Re-runs the profile choice for the app B9 is following, after the store changed.
    pub fn reresolve(&self) {
        let _g = self.follow_lock.lock().unwrap();
        let a = self.active();
        self.follow(a.app, a.b9_focused);
    }

    /// Caller holds `follow_lock`.
    fn follow(&self, app: Option<AppInfo>, b9_focused: bool) {
        let (key, profile) = {
            let store = self.store.lock().unwrap();
            let key = store.resolve(app.as_ref().map(|a| a.exe.as_str()));
            (key, store.profile(key).cloned())
        };
        let mut a = self.active.lock().unwrap();
        if key != a.key {
            self.ctl.stop_all();
        }
        match &profile {
            Some(p) => {
                self.ctl.apply_profile(p);
                self.ctl.set_gate(true);
            }
            None => self.ctl.set_gate(false),
        }
        a.key = key;
        a.app = app;
        a.b9_focused = b9_focused;
        drop(a);
        self.changed();
    }

    /// The UI changed a profile: push it to the hot path if it is the live one.
    pub fn profile_edited(&self, key: ProfileKey) {
        let _g = self.follow_lock.lock().unwrap();
        let live = self.active.lock().unwrap().key;
        if live != key {
            return;
        }
        let p = self.store.lock().unwrap().profile(key).cloned();
        if let Some(p) = p {
            self.ctl.apply_profile(&p);
        }
    }

    /// Records where the window sits, in physical pixels, for the current mode.
    pub fn remember_position(&self) {
        let h = self.main();
        if h.is_null() || !window::is_visible(h) {
            return;
        }
        let Some(r) = window::window_rect(h) else { return };
        let mut st = self.store.lock().unwrap();
        match self.mode() {
            Mode::Main => st.prefs.window_pos = Some((r.x, r.y)),
            Mode::Mini => st.prefs.mini_pos = Some((r.x, r.y)),
            Mode::Tray => {}
        }
    }

    /// Stops everything, releases held buttons, saves, removes the tray icon, exits.
    pub fn exit(&self) -> ! {
        if self.exiting.swap(true, AcqRel) {
            loop {
                std::thread::park();
            }
        }
        self.ctl.engine.shutdown();
        self.remember_position();
        if let Ok(st) = self.store.lock() {
            st.save();
        }
        crate::shell::remove_tray(self.shell_hwnd.load(Acquire));
        std::process::exit(0);
    }
}
