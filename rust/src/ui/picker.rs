//! "Add an app": choose from running apps, drag a crosshair onto a window, or browse to an exe.

use std::collections::HashSet;
use std::sync::mpsc::Receiver;

use egui::{pos2, vec2, Align2, Color32, CornerRadius, Id, Order, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};

use super::layout::{app_icon, elided};
use super::theme::{self, glyph};
use super::widgets::{self, card_frame, tag};
use super::{Act, B9App, Live};
use crate::sys::apps::{self, exe_name, AppInfo};

pub struct Picker {
    tab: usize,
    running: Option<Vec<AppInfo>>,
    hover: Option<AppInfo>,
    picked: Option<AppInfo>,
    browse_rx: Option<Receiver<Option<String>>>,
    browsed: Option<String>,
}

impl Picker {
    pub fn new() -> Self {
        Self { tab: 0, running: None, hover: None, picked: None, browse_rx: None, browsed: None }
    }
}

fn at<R>(ui: &mut Ui, rect: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect), f).inner
}

impl B9App {
    pub(super) fn picker_overlay(&mut self, ui: &mut Ui, full: Rect, live: &Live, now: f64) -> bool {
        let ctx = ui.ctx().clone();
        let mut anim = false;
        egui::Area::new(Id::new("picker"))
            .order(Order::Foreground)
            .fixed_pos(full.min)
            .show(&ctx, |ui| {
                ui.set_clip_rect(full);
                let (bg_rect, bg) = ui.allocate_exact_size(full.size(), Sense::click());
                let p = ui.painter().clone();
                p.rect_filled(bg_rect, CornerRadius::same(theme::RADIUS), Color32::from_black_alpha(170));
                let panel = Rect::from_center_size(full.center(), vec2(560.0, 500.0).min(full.size() - vec2(40.0, 40.0)));
                if bg.clicked() && !panel.contains(bg.interact_pointer_pos().unwrap_or_default()) {
                    self.acts.push(Act::ClosePicker);
                }
                card_frame(&p, panel, false);
                p.rect_filled(panel, CornerRadius::same(theme::RADIUS), theme::CARD);
                p.rect_stroke(panel, CornerRadius::same(theme::RADIUS), Stroke::new(1.0, theme::LINE_HI), StrokeKind::Inside);
                let inner = panel.shrink2(vec2(22.0, 18.0));
                p.text(inner.left_top(), Align2::LEFT_TOP, "Add an app", theme::semi(19.0), theme::TEXT);
                p.text(
                    inner.left_top() + vec2(0.0, 30.0),
                    Align2::LEFT_TOP,
                    "B9 switches to this app's profile whenever the app is in front.",
                    theme::ui(12.0),
                    theme::DIM,
                );
                let close = Rect::from_min_size(pos2(inner.right() - 30.0, inner.top() - 4.0), vec2(30.0, 30.0));
                if at(ui, close, |ui| widgets::icon_button(ui, glyph::CLOSE, 30.0, false, "Close")).clicked() {
                    self.acts.push(Act::ClosePicker);
                }

                let seg = Rect::from_min_size(inner.left_top() + vec2(0.0, 62.0), vec2(360.0, 34.0));
                let mut tab = self.picker.as_ref().map(|p| p.tab).unwrap_or(0);
                at(ui, seg, |ui| widgets::segmented(ui, "picker-tab", &["RUNNING", "PICK", "BROWSE"], &mut tab, seg.size(), theme::CYAN));
                if let Some(pk) = self.picker.as_mut() {
                    pk.tab = tab;
                }
                let body = Rect::from_min_max(pos2(inner.left(), seg.bottom() + 16.0), inner.max);
                anim |= match tab {
                    0 => self.tab_running(ui, body, live),
                    1 => self.tab_pick(ui, body, now),
                    _ => self.tab_browse(ui, body),
                };
            });
        anim
    }

    fn known_exes(&self) -> HashSet<String> {
        self.sh.store.lock().unwrap().apps.iter().map(|a| a.exe.clone()).collect()
    }

    fn add_act(&mut self, app_path: &str, exe: &str) -> Act {
        let name = self.app_name(app_path, exe);
        Act::Add { exe: exe.to_string(), path: app_path.to_string(), name }
    }

