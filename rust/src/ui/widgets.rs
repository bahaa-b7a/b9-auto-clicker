//! Custom controls: liquid toggle, wake slider, segmented control, key chip, buttons.

use egui::{pos2, vec2, Align2, Color32, CornerRadius, Id, Rect, Response, Sense, Stroke, StrokeKind, Ui};

use super::fx::{self, Spring};
use super::theme::{self, mix};

fn dt(ui: &Ui) -> f32 {
    ui.input(|i| i.stable_dt).clamp(0.001, 0.05)
}

// ── liq-toggle ─────────────────────────────────────────────────────────────

/// A switch whose knob moves like a drop of liquid: a fast lead spring and a slow
/// trailing spring, drawn as one stretched capsule between them.
pub fn liquid_toggle(ui: &mut Ui, on: &mut bool, accent: Color32, scale: f32) -> Response {
    let size = vec2(44.0, 24.0) * scale;
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let target = if *on { 1.0 } else { 0.0 };
    let id = resp.id.with("liq");
    let (mut lead, mut trail): (Spring, Spring) =
        ui.data(|d| d.get_temp(id)).unwrap_or((Spring::at(target), Spring::at(target)));
    let dt = dt(ui);
    lead.step(target, 420.0, 26.0, dt);
    trail.step(target, 170.0, 18.0, dt);
    let moving = !(lead.settled(target) && trail.settled(target));
    ui.data_mut(|d| d.insert_temp(id, (lead, trail)));
    if moving {
        ui.ctx().request_repaint();
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let t = lead.x.clamp(0.0, 1.0);
        let r = rect.height() / 2.0;
        let track = mix(theme::RAISED, accent.gamma_multiply(0.85), t);
        let hovered = resp.hovered();
        p.rect(
            rect,
            CornerRadius::same(r as u8),
            track,
            Stroke::new(1.0, if hovered { theme::LINE_HI } else { theme::LINE }),
            StrokeKind::Inside,
        );
        let pad = 3.0 * scale;
        let kr = r - pad;
        let x0 = rect.left() + pad + kr;
        let x1 = rect.right() - pad - kr;
        let a = x0 + (x1 - x0) * lead.x;
        let b = x0 + (x1 - x0) * trail.x;
        let stretch = ((a - b).abs() / (x1 - x0)).min(1.0);
        let cy = rect.center().y;
        let knob = mix(theme::DIM, Color32::WHITE, t);
        // the trailing drop is a little smaller; the bridge between them thins as it stretches
        let tr = kr * (1.0 - 0.22 * stretch);
        let bridge = kr * (1.0 - 0.45 * stretch);
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        p.rect_filled(
            Rect::from_min_max(pos2(lo, cy - bridge), pos2(hi, cy + bridge)),
            CornerRadius::same(bridge as u8),
            knob,
        );
        p.circle_filled(pos2(b, cy), tr, knob);
        p.circle_filled(pos2(a, cy), kr, knob);
        if t > 0.5 {
            p.circle_filled(pos2(a, cy), kr * 0.32, accent.gamma_multiply(0.55 * t));
        }
    }
    resp
}

// ── wake-slider ────────────────────────────────────────────────────────────

#[derive(Clone, Default)]
struct WakeState {
    shown: f32,
    bars: Vec<f32>,
}

pub struct SliderSpec<'a> {
    pub label: &'a str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub accent: Color32,
    pub format: &'a dyn Fn(f64) -> String,
}

