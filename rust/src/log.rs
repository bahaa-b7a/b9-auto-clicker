//! Deliberately dumb file log. Never called from the engine thread. Writes are
//! serialised and rate-limited so a repeating fault cannot become a disk-I/O storm.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static GATE: Mutex<Option<Instant>> = Mutex::new(None);

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("B9")
}

pub fn warn(context: &str, body: &str) {
    write(context, body);
}

pub fn error(context: &str, body: &str) {
    write(context, body);
}

fn write(context: &str, body: &str) {
    let Ok(mut last) = GATE.lock() else { return };
    let now = Instant::now();
    if let Some(prev) = *last {
        if now.duration_since(prev).as_millis() < 250 {
            return;
        }
    }
    *last = Some(now);

    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("b9.log");
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 512 * 1024 {
            let _ = fs::remove_file(&path);
        }
    }
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{secs}] [{context}] {body}");
    }
}