    /// One selectable app row; returns true when clicked.
    fn app_row(&mut self, ui: &mut Ui, app: &AppInfo, known: bool, badge: Option<&str>) -> bool {
        let ctx = ui.ctx().clone();
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 48.0), Sense::click());
        let p = ui.painter().clone();
        let hovered = resp.hovered();
        p.rect(
            rect,
            CornerRadius::same(10),
            if hovered { theme::RAISED } else { theme::PANEL },
            Stroke::new(1.0, if hovered { theme::LINE_HI } else { theme::LINE }),
            StrokeKind::Inside,
        );
        let name = self.app_name(&app.path, &app.exe);
        let tex = self.icon(&ctx, &app.path);
        let icon = Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), vec2(24.0, 24.0));
        app_icon(&p, icon, tex, &name, theme::CYAN);
        let tw = rect.width() - 150.0;
        let g = elided(&p, &name, theme::semi(13.0), theme::TEXT, tw);
        p.galley(pos2(icon.right() + 12.0, rect.top() + 8.0), g, theme::TEXT);
        let sub = if app.title.is_empty() { app.exe.clone() } else { format!("{} · {}", app.exe, app.title) };
        let g = elided(&p, &sub, theme::ui(11.0), theme::FAINT, tw);
        p.galley(pos2(icon.right() + 12.0, rect.top() + 26.0), g, theme::FAINT);
        let right = pos2(rect.right() - 14.0, rect.center().y);
        if known {
            tag(&p, right, Align2::RIGHT_CENTER, "HAS PROFILE", theme::DIM);
        } else if let Some(b) = badge {
            tag(&p, right, Align2::RIGHT_CENTER, b, theme::CYAN);
        } else if hovered {
            p.text(right, Align2::RIGHT_CENTER, "Add  \u{2192}", theme::semi(12.0), theme::CYAN);
        }
        let resp = if app.path.is_empty() { resp } else { resp.on_hover_text(&app.path) };
        resp.clicked()
    }

    fn tab_running(&mut self, ui: &mut Ui, body: Rect, live: &Live) -> bool {
        let p = ui.painter().clone();
        let need_load = self.picker.as_ref().is_some_and(|pk| pk.running.is_none());
        if need_load {
            let list = apps::running_apps();
            if let Some(pk) = self.picker.as_mut() {
                pk.running = Some(list);
            }
        }
        let known = self.known_exes();
        let refresh = Rect::from_min_size(pos2(body.right() - 30.0, body.top() - 2.0), vec2(30.0, 30.0));
        p.text(body.left_top() + vec2(0.0, 6.0), Align2::LEFT_TOP, "Apps with an open window", theme::semi(12.0), theme::DIM);
        if at(ui, refresh, |ui| widgets::icon_button(ui, glyph::REFRESH, 30.0, false, "Refresh the list")).clicked() {
            if let Some(pk) = self.picker.as_mut() {
                pk.running = None;
            }
        }
        let list_rect = Rect::from_min_max(pos2(body.left(), body.top() + 34.0), body.max);
        let mut list = self.picker.as_ref().and_then(|pk| pk.running.clone()).unwrap_or_default();
        // the last app you used goes first
        let last = live.app.clone().filter(|a| !known.contains(&a.exe));
        if let Some(l) = &last {
            list.retain(|a| a.exe != l.exe);
        }
        let mut chosen: Option<Act> = None;
        at(ui, list_rect, |ui| {
            egui::ScrollArea::vertical().id_salt("running").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if let Some(l) = &last {
                    if self.app_row(ui, l, false, Some("LAST USED")) {
                        chosen = Some(self.add_act(&l.path, &l.exe));
                    }
                }
                for a in &list {
                    let k = known.contains(&a.exe);
                    if self.app_row(ui, a, k, None) {
                        chosen = Some(if k {
                            let id = self.sh.store.lock().unwrap().apps.iter().find(|x| x.exe == a.exe).map(|x| x.id);
                            match id {
                                Some(id) => {
                                    self.acts.push(Act::ClosePicker);
                                    Act::Select(crate::profiles::ProfileKey::App(id))
                                }
                                None => self.add_act(&a.path, &a.exe),
                            }
                        } else {
                            self.add_act(&a.path, &a.exe)
                        });
                    }
                }
                if list.is_empty() && last.is_none() {
                    ui.label(egui::RichText::new("No other app windows are open.").color(theme::FAINT));
                }
            });
        });
        if let Some(a) = chosen {
            self.acts.push(a);
        }
        false
    }

    fn tab_pick(&mut self, ui: &mut Ui, body: Rect, now: f64) -> bool {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        let center = pos2(body.center().x, body.top() + 78.0);
        let target = Rect::from_center_size(center, vec2(104.0, 104.0));
        let resp = ui.interact(target, Id::new("crosshair"), Sense::drag());
        let dragging = resp.dragged();
        let t = now as f32;

        // the target: pulsing rings and the crosshair glyph
        let pulse = 0.5 + 0.5 * (t * 2.4).sin();
        for (i, r) in [50.0f32, 38.0, 26.0].iter().enumerate() {
            let a = if dragging { 0.25 } else { 0.18 + 0.22 * pulse * (1.0 - i as f32 * 0.25) };
            p.circle_stroke(center, *r, Stroke::new(1.0, theme::CYAN.gamma_multiply(a)));
        }
        if !dragging {
            p.text(center, Align2::CENTER_CENTER, glyph::TARGET, theme::icon(30.0), theme::CYAN);
        }

        if dragging {
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            let hit = apps::app_under_cursor().filter(|a| a.pid != crate::sys::own_pid());
            if let Some(pk) = self.picker.as_mut() {
                pk.hover = hit;
            }
            if let Some(ptr) = ctx.input(|i| i.pointer.latest_pos()) {
                p.line_segment([center, ptr], Stroke::new(1.5, theme::CYAN.gamma_multiply(0.6)));
                p.circle_stroke(ptr, 10.0, Stroke::new(1.5, theme::CYAN));
            }
        }
        if resp.drag_stopped() {
            if let Some(pk) = self.picker.as_mut() {
                pk.picked = pk.hover.take();
            }
        }

        let info_y = target.bottom() + 22.0;
        let hover = self.picker.as_ref().and_then(|pk| pk.hover.clone());
        let picked = self.picker.as_ref().and_then(|pk| pk.picked.clone());
        if dragging {
            let text = match &hover {
                Some(a) => format!("Over: {}  ({})", self.app_name(&a.path, &a.exe), a.exe),
                None => "Move over the window of the app you want".to_string(),
            };
            p.text(pos2(body.center().x, info_y), Align2::CENTER_TOP, text, theme::semi(13.0), theme::TEXT);
        } else if let Some(a) = picked {
            p.text(pos2(body.center().x, info_y), Align2::CENTER_TOP, "You picked", theme::ui(12.0), theme::FAINT);
            let row = Rect::from_min_size(pos2(body.left(), info_y + 24.0), vec2(body.width(), 48.0));
            let known = self.known_exes().contains(&a.exe);
            let clicked = at(ui, row, |ui| self.app_row(ui, &a, known, Some("ADD")));
            let btn = Rect::from_min_size(pos2(body.center().x - 90.0, row.bottom() + 16.0), vec2(180.0, 32.0));
            let name = self.app_name(&a.path, &a.exe);
            let add = at(ui, btn, |ui| widgets::pill_button(ui, Some(glyph::ADD), &format!("Add {name}"), theme::CYAN, Some(180.0))).clicked();
            if (clicked || add) && !known {
                let act = self.add_act(&a.path, &a.exe);
                self.acts.push(act);
            }
        } else {
            p.text(
                pos2(body.center().x, info_y),
                Align2::CENTER_TOP,
                "Press on the target, drag it onto any window, then let go",
                theme::semi(13.0),
                theme::TEXT,
            );
            p.text(
                pos2(body.center().x, info_y + 22.0),
                Align2::CENTER_TOP,
                "Handy for games and apps whose window has no title",
                theme::ui(11.5),
                theme::FAINT,
            );
        }
        dragging || !dragging
    }

    fn tab_browse(&mut self, ui: &mut Ui, body: Rect) -> bool {
        let p = ui.painter().clone();
        // collect a finished dialog
        let mut waiting = false;
        if let Some(pk) = self.picker.as_mut() {
            if let Some(rx) = &pk.browse_rx {
                match rx.try_recv() {
                    Ok(path) => {
                        pk.browse_rx = None;
                        if path.is_some() {
                            pk.browsed = path;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => waiting = true,
                    Err(_) => pk.browse_rx = None,
                }
            }
        }
        p.text(body.left_top() + vec2(0.0, 6.0), Align2::LEFT_TOP, "Choose the program file (.exe) of the app", theme::semi(13.0), theme::TEXT);
        p.text(
            body.left_top() + vec2(0.0, 28.0),
            Align2::LEFT_TOP,
            "Works for apps that are not running yet. B9 matches on the file name.",
            theme::ui(11.5),
            theme::FAINT,
        );
        let btn = Rect::from_min_size(body.left_top() + vec2(0.0, 62.0), vec2(170.0, 32.0));
        let label = if waiting { "Dialog is open…" } else { "Choose .exe…" };
        let clicked = at(ui, btn, |ui| widgets::pill_button(ui, Some(glyph::FOLDER), label, theme::CYAN, Some(170.0))).clicked();
        if clicked && !waiting {
            let owner = self.sh.main_hwnd.load(std::sync::atomic::Ordering::Acquire);
            if let Some(pk) = self.picker.as_mut() {
                pk.browse_rx = Some(apps::browse_exe(owner));
            }
        }
        let browsed = self.picker.as_ref().and_then(|pk| pk.browsed.clone());
        if let Some(path) = browsed {
            let exe = exe_name(&path);
            let a = AppInfo { pid: 0, path: path.clone(), exe: exe.clone(), title: String::new() };
            let row = Rect::from_min_size(pos2(body.left(), btn.bottom() + 22.0), vec2(body.width(), 48.0));
            let known = self.known_exes().contains(&exe);
            let clicked_row = at(ui, row, |ui| self.app_row(ui, &a, known, Some("ADD")));
            let add_btn = Rect::from_min_size(pos2(body.left(), row.bottom() + 14.0), vec2(170.0, 32.0));
            let add = !known
                && at(ui, add_btn, |ui| widgets::pill_button(ui, Some(glyph::ADD), "Add this app", theme::CYAN, Some(170.0))).clicked();
            if (clicked_row || add) && !known {
                let act = self.add_act(&path, &exe);
                self.acts.push(act);
            }
        }
        waiting
    }
}
