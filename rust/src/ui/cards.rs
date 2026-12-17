//! Channel cards (auto repeat) and multiplier cards.

use egui::{pos2, vec2, Align, Align2, Id, Layout, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};

use super::fx;
use super::theme::{self, glyph, ACCENTS};
use super::widgets::{self, card_frame, SliderSpec};
use super::{Act, B9App, Live};
use crate::core::controller::CaptureTarget;
use crate::core::hotkey::{key_name, BindKind};

const WORDS: [&str; 3] = ["LEFT", "RIGHT", "KEY"];
const TITLES: [&str; 3] = ["Left click", "Right click", "Key press"];

fn at<R>(ui: &mut Ui, rect: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect), f).inner
}

fn small_label(ui: &mut Ui, text: &str) {
    let font = theme::semi(9.5);
    let w: f32 = text.chars().count() as f32 * 7.4;
    let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    fx::spaced(ui.painter(), pos2(r.left(), r.center().y), Align2::LEFT_CENTER, text, font, theme::LABEL, 1.5);
}

fn fmt_mult(v: f64) -> String {
    if (v.fract()).abs() < 1e-6 {
        format!("×{}", v as i32)
    } else {
        format!("×{v:.1}")
    }
}

impl B9App {
    /// Draws the shared card chrome; returns (rect, hovered, pointer).
    fn card_shell(&self, ui: &mut Ui, id: Id, height: f32, accent: egui::Color32, running: bool) -> (Rect, bool) {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
        let hovered = ui.rect_contains_pointer(rect);
        let p = ui.painter().clone();
        card_frame(&p, rect, hovered);
        let strength = ui.ctx().animate_bool_with_time(id.with("hover"), hovered, 0.25);
        if let Some(ptr) = ui.ctx().input(|i| i.pointer.hover_pos()) {
            fx::card_glow(&p, &self.sprites, rect, ptr, strength, accent);
        }
        if running {
            let t = ui.input(|i| i.time) as f32;
            let a = 0.45 + 0.25 * (t * 4.0).sin();
            p.rect_stroke(rect, egui::CornerRadius::same(theme::RADIUS), Stroke::new(1.2, accent.gamma_multiply(a)), StrokeKind::Inside);
        }
        (rect, hovered)
    }

