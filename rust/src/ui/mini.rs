//! The mini pill: an always-on-top status capsule. Click opens B9, drag moves it,
//! right-click shows a small menu.

use egui::{pos2, vec2, Align2, CornerRadius, Id, Sense, Stroke, StrokeKind, Ui};

use super::fx;
use super::theme::{self, ACCENTS};
use super::{Act, B9App, Live};
use crate::profiles::ProfileKey;
use crate::sys::window;

const M_OPEN: usize = 1;
const M_TRAY: usize = 2;
const M_STOP: usize = 3;
const M_EXIT: usize = 4;

pub(super) fn context_menu(app: &mut B9App, ctx: &egui::Context) {
    let items = [(M_OPEN, "Open B9"), (M_TRAY, "Hide to tray"), (0, ""), (M_STOP, "Stop all channels"), (0, ""), (M_EXIT, "Exit")];
    match window::popup_menu(app.sh.main(), &items) {
        M_OPEN => app.to_main(ctx),
        M_TRAY => app.to_tray(ctx),
        M_STOP => app.sh.ctl.stop_all(),
        M_EXIT => app.sh.exit(),
        _ => {}
    }
}

impl B9App {
    pub(super) fn mini_ui(&mut self, ui: &mut Ui, live: &Live, now: f64, dt: f32) -> bool {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        let resp = ui.interact(full, Id::new("pill"), Sense::click_and_drag());
        let dragging = self.drag_window(&ctx, &resp);
        let mult = &self.sh.ctl.mult;
        let armed = mult.any_armed();
        let busy = live.any_active() || armed;
        let hovered = resp.hovered() || dragging;
        let target = if hovered || busy { 1.0 } else { 0.55 };
        let k = 1.0 - (-dt * 10.0).exp();
        self.mini_hover += (target - self.mini_hover) * k;
        let anim = (target - self.mini_hover).abs() > 0.01 || busy;

        let mut p = ui.painter().clone();
        p.set_opacity(self.mini_hover);
        let r = full.shrink(1.0);
        let rad = (r.height() / 2.0) as u8;
        let edge = live.accent().map(|c| c.gamma_multiply(0.7)).unwrap_or(theme::LINE_HI);
        p.rect(r, CornerRadius::same(rad), theme::BG, Stroke::new(1.0, edge), StrokeKind::Inside);

        // logo
        let pitch = 2.0;
        let ws = fx::word_size("B9", pitch);
        let origin = pos2(r.left() + 14.0, r.center().y - ws.y / 2.0);
        let since = live.since_click.iter().cloned().fold(10.0, f32::min);
        let act = live.activity.iter().cloned().fold(0.0, f32::max);
        let ptr = ctx.input(|i| i.pointer.hover_pos());
        let anim = anim | fx::heat_word(&ctx, &p, &self.sprites, Id::new("pill-logo"), "B9", origin, pitch, ptr, act, since, now, dt);

        // three channel dots: lit when running, faint when ready, ghost when off
        let enabled = {
            let st = self.sh.store.lock().unwrap();
            match st.profile(live.key) {
                Some(pr) => [pr.left.enabled, pr.right.enabled, pr.key.enabled],
                None => [false; 3],
            }
        };
        let mut x = origin.x + ws.x + 16.0;
        for i in 0..3 {
            let c = pos2(x, r.center().y);
            if live.active[i] {
                fx::halo(&p, &self.sprites, c, 10.0, ACCENTS[i], 0.6);
                p.circle_filled(c, 3.6, ACCENTS[i]);
            } else if enabled[i] && live.key != ProfileKey::Off {
                p.circle_filled(c, 3.0, ACCENTS[i].gamma_multiply(0.35));
            } else {
                p.circle_filled(c, 3.0, theme::GHOST);
            }
            x += 13.0;
        }

        let (text, color) = if live.any_active() {
            (format!("{:.1}/s", live.total_rate()), live.accent().unwrap_or(theme::TEXT))
        } else if armed {
            (format!("×{}", mult.armed_multiplier()), theme::AMBER)
        } else if live.key == ProfileKey::Off {
            ("off".to_string(), theme::FAINT)
        } else if enabled.iter().any(|e| *e) || mult.enabled(true) || mult.enabled(false) {
            ("ready".to_string(), theme::DIM)
        } else {
            ("idle".to_string(), theme::FAINT)
        };
        p.text(pos2(r.right() - 16.0, r.center().y), Align2::RIGHT_CENTER, text, theme::mono(12.5), color);
        if (mult.enabled(true) || mult.enabled(false)) && !armed {
            p.circle_filled(pos2(r.right() - 8.0, r.top() + 8.0), 2.5, theme::AMBER);
        }

        if resp.clicked() {
            self.acts.push(Act::Main);
        }
        if resp.secondary_clicked() {
            self.acts.push(Act::MiniMenu);
        }
        let _ = vec2(0.0, 0.0);
        resp.on_hover_text("Click to open B9 · drag to move · right-click for more");
        anim
    }
}
