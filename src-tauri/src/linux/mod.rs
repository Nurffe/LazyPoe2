//! The Linux platform seam: the same functions and types as `win.rs`, so the rest of the code
//! compiles unchanged. Nothing talks to X11 yet — these are placeholders that report "no result"
//! until the real implementation lands (Task 2 and following).

use std::time::{SystemTime, UNIX_EPOCH};
use tauri::WebviewWindow;

/// A window's native handle, as an integer (comparable, and Send).
pub type WindowId = isize;

/// A screen rectangle in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// A screen area in physical pixels, given by its corners.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The game's main window, found by WM_CLASS `steam_app_2694490` or, failing that, its title.
pub fn find_game_window() -> Option<WindowId> {
    None
}

/// Handle of the window in front.
pub fn foreground() -> WindowId {
    0
}

/// True when the game window is in front.
pub fn is_game_focused() -> bool {
    false
}

/// The game window's client area, on screen.
pub fn game_client_rect() -> Option<Rect> {
    None
}

/// Outer rectangle of a window, on screen.
pub fn window_rect(_id: WindowId) -> Bounds {
    Bounds::default()
}

/// Where the mouse pointer is, in physical pixels.
pub fn cursor_pos() -> (i32, i32) {
    (0, 0)
}

/// Bounds of the screen the point is on.
pub fn monitor_rect(_x: i32, _y: i32) -> Bounds {
    Bounds::default()
}

/// True while a key or mouse button (Windows virtual-key code) is held down.
pub fn is_key_down(_vk: u16) -> bool {
    false
}

/// One keyboard event (key down, or `up` for key up), sent with no delay around it.
pub fn send_key(_vk: u16, _up: bool) {}

/// The clipboard's sequence number: goes up whenever anything is copied.
pub fn clipboard_sequence() -> u32 {
    0
}

/// A Tauri window's native handle, if it has one yet.
pub fn window_id(_window: &WebviewWindow) -> Option<WindowId> {
    None
}

/// Shows a window over everything without ever taking the focus; with `click_through` the
/// mouse goes through the window too.
pub fn show_no_activate(_window: &WebviewWindow, _click_through: bool, _raise: bool) {}

/// Hides a window.
pub fn hide_window(_window: &WebviewWindow) {}

/// Whether a window is shown on screen.
pub fn is_shown(_window: &WebviewWindow) -> bool {
    false
}

/// The display scale of a window's monitor (physical pixels per logical pixel).
pub fn ui_scale(window: &WebviewWindow) -> f64 {
    window.scale_factor().unwrap_or(1.0)
}

/// The local date and time: year, month, day, hour, minute, second (for the log).
/// UTC for now; local time follows with the session lookup in Task 7.
pub fn local_time() -> (i32, u32, u32, u32, u32, u32) {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // Days since 1970-01-01 split into calendar fields, counting months from March.
    let days = (secs / 86_400) as i64;
    let (hour, min, sec) = ((secs % 86_400 / 3600) as u32, (secs % 3600 / 60) as u32, (secs % 60) as u32);
    let z = days + 719_468; // 719468 = days from 0000-03-01 to 1970-01-01
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as i32;
    (year, month, day, hour, min, sec)
}

/// The "System:" line of the diagnostic report.
pub fn system_name() -> String {
    "Linux".into()
}