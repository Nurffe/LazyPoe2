//! The Linux platform seam: the same functions and types as `win.rs`, so the rest of the code
//! compiles unchanged. Windows, focus, cursor and monitors talk to X11 through `x11` below;
//! keys, clipboard and native window handling stay placeholders until their own tasks land.

mod x11;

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
/// Queried fresh on every call: the game can restart or change windows at any time.
pub fn find_game_window() -> Option<WindowId> {
    let conn = x11::conn()?;
    let windows = x11::candidate_windows(conn);
    // WM_CLASS is authoritative; the exact title only breaks ties for launchers that strip it.
    if let Some(window) = windows.iter().copied().find(|w| x11::wm_class_is_game(conn, *w)) {
        return Some(window as WindowId);
    }
    windows.into_iter().find(|w| x11::title_is_game(conn, *w)).map(|w| w as WindowId)
}

/// Handle of the window in front: what the window manager reports active, or the window with
/// keyboard focus when there is no window manager. 0 when neither exists.
pub fn foreground() -> WindowId {
    let Some(conn) = x11::conn() else {
        return 0;
    };
    x11::active_window(conn).or_else(|| x11::input_focus(conn)).unwrap_or(0) as WindowId
}

/// True when the game window is in front.
pub fn is_game_focused() -> bool {
    let front = foreground();
    front != 0 && find_game_window() == Some(front)
}

/// The game window's client area, on screen.
pub fn game_client_rect() -> Option<Rect> {
    let conn = x11::conn()?;
    let geometry = x11::window_geometry(conn, find_game_window()? as u32)?;
    Some(Rect { left: geometry.x, top: geometry.y, width: geometry.width, height: geometry.height })
}

/// Outer rectangle of a window, on screen; zeros when the window is gone or unreachable.
pub fn window_rect(id: WindowId) -> Bounds {
    let Some(conn) = x11::conn() else {
        return Bounds::default();
    };
    match x11::window_geometry(conn, id as u32) {
        Some(g) => Bounds { left: g.x, top: g.y, right: g.x + g.width, bottom: g.y + g.height },
        None => Bounds::default(),
    }
}

/// Where the mouse pointer is, in physical pixels.
pub fn cursor_pos() -> (i32, i32) {
    x11::conn().and_then(x11::pointer_position).unwrap_or((0, 0))
}

