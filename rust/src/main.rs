//! Project B9 v10: a precise Windows auto-clicker that follows the app you are using.
#![windows_subsystem = "windows"]

mod core;
mod log;
mod profiles;
mod selftest;
mod shell;
mod state;
mod sys;
mod ui;

use std::sync::OnceLock;
use std::time::Duration;

use crate::core::controller::Controller;
use crate::core::engine::Engine;
use crate::profiles::Store;
use crate::state::Shared;

static ENGINE: OnceLock<&'static Engine> = OnceLock::new();

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a.eq_ignore_ascii_case(flag));
    install_panic_hook();

    if has("--selftest") {
        selftest::run();
        return;
    }

    // A copy is already running: bring it forward instead of starting a clone.
    if let Some(h) = shell::find_running() {
        shell::signal_running(h);
        return;
    }

    // Admin rights let B9 click into games that run elevated. Only the first launch
    // asks; a later launch finds the running copy above and never shows UAC.
    let elevated = sys::is_elevated();
    // --elevated marks the copy started through UAC: if it still is not elevated
    // (policy, odd token), it runs limited instead of asking again in a loop.
    let no_elevate =
        has("--no-elevate") || has("--elevated") || std::env::var_os("B9_NO_ELEVATE").is_some();
    if !elevated && !no_elevate {
        let mut child: Vec<String> = args.clone();
        child.push("--elevated".into());
        if sys::relaunch_elevated(&child.join(" ")) {
            return;
        }
    }

    // Two launches in the same instant: the loser hands over to the winner.
    let Some(_guard) = sys::single_instance_mutex() else {
        for _ in 0..50 {
            if let Some(h) = shell::find_running() {
                shell::signal_running(h);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        return;
    };

    let engine = Engine::start();
    let _ = ENGINE.set(engine);
    let ctl: &'static Controller = Box::leak(Box::new(Controller::new(engine)));
    let (tx, rx) = std::sync::mpsc::channel();
    ctl.set_capture_sink(tx);
    core::raw_input::start(ctl);

    let shared = Shared::new(ctl, Store::load(), elevated);
    shell::start(shared);
    ui::run(shared, rx);
    shared.exit();
}

fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error("panic", &info.to_string());
        // never leave a mouse button held down
        let on_engine = std::thread::current().name() == Some("B9.Engine");
        if !on_engine {
            if let Some(e) = ENGINE.get() {
                e.shutdown();
            }
        }
        default(info);
    }));
}
