//! The shared X11 connection every Linux platform function talks over.
//!
//! One connection for the whole process, opened on first use and kept forever: `RustConnection`
//! guards its stream and reply table with locks and matches replies by sequence number, so it is
//! `Send + Sync` and safe to share between threads. A failed connection is logged once; after
//! that `conn()` returns `None` forever and every caller falls back to its nothing value instead
//! of panicking.

use std::sync::OnceLock;

use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;

use super::Bounds;

/// The game's Steam app id window class: `WM_CLASS` contains "steam_app_2694490".
pub(crate) const GAME_WM_CLASS: &str = "steam_app_2694490";

/// The exact window title matched when `WM_CLASS` is missing (some launchers strip it).
pub(crate) const GAME_TITLE: &str = "Path of Exile 2";

/// The shared connection plus the screen number it was opened on.
pub(crate) type Shared = (RustConnection, usize);

static CONN: OnceLock<Option<Shared>> = OnceLock::new();

/// The process-wide connection and screen number, or `None` when there is no X server to talk
/// to (or connecting failed once and for all). Opens the connection on first call.
pub(crate) fn conn() -> Option<&'static Shared> {
    CONN.get_or_init(|| match x11rb::connect(None) {
        Ok(pair) => Some(pair),
        Err(err) => {
            eprintln!("LazyPoe2: could not connect to the X server: {err}");
            None
        }
    })
    .as_ref()
}

/// The root window of the screen the connection is on.
pub(crate) fn root(conn: &Shared) -> u32 {
    conn.0.setup().roots[conn.1].root
}

/// The monitor whose rectangle contains `(x, y)`; the nearest one when none does (distance to
/// the closest point of each monitor); `Bounds::default()` when there are no monitors.
pub(crate) fn pick_monitor(monitors: &[Bounds], x: i32, y: i32) -> Bounds {
    let mut best = Bounds::default();
    let mut best_distance = i64::MAX;
    for m in monitors {
        if x >= m.left && x < m.right && y >= m.top && y < m.bottom {
            return *m;
        }
        // Distance from the point to the monitor rectangle (0 inside, grows outside).
        let dx = (x.max(m.left).min(m.right) - x) as i64;
        let dy = (y.max(m.top).min(m.bottom) - y) as i64;
        let distance = dx * dx + dy * dy;
        if distance < best_distance {
            best_distance = distance;
            best = *m;
        }
    }
    best
}

/// A window's position and size in root coordinates.
pub(crate) struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The window's geometry translated into root coordinates. `None` when the window is gone or
/// unreachable (bad window, closed connection). `GetGeometry` reports the position relative to
/// the parent, so the window origin is `(0, 0)` in its own coordinates.
pub(crate) fn window_geometry(conn: &Shared, window: u32) -> Option<WindowGeometry> {
    let geo = conn.0.get_geometry(window).ok()?.reply().ok()?;
    let translated = conn.0.translate_coordinates(window, root(conn), 0, 0).ok()?.reply().ok()?;
    Some(WindowGeometry {
        x: translated.dst_x as i32,
        y: translated.dst_y as i32,
        width: geo.width as i32,
        height: geo.height as i32,
    })
}

/// Reads a whole property as raw bytes; `None` when the property is missing or unreadable. The
/// `ANY` type asks the server to answer with whatever type the property actually has.
pub(crate) fn get_property_bytes(conn: &Shared, window: u32, property: u32) -> Option<Vec<u8>> {
    let reply = conn.0.get_property(false, window, property, AtomEnum::ANY, 0, 1 << 20).ok()?.reply().ok()?;
    Some(reply.value)
}

/// Interns an atom by name (`only_if_exists`, so we never create atoms); `None` on failure.
pub(crate) fn intern_atom(conn: &Shared, name: &str) -> Option<u32> {
    conn.0.intern_atom(true, name.as_bytes()).ok()?.reply().ok().map(|r| r.atom)
}

/// Decodes an ATOM-typed property into atom ids; empty when missing or unreadable.
pub(crate) fn property_atoms(conn: &Shared, window: u32, property: u32) -> Vec<u32> {
    get_property_bytes(conn, window, property)
        .map(|bytes| bytes.as_chunks::<4>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect())
        .unwrap_or_default()
}

