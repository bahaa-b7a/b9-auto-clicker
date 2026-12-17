//! Single scheduler thread driving all three channels off one QPC clock.
//!
//! Ported from the C# B9 engine without behavioural changes:
//!  - the thread is created once and parks on a kernel event when idle (0% CPU);
//!  - no allocation, no locks, no logging inside the loop;
//!  - deadlines are absolute (cycle_start + n * cycle), so error never accumulates,
//!    and falling more than four cycles behind resyncs instead of bursting;
//!  - the engine never touches the UI; the UI polls these atomics.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering::*};
use std::sync::Mutex;
use std::thread::JoinHandle;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, SetEvent, SetThreadPriority, WaitForSingleObject, INFINITE,
    THREAD_PRIORITY_HIGHEST,
};

use super::clock;
use super::input;
use super::waiter::PrecisionWaiter;

pub const MAX_CPS: i32 = 100;

const REQ_NONE: i32 = 0;
const REQ_START: i32 = 1;
const REQ_STOP: i32 = 2;
/// Most multiplier extras that may wait per button (about a third of a second of bursts).
const MAX_BURST_BACKLOG: i32 = 8;
const REQ_TOGGLE: i32 = 3;

const RATE_SLOTS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelId {
    Left = 0,
    Right = 1,
    Key = 2,
}

impl ChannelId {
    pub const ALL: [ChannelId; 3] = [ChannelId::Left, ChannelId::Right, ChannelId::Key];
    #[inline]
    pub fn ix(self) -> usize {
        self as usize
    }
}

/// A kernel handle that may cross threads (events are thread-agnostic).
#[derive(Clone, Copy)]
struct Handle(HANDLE);
// SAFETY: Win32 event handles can be signalled and waited on from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

struct Channel {
    id: ChannelId,
    // config: written by the UI / shell threads, read by the engine thread
    cps: AtomicI32,
    hold: AtomicI32,
    variance: AtomicI32,
    /// vk (bits 0-7) | scan (bits 8-23) | extended (bit 24). One word so the engine
    /// never sees a vk from one key with the scan code of another.
    send: AtomicU32,
    /// Engine-thread only: the exact key word `send_down` pressed, so the matching
    /// release always lifts that key even if `send` changed in between.
    pressed: AtomicU32,
    // cross-thread signalling
    request: AtomicI32,
    active: AtomicBool,
    clicks: AtomicU64,
    // exact rate from real event timestamps (no sampling quantisation)
    stamps: [AtomicI64; RATE_SLOTS],
    head: AtomicU32,
}

impl Channel {
    fn new(id: ChannelId) -> Self {
        let ch = Self {
            id,
            cps: AtomicI32::new(10),
            hold: AtomicI32::new(50),
            variance: AtomicI32::new(0),
            send: AtomicU32::new(0),
            pressed: AtomicU32::new(0),
            request: AtomicI32::new(REQ_NONE),
            active: AtomicBool::new(false),
            clicks: AtomicU64::new(0),
            stamps: std::array::from_fn(|_| AtomicI64::new(0)),
            head: AtomicU32::new(0),
        };
        ch.set_send_vk(0x20);
        ch
    }

    fn set_send_vk(&self, vk: i32) {
        let vk = vk.clamp(1, 254) as u16;
        let scan = input::scan_code_of(vk) as u32;
        let ext = input::is_extended_key(vk) as u32;
        self.send.store(vk as u32 | (scan & 0xFFFF) << 8 | ext << 24, Release);
    }

    fn send_vk(&self) -> u16 {
        (self.send.load(Acquire) & 0xFF) as u16
    }

    #[inline]
    fn count_click(&self, ts: i64) {
        let h = self.head.load(Relaxed);
        self.stamps[h as usize & (RATE_SLOTS - 1)].store(ts, Relaxed);
        self.head.store(h.wrapping_add(1), Release);
        self.clicks.fetch_add(1, Relaxed);
    }

    /// Rate over the last second; slow channels (a cycle of a second or more) never
    /// fit two clicks in that window, so they are measured over 2.5 s instead.
    fn rate(&self, now: i64) -> f64 {
        let f = clock::freq();
        let r = self.rate_over(now, f);
        if r > 0.0 { r } else { self.rate_over(now, f * 5 / 2) }
    }

