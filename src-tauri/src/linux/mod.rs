//! The Linux platform seam: the same functions and types as `win.rs`, so the rest of the code
//! compiles unchanged. Windows, focus, cursor, monitors, keys and the clipboard counter talk
//! to X11 through `x11`, `keys` and `clipboard` below; native window handling stays a
//! placeholder until its own task lands.

mod clipboard;
mod input;
mod keys;
mod scale;
mod x11;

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

/// True when `window` belongs to this process: native popups (a <select>'s option menu) are
/// separate windows that take X focus while open and must not count as "focus left".
pub fn is_own_window(window: WindowId) -> bool {
    let Some(conn) = x11::conn() else {
        return false;
    };
    // Popups may carry no _NET_WM_PID themselves: walk up towards the app's frame.
    let mut id = window as u32;
    for _ in 0..8 {
        if x11::window_pid(conn, id) == Some(std::process::id()) {
            return true;
        }
        match x11::window_parent(conn, id) {
            Some(parent) => id = parent,
            None => return false,
        }
    }
    false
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
pub fn is_key_down(vk: u16) -> bool {
    keys::is_key_down(vk)
}

/// One keyboard event (key down, or `up` for key up), sent with no delay around it.
pub fn send_key(vk: u16, up: bool) {
    keys::send_key(vk, up);
}

/// The clipboard's sequence number: goes up whenever anything is copied.
pub fn clipboard_sequence() -> u32 {
    clipboard::sequence()
}

/// A Tauri window's native handle, if it has one yet.
pub fn window_id(window: &WebviewWindow) -> Option<WindowId> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => Some(handle.window as WindowId),
        // GDK_BACKEND=x11 (main.rs) keeps us on Xlib; any other backend simply has no X id yet.
        _ => None,
    }
}

/// Stacks `window` above the game: critical-notification type (KWin keeps those in a layer
/// above even a focused fullscreen game) plus a transient link (KWin holds a transient above
/// its parent whatever layer the parent is in). `false` when the X window id isn't available
/// yet, so the caller can retry once; the reason is logged either way.
fn stack_above_game(window: &WebviewWindow) -> bool {
    let Some(conn) = x11::conn() else {
        crate::debug::line(format!("[overlay] {}: no X connection, cannot stack above the game", window.label()));
        return true; // Retrying cannot summon a connection.
    };
    let Some(id) = window_id(window) else { return false };
    let game = find_game_window().map(|g| g as u32);
    x11::set_kde_critical_notification(conn, id as u32);
    x11::set_transient_for(conn, id as u32, game);
    log_hint_state(conn, window.label(), id as u32, "after writing the hints");
    if let Some(game) = game {
        log_hint_state(conn, &format!("game {game:#x}"), game, "its own hints");
    }
    crate::debug::line(format!(
        "[overlay] {} stacked above the game (critical notification, transient of {})",
        window.label(),
        game.map_or("nothing (no game window)".to_string(), |g| format!("{g:#x}"))
    ));
    true
}

/// What the server actually holds for `_NET_WM_WINDOW_TYPE` and `_NET_WM_STATE`: proves the
/// hint writes stuck (or that something rewrote them) and shows the game's own claims --
/// FULLSCREEN there would put it in KWin's active layer, above plain keep-above windows.
fn log_hint_state(conn: &x11::Shared, label: &str, window: u32, when: &str) {
    let Some(wm_type) = x11::intern_atom(conn, "_NET_WM_WINDOW_TYPE") else { return };
    let Some(wm_state) = x11::intern_atom(conn, "_NET_WM_STATE") else { return };
    let types = x11::atom_names(conn, &x11::property_atoms(conn, window, wm_type));
    let states = x11::atom_names(conn, &x11::property_atoms(conn, window, wm_state));
    crate::debug::line(format!("[overlay] {label} {when}: window-type {types:?}, state {states:?}"));
}

