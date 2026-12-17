//! The window: main view, mini pill, and the moves between them and the tray.

mod cards;
mod fx;
mod layout;
mod mini;
mod picker;
mod theme;
mod widgets;

use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use egui::{Color32, TextureHandle};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::core::controller::{CaptureEvent, CaptureTarget};
use crate::core::engine::ChannelId;
use crate::core::hotkey::{BindKind, Binding};
use crate::profiles::{pretty_exe, ProfileKey};
use crate::state::{Mode, Shared, SHOW_MAIN, SHOW_MINI};
use crate::sys::apps::{self, AppInfo};
use crate::sys::window::{self, Rect as WinRect};

pub const MAIN_W: f32 = 880.0;
pub const MAIN_H: f32 = 720.0;
pub const MINI_W: f32 = 176.0;
pub const MINI_H: f32 = 40.0;

pub fn run(shared: &'static Shared, rx: Receiver<CaptureEvent>) {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Project B9")
        .with_app_id("ProjectB9")
        .with_inner_size([MAIN_W, MAIN_H])
        .with_min_inner_size([MINI_W - 40.0, MINI_H - 10.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false);
    if let Some((w, h, rgba)) = crate::sys::own_icon_rgba(64) {
        viewport = viewport.with_icon(egui::IconData { rgba, width: w as u32, height: h as u32 });
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Project B9",
        options,
        Box::new(move |cc| {
            shared.set_ctx(cc.egui_ctx.clone());
            if let Ok(h) = cc.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    shared.main_hwnd.store(w.hwnd.get(), std::sync::atomic::Ordering::Release);
                }
            }
            theme::install(&cc.egui_ctx);
            // winit registered its own raw-input target when the event loop started; take it back.
            crate::core::raw_input::reassert();
            Ok(Box::new(B9App::new(&cc.egui_ctx, shared, rx)))
        }),
    );
    if let Err(e) = result {
        crate::log::error("ui", &format!("window failed: {e}"));
    }
}

/// What the live engine is doing, gathered once per frame.
pub(crate) struct Live {
    pub key: ProfileKey,
    pub app: Option<AppInfo>,
    pub b9_focused: bool,
    pub active: [bool; 3],
    pub rate: [f64; 3],
    pub since_click: [f32; 3],
    pub activity: [f32; 3],
}

impl Live {
    pub fn any_active(&self) -> bool {
        self.active.iter().any(|a| *a)
    }
    /// The accent of the first running channel, or None.
    pub fn accent(&self) -> Option<Color32> {
        (0..3).find(|i| self.active[*i]).map(|i| theme::ACCENTS[i])
    }
    pub fn total_rate(&self) -> f64 {
        self.rate.iter().sum()
    }
}

pub(crate) enum Act {
    Select(ProfileKey),
    Delete(u64),
    ResetToGlobal(u64),
    Add { exe: String, path: String, name: String },
    OnlyMine(bool),
    Topmost(bool),
    Mini,
    Tray,
    Main,
    Exit,
    OpenPicker,
    ClosePicker,
    Capture(CaptureTarget),
    Clear(CaptureTarget),
    MiniMenu,
}

pub struct B9App {
    sh: &'static Shared,
    rx: Receiver<CaptureEvent>,
    sprites: fx::Sprites,
    field: fx::AsciiField,
    orb: fx::AsciiOrb,
    sel: ProfileKey,
    page: usize,
    capture: Option<(ProfileKey, CaptureTarget)>,
    icons: HashMap<String, Option<TextureHandle>>,
    names: HashMap<String, String>,
    picker: Option<picker::Picker>,
    save_at: Option<f64>,
    armed_delete: Option<(u64, f64)>,
    armed_reset: Option<(u64, f64)>,
    drag: Option<((i32, i32), (i32, i32))>,
    placed: bool,
    /// Passes left before "start in mini" runs: eframe shows the window only after its
    /// first paint, and morphing it before that leaves a broken pill.
    start_mini_in: u8,
    last_clicks: [u64; 3],
    last_click_t: [f64; 3],
    acts: Vec<Act>,
    mini_hover: f32,
}

impl B9App {
    fn new(ctx: &egui::Context, sh: &'static Shared, rx: Receiver<CaptureEvent>) -> Self {
        let e = sh.ctl.engine;
        Self {
            sh,
            rx,
            sprites: fx::Sprites::new(ctx),
            field: fx::AsciiField::new(),
            orb: fx::AsciiOrb::new(),
            sel: sh.active().key.min_global(),
            page: 0,
            capture: None,
            icons: HashMap::new(),
            names: HashMap::new(),
            picker: None,
            save_at: None,
            armed_delete: None,
            armed_reset: None,
            drag: None,
            placed: false,
            start_mini_in: 0,
            last_clicks: [e.clicks(ChannelId::Left), e.clicks(ChannelId::Right), e.clicks(ChannelId::Key)],
            last_click_t: [-10.0; 3],
            acts: Vec::new(),
            mini_hover: 0.0,
        }
    }