/// Bounds of the screen the point is on.
pub fn monitor_rect(x: i32, y: i32) -> Bounds {
    let Some(conn) = x11::conn() else {
        return Bounds::default();
    };
    x11::pick_monitor(&x11::monitor_bounds(conn), x, y)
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

// Named `linux_tests`, not `tests`: this file compiles as module `win`, and the plan verifies
// these with `cargo test linux`, which matches on the test path.
#[cfg(test)]
mod linux_tests {
    use super::*;
    use x11rb::connection::Connection as _;

    #[test]
    fn pick_monitor_cases() {
        let left = Bounds { left: 0, top: 0, right: 3840, bottom: 2160 };
        let right = Bounds { left: 3840, top: 0, right: 6400, bottom: 1440 };
        assert_eq!(x11::pick_monitor(&[left, right], 6399, 0), right);
        assert_eq!(x11::pick_monitor(&[left, right], 3839, 100), left);
        assert_eq!(x11::pick_monitor(&[left, right], 3840, 100), right);
        assert_eq!(x11::pick_monitor(&[left, right], 5000, 2000), right); // below the shorter monitor: nearest
        assert_eq!(x11::pick_monitor(&[], 10, 10), Bounds::default());
    }

    /// Set in the child process spawned below; marks the run whose DISPLAY was removed.
    const NO_DISPLAY_CHILD: &str = "LAZY_POE2_NO_DISPLAY_CHILD";

    /// Runs this test binary as a child with `DISPLAY` removed, so the X connection can never
    /// open; every platform function must fall back to its nothing value instead of panicking.
    /// When executed directly (without the marker) it only spawns and checks the child, so it
    /// also passes under `xvfb-run`, where the parent does have a display.
    #[test]
    fn nothing_found_without_a_display() {
        if std::env::var_os(NO_DISPLAY_CHILD).is_some() {
            assert_eq!(find_game_window(), None);
            assert!(!is_game_focused());
            assert_eq!(game_client_rect(), None);
            assert_eq!(cursor_pos(), (0, 0));
            assert_eq!(window_rect(123), Bounds::default());
            assert_eq!(monitor_rect(10, 10), Bounds::default());
            return;
        }
        let exe = std::env::current_exe().expect("test binary path");
        let output = std::process::Command::new(exe)
            .args(["--exact", "win::linux_tests::nothing_found_without_a_display", "--nocapture"])
            .env(NO_DISPLAY_CHILD, "1")
            .env_remove("DISPLAY")
            .output()
            .expect("run child test");
        assert!(output.status.success(), "child failed:\n{}", String::from_utf8_lossy(&output.stderr));
    }

    /// Builds a fake game window on the shared connection: mapped, focused, pointer warped onto
    /// it. Under bare Xvfb there is no window manager, so the lookups must go through the
    /// QueryTree / GetInputFocus fallbacks.
    fn create_fake_game_window() -> u32 {
        use x11rb::protocol::xproto::{
            AtomEnum, ConnectionExt as _, CreateWindowAux, InputFocus, PropMode, WindowClass,
        };
        use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME};

        let conn = x11::conn().expect("Xvfb tests need a display");
        let root = x11::root(conn);
        let window = conn.0.generate_id().expect("window id");
        conn.0
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                100,
                50,
                800,
                600,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::default(),
            )
            .expect("create")
            .check()
            .expect("create window");
        let class = b"steam_app_2694490\0steam_app_2694490\0";
        conn.0
            .change_property(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                8,
                class.len() as u32,
                class,
            )
            .expect("set")
            .check()
            .expect("WM_CLASS");
        let title = b"Path of Exile 2";
        conn.0
            .change_property(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                8,
                title.len() as u32,
                title,
            )
            .expect("set")
            .check()
            .expect("WM_NAME");
        conn.0.map_window(window).expect("map").check().expect("map window");
        conn.0.set_input_focus(InputFocus::PARENT, window, CURRENT_TIME).expect("focus").check().expect("input focus");
        conn.0.warp_pointer(root, root, 0, 0, 0, 0, 120, 70).expect("warp").check().expect("warp pointer");
        conn.0.flush().expect("flush");
        window
    }

    /// Serializes the two Xvfb tests: they share one X server, and `nothing_found_without_the_game`
    /// must not observe the fake window the other test creates.
    fn xvfb_serial() -> std::sync::MutexGuard<'static, ()> {
        static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
        SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    #[ignore] // needs X: xvfb-run -a cargo test -- --include-ignored
    fn finds_and_measures_the_game_window() {
        let _serial = xvfb_serial();
        let window = create_fake_game_window();
        assert_eq!(find_game_window(), Some(window as WindowId));
        assert!(is_game_focused());
        assert_eq!(game_client_rect(), Some(Rect { left: 100, top: 50, width: 800, height: 600 }));
        assert_eq!(window_rect(window as WindowId), Bounds { left: 100, top: 50, right: 900, bottom: 650 });
        assert_eq!(cursor_pos(), (120, 70));
        // Clean up so nothing_found_without_the_game stays true if it runs after this one.
        let conn = x11::conn().unwrap();
        use x11rb::protocol::xproto::ConnectionExt as _;
        if let Ok(cookie) = conn.0.destroy_window(window) {
            let _ = cookie.check();
        }
        let _ = conn.0.flush();
    }

    #[test]
    #[ignore] // needs X: xvfb-run -a cargo test -- --include-ignored
    fn nothing_found_without_the_game() {
        let _serial = xvfb_serial();
        assert_eq!(find_game_window(), None);
        assert!(!is_game_focused());
        assert_eq!(game_client_rect(), None);
    }
}