/// Shows a window over everything without ever taking the focus; with `click_through` the
/// mouse goes through the window too. GTK only accepts these calls on the main thread, and the
/// overlay hides from its own cursor-watcher thread, so every call hops there.
pub fn show_no_activate(window: &WebviewWindow, click_through: bool, raise: bool) {
    use gtk::glib::object::Cast as _;
    use gtk::prelude::WidgetExt as _;
    use gtk::prelude::GtkWindowExt as _;
    use tauri::Manager as _;
    let window = window.clone();
    let app = window.app_handle().clone();
    let _ = app.run_on_main_thread(move || {
        let Ok(gtk_window) = window.gtk_window() else { return };
        // Give the window its X identity now: KWin decides a window's layer when it maps it,
        // and hints written after the first map are ignored. Realizing shows nothing yet.
        gtk_window.upcast_ref::<gtk::Widget>().realize();
        // Stack the window above the game, before the first map and again at every re-show
        // (the game may have restarted).
        if !stack_above_game(&window) {
            // A freshly created window has no X id at the instant of its first show: retry once.
            let retry = window.clone();
            let _ = gtk::glib::timeout_add_once(std::time::Duration::from_millis(250), move || {
                if !stack_above_game(&retry) {
                    crate::debug::line(format!("[overlay] {}: still no X window id, showing unstacked", retry.label()));
                }
            });
        }
        // Never takes focus, unlike Tauri's own show(): the game keeps it.
        let win = gtk_window.upcast_ref::<gtk::Window>();
        win.set_accept_focus(false);
        win.set_keep_above(raise);
        if click_through {
            // The labels must let every click reach the game underneath.
            let _ = window.set_ignore_cursor_events(true);
        }
        // show_all(), not show(): Tauri's own path (tao's WindowRequest::Visible handler)
        // recursively shows the whole widget tree, webview included. Showing only the
        // top-level leaves the webview unmapped forever: a grey window with nothing painted.
        gtk_window.upcast_ref::<gtk::Widget>().show_all();
        // Where did it really land? KWin places special window types at its own spot when the
        // client asked for none, so log the mapped geometry instead of trusting the request.
        let watcher = window.clone();
        let _ = gtk::glib::timeout_add_once(std::time::Duration::from_millis(400), move || {
            if let (Some(conn), Some(id)) = (x11::conn(), window_id(&watcher)) {
                log_hint_state(conn, watcher.label(), id as u32, "400 ms after showing");
                crate::debug::line(format!(
                    "[overlay] {} listed by the WM as a managed client: {}",
                    watcher.label(),
                    x11::is_managed_client(conn, id as u32)
                ));
                match x11::window_geometry(conn, id as u32) {
                    Some(g) => crate::debug::line(format!(
                        "[overlay] {} mapped at {},{} {}x{}",
                        watcher.label(),
                        g.x,
                        g.y,
                        g.width,
                        g.height
                    )),
                    None => crate::debug::line(format!("[overlay] {} has no geometry 400 ms after showing", watcher.label())),
                }
            }
        });
    });
}

/// Hides a window (dispatched like [`show_no_activate`]: cursor and hotkey threads call this).
pub fn hide_window(window: &WebviewWindow) {
    use gtk::glib::object::Cast as _;
    use gtk::prelude::WidgetExt as _;
    use tauri::Manager as _;
    let window = window.clone();
    let app = window.app_handle().clone();
    let _ = app.run_on_main_thread(move || {
        if let Ok(gtk_window) = window.gtk_window() {
            gtk_window.upcast_ref::<gtk::Widget>().hide();
        }
    });
}

/// Gives the X keyboard focus to the game window. Synthetic keys go to whichever window holds
/// the X focus, which can lag behind the window the compositor shows as active: without this
/// the game's Ctrl+C may never arrive. Returns why it could not when it could not.
pub fn focus_game_window() -> Result<(), String> {
    let (Some(conn), Some(game)) = (x11::conn(), find_game_window()) else {
        return Err("no game window".to_string());
    };
    let game = game as u32;
    x11::set_input_focus(conn, game)?;
    match x11::input_focus(conn) {
        Some(focus) if focus == game => Ok(()),
        other => Err(format!("X focus stayed elsewhere ({other:?})")),
    }
}

/// Whether a window is shown on screen.
pub fn is_shown(window: &WebviewWindow) -> bool {
    // Through Tauri's dispatcher, so it is safe from any thread and needs no GTK call.
    window.is_visible().unwrap_or(false)
}

