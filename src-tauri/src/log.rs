//! Log file (lazypoe2.log in the app's log folder): startup, errors and notable events,
//! so a bug report can include what happened. Nothing personal is written to it.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Manager};

use crate::win;

/// Past this size, the log is renamed to lazypoe2.old.log and a new one starts.
const MAX_SIZE: u64 = 512 * 1024;

static PATH: OnceLock<PathBuf> = OnceLock::new();
static WRITE: Mutex<()> = Mutex::new(());

pub fn init(app: &AppHandle) {
    if PATH.get().is_some() {
        return;
    }
    let Ok(dir) = app.path().app_log_dir() else { return };
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("lazypoe2.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = fs::rename(&path, dir.join("lazypoe2.old.log"));
    }
    let _ = PATH.set(path);
}

pub fn path() -> Option<&'static PathBuf> {
    PATH.get()
}

fn timestamp() -> String {
    let (year, month, day, hour, minute, second) = win::local_time();
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// Appends a line to the log (and to the console in development).
pub fn line(message: impl AsRef<str>) {
    let message = message.as_ref();
    #[cfg(debug_assertions)]
    eprintln!("{message}");
    let Some(path) = PATH.get() else { return };
    let _guard = WRITE.lock();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {message}", timestamp());
    }
}

/// The last `count` lines of the log.
pub fn tail(count: usize) -> String {
    let text = PATH.get().and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

/// Lets the frontend log its own errors (an item it couldn't read, an update that failed…).
#[tauri::command]
pub fn log_message(message: String) {
    line(format!("[ui] {}", message.chars().take(500).collect::<String>()));
}
