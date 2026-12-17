//! Turns one physical mouse click into several.
//!
//! Rules, in order (unchanged from the C# version):
//!  1. Only real hardware clicks count. Synthetic input is filtered by the
//!     dwExtraInfo signature before it reaches this type, so a burst can never
//!     re-trigger itself and auto-repeat clicks are never multiplied.
//!  2. A press longer than DRAG_MS is a drag, not a click, and is never multiplied.
//!  3. Extra clicks are queued on release, so the target sees a complete click first.
//!  4. Your manual rate is the interval between the last two releases, so
//!     "activate at 7/s" means exactly "the gap since your previous click was < 143 ms".

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::*};

use super::clock;
use super::engine::{ChannelId, Engine};

const DRAG_MS: f64 = 180.0;
const STALE_RATE_MS: f64 = 1500.0;

pub const MIN_MULTIPLIER: f64 = 1.0;
pub const MAX_MULTIPLIER: f64 = 5.0;
pub const MIN_ACTIVATION: f64 = 1.0;
pub const MAX_ACTIVATION: f64 = 10.0;

pub struct Multiplier {
    engine: &'static Engine,
    enabled: [AtomicBool; 2],
    multiplier: [AtomicU64; 2], // f64 bits
    activation: [AtomicU64; 2], // f64 bits
    down_ts: [AtomicI64; 2],
    last_release: [AtomicI64; 2],
    rate: [AtomicU64; 2], // f64 bits
    rng: AtomicU32,
    fired: AtomicU64,
}

#[inline]
fn ix(left: bool) -> usize {
    if left {
        0
    } else {
        1
    }
}

impl Multiplier {
    pub fn new(engine: &'static Engine) -> Self {
        Self {
            engine,
            enabled: [AtomicBool::new(false), AtomicBool::new(false)],
            multiplier: [AtomicU64::new(2f64.to_bits()), AtomicU64::new(2f64.to_bits())],
            activation: [AtomicU64::new(7f64.to_bits()), AtomicU64::new(7f64.to_bits())],
            down_ts: [AtomicI64::new(0), AtomicI64::new(0)],
            last_release: [AtomicI64::new(0), AtomicI64::new(0)],
            rate: [AtomicU64::new(0), AtomicU64::new(0)],
            rng: AtomicU32::new(0x9E37_79B9),
            fired: AtomicU64::new(0),
        }
    }

    pub fn enabled(&self, left: bool) -> bool {
        self.enabled[ix(left)].load(Relaxed)
    }
    pub fn set_enabled(&self, left: bool, v: bool) {
        self.enabled[ix(left)].store(v, Relaxed);
    }
    pub fn multiplier(&self, left: bool) -> f64 {
        f64::from_bits(self.multiplier[ix(left)].load(Relaxed))
    }
    pub fn set_multiplier(&self, left: bool, v: f64) {
        self.multiplier[ix(left)].store(v.clamp(MIN_MULTIPLIER, MAX_MULTIPLIER).to_bits(), Relaxed);
    }
    pub fn activation(&self, left: bool) -> f64 {
        f64::from_bits(self.activation[ix(left)].load(Relaxed))
    }
    pub fn set_activation(&self, left: bool, v: f64) {
        self.activation[ix(left)].store(v.clamp(MIN_ACTIVATION, MAX_ACTIVATION).to_bits(), Relaxed);
    }
    pub fn fired_count(&self) -> u64 {
        self.fired.load(Relaxed)
    }

    /// Your current manual clicking speed, or 0 if you stopped.
    pub fn manual_rate(&self, left: bool) -> f64 {
        let i = ix(left);
        let last = self.last_release[i].load(Relaxed);
        if last <= 0 || clock::now() - last > clock::ms(STALE_RATE_MS) {
            return 0.0;
        }
        f64::from_bits(self.rate[i].load(Relaxed))
    }

    /// Enabled and you are currently clicking fast enough.
    pub fn is_armed(&self, left: bool) -> bool {
        self.enabled(left) && self.multiplier(left) > 1.0 && self.manual_rate(left) >= self.activation(left)
    }
    pub fn any_enabled(&self) -> bool {
        self.enabled(true) || self.enabled(false)
    }
    pub fn any_armed(&self) -> bool {
        self.is_armed(true) || self.is_armed(false)
    }
    pub fn armed_multiplier(&self) -> f64 {
        if self.is_armed(true) {
            self.multiplier(true)
        } else if self.is_armed(false) {
            self.multiplier(false)
        } else {
            0.0
        }
    }

    /// Hot path, raw-input thread. `gate` is false when the focused app has B9 off:
    /// the rate is still measured (so the UI stays honest) but nothing is injected.
    pub fn on_mouse_button(&self, left: bool, down: bool, gate: bool) {
        let i = ix(left);
        let now = clock::now();
        if down {
            self.down_ts[i].store(now, Relaxed);
            return;
        }
        let down_ts = self.down_ts[i].swap(0, Relaxed);
        let prev = self.last_release[i].swap(now, Relaxed);

        let mut rate = 0.0;
        if prev > 0 {
            let delta = now - prev;
            if delta > 0 {
                rate = clock::freq() as f64 / delta as f64;
            }
            if rate > 200.0 {
                rate = 200.0;
            }
        }
        self.rate[i].store(rate.to_bits(), Relaxed);

        if !gate || !self.enabled[i].load(Relaxed) {
            return;
        }
        if down_ts <= 0 || now - down_ts > clock::ms(DRAG_MS) {
            return; // a drag, not a click
        }
        if rate < self.activation(left) {
            return; // not clicking fast enough
        }
        let extras = self.multiplier(left) - 1.0;
        if extras <= 0.0001 {
            return;
        }
        let mut n = extras as i32;
        let frac = extras - n as f64;
        if frac > 0.0001 && self.next_unit() < frac {
            n += 1;
        }
        if n <= 0 {
            return;
        }
        self.fired.fetch_add(1, Relaxed);
        self.engine.queue_burst(if left { ChannelId::Left } else { ChannelId::Right }, n);
    }

    fn next_unit(&self) -> f64 {
        // only the raw-input thread calls this; Relaxed is enough
        let mut x = self.rng.load(Relaxed);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng.store(x, Relaxed);
        (x >> 8) as f64 * (1.0 / 16_777_216.0)
    }
}