    /// Clicks per second from real event timestamps inside the last `window` ticks.
    fn rate_over(&self, now: i64, window: i64) -> f64 {
        let head = self.head.load(Acquire) as usize;
        if head < 2 {
            return 0.0;
        }
        let newest = self.stamps[(head - 1) & (RATE_SLOTS - 1)].load(Relaxed);
        if newest <= 0 || now - newest > window {
            return 0.0;
        }
        let max = head.min(RATE_SLOTS);
        let mut oldest = newest;
        let mut used = 1usize;
        for i in 2..=max {
            let t = self.stamps[(head - i) & (RATE_SLOTS - 1)].load(Relaxed);
            if t <= 0 || now - t > window {
                break;
            }
            oldest = t;
            used = i;
        }
        if used < 2 {
            return 0.0;
        }
        let span = newest - oldest;
        if span <= 0 {
            0.0
        } else {
            (used - 1) as f64 * clock::freq() as f64 / span as f64
        }
    }

    #[inline]
    fn send_down(&self) {
        match self.id {
            ChannelId::Left => input::mouse(input::LEFT_DOWN),
            ChannelId::Right => input::mouse(input::RIGHT_DOWN),
            ChannelId::Key => {
                let s = self.send.load(Acquire);
                self.pressed.store(s, Relaxed);
                input::key((s & 0xFF) as u16, ((s >> 8) & 0xFFFF) as u16, s >> 24 & 1 != 0, false)
            }
        }
    }

    #[inline]
    fn send_up(&self) {
        match self.id {
            ChannelId::Left => input::mouse(input::LEFT_UP),
            ChannelId::Right => input::mouse(input::RIGHT_UP),
            ChannelId::Key => {
                let s = self.pressed.load(Relaxed);
                input::key((s & 0xFF) as u16, ((s >> 8) & 0xFFFF) as u16, s >> 24 & 1 != 0, true)
            }
        }
    }
}

/// Engine-thread-only per-channel state.
#[derive(Clone, Copy)]
struct Local {
    is_down: bool,
    cycle_start: i64,
    next_ts: i64,
    cycle_ticks: i64,
    hold_ticks: i64,
    rng: u32,
}