/// The display scale: physical pixels per logical pixel. X11 has no scale factor to report
/// (it is always 1); the desktop scale comes from the root window's `RESOURCE_MANAGER`
/// property, where HiDPI users set `Xft.dpi`, as `dpi / 96`. Read once and cached: the DPI is
/// a login-time setting. No display or no `Xft.dpi`: 1.0.
pub fn ui_scale(_window: &WebviewWindow) -> f64 {
    static SCALE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *SCALE.get_or_init(desktop_scale)
}

fn desktop_scale() -> f64 {
    let Some(conn) = x11::conn() else { return 1.0 };
    let resources = x11::get_property_bytes(conn, x11::root(conn), u32::from(x11rb::protocol::xproto::AtomEnum::RESOURCE_MANAGER));
    let Some(resources) = resources else { return 1.0 };
    let text = String::from_utf8_lossy(&resources);
    scale::xft_dpi(&text).map_or(1.0, |dpi| dpi / 96.0)
}

/// Watches real (non-XTEST) key releases and reports each as a VK for the hotkey layer.
pub fn watch_real_key_releases(on_release: fn(u16)) {
    input::watch_real_key_releases(on_release)
}

/// The local date and time: year, month, day, hour, minute, second (for the log).
pub fn local_time() -> (i32, u32, u32, u32, u32, u32) {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `now` is a valid time_t and `tm` a zeroed struct for localtime_r to fill.
    unsafe { libc::localtime_r(&now, &mut tm) };
    (tm.tm_year + 1900, tm.tm_mon as u32 + 1, tm.tm_mday as u32, tm.tm_hour as u32, tm.tm_min as u32, tm.tm_sec as u32)
}

/// Formats the "System:" line from the raw /etc/os-release content and environment values, so
/// the tests can exercise parsing without touching the host. Example:
/// "CachyOS Linux, wayland session, X11 via :0".
fn system_name_from(os_release: &str, session: Option<&str>, display: Option<&str>) -> String {
    let pretty = os_release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map(str::trim)
        .map(|v| v.trim_matches('"'))
        .filter(|v| !v.is_empty())
        .unwrap_or("Linux");
    let session = session.filter(|s| !s.is_empty()).unwrap_or("unknown");
    let display = display.filter(|d| !d.is_empty()).unwrap_or("no display");
    format!("{pretty}, {session} session, X11 via {display}")
}

/// The "System:" line of the diagnostic report.
pub fn system_name() -> String {
    system_name_from(
        &std::fs::read_to_string("/etc/os-release").unwrap_or_default(),
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        std::env::var("DISPLAY").ok().as_deref(),
    )
}

// Named `linux_tests`, not `tests`: this file compiles as module `win`, and the plan verifies
// these with `cargo test linux`, which matches on the test path.
#[cfg(test)]
mod linux_tests {
    use super::*;
    use x11rb::connection::Connection as _;

    #[test]
    fn local_time_is_sane() {
        let (y, mo, d, h, mi, s) = local_time();
        assert!(y >= 2026 && (1..=12).contains(&mo) && (1..=31).contains(&d) && h < 24 && mi < 60 && s < 61);
    }

    #[test]
    fn system_name_reads_distribution_and_session() {
        let os_release = "NAME=CachyOS\nPRETTY_NAME=\"CachyOS Linux\"\n";
        assert_eq!(
            system_name_from(os_release, Some("wayland"), Some(":0")),
            "CachyOS Linux, wayland session, X11 via :0"
        );
        // Missing PRETTY_NAME, unset env, empty env: every part falls back to its plain text.
        assert_eq!(system_name_from("", None, None), "Linux, unknown session, X11 via no display");
        assert_eq!(
            system_name_from("PRETTY_NAME=\n", Some(""), Some("")),
            "Linux, unknown session, X11 via no display"
        );
    }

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
    fn overlay_becomes_a_transient_of_the_game() {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, WindowClass};
        let _serial = xvfb_serial();
        let game = create_fake_game_window();
        let conn = x11::conn().unwrap();
        let overlay = conn.0.generate_id().unwrap();
        conn.0
            .create_window(0, overlay, x11::root(conn), 0, 0, 10, 10, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::default())
            .unwrap()
            .check()
            .unwrap();
        let transient_for = || x11::get_property_bytes(conn, overlay, u32::from(AtomEnum::WM_TRANSIENT_FOR)).unwrap_or_default();

        x11::set_transient_for(conn, overlay, Some(game));
        assert_eq!(transient_for(), game.to_le_bytes().to_vec());
        x11::set_transient_for(conn, overlay, None);
        assert!(transient_for().is_empty());

