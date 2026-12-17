//! Routes triggers to the engine. Deliberately thin: the raw-input thread reaches the
//! engine through here without locks or allocation, so trigger -> first click stays
//! in the tens-of-microseconds range. Everything the hot path reads is an atomic.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::*};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

use super::engine::{ChannelId, Engine};
use super::hotkey::{is_rejected_as_trigger, BindKind, Binding};
use super::multiplier::Multiplier;
use crate::profiles::Profile;

/// What the next key / mouse-button press will be captured into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureTarget {
    None = 0,
    Trigger0 = 1,
    Trigger1 = 2,
    Trigger2 = 3,
    SendKey = 4,
}

impl CaptureTarget {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Trigger0,
            2 => Self::Trigger1,
            3 => Self::Trigger2,
            4 => Self::SendKey,
            _ => Self::None,
        }
    }
    pub fn trigger(channel: usize) -> Self {
        match channel {
            0 => Self::Trigger0,
            1 => Self::Trigger1,
            _ => Self::Trigger2,
        }
    }
    pub fn channel(self) -> Option<usize> {
        match self {
            Self::Trigger0 => Some(0),
            Self::Trigger1 => Some(1),
            Self::Trigger2 => Some(2),
            _ => None,
        }
    }
}

/// A completed capture, sent from the raw-input thread to the UI.
#[derive(Clone, Copy, Debug)]
pub struct CaptureEvent {
    pub target: CaptureTarget,
    pub kind: BindKind,
    pub vk: u16,
}

pub struct Controller {
    pub engine: &'static Engine,
    pub mult: Multiplier,
    triggers: [AtomicU32; 3],
    toggle: [AtomicBool; 3],
    enabled: [AtomicBool; 3],
    held: [AtomicBool; 3],
    capture: AtomicU8,
    /// false while the focused app has B9 switched off ("Only my apps").
    gate: AtomicBool,
    capture_tx: Mutex<Option<Sender<CaptureEvent>>>,
    repaint: OnceLock<egui::Context>,
    pub raw_healthy: AtomicBool,
    pub fault: Mutex<Option<String>>,
}

impl Controller {
    pub fn new(engine: &'static Engine) -> Self {
        Self {
            engine,
            mult: Multiplier::new(engine),
            triggers: std::array::from_fn(|_| AtomicU32::new(0)),
            toggle: std::array::from_fn(|_| AtomicBool::new(false)),
            enabled: std::array::from_fn(|_| AtomicBool::new(false)),
            held: std::array::from_fn(|_| AtomicBool::new(false)),
            capture: AtomicU8::new(0),
            gate: AtomicBool::new(true),
            capture_tx: Mutex::new(None),
            repaint: OnceLock::new(),
            raw_healthy: AtomicBool::new(false),
            fault: Mutex::new(None),
        }
    }

    pub fn set_capture_sink(&self, tx: Sender<CaptureEvent>) {
        *self.capture_tx.lock().unwrap() = Some(tx);
    }
    pub fn set_repaint_ctx(&self, ctx: egui::Context) {
        let _ = self.repaint.set(ctx);
    }
    pub fn request_repaint(&self) {
        if let Some(c) = self.repaint.get() {
            c.request_repaint();
        }
    }

    /// Loads a whole profile into the hot-path atomics.
    /// A channel whose mode changed or that was switched off is stopped, as in the C# app.
    pub fn apply_profile(&self, p: &Profile) {
        for id in ChannelId::ALL {
            let i = id.ix();
            let c = p.channel(i);
            self.engine.set_cps(id, c.cps);
            self.engine.set_hold(id, c.hold);
            self.engine.set_variance(id, c.variance);

            let old_trigger = self.triggers[i].swap(c.trigger.pack(), AcqRel);
            if old_trigger != c.trigger.pack() {
                // the old trigger can no longer release it, so stop it now
                self.engine.stop_channel(id);
                self.held[i].store(false, Release);
            }
            let old_toggle = self.toggle[i].swap(c.toggle, AcqRel);
            let old_enabled = self.enabled[i].swap(c.enabled, AcqRel);
            if old_toggle != c.toggle || (old_enabled && !c.enabled) {
                self.engine.stop_channel(id);
                self.held[i].store(false, Release);
            }
        }
        if self.engine.send_key() != p.send_key {
            self.engine.set_send_key(p.send_key);
        }
        for left in [true, false] {
            let m = p.mult(left);
            self.mult.set_multiplier(left, m.multiplier);
            self.mult.set_activation(left, m.activation);
            self.mult.set_enabled(left, m.enabled);
        }
    }

    /// Opens or closes the gate. Closing it stops everything that is running.
    pub fn set_gate(&self, open: bool) {
        let was = self.gate.swap(open, AcqRel);
        if was && !open {
            self.engine.stop_all();
            for h in &self.held {
                h.store(false, Release);
            }
        }
    }
    pub fn gate_open(&self) -> bool {
        self.gate.load(Acquire)
    }

    pub fn stop_all(&self) {
        self.engine.stop_all();
        for h in &self.held {
            h.store(false, Release);
        }
    }

    pub fn trigger(&self, channel: usize) -> Binding {
        Binding::unpack(self.triggers[channel].load(Acquire))
    }

    // ── capture ─────────────────────────────────────────────────────────────
    pub fn capture_mode(&self) -> CaptureTarget {
        CaptureTarget::from_u8(self.capture.load(Acquire))
    }
    pub fn begin_capture(&self, target: CaptureTarget) {
        self.capture.store(target as u8, Release);
    }
    pub fn cancel_capture(&self) {
        self.capture.store(0, Release);
    }

    // ── the hot path: raw-input thread ──────────────────────────────────────
    pub fn on_trigger(&self, kind: BindKind, vk: u16, down: bool) {
        let cap = self.capture.load(Acquire);
        // Capture takes presses only; releases fall through so a held channel still stops.
        if cap != 0 && down {
            if kind == BindKind::Key && is_rejected_as_trigger(vk) {
                return;
            }
            // Send before clearing the mode, so the UI never sees "no capture" with
            // the event still in flight and throws its capture away.
            if let Ok(tx) = self.capture_tx.lock() {
                if let Some(tx) = tx.as_ref() {
                    let _ = tx.send(CaptureEvent { target: CaptureTarget::from_u8(cap), kind, vk });
                }
            }
            self.capture.store(0, Release);
            self.request_repaint();
            return;
        }

        if !self.gate.load(Relaxed) {
            return;
        }

        for id in ChannelId::ALL {
            let i = id.ix();
            if !self.enabled[i].load(Relaxed) {
                continue;
            }
            let t = Binding::unpack(self.triggers[i].load(Relaxed));
            if t.kind == BindKind::None || !t.matches(kind, vk) {
                continue;
            }
            if self.toggle[i].load(Relaxed) {
                if down {
                    self.engine.toggle_channel(id);
                }
            } else if down {
                if !self.held[i].swap(true, AcqRel) {
                    self.engine.start_channel(id);
                }
            } else if self.held[i].swap(false, AcqRel) {
                self.engine.stop_channel(id);
            }
        }
    }

    pub fn on_mouse_button(&self, left: bool, down: bool) {
        self.mult.on_mouse_button(left, down, self.gate.load(Relaxed));
    }
}