pub struct Engine {
    ch: [Channel; 3],
    burst_queue: [AtomicI32; 2],
    burst_remaining: [AtomicI32; 2],
    /// Set by stop_all: the engine drops any burst it is in the middle of.
    burst_cancel: AtomicBool,
    wake: Handle,
    stop: AtomicBool,
    worst_jitter: AtomicI64,
    high_res: AtomicBool,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Engine {
    /// Creates the engine and its one scheduler thread. Lives for the whole process.
    pub fn start() -> &'static Engine {
        // SAFETY: auto-reset, initially non-signalled, unnamed event.
        let wake = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        let engine: &'static Engine = Box::leak(Box::new(Engine {
            ch: [Channel::new(ChannelId::Left), Channel::new(ChannelId::Right), Channel::new(ChannelId::Key)],
            burst_queue: [AtomicI32::new(0), AtomicI32::new(0)],
            burst_remaining: [AtomicI32::new(0), AtomicI32::new(0)],
            burst_cancel: AtomicBool::new(false),
            wake: Handle(wake),
            stop: AtomicBool::new(false),
            worst_jitter: AtomicI64::new(0),
            high_res: AtomicBool::new(false),
            thread: Mutex::new(None),
        }));
        let handle = std::thread::Builder::new()
            .name("B9.Engine".into())
            .spawn(move || engine.run())
            .expect("spawning the engine thread failed");
        *engine.thread.lock().unwrap() = Some(handle);
        engine
    }

    // ── public surface ──────────────────────────────────────────────────────
    pub fn is_active(&self, id: ChannelId) -> bool {
        self.ch[id.ix()].active.load(Acquire)
    }
    pub fn any_active(&self) -> bool {
        self.ch.iter().any(|c| c.active.load(Acquire))
    }
    pub fn clicks(&self, id: ChannelId) -> u64 {
        self.ch[id.ix()].clicks.load(Relaxed)
    }
    /// True clicks per second over the last second, from event timestamps.
    pub fn measured_rate(&self, id: ChannelId) -> f64 {
        self.ch[id.ix()].rate(clock::now())
    }
    pub fn measured_rate_total(&self) -> f64 {
        let now = clock::now();
        self.ch.iter().map(|c| c.rate(now)).sum()
    }

    pub fn cps(&self, id: ChannelId) -> i32 {
        self.ch[id.ix()].cps.load(Relaxed)
    }
    pub fn set_cps(&self, id: ChannelId, v: i32) {
        self.ch[id.ix()].cps.store(v.clamp(1, MAX_CPS), Relaxed);
    }
    pub fn hold(&self, id: ChannelId) -> i32 {
        self.ch[id.ix()].hold.load(Relaxed)
    }
    pub fn set_hold(&self, id: ChannelId, v: i32) {
        self.ch[id.ix()].hold.store(v.clamp(1, 99), Relaxed);
    }
    pub fn variance(&self, id: ChannelId) -> i32 {
        self.ch[id.ix()].variance.load(Relaxed)
    }
    pub fn set_variance(&self, id: ChannelId, v: i32) {
        self.ch[id.ix()].variance.store(v.clamp(0, 50), Relaxed);
    }
    pub fn send_key(&self) -> u16 {
        self.ch[ChannelId::Key.ix()].send_vk()
    }
    pub fn set_send_key(&self, vk: u16) {
        self.ch[ChannelId::Key.ix()].set_send_vk(vk as i32);
    }

    pub fn high_resolution_timers(&self) -> bool {
        self.high_res.load(Relaxed)
    }
    pub fn worst_jitter_us(&self) -> i64 {
        self.worst_jitter.load(Relaxed) * 1_000_000 / clock::freq()
    }
    pub fn reset_jitter(&self) {
        self.worst_jitter.store(0, Relaxed);
    }
    pub fn send_failures(&self) -> u64 {
        input::failures()
    }

    #[inline]
    fn signal(&self) {
        // SAFETY: valid event handle for the life of the process.
        unsafe { SetEvent(self.wake.0) };
    }

    pub fn start_channel(&self, id: ChannelId) {
        self.ch[id.ix()].request.store(REQ_START, Release);
        self.signal();
    }
    pub fn stop_channel(&self, id: ChannelId) {
        self.ch[id.ix()].request.store(REQ_STOP, Release);
        self.signal();
    }
    pub fn toggle_channel(&self, id: ChannelId) {
        self.ch[id.ix()].request.store(REQ_TOGGLE, Release);
        self.signal();
    }

    pub fn stop_all(&self) {
        for c in &self.ch {
            c.request.store(REQ_STOP, Release);
        }
        for q in &self.burst_queue {
            q.store(0, Release);
        }
        self.burst_cancel.store(true, Release);
        self.signal();
    }

    /// Queue extra clicks on a mouse channel. Called from the raw-input thread; it only
    /// bumps a counter and signals, so the caller never blocks.
    pub fn queue_burst(&self, id: ChannelId, clicks: i32) {
        if clicks <= 0 || id == ChannelId::Key {
            return;
        }
        let i = id.ix();
        if self.ch[i].active.load(Acquire) {
            return; // auto-repeat owns the button right now
        }
        self.burst_queue[i].fetch_add(clicks.min(8), AcqRel);
        self.signal();
    }

    pub fn burst_pending(&self) -> bool {
        self.burst_remaining.iter().any(|b| b.load(Relaxed) > 0)
    }

    /// Stops the scheduler, releasing any button or key it is holding down.
    pub fn shutdown(&self) {
        self.stop.store(true, Release);
        self.stop_all();
        if let Ok(mut t) = self.thread.lock() {
            if let Some(h) = t.take() {
                let _ = h.join();
            }
        }
    }

    // ── engine thread ───────────────────────────────────────────────────────
    fn run(&'static self) {
        // SAFETY: adjusts this thread only.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };

        let waiter = PrecisionWaiter::new(self.wake.0);
        self.high_res.store(waiter.is_high_resolution(), Relaxed);

        let seed = clock::now() as u32;
        let mut local: [Local; 3] = std::array::from_fn(|i| Local {
            is_down: false,
            cycle_start: 0,
            next_ts: 0,
            cycle_ticks: 0,
            hold_ticks: 0,
            rng: (seed.wrapping_mul(2_654_435_761).wrapping_add((i as u32).wrapping_mul(2_246_822_519))) | 1,
        });
        let mut burst_down = [false; 2];
        let mut burst_next = [0i64; 2];
        let mut period_raised = false;

        // warm the hot path so the first real click is not a cold start
        {
            let now = clock::now();
            for _ in 0..32 {
                self.plan_cycle(0, &mut local[0], now);
                next_unit(&mut local[0].rng);
            }
            waiter.wait_until(clock::now() + clock::freq() / 5000);
            local[0].cycle_start = 0;
            local[0].next_ts = 0;
        }

        while !self.stop.load(Acquire) {
            self.apply_requests(&mut local);

            let mut now = clock::now();
            let mut earliest = i64::MAX;

            for i in 0..3 {
                if !self.ch[i].active.load(Relaxed) {
                    continue;
                }
                let mut guard = 0;
                while local[i].next_ts <= now && guard < 8 {
                    guard += 1;
                    self.advance(i, &mut local[i], now);
                    now = clock::now();
                }
                if local[i].next_ts < earliest {
                    earliest = local[i].next_ts;
                }
            }

            now = self.service_bursts(now, &mut earliest, &mut burst_down, &mut burst_next);
            let _ = now;

            if earliest == i64::MAX {
                if period_raised {
                    // SAFETY: balanced with the timeBeginPeriod below.
                    unsafe { timeEndPeriod(1) };
                    period_raised = false;
                }
                // SAFETY: valid event handle.
                unsafe { WaitForSingleObject(self.wake.0, INFINITE) };
                continue;
            }

            if !period_raised {
                // SAFETY: refcounted system call, balanced above / on exit.
                unsafe { timeBeginPeriod(1) };
                period_raised = true;
            }
            waiter.wait_until(earliest);
        }

        // release everything we might be holding down
        for i in 0..2 {
            if burst_down[i] {
                self.ch[i].send_up();
            }
            self.burst_remaining[i].store(0, Relaxed);
        }
        for i in 0..3 {
            if local[i].is_down {
                self.ch[i].send_up();
                local[i].is_down = false;
            }
            self.ch[i].active.store(false, Release);
        }
        if period_raised {
            // SAFETY: balanced.
            unsafe { timeEndPeriod(1) };
        }
    }

    fn apply_requests(&self, local: &mut [Local; 3]) {
        for i in 0..3 {
            let c = &self.ch[i];
            let mut req = c.request.swap(REQ_NONE, AcqRel);
            let active = c.active.load(Relaxed);
            if req == REQ_TOGGLE {
                req = if active { REQ_STOP } else { REQ_START };
            }
            if req == REQ_START && !active {
                let now = clock::now();
                self.plan_cycle(i, &mut local[i], now);
                local[i].is_down = false;
                local[i].next_ts = now;
                c.active.store(true, Release);
            } else if req == REQ_STOP && active {
                if local[i].is_down {
                    c.send_up();
                    local[i].is_down = false;
                }
                c.active.store(false, Release);
            }
        }
    }

    #[inline]
    fn advance(&self, i: usize, l: &mut Local, now: i64) {
        let c = &self.ch[i];
        if !l.is_down {
            let late = now - l.next_ts;
            if late > self.worst_jitter.load(Relaxed) {
                self.worst_jitter.store(late, Relaxed);
            }
            c.send_down();
            l.is_down = true;
            l.next_ts = l.cycle_start + l.hold_ticks;
        } else {
            c.send_up();
            l.is_down = false;
            c.count_click(now);

            let next_start = l.cycle_start + l.cycle_ticks;
            self.plan_cycle(i, l, next_start);
            // resync if we fell more than four cycles behind (sleep/resume, stall)
            if now - l.cycle_start > l.cycle_ticks * 4 {
                l.cycle_start = now;
            }
            l.next_ts = l.cycle_start;
        }
    }

    #[inline]
    fn plan_cycle(&self, i: usize, l: &mut Local, cycle_start: i64) {
        let c = &self.ch[i];
        let tps = clock::freq();
        let min_hold = tps / 2000; // 0.5 ms floor
        l.cycle_start = cycle_start;

        let cps = c.cps.load(Relaxed).max(1) as i64;
        let variance = c.variance.load(Relaxed);
        let hold_pct = c.hold.load(Relaxed) as i64;

        let mut base = tps / cps;
        if variance > 0 {
            let f1 = 1.0 + (next_unit(&mut l.rng) * 2.0 - 1.0) * (variance as f64 / 100.0);
            base = (base as f64 * f1) as i64;
        }
        if base < tps / 1000 {
            base = tps / 1000; // 1000 cps ceiling guard
        }

        let mut hold = base * hold_pct / 100;
        if variance > 0 {
            let f2 = 1.0 + (next_unit(&mut l.rng) * 2.0 - 1.0) * (variance as f64 / 200.0);
            hold = (hold as f64 * f2) as i64;
        }
        let mut max_hold = base - min_hold;
        if max_hold < min_hold {
            max_hold = base / 2;
        }
        if hold < min_hold {
            hold = min_hold;
        }
        if hold > max_hold {
            hold = max_hold;
        }
        l.cycle_ticks = base;
        l.hold_ticks = hold;
    }

    /// Drives the multiplier's extra clicks on the same clock as everything else.
    fn service_bursts(&self, mut now: i64, earliest: &mut i64, down: &mut [bool; 2], next: &mut [i64; 2]) -> i64 {
        // 12 ms press / 30 ms spacing: inside the double-click window, slow enough that no app drops one.
        let burst_hold = clock::ms(12.0);
        let burst_gap = clock::ms(30.0);

        if self.burst_cancel.swap(false, AcqRel) {
            for i in 0..2 {
                if down[i] {
                    self.ch[i].send_up();
                    down[i] = false;
                }
                self.burst_queue[i].store(0, Release);
                self.burst_remaining[i].store(0, Relaxed);
            }
        }
        for i in 0..2 {
            let add = self.burst_queue[i].swap(0, AcqRel);
            let mut remaining = self.burst_remaining[i].load(Relaxed);
            if add > 0 {
                if remaining == 0 && !down[i] {
                    next[i] = now;
                }
                // Extras drain at ~24/s per button; cap the backlog so clicking faster than
                // that never leaves seconds of queued clicks firing after the user stops.
                remaining = (remaining + add).min(MAX_BURST_BACKLOG);
                self.burst_remaining[i].store(remaining, Relaxed);
            }
            if remaining == 0 && !down[i] {
                continue;
            }
            // if auto-repeat took the button over mid-burst, abandon it cleanly
            if self.ch[i].active.load(Relaxed) {
                if down[i] {
                    self.ch[i].send_up();
                    down[i] = false;
                }
                self.burst_remaining[i].store(0, Relaxed);
                continue;
            }
            let mut guard = 0;
            while (remaining > 0 || down[i]) && next[i] <= now && guard < 8 {
                guard += 1;
                let c = &self.ch[i];
                if !down[i] {
                    c.send_down();
                    down[i] = true;
                    next[i] = now + burst_hold;
                } else {
                    c.send_up();
                    down[i] = false;
                    remaining -= 1;
                    self.burst_remaining[i].store(remaining, Relaxed);
                    c.count_click(now);
                    next[i] = now + burst_gap;
                }
                now = clock::now();
            }
            if (remaining > 0 || down[i]) && next[i] < *earliest {
                *earliest = next[i];
            }
        }
        now
    }
}