    fn ppp(ctx: &egui::Context) -> f32 {
        ctx.pixels_per_point()
    }

    fn main_rect(&self, ctx: &egui::Context) -> WinRect {
        let ppp = Self::ppp(ctx);
        let (w, h) = ((MAIN_W * ppp).round() as i32, (MAIN_H * ppp).round() as i32);
        let saved = self.sh.store.lock().unwrap().prefs.window_pos;
        let (x, y) = match saved {
            Some(p) => p,
            None => {
                let (cx, cy) = window::cursor_pos();
                let wa = window::work_area_at(cx, cy).unwrap_or(WinRect { x: 0, y: 0, w: 1280, h: 800 });
                (wa.x + (wa.w - w) / 2, wa.y + (wa.h - h) / 2)
            }
        };
        window::clamp_to_work(WinRect { x, y, w, h })
    }

    fn mini_rect(&self, ctx: &egui::Context) -> WinRect {
        let ppp = Self::ppp(ctx);
        let (w, h) = ((MINI_W * ppp).round() as i32, (MINI_H * ppp).round() as i32);
        let saved = self.sh.store.lock().unwrap().prefs.mini_pos;
        let (x, y) = match saved {
            Some(p) => p,
            None => {
                let wa = window::work_area_of_window(self.sh.main()).unwrap_or(WinRect { x: 0, y: 0, w: 1280, h: 800 });
                let m = (24.0 * ppp) as i32;
                (wa.x + wa.w - w - m, wa.y + wa.h - h - m)
            }
        };
        window::clamp_to_work(WinRect { x, y, w, h })
    }

    fn topmost_pref(&self) -> bool {
        self.sh.store.lock().unwrap().prefs.always_on_top
    }

    /// First frame: put the window where it was last time.
    fn place(&mut self, ctx: &egui::Context) {
        let h = self.sh.main();
        if h.is_null() {
            return;
        }
        self.placed = true;
        window::set_corner_preference(h, 2);
        let r = self.main_rect(ctx);
        window::set_rect(h, r, self.topmost_pref());
        if self.sh.store.lock().unwrap().prefs.start_in_mini {
            self.start_mini_in = 3;
            ctx.request_repaint();
        }
    }

    fn to_mini(&mut self, ctx: &egui::Context) {
        let h = self.sh.main();
        if self.sh.mode() == Mode::Mini {
            return;
        }
        if self.sh.mode() == Mode::Main {
            self.sh.remember_position();
        }
        self.cancel_capture();
        let r = self.mini_rect(ctx);
        window::hide(h);
        window::set_tool_window(h, true);
        window::set_corner_preference(h, 1);
        window::set_rect(h, r, true);
        window::show_no_activate(h);
        self.sh.set_mode(Mode::Mini);
        self.save_soon(ctx);
        ctx.request_repaint();
    }

    fn to_main(&mut self, ctx: &egui::Context) {
        let h = self.sh.main();
        let from = self.sh.mode();
        if from == Mode::Mini {
            self.sh.remember_position();
            window::hide(h);
            window::set_tool_window(h, false);
            window::set_corner_preference(h, 2);
        }
        if from != Mode::Main {
            let r = self.main_rect(ctx);
            window::set_rect(h, r, self.topmost_pref());
        }
        window::bring_to_front(h);
        self.sh.set_mode(Mode::Main);
        ctx.request_repaint();
    }

    fn to_tray(&mut self, ctx: &egui::Context) {
        let h = self.sh.main();
        self.sh.remember_position();
        self.cancel_capture();
        window::hide(h);
        if self.sh.mode() == Mode::Mini {
            // leave the hidden window in its main shape, ready to be shown again
            window::set_tool_window(h, false);
            window::set_corner_preference(h, 2);
            let r = self.main_rect(ctx);
            window::set_rect(h, r, self.topmost_pref());
            window::hide(h);
        }
        self.sh.set_mode(Mode::Tray);
        self.save_now();
    }

    fn handle_pending(&mut self, ctx: &egui::Context) {
        let p = self.sh.take_pending();
        if p & SHOW_MINI != 0 {
            self.to_mini(ctx);
        } else if p & SHOW_MAIN != 0 {
            self.to_main(ctx);
        }
    }

    // ── profiles ────────────────────────────────────────────────────────────