/// A thumbless slider: a row of thin bars that rise in a wake around the pointer.
/// Click or drag anywhere to set, scroll or use the arrow keys to nudge.
pub fn wake_slider(ui: &mut Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, value: &mut f64, spec: &SliderSpec) -> Response {
    let width = ui.available_width().max(120.0);
    let (rect, mut resp) =
        ui.allocate_exact_size(vec2(width, 48.0), Sense::click_and_drag().union(Sense::focusable_noninteractive()));
    let id = Id::new(id_salt).with("wake");
    let span = spec.max - spec.min;
    let bars_rect = Rect::from_min_max(pos2(rect.left(), rect.top() + 22.0), pos2(rect.right(), rect.bottom() - 2.0));

    let quant = |v: f64| ((v - spec.min) / spec.step).round() * spec.step + spec.min;
    let mut new = *value;
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.is_pointer_button_down_on() || resp.clicked() {
            let f = ((pos.x - bars_rect.left()) / bars_rect.width()).clamp(0.0, 1.0) as f64;
            new = quant(spec.min + f * span);
        }
    }
    if resp.hovered() {
        let scroll: f32 = ui.input(|i| {
            i.raw
                .events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => delta.y + delta.x,
                    _ => 0.0,
                })
                .sum()
        });
        if scroll.abs() > 0.01 {
            new = quant(new + spec.step * scroll.signum() as f64);
            ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        }
    }
    if resp.clicked() {
        resp.request_focus();
    }
    if resp.has_focus() {
        // keep Left/Right for the value, or egui also moves focus to the next slider
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() })
        });
        let (l, r) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
        if l {
            new = quant(new - spec.step);
        }
        if r {
            new = quant(new + spec.step);
        }
    }
    new = new.clamp(spec.min, spec.max);
    if (new - *value).abs() > f64::EPSILON {
        *value = new;
        resp.mark_changed();
    }

    let mut st: WakeState = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let n = ((bars_rect.width() / 5.0) as usize).max(8);
    if st.bars.len() != n {
        st.bars = vec![0.0; n];
        st.shown = ((*value - spec.min) / span) as f32;
    }
    let dt = dt(ui);
    let goal = ((*value - spec.min) / span) as f32;
    st.shown += (goal - st.shown) * (1.0 - (-dt * 14.0).exp());
    let ptr = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.expand(6.0).contains(*p));
    let active = resp.is_pointer_button_down_on();
    let mut moving = (goal - st.shown).abs() > 0.001;
    let gap = bars_rect.width() / n as f32;
    for (i, b) in st.bars.iter_mut().enumerate() {
        let x = bars_rect.left() + gap * (i as f32 + 0.5);
        let target = match ptr {
            Some(p) => {
                let dx = x - p.x;
                (-dx * dx / (2.0 * 20.0 * 20.0)).exp() * if active { 1.0 } else { 0.8 }
            }
            None => 0.0,
        };
        let rate = if target > *b { 22.0 } else { 5.0 };
        *b += (target - *b) * (1.0 - (-dt * rate).exp());
        if (target - *b).abs() > 0.004 {
            moving = true;
        }
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let label_color = if resp.hovered() || active { theme::DIM } else { theme::LABEL };
        fx::spaced(p, rect.left_top() + vec2(0.0, 2.0), Align2::LEFT_TOP, spec.label, theme::semi(10.5), label_color, 1.2);
        let vtext = (spec.format)(*value);
        p.text(
            rect.right_top() + vec2(0.0, 0.0),
            Align2::RIGHT_TOP,
            vtext,
            theme::mono(13.0),
            if active { spec.accent } else { theme::TEXT },
        );
        let fill_x = bars_rect.left() + bars_rect.width() * st.shown;
        let base_h = 5.0;
        let max_h = bars_rect.height();
        for (i, b) in st.bars.iter().enumerate() {
            let x = bars_rect.left() + gap * (i as f32 + 0.5);
            let filled = x <= fill_x;
            let near_end = filled && fill_x - x < gap * 1.5;
            let h = base_h + (max_h - base_h) * *b + if near_end { 5.0 } else { 0.0 };
            let along = (x - bars_rect.left()) / bars_rect.width().max(1.0);
            let color = if filled {
                mix(spec.accent.gamma_multiply(0.45), spec.accent, along.powf(0.6).max(*b))
            } else {
                mix(theme::GHOST, theme::FAINT, *b)
            };
            let bar = Rect::from_center_size(pos2(x, bars_rect.bottom() - h / 2.0), vec2(2.0, h));
            p.rect_filled(bar, CornerRadius::same(1), color);
        }
        if resp.has_focus() {
            p.rect_stroke(
                bars_rect.expand2(vec2(4.0, 3.0)),
                CornerRadius::same(4),
                Stroke::new(1.0, spec.accent.gamma_multiply(0.35)),
                StrokeKind::Outside,
            );
        }
    }
    ui.data_mut(|d| d.insert_temp(id, st));
    if moving {
        ui.ctx().request_repaint();
    }
    resp
}

// ── segmented control ──────────────────────────────────────────────────────

pub fn segmented(ui: &mut Ui, id_salt: impl std::hash::Hash + std::fmt::Debug, options: &[&str], selected: &mut usize, size: egui::Vec2, accent: Color32) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    let id = Id::new(id_salt).with("seg");
    let n = options.len().max(1);
    let w = rect.width() / n as f32;
    if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let i = (((p.x - rect.left()) / w) as usize).min(n - 1);
            if i != *selected {
                *selected = i;
                resp.mark_changed();
            }
        }
    }
    let x = ui.ctx().animate_value_with_time(id, *selected as f32, 0.18);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let r = (rect.height() / 2.0) as u8;
        p.rect(rect, CornerRadius::same(r), theme::PANEL, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        let hl = Rect::from_min_size(pos2(rect.left() + x * w, rect.top()), vec2(w, rect.height())).shrink(3.0);
        p.rect(hl, CornerRadius::same(r.saturating_sub(3)), theme::RAISED, Stroke::new(1.0, theme::LINE_HI), StrokeKind::Inside);
        p.circle_filled(pos2(hl.left() + 10.0, hl.center().y), 2.5, accent);
        let hover_i = resp.hover_pos().map(|p| (((p.x - rect.left()) / w) as usize).min(n - 1));
        for (i, o) in options.iter().enumerate() {
            let c = pos2(rect.left() + w * (i as f32 + 0.5) + if i == *selected { 4.0 } else { 0.0 }, rect.center().y);
            let color = if i == *selected {
                theme::TEXT
            } else if hover_i == Some(i) {
                theme::DIM
            } else {
                theme::FAINT
            };
            fx::spaced(p, c, Align2::CENTER_CENTER, o, theme::semi(10.5), color, 1.1);
        }
    }
    resp
}