/// xorshift32: deterministic, allocation-free, ~1 ns.
#[inline]
fn next_unit(rng: &mut u32) -> f64 {
    let mut x = *rng;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *rng = x;
    (x >> 8) as f64 * (1.0 / 16_777_216.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xorshift_stays_in_unit_range() {
        let mut r = 0x9E37_79B9u32;
        for _ in 0..10_000 {
            let v = next_unit(&mut r);
            assert!((0.0..1.0).contains(&v));
        }
    }

    #[test]
    fn send_word_packs_vk_scan_and_extended() {
        let c = Channel::new(ChannelId::Key);
        c.set_send_vk(0x26); // up arrow, extended
        let s = c.send.load(Relaxed);
        assert_eq!(s & 0xFF, 0x26);
        assert_eq!(s >> 24 & 1, 1);
        c.set_send_vk(0x20); // space
        assert_eq!(c.send.load(Relaxed) >> 24 & 1, 0);
        assert_eq!(c.send_vk(), 0x20);
    }

    #[test]
    fn rate_from_timestamps_is_exact() {
        let c = Channel::new(ChannelId::Left);
        let f = clock::freq();
        let base = 1_000_000_000i64;
        // 21 clicks at exactly 20 cps
        for k in 0..21 {
            c.count_click(base + k * f / 20);
        }
        let r = c.rate_over(base + 20 * f / 20, f);
        assert!((r - 20.0).abs() < 0.01, "rate was {r}");
        // a second later than the newest click there is no rate
        assert_eq!(c.rate_over(base + 20 * f / 20 + 2 * f, f), 0.0);
    }
}