/// Resolves atom ids to their names for the debug log; unresolvable ones stay hex.
pub(crate) fn atom_names(conn: &Shared, atoms: &[u32]) -> Vec<String> {
    atoms
        .iter()
        .map(|atom| {
            conn.0.get_atom_name(*atom).ok().and_then(|cookie| cookie.reply().ok())
                .map(|reply| String::from_utf8_lossy(&reply.name).into_owned())
                .unwrap_or_else(|| format!("{atom:#x}"))
        })
        .collect()
}

/// The `_NET` atoms used below, interned once per connection (atoms are stable for its life).
struct NetAtoms {
    client_list: u32,
    active_window: u32,
    net_wm_name: u32,
}

static NET_ATOMS: OnceLock<Option<NetAtoms>> = OnceLock::new();

fn net_atoms(conn: &Shared) -> Option<&'static NetAtoms> {
    NET_ATOMS
        .get_or_init(|| {
            Some(NetAtoms {
                client_list: intern_atom(conn, "_NET_CLIENT_LIST")?,
                active_window: intern_atom(conn, "_NET_ACTIVE_WINDOW")?,
                net_wm_name: intern_atom(conn, "_NET_WM_NAME")?,
            })
        })
        .as_ref()
}

/// Every window to consider for "the game": the WM's client list when it publishes one, else
/// the root window's direct children (what a bare X server without a window manager shows).
pub(crate) fn candidate_windows(conn: &Shared) -> Vec<u32> {
    let root = root(conn);
    if let Some(bytes) = net_atoms(conn).and_then(|a| get_property_bytes(conn, root, a.client_list))
        && !bytes.is_empty()
        && bytes.len() % 4 == 0
    {
        let ids: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect();
        if !ids.is_empty() {
            return ids;
        }
    }
    conn.0.query_tree(root).ok().and_then(|cookie| cookie.reply().ok()).map(|r| r.children).unwrap_or_default()
}

/// True when the window's `WM_CLASS` (instance or class) is the game's Steam app class.
pub(crate) fn wm_class_is_game(conn: &Shared, window: u32) -> bool {
    match get_property_bytes(conn, window, u32::from(AtomEnum::WM_CLASS)) {
        Some(bytes) => bytes.split(|b| *b == 0).any(|part| part == GAME_WM_CLASS.as_bytes()),
        None => false,
    }
}

/// True when the window title is exactly the game's, read from `_NET_WM_NAME` first and
/// `WM_NAME` as the fallback (older or minimal WMs only set the latter).
pub(crate) fn title_is_game(conn: &Shared, window: u32) -> bool {
    let Some(atoms) = net_atoms(conn) else {
        return false;
    };
    for property in [atoms.net_wm_name, u32::from(AtomEnum::WM_NAME)] {
        if get_property_bytes(conn, window, property).as_deref() == Some(GAME_TITLE.as_bytes()) {
            return true;
        }
    }
    false
}

/// Makes `window` a transient of `parent` (`WM_TRANSIENT_FOR`), or removes that link when
/// `parent` is `None`. KWin always stacks a transient right above its main window, even when
/// the main window sits in a higher layer: the focused fullscreen game is in KWin's "active"
/// layer, above every keep-above window, so this is what keeps the overlay over the game.
/// Errors are ignored: without the link the overlay is merely stacked like before.
pub(crate) fn set_transient_for(conn: &Shared, window: u32, parent: Option<u32>) {
    use x11rb::protocol::xproto::PropMode;
    use x11rb::wrapper::ConnectionExt as _;
    let property = u32::from(AtomEnum::WM_TRANSIENT_FOR);
    let sent = match parent {
        Some(parent) => {
            // Delete first: KWin only re-runs its stacking logic when the transient really
            // changes, and re-setting the same game window would look like no change at all.
            let _ = conn.0.delete_property(window, property).map(|c| c.ignore_error());
            conn.0.change_property32(PropMode::REPLACE, window, property, AtomEnum::WINDOW, &[parent]).map(|c| c.ignore_error())
        }
        None => conn.0.delete_property(window, property).map(|c| c.ignore_error()),
    };
    if sent.is_ok() {
        let _ = conn.0.flush();
    }
}

