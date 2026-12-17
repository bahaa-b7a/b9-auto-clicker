//! The main view: title bar, profile sidebar, content area, footer.

use egui::{pos2, vec2, Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};

use super::fx;
use super::theme::{self, glyph};
use super::widgets::{self, card_frame, tag};
use super::{Act, B9App, Live};
use crate::profiles::ProfileKey;

const TITLE_H: f32 = 46.0;
const FOOTER_H: f32 = 34.0;
const SIDE_W: f32 = 250.0;

pub(super) fn elided(painter: &egui::Painter, text: &str, font: egui::FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(10.0));
    painter.layout_job(job)
}

/// Exe icon, or a lettered tile when there is none.
pub(super) fn app_icon(painter: &egui::Painter, rect: Rect, tex: Option<egui::TextureId>, name: &str, accent: Color32) {
    match tex {
        Some(t) => {
            painter.image(t, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            painter.rect_filled(rect, CornerRadius::same(6), theme::RAISED);
            let letter = name.chars().next().unwrap_or('?').to_uppercase().to_string();
            painter.text(rect.center(), Align2::CENTER_CENTER, letter, theme::bold(rect.height() * 0.5), accent);
        }
    }
}

impl B9App {
    pub(super) fn main_ui(&mut self, ui: &mut Ui, live: &Live, now: f64, dt: f32) -> bool {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        let painter = ui.painter().clone();
        let mut anim = false;

        // window body and the ascii-wake field behind everything
        painter.rect_filled(full, CornerRadius::same(theme::RADIUS), theme::BG);
        let ptr = ctx.input(|i| i.pointer.hover_pos());
        if ctx.input(|i| i.pointer.any_pressed()) {
            if let Some(p) = ptr {
                let c = live.accent().unwrap_or(theme::CYAN);
                self.field.ripple(p, now, c);
            }
        }
        let reduce = self.sh.store.lock().unwrap().prefs.reduce_motion;
        if !reduce {
            let field_painter = painter.with_clip_rect(full.shrink(2.0));
            anim |= self.field.paint(&field_painter, full, ptr, now, dt, live.accent().unwrap_or(theme::CYAN));
        }

        let title = Rect::from_min_size(full.min, vec2(full.width(), TITLE_H));
        let footer = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOTER_H), full.max);
        let side = Rect::from_min_max(pos2(full.left(), title.bottom()), pos2(full.left() + SIDE_W, footer.top()));
        let content = Rect::from_min_max(pos2(side.right(), title.bottom()), pos2(full.right(), footer.top()));

        anim |= self.title_bar(ui, title, live, now, dt);
        anim |= self.sidebar(ui, side, live, now, dt);
        anim |= self.content(ui, content, live, now, dt);
        self.footer(ui, footer, live);

        if self.picker.is_some() {
            anim |= self.picker_overlay(ui, full, live, now);
        }
        painter.rect_stroke(full, CornerRadius::same(theme::RADIUS), Stroke::new(1.0, theme::LINE_HI), StrokeKind::Inside);
        anim
    }

    fn title_bar(&mut self, ui: &mut Ui, rect: Rect, live: &Live, now: f64, dt: f32) -> bool {
        let ctx = ui.ctx().clone();
        let drag = ui.interact(rect, Id::new("title-drag"), Sense::click_and_drag());
        self.drag_window(&ctx, &drag);
        let p = ui.painter().clone();
        let ptr = ctx.input(|i| i.pointer.hover_pos());

        // logo: "B9" in heated dots
        let pitch = 2.7;
        let size = fx::word_size("B9", pitch);
        let origin = pos2(rect.left() + 18.0, rect.center().y - size.y / 2.0);
        let since = live.since_click.iter().cloned().fold(10.0, f32::min);
        let act = live.activity.iter().cloned().fold(0.0, f32::max);
        let mut anim = fx::heat_word(&ctx, &p, &self.sprites, Id::new("logo"), "B9", origin, pitch, ptr, act, since, now, dt);
        let x = origin.x + size.x + 12.0;
        let r = fx::spaced(&p, pos2(x, rect.center().y), Align2::LEFT_CENTER, "PROJECT B9", theme::semi(11.5), theme::TEXT, 1.8);
        let v = p.text(pos2(r.right() + 8.0, rect.center().y + 0.5), Align2::LEFT_CENTER, "v10", theme::mono(11.0), theme::FAINT);
        let chip_pos = pos2(v.right() + 10.0, rect.center().y);
        let chip = if self.sh.elevated {
            tag(&p, chip_pos, Align2::LEFT_CENTER, "ADMIN", theme::CYAN)
        } else {
            tag(&p, chip_pos, Align2::LEFT_CENTER, "LIMITED", theme::AMBER)
        };
        let chip_resp = ui.interact(chip, Id::new("elev-chip"), Sense::hover());
        chip_resp.on_hover_text(if self.sh.elevated {
            "Running as administrator: B9 can click into every app, including games that run elevated."
        } else {
            "Running without admin rights: apps that run as administrator ignore B9's clicks. Restart B9 and accept the prompt to fix this."
        });

        // window buttons
        let btn = 34.0;
        let mut x = rect.right() - 10.0 - btn;
        let y = rect.center().y - btn / 2.0;
        let mut button = |ui: &mut Ui, g: &str, danger: bool, tip: &str, x: f32| {
            let r = Rect::from_min_size(pos2(x, y), vec2(btn, btn));
            ui.scope_builder(UiBuilder::new().max_rect(r), |ui| widgets::icon_button(ui, g, btn, danger, tip)).inner
        };
        if button(ui, glyph::CLOSE, true, "Exit B9", x).clicked() {
            self.acts.push(Act::Exit);
        }
        x -= btn + 2.0;
        if button(ui, glyph::TRAY, false, "Hide to the tray (B9 keeps working)", x).clicked() {
            self.acts.push(Act::Tray);
        }
        x -= btn + 2.0;
        if button(ui, glyph::PILL, false, "Shrink to a status pill (always on top)", x).clicked() {
            self.acts.push(Act::Mini);
        }
        anim |= self.drag.is_some();
        anim
    }

    fn sidebar(&mut self, ui: &mut Ui, rect: Rect, live: &Live, now: f64, dt: f32) -> bool {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        p.rect_filled(
            Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom())),
            CornerRadius::ZERO,
            theme::PANEL.gamma_multiply(0.55),
        );
        p.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0, theme::LINE));
        let inner = rect.shrink2(vec2(14.0, 12.0));
        let mut anim = false;

        // ── hero: the orb and the app B9 is following
        let hero = Rect::from_min_size(inner.min, vec2(inner.width(), 200.0));
        let hovered = ui.rect_contains_pointer(hero);
        card_frame(&p, hero, hovered);
        let ptr = ctx.input(|i| i.pointer.hover_pos());
        let tint = live.accent().unwrap_or(match live.key {
            ProfileKey::Off => theme::FAINT,
            ProfileKey::App(_) => theme::CYAN,
            ProfileKey::Global => theme::BLUE,
        });
        let act = live.activity.iter().cloned().fold(0.0, f32::max);
        let orb_rect = Rect::from_min_size(hero.min + vec2(6.0, 6.0), vec2(hero.width() - 12.0, 118.0));
        let reduce = self.sh.store.lock().unwrap().prefs.reduce_motion;
        let orb_painter = p.with_clip_rect(hero.shrink(1.0));
        anim |= self.orb.paint(&orb_painter, orb_rect, ptr, now, dt, act, tint, reduce);

        let (name, sub, tex) = self.following(&ctx, live);
        let y = orb_rect.bottom() + 8.0;
        fx::spaced(&p, pos2(hero.left() + 14.0, y), Align2::LEFT_TOP, "FOLLOWING", theme::semi(9.5), theme::FAINT, 1.6);
        let row = Rect::from_min_size(pos2(hero.left() + 14.0, y + 18.0), vec2(hero.width() - 28.0, 22.0));
        let icon_rect = Rect::from_min_size(row.min, vec2(20.0, 20.0));
        super::layout::app_icon(&p, icon_rect, tex, &name, tint);
        let g = elided(&p, &name, theme::semi(15.0), theme::TEXT, row.width() - 28.0);
        p.galley(pos2(icon_rect.right() + 8.0, row.center().y - g.size().y / 2.0), g, theme::TEXT);
        let sg = elided(&p, &sub, theme::ui(12.0), theme::DIM, row.width());
        p.galley(pos2(row.left(), row.bottom() + 5.0), sg, theme::DIM);

        // ── profile list
        let list_top = hero.bottom() + 16.0;
        let count = self.sh.store.lock().unwrap().apps.len();
        fx::spaced(&p, pos2(inner.left() + 2.0, list_top), Align2::LEFT_TOP, "PROFILES", theme::semi(9.5), theme::FAINT, 1.6);
        p.text(pos2(inner.right() - 2.0, list_top), Align2::RIGHT_TOP, format!("{}", count + 1), theme::mono(10.5), theme::FAINT);

        let bottom_h = 96.0;
        let list = Rect::from_min_max(pos2(inner.left(), list_top + 20.0), pos2(inner.right(), inner.bottom() - bottom_h));
        let rows = self.profile_rows();
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            egui::ScrollArea::vertical().id_salt("profiles").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for (key, name, exe, path) in rows {
                    anim |= self.profile_row(ui, key, &name, &exe, &path, live, now);
                }
            });
        });

        // ── add + only-my-apps
        let add = Rect::from_min_size(pos2(inner.left(), inner.bottom() - bottom_h + 10.0), vec2(inner.width(), 32.0));
        let clicked = ui
            .scope_builder(UiBuilder::new().max_rect(add), |ui| {
                widgets::pill_button(ui, Some(glyph::ADD), "Add app", theme::CYAN, Some(add.width()))
            })
            .inner
            .clicked();
        if clicked {
            self.acts.push(Act::OpenPicker);
        }
        let om = Rect::from_min_max(pos2(inner.left(), add.bottom() + 10.0), inner.max);
        let mut only = self.sh.store.lock().unwrap().prefs.only_my_apps;
        p.text(pos2(om.left() + 2.0, om.top() + 6.0), Align2::LEFT_TOP, "Only my apps", theme::semi(12.5), theme::TEXT);
        p.text(pos2(om.left() + 2.0, om.top() + 25.0), Align2::LEFT_TOP, "Pause B9 in apps without a profile", theme::ui(11.0), theme::FAINT);
        let tr = Rect::from_min_size(pos2(om.right() - 44.0, om.top() + 8.0), vec2(44.0, 24.0));
        let changed = ui
            .scope_builder(UiBuilder::new().max_rect(tr), |ui| widgets::liquid_toggle(ui, &mut only, theme::AMBER, 1.0))
            .inner
            .changed();
        if changed {
            self.acts.push(Act::OnlyMine(only));
        }
        anim
    }

    /// Name, status line and icon for the hero card.
    fn following(&mut self, ctx: &egui::Context, live: &Live) -> (String, String, Option<egui::TextureId>) {
        let Some(app) = live.app.clone() else {
            return ("Your desktop".into(), "Global defaults".into(), None);
        };
        let tex = self.icon(ctx, &app.path);
        let (name, sub) = match live.key {
            ProfileKey::App(id) => {
                let n = self.sh.store.lock().unwrap().app(id).map(|a| a.name.clone()).unwrap_or_default();
                (n, "Using its own profile".to_string())
            }
            ProfileKey::Global => (self.app_name(&app.path, &app.exe), "No profile yet · using Global".to_string()),
            ProfileKey::Off => (self.app_name(&app.path, &app.exe), "B9 is off in this app".to_string()),
        };
        let sub = if live.b9_focused { format!("{sub} · paused while you're in B9") } else { sub };
        (name, sub, tex)
    }

    fn profile_rows(&self) -> Vec<(ProfileKey, String, String, String)> {
        let st = self.sh.store.lock().unwrap();
        let mut v = vec![(ProfileKey::Global, "Global".to_string(), "every other app".to_string(), String::new())];
        for a in &st.apps {
            v.push((ProfileKey::App(a.id), a.name.clone(), a.exe.clone(), a.path.clone()));
        }
        v
    }

    #[allow(clippy::too_many_arguments)]
    fn profile_row(&mut self, ui: &mut Ui, key: ProfileKey, name: &str, exe: &str, path: &str, live: &Live, now: f64) -> bool {
        let ctx = ui.ctx().clone();
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 42.0), Sense::click());
        let selected = self.sel == key;
        let is_live = live.key == key;
        // geometric hover: the delete button inside the row must not un-hover the row,
        // or the button disappears the next pass and flickers
        let hovered = ui.rect_contains_pointer(rect);
        let p = ui.painter().clone();
        let mut anim = false;
        if selected || hovered {
            p.rect(
                rect,
                CornerRadius::same(10),
                if selected { theme::RAISED } else { theme::CARD },
                Stroke::new(1.0, if selected { theme::LINE_HI } else { theme::LINE }),
                StrokeKind::Inside,
            );
        }
        if selected {
            let bar = Rect::from_min_size(pos2(rect.left() + 1.0, rect.top() + 10.0), vec2(3.0, rect.height() - 20.0));
            p.rect_filled(bar, CornerRadius::same(2), theme::CYAN);
        }
        let icon_rect = Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(22.0, 22.0));
        if key == ProfileKey::Global {
            p.rect_filled(icon_rect, CornerRadius::same(6), theme::PANEL);
            p.text(icon_rect.center(), Align2::CENTER_CENTER, glyph::GLOBE, theme::icon(13.0), theme::BLUE);
        } else {
            let tex = self.icon(&ctx, path);
            app_icon(&p, icon_rect, tex, name, theme::CYAN);
        }
        let text_left = icon_rect.right() + 10.0;
        let right_pad = if hovered && key != ProfileKey::Global { 40.0 } else { 26.0 };
        let tw = rect.right() - text_left - right_pad;
        let g = elided(&p, name, theme::semi(13.0), theme::TEXT, tw);
        p.galley(pos2(text_left, rect.top() + 6.0), g, theme::TEXT);
        let armed = matches!(key, ProfileKey::App(id) if self.armed_delete.is_some_and(|(d, t)| d == id && now - t < 4.0));
        let (sub, sub_color) = if armed { ("click again to delete".to_string(), theme::RED) } else { (exe.to_string(), theme::FAINT) };
        let g = elided(&p, &sub, theme::ui(11.0), sub_color, tw);
        p.galley(pos2(text_left, rect.top() + 23.0), g, sub_color);

        if is_live {
            let c = pos2(rect.right() - 14.0, rect.center().y);
            let color = live.accent().unwrap_or(theme::CYAN);
            let t = ctx.input(|i| i.time) as f32;
            let pulse = 0.5 + 0.5 * (t * 3.0).sin();
            fx::halo(&p, &self.sprites, c, 9.0 + 3.0 * pulse, color, 0.55);
            p.circle_filled(c, 3.2, color);
            anim = true;
        }
        if let ProfileKey::App(id) = key {
            if hovered || armed {
                let r = Rect::from_center_size(pos2(rect.right() - if is_live { 38.0 } else { 18.0 }, rect.center().y), vec2(26.0, 26.0));
                let del = ui
                    .scope_builder(UiBuilder::new().max_rect(r), |ui| widgets::icon_button(ui, glyph::DELETE, 26.0, true, "Delete this profile"))
                    .inner;
                // the child scope pulled the cursor up into the row; park it below again
                ui.advance_cursor_after_rect(rect);
                if del.clicked() {
                    self.acts.push(Act::Delete(id));
                    return anim;
                }
            }
        }
        if resp.clicked() {
            self.acts.push(Act::Select(key));
        }
        anim
    }

    fn content(&mut self, ui: &mut Ui, rect: Rect, live: &Live, now: f64, dt: f32) -> bool {
        let p = ui.painter().clone();
        let inner = rect.shrink2(vec2(22.0, 16.0));
        let mut anim = false;

        // header
        let (title, sub) = self.header_text(live);
        let g = elided(&p, &title, theme::semi(22.0), theme::TEXT, inner.width() - 200.0);
        let title_w = g.size().x;
        p.galley(inner.min, g, theme::TEXT);
        let sel_live = live.key == self.sel;
        if sel_live {
            let color = live.accent().unwrap_or(theme::CYAN);
            tag(&p, pos2(inner.left() + title_w + 12.0, inner.top() + 15.0), Align2::LEFT_CENTER, "LIVE", color);
        }
        p.text(pos2(inner.left(), inner.top() + 34.0), Align2::LEFT_TOP, sub, theme::ui(12.5), theme::DIM);

        if let ProfileKey::App(id) = self.sel {
            let armed = self.armed_reset.is_some_and(|(d, t)| d == id && now - t < 4.0);
            let text = if armed { "Click again to reset" } else { "Reset to Global" };
            let accent = if armed { theme::RED } else { theme::CYAN };
            let w = if armed { 172.0 } else { 150.0 };
            let r = Rect::from_min_size(pos2(inner.right() - w, inner.top() + 4.0), vec2(w, 32.0));
            let clicked = ui
                .scope_builder(UiBuilder::new().max_rect(r), |ui| widgets::pill_button(ui, Some(glyph::RESET), text, accent, Some(w)))
                .inner
                .on_hover_text("Copy the Global settings into this profile again")
                .clicked();
            if clicked {
                self.acts.push(Act::ResetToGlobal(id));
            }
        }

        // pages
        let seg = Rect::from_min_size(pos2(inner.left(), inner.top() + 64.0), vec2(320.0, 34.0));
        let mut page = self.page;
        let seg_accent = if page == 0 { theme::CYAN } else { theme::AMBER };
        ui.scope_builder(UiBuilder::new().max_rect(seg), |ui| {
            widgets::segmented(ui, "page", &["AUTO REPEAT", "MULTIPLIER"], &mut page, seg.size(), seg_accent)
        });
        self.page = page;
        let hint = if self.page == 0 { "Hold or toggle a key to click for you" } else { "Adds extra clicks to your own fast clicks" };
        p.text(pos2(seg.right() + 14.0, seg.center().y), Align2::LEFT_CENTER, hint, theme::ui(11.5), theme::FAINT);

        let body = Rect::from_min_max(pos2(rect.left() + 10.0, seg.bottom() + 14.0), pos2(rect.right() - 10.0, rect.bottom() - 4.0));
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical().id_salt(("cards", self.page)).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                let pad = 12.0;
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(body.width() - pad * 2.0 - 8.0);
                        if self.page == 0 {
                            for ch in 0..3 {
                                if ch > 0 {
                                    ui.add_space(8.0);
                                }
                                anim |= self.channel_card(ui, ch, live, now, dt);
                            }
                        } else {
                            anim |= self.mult_banner(ui);
                            for left in [true, false] {
                                ui.add_space(8.0);
                                anim |= self.mult_card(ui, left, live, now, dt);
                            }
                        }
                        ui.add_space(4.0);
                    });
                });
            });
        });
        anim
    }

    fn header_text(&self, live: &Live) -> (String, String) {
        let st = self.sh.store.lock().unwrap();
        match self.sel {
            ProfileKey::Global | ProfileKey::Off => {
                let sub = if st.prefs.only_my_apps {
                    "Only my apps is on: Global is not used anywhere right now"
                } else {
                    "Used in every app that has no profile of its own"
                };
                ("Global".into(), sub.into())
            }
            ProfileKey::App(id) => {
                let a = st.app(id);
                let name = a.map(|a| a.name.clone()).unwrap_or_default();
                let exe = a.map(|a| a.exe.clone()).unwrap_or_default();
                let sub = if live.key == self.sel {
                    format!("{exe} · active now")
                } else {
                    format!("{exe} · switches on when this app is in front")
                };
                (name, sub)
            }
        }
    }

    fn footer(&mut self, ui: &mut Ui, rect: Rect, live: &Live) {
        let p = ui.painter().clone();
        p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, theme::LINE));
        let ctl = self.sh.ctl;
        let (text, color) = if live.any_active() {
            ("RUNNING".to_string(), live.accent().unwrap_or(theme::CYAN))
        } else if live.key == ProfileKey::Off {
            ("OFF IN THIS APP".to_string(), theme::FAINT)
        } else if self.capture.is_some() {
            ("WAITING FOR INPUT…".to_string(), theme::AMBER)
        } else if ctl.mult.any_armed() {
            ("MULTIPLIER ARMED".to_string(), theme::AMBER)
        } else if ctl.mult.enabled(true) || ctl.mult.enabled(false) {
            ("MULTIPLIER ON".to_string(), theme::AMBER)
        } else {
            ("IDLE".to_string(), theme::DIM)
        };
        let c = pos2(rect.left() + 20.0, rect.center().y);
        if color != theme::DIM && color != theme::FAINT {
            fx::halo(&p, &self.sprites, c, 9.0, color, 0.5);
        }
        p.circle_filled(c, 3.5, color);
        let r = fx::spaced(&p, pos2(c.x + 12.0, c.y), Align2::LEFT_CENTER, &text, theme::semi(10.5), color, 1.4);

        let e = ctl.engine;
        let raw_ok = ctl.raw_healthy.load(std::sync::atomic::Ordering::Relaxed);
        let diag = format!(
            "input: {} · timer: {} · worst jitter: {:.2} ms · send errors: {}",
            if raw_ok { "raw" } else { "FAILED" },
            if e.high_resolution_timers() { "high-res" } else { "standard" },
            e.worst_jitter_us() as f64 / 1000.0,
            e.send_failures()
        );
        p.text(pos2(r.right() + 18.0, c.y), Align2::LEFT_CENTER, diag, theme::mono(10.5), if raw_ok { theme::FAINT } else { theme::RED });

        let mut top = self.sh.store.lock().unwrap().prefs.always_on_top;
        let tr = Rect::from_min_size(pos2(rect.right() - 16.0 - 36.0, rect.center().y - 10.0), vec2(36.0, 20.0));
        p.text(pos2(tr.left() - 8.0, c.y), Align2::RIGHT_CENTER, "Always on top", theme::ui(11.5), theme::DIM);
        let changed =
            ui.scope_builder(UiBuilder::new().max_rect(tr), |ui| widgets::liquid_toggle(ui, &mut top, theme::CYAN, 20.0 / 24.0)).inner.changed();
        if changed {
            self.acts.push(Act::Topmost(top));
        }
    }
}