    pub(super) fn channel_card(&mut self, ui: &mut Ui, ch: usize, live: &Live, now: f64, dt: f32) -> bool {
        let ctx = ui.ctx().clone();
        let key = self.sel;
        let Some(prof) = self.sh.store.lock().unwrap().profile(key).cloned() else { return false };
        let orig = prof.channel(ch).clone();
        let mut c = orig.clone();
        let send_key = prof.send_key;
        let accent = ACCENTS[ch];
        let sel_live = live.key == key;
        let running = sel_live && live.active[ch];
        let id = Id::new(("chan", ch));
        let mut anim = false;

        let (rect, hovered) = self.card_shell(ui, id, 152.0, accent, running);
        let inner = rect.shrink2(vec2(18.0, 14.0));
        let ptr = ctx.input(|i| i.pointer.hover_pos()).filter(|_| hovered);

        // ── header: heated dot word, title, status, on/off
        let pitch = 3.2;
        let word = WORDS[ch];
        let wsize = fx::word_size(word, pitch);
        let p = ui.painter().clone();
        let activity = if running { live.activity[ch] } else { 0.0 };
        let since = if sel_live { live.since_click[ch] } else { 10.0 };
        {
            let mut wp = p.clone();
            if !c.enabled {
                wp.multiply_opacity(0.55);
            }
            anim |= fx::heat_word(&ctx, &wp, &self.sprites, id.with("word"), word, inner.left_top() + vec2(0.0, 1.0), pitch, ptr, activity, since, now, dt);
        }
        let tx = inner.left() + wsize.x + 16.0;
        p.text(pos2(tx, inner.top() - 1.0), Align2::LEFT_TOP, TITLES[ch], theme::semi(14.0), if c.enabled { theme::TEXT } else { theme::DIM });
        let label = c.trigger.label();
        let (status, scolor) = if running {
            (format!("clicking · {:.1}/s", live.rate[ch]), accent)
        } else if !c.enabled {
            ("off".to_string(), theme::FAINT)
        } else if c.trigger.kind == BindKind::None {
            ("no trigger set".to_string(), theme::AMBER)
        } else if c.toggle {
            (format!("press {label} to start and stop"), theme::DIM)
        } else {
            (format!("hold {label} to click"), theme::DIM)
        };
        p.text(pos2(tx, inner.top() + 18.0), Align2::LEFT_TOP, status, theme::ui(11.5), scolor);

        let tr = Rect::from_min_size(pos2(inner.right() - 44.0, inner.top()), vec2(44.0, 24.0));
        at(ui, tr, |ui| widgets::liquid_toggle(ui, &mut c.enabled, accent, 1.0))
            .on_hover_text(if c.enabled { "Channel on" } else { "Channel off" });

        // ── controls (dimmed while the channel is off)
        let row2 = Rect::from_min_size(pos2(inner.left(), inner.top() + 40.0), vec2(inner.width(), 28.0));
        let row3 = Rect::from_min_size(pos2(inner.left(), inner.top() + 78.0), vec2(inner.width(), 48.0));
        let target = CaptureTarget::trigger(ch);
        let capturing = self.capture == Some((key, target));
        let capturing_send = self.capture == Some((key, CaptureTarget::SendKey));
        let mut acts = Vec::new();
        ui.scope(|ui| {
            if !c.enabled {
                ui.multiply_opacity(0.55);
            }
            ui.scope_builder(UiBuilder::new().max_rect(row2).layout(Layout::left_to_right(Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                small_label(ui, "TRIGGER");
                let chip = widgets::key_chip(ui, &label, capturing, accent);
                if chip.clicked() {
                    acts.push(Act::Capture(target));
                }
                if chip.secondary_clicked() {
                    acts.push(Act::Clear(target));
                }
                ui.add_space(10.0);
                let mut mode = c.toggle as usize;
                if widgets::segmented(ui, ("mode", ch), &["HOLD", "TOGGLE"], &mut mode, vec2(156.0, 28.0), accent).changed() {
                    c.toggle = mode == 1;
                }
                if ch == 2 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let chip = widgets::key_chip(ui, &key_name(send_key), capturing_send, accent);
                        if chip.clicked() {
                            acts.push(Act::Capture(CaptureTarget::SendKey));
                        }
                        if chip.secondary_clicked() {
                            acts.push(Act::Clear(CaptureTarget::SendKey));
                        }
                        small_label(ui, "SENDS");
                    });
                }
            });

            let gap = 22.0;
            let sw = (row3.width() - gap * 2.0) / 3.0;
            let mut cps = c.cps as f64;
            let mut hold = c.hold as f64;
            let mut var = c.variance as f64;
            let specs: [(&mut f64, SliderSpec); 3] = [
                (&mut cps, SliderSpec { label: "RATE", min: 1.0, max: 100.0, step: 1.0, accent, format: &|v| format!("{}/s", v as i32) }),
                (&mut hold, SliderSpec { label: "HOLD", min: 1.0, max: 99.0, step: 1.0, accent, format: &|v| format!("{}%", v as i32) }),
                (
                    &mut var,
                    SliderSpec {
                        label: "RANDOM",
                        min: 0.0,
                        max: 50.0,
                        step: 1.0,
                        accent,
                        format: &|v| if v < 0.5 { "off".to_string() } else { format!("±{}%", v as i32) },
                    },
                ),
            ];
            for (i, (v, spec)) in specs.into_iter().enumerate() {
                let r = Rect::from_min_size(pos2(row3.left() + i as f32 * (sw + gap), row3.top()), vec2(sw, 48.0));
                at(ui, r, |ui| widgets::wake_slider(ui, ("ch", ch, i), v, &spec));
            }
            c.cps = cps as i32;
            c.hold = hold as i32;
            c.variance = var as i32;
        });
        self.acts.extend(acts);

        if c != orig {
            self.edit_profile(&ctx, key, |p| {
                let t = p.channel(ch).trigger;
                *p.channel_mut(ch) = c;
                p.channel_mut(ch).trigger = t; // triggers only change through capture
            });
        }
        // Child scopes placed inside the card can pull the cursor back up; park it below the card.
        ui.advance_cursor_after_rect(rect);
        anim || running
    }

    pub(super) fn mult_banner(&mut self, ui: &mut Ui) -> bool {
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 74.0), Sense::hover());
        let p = ui.painter();
        p.rect(
            rect,
            egui::CornerRadius::same(theme::RADIUS),
            theme::AMBER.gamma_multiply(0.07),
            Stroke::new(1.0, theme::AMBER.gamma_multiply(0.35)),
            StrokeKind::Inside,
        );
        p.text(pos2(rect.left() + 22.0, rect.top() + 22.0), Align2::CENTER_CENTER, glyph::WARN, theme::icon(15.0), theme::AMBER);
        fx::spaced(p, pos2(rect.left() + 40.0, rect.top() + 22.0), Align2::LEFT_CENTER, "THIS AFFECTS EVERY CLICK YOU MAKE", theme::semi(10.5), theme::AMBER, 1.3);
        let body = "While armed, real clicks anywhere in Windows are duplicated, including on the desktop, where two fast clicks open a file instead of selecting it. Presses longer than 180 ms count as drags and are never multiplied. Turn this off before you leave the game.";
        let galley = p.layout(body.to_string(), theme::ui(11.5), theme::DIM, rect.width() - 56.0);
        p.galley(pos2(rect.left() + 40.0, rect.top() + 34.0), galley, theme::DIM);
        false
    }

    pub(super) fn mult_card(&mut self, ui: &mut Ui, left: bool, live: &Live, now: f64, dt: f32) -> bool {
        let ctx = ui.ctx().clone();
        let key = self.sel;
        let Some(prof) = self.sh.store.lock().unwrap().profile(key).cloned() else { return false };
        let orig = prof.mult(left).clone();
        let mut m = orig.clone();
        let ch = if left { 0 } else { 1 };
        let accent = ACCENTS[ch];
        let sel_live = live.key == key;
        let mult = &self.sh.ctl.mult;
        let armed = sel_live && mult.is_armed(left);
        let id = Id::new(("mult", left));
        let mut anim = false;

        let (rect, hovered) = self.card_shell(ui, id, 150.0, accent, armed);
        let inner = rect.shrink2(vec2(18.0, 14.0));
        let ptr = ctx.input(|i| i.pointer.hover_pos()).filter(|_| hovered);
        let p = ui.painter().clone();
        let pitch = 3.2;
        let word = WORDS[ch];
        let wsize = fx::word_size(word, pitch);
        let rate = if sel_live { mult.manual_rate(left) } else { 0.0 };
        let activity = if armed { 0.5 + 0.5 * (rate / 15.0).min(1.0) as f32 } else { 0.0 };
        let since = if armed { live.since_click[ch] } else { 10.0 };
        {
            let mut wp = p.clone();
            if !m.enabled {
                wp.multiply_opacity(0.55);
            }
            anim |= fx::heat_word(&ctx, &wp, &self.sprites, id.with("word"), word, inner.left_top() + vec2(0.0, 1.0), pitch, ptr, activity, since, now, dt);
        }
        let tx = inner.left() + wsize.x + 16.0;
        let title = if left { "Left button" } else { "Right button" };
        p.text(pos2(tx, inner.top() - 1.0), Align2::LEFT_TOP, title, theme::semi(14.0), if m.enabled { theme::TEXT } else { theme::DIM });
        let hint = if !m.enabled {
            "off — your clicks pass through untouched".to_string()
        } else if m.multiplier <= 1.0 {
            "multiplier is 1× — nothing is added".to_string()
        } else if armed {
            format!("armed — each click becomes {}", fmt_mult(m.multiplier))
        } else {
            format!("waiting — click faster than {:.1}/s to engage", m.activation)
        };
        p.text(pos2(tx, inner.top() + 18.0), Align2::LEFT_TOP, hint, theme::ui(11.5), if armed { accent } else { theme::DIM });

        let tr = Rect::from_min_size(pos2(inner.right() - 44.0, inner.top()), vec2(44.0, 24.0));
        at(ui, tr, |ui| widgets::liquid_toggle(ui, &mut m.enabled, theme::AMBER, 1.0));

        let row = Rect::from_min_size(pos2(inner.left(), inner.top() + 44.0), vec2(inner.width(), 48.0));
        ui.scope(|ui| {
            if !m.enabled {
                ui.multiply_opacity(0.55);
            }
            let gap = 26.0;
            let sw = (row.width() - gap) / 2.0;
            let r1 = Rect::from_min_size(row.min, vec2(sw, 48.0));
            let r2 = Rect::from_min_size(pos2(row.left() + sw + gap, row.top()), vec2(sw, 48.0));
            at(ui, r1, |ui| {
                widgets::wake_slider(
                    ui,
                    ("mult", left, 0),
                    &mut m.multiplier,
                    &SliderSpec { label: "MULTIPLIER", min: 1.0, max: 5.0, step: 0.5, accent, format: &fmt_mult },
                )
            });
            at(ui, r2, |ui| {
                widgets::wake_slider(
                    ui,
                    ("mult", left, 1),
                    &mut m.activation,
                    &SliderSpec { label: "ENGAGE ABOVE", min: 1.0, max: 10.0, step: 0.5, accent, format: &|v| format!("{v:.1}/s") },
                )
            });
        });
        let live_line = if sel_live { format!("you {rate:.1}/s") } else { "not the live profile".to_string() };
        p.text(
            pos2(inner.left(), inner.bottom() - 4.0),
            Align2::LEFT_BOTTOM,
            live_line,
            theme::mono(11.5),
            if armed { accent } else { theme::FAINT },
        );

        if m != orig {
            self.edit_profile(&ctx, key, |p| *p.mult_mut(left) = m);
        }
        ui.advance_cursor_after_rect(rect);
        anim || armed
    }
}