    fn save_soon(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.save_at = Some(now + 0.6);
    }
    fn save_now(&mut self) {
        self.save_at = None;
        if let Ok(st) = self.sh.store.lock() {
            st.save();
        }
    }
    fn save_if_due(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(t) = self.save_at {
            if now >= t {
                self.save_now();
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64((t - now).max(0.01)));
            }
        }
    }

    /// Applies an edit to the selected profile, saves soon and updates the hot path.
    fn edit_profile(&mut self, ctx: &egui::Context, key: ProfileKey, f: impl FnOnce(&mut crate::profiles::Profile)) {
        {
            let mut st = self.sh.store.lock().unwrap();
            let Some(p) = st.profile_mut(key) else { return };
            f(p);
        }
        self.sh.profile_edited(key);
        self.save_soon(ctx);
    }

    fn cancel_capture(&mut self) {
        if self.capture.take().is_some() {
            self.sh.ctl.cancel_capture();
        }
    }

    fn drain_captures(&mut self, ctx: &egui::Context) {
        // Read the mode before draining: the hot path sends its event before it clears
        // the mode, so "none" seen here means any event is already in the channel.
        let mode_cleared = self.sh.ctl.capture_mode() == CaptureTarget::None;
        while let Ok(ev) = self.rx.try_recv() {
            let Some((key, target)) = self.capture else { continue };
            if ev.target != target {
                continue;
            }
            self.capture = None;
            if ev.kind == BindKind::Key && ev.vk == 0x1B {
                continue; // Esc cancels
            }
            match target.channel() {
                Some(ch) => {
                    let b = Binding::new(ev.kind, ev.vk);
                    self.edit_profile(ctx, key, |p| p.assign_trigger(ch, b));
                }
                None if target == CaptureTarget::SendKey && ev.kind == BindKind::Key => {
                    self.edit_profile(ctx, key, |p| p.send_key = ev.vk);
                }
                None => {}
            }
        }
        if self.capture.is_some() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.cancel_capture();
        }
        // the hot path may have finished a capture we no longer track
        if self.capture.is_some() && mode_cleared {
            self.capture = None;
        }
    }

    fn run_acts(&mut self, ctx: &egui::Context, now: f64) {
        let acts = std::mem::take(&mut self.acts);
        for a in acts {
            match a {
                Act::Select(k) => {
                    if k != self.sel {
                        self.cancel_capture();
                        self.sel = k;
                        self.armed_reset = None;
                    }
                }
                Act::Delete(id) => {
                    if self.armed_delete.is_some_and(|(d, t)| d == id && now - t < 4.0) {
                        self.armed_delete = None;
                        self.sh.store.lock().unwrap().remove_app(id);
                        if self.sel == ProfileKey::App(id) {
                            self.cancel_capture();
                            self.sel = ProfileKey::Global;
                        }
                        self.sh.reresolve();
                        self.save_now();
                    } else {
                        self.armed_delete = Some((id, now));
                    }
                }
                Act::ResetToGlobal(id) => {
                    if self.armed_reset.is_some_and(|(d, t)| d == id && now - t < 4.0) {
                        self.armed_reset = None;
                        self.cancel_capture();
                        self.sh.store.lock().unwrap().reset_to_global(id);
                        self.sh.profile_edited(ProfileKey::App(id));
                        self.save_now();
                    } else {
                        self.armed_reset = Some((id, now));
                    }
                }
                Act::Add { exe, path, name } => {
                    let id = self.sh.store.lock().unwrap().add_app(&exe, &path, &name);
                    self.sel = ProfileKey::App(id);
                    self.picker = None;
                    self.sh.reresolve();
                    self.save_now();
                }
                Act::OnlyMine(on) => {
                    self.sh.store.lock().unwrap().prefs.only_my_apps = on;
                    self.sh.reresolve();
                    self.save_soon(ctx);
                }
                Act::Topmost(on) => {
                    self.sh.store.lock().unwrap().prefs.always_on_top = on;
                    window::set_topmost(self.sh.main(), on);
                    self.save_soon(ctx);
                }
                Act::Mini => self.to_mini(ctx),
                Act::Tray => self.to_tray(ctx),
                Act::Main => self.to_main(ctx),
                Act::Exit => self.sh.exit(),
                Act::OpenPicker => {
                    self.cancel_capture();
                    self.picker = Some(picker::Picker::new());
                }
                Act::ClosePicker => self.picker = None,
                Act::Capture(t) => {
                    if self.capture == Some((self.sel, t)) {
                        self.cancel_capture();
                    } else {
                        self.capture = Some((self.sel, t));
                        self.sh.ctl.begin_capture(t);
                    }
                }
                Act::Clear(t) => {
                    self.cancel_capture();
                    let key = self.sel;
                    match t.channel() {
                        Some(ch) => self.edit_profile(ctx, key, |p| p.channel_mut(ch).trigger = Binding::NONE),
                        None => self.edit_profile(ctx, key, |p| p.send_key = 0x20),
                    }
                }
                Act::MiniMenu => mini::context_menu(self, ctx),
            }
        }
    }

    // ── per-frame data ──────────────────────────────────────────────────────

    fn live(&mut self, now: f64) -> Live {
        let a = self.sh.active();
        let e = self.sh.ctl.engine;
        let mut l = Live {
            key: a.key,
            app: a.app,
            b9_focused: a.b9_focused,
            active: [false; 3],
            rate: [0.0; 3],
            since_click: [10.0; 3],
            activity: [0.0; 3],
        };
        for id in ChannelId::ALL {
            let i = id.ix();
            let c = e.clicks(id);
            if c != self.last_clicks[i] {
                self.last_clicks[i] = c;
                self.last_click_t[i] = now;
                self.orb.pulse(now, theme::ACCENTS[i]);
            }
            l.active[i] = e.is_active(id);
            if l.active[i] {
                l.rate[i] = e.measured_rate(id);
                l.activity[i] = (0.35 + 0.65 * (l.rate[i] / 40.0).min(1.0)) as f32;
            }
            l.since_click[i] = (now - self.last_click_t[i]) as f32;
        }
        l
    }

    /// Friendly name for an exe path: the file description, else the file name.
    fn app_name(&mut self, path: &str, exe: &str) -> String {
        if let Some(n) = self.names.get(path) {
            return n.clone();
        }
        let n = apps::file_description(path).unwrap_or_else(|| pretty_exe(exe));
        self.names.insert(path.to_string(), n.clone());
        n
    }

    fn icon(&mut self, ctx: &egui::Context, path: &str) -> Option<egui::TextureId> {
        if path.is_empty() {
            return None;
        }
        if !self.icons.contains_key(path) {
            let tex = apps::exe_icon_rgba(path, 32).map(|(w, h, rgba)| {
                ctx.load_texture(format!("icon:{path}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), egui::TextureOptions::LINEAR)
            });
            self.icons.insert(path.to_string(), tex);
        }
        self.icons.get(path).and_then(|t| t.as_ref().map(|t| t.id()))
    }

    /// Manual window drag (title bar and pill): follows the OS cursor.
    fn drag_window(&mut self, ctx: &egui::Context, resp: &egui::Response) -> bool {
        let h = self.sh.main();
        if resp.drag_started() {
            if let Some(r) = window::window_rect(h) {
                self.drag = Some((window::cursor_pos(), (r.x, r.y)));
            }
        }
        if resp.dragged() {
            if let Some(((sx, sy), (wx, wy))) = self.drag {
                let (cx, cy) = window::cursor_pos();
                window::set_pos(h, wx + cx - sx, wy + cy - sy);
                ctx.request_repaint();
            }
        }
        if resp.drag_stopped() {
            let moved = self.drag.take().is_some();
            self.sh.remember_position();
            self.save_soon(ctx);
            return moved;
        }
        self.drag.is_some()
    }
}

trait KeyExt {
    fn min_global(self) -> ProfileKey;
}
impl KeyExt for ProfileKey {
    /// "Off" is not a profile you can edit; show Global instead.
    fn min_global(self) -> ProfileKey {
        if self == ProfileKey::Off {
            ProfileKey::Global
        } else {
            self
        }
    }
}

impl eframe::App for B9App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.placed {
            self.place(ctx);
        } else if self.start_mini_in > 0 && self.sh.mode() != Mode::Main {
            self.start_mini_in = 0; // the user already moved it elsewhere
        } else if self.start_mini_in > 0 {
            self.start_mini_in -= 1;
            if self.start_mini_in == 0 && window::is_visible(self.sh.main()) {
                self.to_mini(ctx);
            } else {
                if self.start_mini_in == 0 {
                    self.start_mini_in = 1; // not shown yet: try again next pass
                }
                ctx.request_repaint();
            }
        }
        self.handle_pending(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.1);
        self.drain_captures(&ctx);
        if self.sh.store.lock().unwrap().profile(self.sel).is_none() {
            self.sel = ProfileKey::Global;
        }
        let live = self.live(now);
        let animating = match self.sh.mode() {
            Mode::Main => self.main_ui(ui, &live, now, dt),
            Mode::Mini => self.mini_ui(ui, &live, now, dt),
            Mode::Tray => false,
        };
        self.run_acts(&ctx, now);
        self.save_if_due(&ctx, now);
        // Full frame rate only while something real is happening: a drag, the pointer
        // moving, or a channel running. Ambient motion (orb, field) runs at 30 fps when
        // B9 has focus and 12 fps behind other windows, so it never eats a core next to a game.
        let (pointer_moving, focused) = ctx.input(|i| (i.pointer.is_moving(), i.viewport().focused.unwrap_or(true)));
        if self.drag.is_some() || (animating && (pointer_moving || live.any_active())) {
            ctx.request_repaint();
        } else if animating {
            ctx.request_repaint_after(Duration::from_millis(if focused { 33 } else { 83 }));
        } else if live.any_active() || self.capture.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}