        for window in [overlay, game] {
            if let Ok(cookie) = conn.0.destroy_window(window) {
                let _ = cookie.check();
            }
        }
        let _ = conn.0.flush();
    }

    #[test]
    #[ignore] // needs X: xvfb-run -a cargo test -- --include-ignored
    fn overlay_gets_the_critical_notification_type_and_can_take_focus() {
        use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, WindowClass};
        let _serial = xvfb_serial();
        let conn = x11::conn().unwrap();
        let window = conn.0.generate_id().unwrap();
        conn.0
            .create_window(
                0,
                window,
                x11::root(conn),
                0,
                0,
                10,
                10,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::default(),
            )
            .unwrap()
            .check()
            .unwrap();

        // The KDE atom marks the window as a critical notification. KWin reads window types
        // from the VALUES of the standard _NET_WM_WINDOW_TYPE property, so that is where the
        // atom goes; plain NOTIFICATION follows as a fallback for other window managers.
        x11::set_kde_critical_notification(conn, window);
        let crit = x11::intern_atom(conn, "_KDE_NET_WM_WINDOW_TYPE_CRITICAL_NOTIFICATION").unwrap();
        let notif = x11::intern_atom(conn, "_NET_WM_WINDOW_TYPE_NOTIFICATION").unwrap();
        let property = x11::intern_atom(conn, "_NET_WM_WINDOW_TYPE").unwrap();
        assert_eq!(x11::property_atoms(conn, window, property), vec![crit, notif]);
        let names = x11::atom_names(conn, &[crit, notif]);
        assert_eq!(names[0], "_KDE_NET_WM_WINDOW_TYPE_CRITICAL_NOTIFICATION");
        assert_eq!(names[1], "_NET_WM_WINDOW_TYPE_NOTIFICATION");

        // Focus moves to the named window, so synthetic keys can be aimed at the game.
        // (SetInputFocus answers BadMatch for a window that isn't mapped.)
        conn.0.map_window(window).unwrap().check().unwrap();
        x11::set_input_focus(conn, window).unwrap();
        assert_eq!(x11::input_focus(conn), Some(window));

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

    #[test]
    fn vk_table_uses_physical_keys() {
        assert_eq!(keys::vk_to_keycode(0x41), Some(38)); // A
        assert_eq!(keys::vk_to_keycode(0x43), Some(54)); // C
        assert_eq!(keys::vk_to_keycode(0x56), Some(55)); // V
        assert_eq!(keys::vk_to_keycode(0x11), Some(37)); // Ctrl (left)
        assert_eq!(keys::vk_to_keycode(0x12), Some(64)); // Alt (left)
        assert_eq!(keys::vk_to_keycode(0x10), Some(50)); // Shift (left)
        assert_eq!(keys::vk_to_keycode(0x0D), Some(36)); // Enter
        assert_eq!(keys::vk_to_keycode(0x1B), Some(9)); // Escape
        assert_eq!(keys::vk_to_keycode(0x74), Some(71)); // F5
        assert_eq!(keys::vk_to_keycode(0xFF), None); // unknown: the binding is ignored, no panic
        // The right-side modifiers get their own keycodes; bindings ask for "either".
        assert_eq!(keys::vk_to_keycode(0xA0), Some(50)); // Shift left
        assert_eq!(keys::vk_to_keycode(0xA1), Some(62)); // Shift right
        assert_eq!(keys::vk_to_keycode(0xA2), Some(37)); // Ctrl left
        assert_eq!(keys::vk_to_keycode(0xA3), Some(105)); // Ctrl right
        assert_eq!(keys::vk_to_keycode(0xA4), Some(64)); // Alt left
        assert_eq!(keys::vk_to_keycode(0xA5), Some(108)); // Alt right
        assert_eq!(keys::vk_to_keycode(0x7B), Some(96)); // F12
        assert_eq!(keys::vk_to_keycode(0x35), Some(14)); // digit 5
        assert_eq!(keys::vk_to_keycode(0x30), Some(19)); // digit 0
        assert_eq!(keys::vk_to_keycode(0xC0), Some(49)); // grave / tilde
        assert_eq!(keys::vk_to_keycode(0x61), Some(87)); // numpad 1 (classic position, not a run)
        assert_eq!(keys::vk_to_keycode(0x6E), Some(91)); // numpad .
        assert_eq!(keys::vk_to_keycode(0xBB), Some(21)); // = +
    }

    #[test]
    #[ignore] // needs X: xvfb-run -a cargo test -- --include-ignored
    fn send_key_reaches_the_focused_window_and_shows_as_held() {
        use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, EventMask, InputFocus, WindowClass};
        use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME};

        let _serial = xvfb_serial();
        let conn = x11::conn().expect("Xvfb tests need a display");
        let root = x11::root(conn);

        // Poll rather than sample once: a server that reflects synthetic holds may still take
        // a moment between processing the faked press and the keymap reading it back.
        let held_within = |vk: u16| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(300);
            let mut held = is_key_down(vk);
            while !held && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(10));
                held = is_key_down(vk);
            }
            held
        };

        // Whether QueryKeymap reports synthetic holds is a property of the server, not of the
        // code under test: minimal Xvfb builds deliver the XTEST events but never update the
        // device key state (checked for every plausible deviceid). Probe that with 'Z' before
        // any window exists, so those stray events cannot pollute the drain below.
        let window = conn.0.generate_id().expect("window id");
        // A plain input window selecting key events; it takes the focus so the faked presses
        // are delivered here rather than vanishing into the root window.
        conn.0
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                100,
                100,
                200,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::default().event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE),
            )
            .expect("create")
            .check()
            .expect("create key window");
        conn.0.map_window(window).expect("map").check().expect("map key window");
        conn.0.set_input_focus(InputFocus::PARENT, window, CURRENT_TIME).expect("focus").check().expect("input focus");
        conn.0.flush().expect("flush");
        std::thread::sleep(std::time::Duration::from_millis(50));

        send_key(0x43, false);
        assert!(held_within(0x43), "C must show as held between press and release");
        send_key(0xA5, false); // right Alt
        assert!(is_key_down(0x12), "either side of Alt answers the generic VK");
        send_key(0xA5, true);
        assert!(!is_key_down(0x12), "generic Alt released with the right key");
        send_key(0x43, true);
        assert!(!is_key_down(0x43), "C must show released once the release arrives");

        // The faked pair must arrive on this connection in order, with keycode 54 ('C').
        let mut seen: Vec<(u8, u8)> = Vec::new(); // (event type, detail)
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while seen.len() < 2 && std::time::Instant::now() < deadline {
            match conn.0.poll_for_event() {
                Ok(Some(x11rb::protocol::Event::KeyPress(event))) if event.detail == 54 => seen.push((2, event.detail)),
                Ok(Some(x11rb::protocol::Event::KeyRelease(event))) if event.detail == 54 => {
                    seen.push((3, event.detail))
                }
                Ok(Some(_)) => {}
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
                Err(err) => panic!("key event poll failed: {err}"),
            }
        }
        assert_eq!(seen, vec![(2, 54), (3, 54)], "expected KeyPress then KeyRelease for 'C'");

        if let Ok(cookie) = conn.0.destroy_window(window) {
            let _ = cookie.check();
        }
        let _ = conn.0.flush();
    }

    #[test]
    #[ignore] // needs X: xvfb-run -a cargo test -- --include-ignored
    fn every_clipboard_change_moves_the_counter() {
        // Every assertion waits instead of sleeping a fixed time.
        let copy_then_count = |text: &'static str| {
            let before = clipboard_sequence();
            arboard::Clipboard::new().expect("clipboard").set_text(text).expect("set text");
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
            while clipboard_sequence() == before && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(clipboard_sequence() > before, "copy {text:?} did not move the counter");
        };

        // The first clipboard_sequence() call only starts the watcher thread, so the very first
        // copy can land before it has selected its events. Keep copying until the counter
        // proves the watcher is live; that warm-up copy measures nothing itself.
        let warm = clipboard_sequence();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while clipboard_sequence() == warm && std::time::Instant::now() < deadline {
            arboard::Clipboard::new().expect("clipboard").set_text("warmup").expect("set text");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(clipboard_sequence() > warm, "the watcher never counted any copy");

        copy_then_count("one");
        copy_then_count("two"); // a second set from a fresh owner, as the plan's repeat copy
    }
}