// ── key chip ───────────────────────────────────────────────────────────────

pub fn key_chip(ui: &mut Ui, label: &str, capturing: bool, accent: Color32) -> Response {
    let text = if capturing { "press a key…".to_string() } else { label.to_string() };
    let font = if capturing { theme::ui(12.0) } else { theme::mono(12.5) };
    let galley = ui.painter().layout_no_wrap(text, font, Color32::PLACEHOLDER);
    let size = vec2((galley.size().x + 26.0).max(70.0), 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let t = ui.input(|i| i.time) as f32;
        let (fill, stroke) = if capturing {
            let pulse = 0.45 + 0.55 * (0.5 + 0.5 * (t * 6.0).sin());
            ui.ctx().request_repaint();
            (theme::RAISED, Stroke::new(1.5, accent.gamma_multiply(pulse)))
        } else if resp.hovered() {
            (theme::RAISED, Stroke::new(1.0, theme::LINE_HI))
        } else {
            (theme::PANEL, Stroke::new(1.0, theme::LINE))
        };
        p.rect(rect, CornerRadius::same(8), fill, stroke, StrokeKind::Inside);
        let color = if capturing { accent } else { theme::TEXT };
        p.galley(rect.center() - galley.size() / 2.0, galley, color);
    }
    resp.on_hover_text("Click, then press a key or mouse button 3/4/5 · Esc cancels · right-click clears")
}

// ── buttons ────────────────────────────────────────────────────────────────

pub fn icon_button(ui: &mut Ui, glyph: &str, size: f32, danger: bool, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let hovered = resp.hovered();
        if hovered {
            let fill = if danger { theme::RED.gamma_multiply(0.85) } else { theme::RAISED };
            p.rect_filled(rect, CornerRadius::same(8), fill);
        }
        let color = if hovered { theme::TEXT } else { theme::DIM };
        p.text(rect.center(), Align2::CENTER_CENTER, glyph, theme::icon(size * 0.36), color);
    }
    resp.on_hover_text(tip)
}

/// A rounded button with an optional icon glyph. `accent` tints the hover.
pub fn pill_button(ui: &mut Ui, glyph: Option<&str>, text: &str, accent: Color32, width: Option<f32>) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::semi(12.5), Color32::PLACEHOLDER);
    let icon_w = if glyph.is_some() { 20.0 } else { 0.0 };
    let w = width.unwrap_or(galley.size().x + icon_w + 26.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let hovered = resp.hovered();
        let stroke = if hovered { Stroke::new(1.0, accent.gamma_multiply(0.7)) } else { Stroke::new(1.0, theme::LINE_HI) };
        p.rect(rect, CornerRadius::same(10), if hovered { theme::RAISED } else { theme::CARD }, stroke, StrokeKind::Inside);
        let content_w = galley.size().x + icon_w;
        let mut x = rect.center().x - content_w / 2.0;
        let color = if hovered { theme::TEXT } else { theme::DIM };
        if let Some(g) = glyph {
            p.text(pos2(x + 7.0, rect.center().y), Align2::CENTER_CENTER, g, theme::icon(12.0), if hovered { accent } else { color });
            x += icon_w;
        }
        p.galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
    }
    resp
}

/// Small rounded tag, e.g. LIVE or ADMIN.
pub fn tag(painter: &egui::Painter, pos: egui::Pos2, anchor: Align2, text: &str, color: Color32) -> Rect {
    let galley = painter.layout_no_wrap(text.to_string(), theme::semi(9.5), color);
    let size = galley.size() + vec2(14.0, 6.0);
    let rect = anchor.anchor_size(pos, size);
    painter.rect(rect, CornerRadius::same(6), color.gamma_multiply(0.12), Stroke::new(1.0, color.gamma_multiply(0.45)), StrokeKind::Inside);
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    rect
}

pub fn card_frame(painter: &egui::Painter, rect: Rect, hovered: bool) {
    painter.rect(
        rect,
        CornerRadius::same(theme::RADIUS),
        if hovered { theme::CARD_HI } else { theme::CARD },
        Stroke::new(1.0, if hovered { theme::LINE_HI } else { theme::LINE }),
        StrokeKind::Inside,
    );
}

pub fn unique(id: Id, s: &str) -> Id {
    id.with(s)
}
