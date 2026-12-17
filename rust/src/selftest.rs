//! `B9.exe --selftest`: drives the real engine and raw-input listener with a
//! harmless key (F24, triggered by F23) and reports timing. Takes about 3 seconds.

use std::fmt::Write as _;
use std::sync::atomic::Ordering::*;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP};

use crate::core::clock;
use crate::core::controller::Controller;
use crate::core::engine::{ChannelId, Engine};
use crate::core::hotkey::Binding;
use crate::core::raw_input;
use crate::profiles::Profile;

const F23: u16 = 0x86;
const F24: u16 = 0x87;

/// A key event that looks like it came from a real keyboard (no B9 signature).
fn foreign_key(vk: u16, up: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
        },
    };
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
}

pub fn run() {
    let engine = Engine::start();
    let ctl: &'static Controller = Box::leak(Box::new(Controller::new(engine)));
    raw_input::start(ctl);

    let mut p = Profile::default();
    p.left.enabled = false;
    p.right.enabled = false;
    p.key.enabled = true;
    p.key.toggle = false;
    p.key.cps = 100;
    p.key.hold = 50;
    p.key.variance = 0;
    p.key.trigger = Binding::key(F23);
    p.send_key = F24;
    ctl.apply_profile(&p);
    std::thread::sleep(Duration::from_millis(400));

    let k = ChannelId::Key;
    let c0 = engine.clicks(k);
    let f0 = raw_input::FILTERED.load(Relaxed);
    engine.reset_jitter();

    // trigger -> first click latency, through the real raw-input path
    let t_press = clock::now();
    foreign_key(F23, false);
    let deadline = Instant::now() + Duration::from_millis(500);
    while engine.clicks(k) == c0 && Instant::now() < deadline {
        std::hint::spin_loop();
    }
    let t_first = clock::now();
    let started = Instant::now();
    std::thread::sleep(Duration::from_millis(2000));
    let rate_window = engine.measured_rate(k);
    foreign_key(F23, true);
    let elapsed = started.elapsed().as_secs_f64();
    std::thread::sleep(Duration::from_millis(150));

    let clicks = engine.clicks(k) - c0;
    let filtered = raw_input::FILTERED.load(Relaxed) - f0;
    let latency_us = (t_first - t_press) * 1_000_000 / clock::freq();
    let stopped = !engine.is_active(k);

    let mut r = String::new();
    let _ = writeln!(r, "Project B9 v10 self-test");
    let _ = writeln!(r, "raw input registered : {}", ctl.raw_healthy.load(Relaxed));
    let _ = writeln!(r, "high-res timer       : {}", engine.high_resolution_timers());
    // a click is counted on release, so the first count includes one hold (50% of 10 ms)
    let hold_us = 1_000_000 / 100 * 50 / 100;
    let _ = writeln!(r, "trigger->first press : ~{} us  (first full click {latency_us} us, incl. {hold_us} us hold)", (latency_us - hold_us).max(0));
    let _ = writeln!(r, "clicks in {elapsed:.2}s      : {clicks} (target 100/s)");
    let _ = writeln!(r, "achieved rate        : {:.1}/s", clicks as f64 / elapsed);
    let _ = writeln!(r, "1s measured rate     : {rate_window:.1}/s");
    let _ = writeln!(r, "worst jitter         : {:.3} ms", engine.worst_jitter_us() as f64 / 1000.0);
    let _ = writeln!(r, "send errors          : {}", engine.send_failures());
    let _ = writeln!(r, "own events filtered  : {filtered} (expect ~{})", clicks * 2);
    let _ = writeln!(r, "stopped on release   : {stopped}");
    engine.shutdown();

    print!("{r}");
    let dir = crate::log::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("selftest.txt"), &r);
}