/// Tells KWin that `window` is a critical notification: KWin layers those above even a focused
/// fullscreen game (a plain keep-above window stays under it there). KWin reads window types
/// from the VALUES of the standard `_NET_WM_WINDOW_TYPE` property, so the KDE atom goes there,
/// not into a standalone property of the same name (that one is ignored and left the overlay
/// under the game). `_NET_WM_WINDOW_TYPE_NOTIFICATION` follows as fallback for window managers
/// that don't know the KDE atom; they ignore the unknown value, so nothing else changes.
/// Both atoms intern with creation: on a bare X server neither may exist yet.
pub(crate) fn set_kde_critical_notification(conn: &Shared, window: u32) {
    use x11rb::protocol::xproto::PropMode;
    use x11rb::wrapper::ConnectionExt as _;
    let interned = |name: &[u8]| {
        conn.0.intern_atom(false, name).ok().and_then(|cookie| cookie.reply().ok()).map(|reply| reply.atom)
    };
    let (Some(property), Some(crit), Some(notif)) = (
        interned(b"_NET_WM_WINDOW_TYPE"),
        interned(b"_KDE_NET_WM_WINDOW_TYPE_CRITICAL_NOTIFICATION"),
        interned(b"_NET_WM_WINDOW_TYPE_NOTIFICATION"),
    ) else {
        return;
    };
    // KDE atom first: readers pick the first type they support, so the fallback must come last.
    if let Ok(cookie) = conn.0.change_property32(PropMode::REPLACE, window, property, AtomEnum::ATOM, &[crit, notif]) {
        cookie.ignore_error();
        let _ = conn.0.flush();
    }
}

/// Gives X keyboard focus to `window`, so synthetic key events land there even when X focus
/// lags behind the window the compositor shows as active. The error carries a description for
/// the debug log.
pub(crate) fn set_input_focus(conn: &Shared, window: u32) -> Result<(), String> {
    use x11rb::protocol::xproto::InputFocus;
    conn.0
        .set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
        .map_err(|e| e.to_string())?
        .check()
        .map_err(|e| e.to_string())
}

/// The window the WM reports as active (`_NET_ACTIVE_WINDOW`), or `None` when it reports none.
pub(crate) fn active_window(conn: &Shared) -> Option<u32> {
    let atoms = net_atoms(conn)?;
    let bytes = get_property_bytes(conn, root(conn), atoms.active_window)?;
    if bytes.len() >= 4 {
        let id = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if id != 0 {
            return Some(id);
        }
    }
    None
}

/// Whether the WM lists `window` among its managed clients (`_NET_CLIENT_LIST` on the root).
pub(crate) fn is_managed_client(conn: &Shared, window: u32) -> bool {
    let Some(atoms) = net_atoms(conn) else { return false };
    property_atoms(conn, root(conn), atoms.client_list).contains(&window)
}

/// The window with keyboard focus (`GetInputFocus`). Special focus values (none, pointer root)
/// never equal a real window id, so callers comparing them stay correct.
pub(crate) fn input_focus(conn: &Shared) -> Option<u32> {
    conn.0.get_input_focus().ok()?.reply().ok().map(|r| r.focus)
}

/// `_NET_WM_PID` of `window`, when set (CARDINAL, one element).
pub(crate) fn window_pid(conn: &Shared, window: u32) -> Option<u32> {
    let atom = conn.0.intern_atom(false, b"_NET_WM_PID").ok()?.reply().ok()?.atom;
    let bytes = get_property_bytes(conn, window, atom)?;
    (bytes.len() >= 4).then(|| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// The parent window, for walking popup/menu chains; None at the root or on failure.
pub(crate) fn window_parent(conn: &Shared, window: u32) -> Option<u32> {
    let reply = conn.0.query_tree(window).ok()?.reply().ok()?;
    (reply.parent != 0).then_some(reply.parent)
}

/// The mouse pointer position in root coordinates.
pub(crate) fn pointer_position(conn: &Shared) -> Option<(i32, i32)> {
    let reply = conn.0.query_pointer(root(conn)).ok()?.reply().ok()?;
    Some((reply.root_x as i32, reply.root_y as i32))
}

/// One rectangle per connected monitor, from RandR. Empty when RandR is missing or fails
/// (then `pick_monitor` yields `Bounds::default()`).
pub(crate) fn monitor_bounds(conn: &Shared) -> Vec<Bounds> {
    let Some(reply) =
        x11rb::protocol::randr::get_monitors(&conn.0, root(conn), false).ok().and_then(|cookie| cookie.reply().ok())
    else {
        return Vec::new();
    };
    reply
        .monitors
        .iter()
        .map(|m| Bounds {
            left: m.x as i32,
            top: m.y as i32,
            right: m.x as i32 + m.width as i32,
            bottom: m.y as i32 + m.height as i32,
        })
        .collect()
}
