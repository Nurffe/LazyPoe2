//! Counts CLIPBOARD changes over XFixes: every time some client takes ownership of the
//! selection, one counter goes up, so the item-copy flow can wait for "the game copied
//! something new" without reading the clipboard on a poll loop.
//!
//! The watcher runs on its own connection because it blocks in `wait_for_event` for the whole
//! life of the process — a pattern the shared connection could not survive next to ordinary
//! request/reply traffic. Started lazily on first use; if there is no X server (or no XFixes),
//! the counter simply stays at 0 and every caller keeps polling harmlessly.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use x11rb::connection::Connection as _;
use x11rb::protocol::xfixes::{self, SelectionEventMask};
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

/// How many times anything has taken CLIPBOARD ownership since startup. A 32-bit counter
/// wraps only after four billion copies, which stays correct because callers compare the
/// *difference* between two readings, not an absolute value.
static SEQUENCE: AtomicU32 = AtomicU32::new(0);

/// Set once the watcher thread has been started or its start-up failed for good, so the
/// connection attempt (and the log line it may produce) happens exactly once per process.
static WATCHER: OnceLock<()> = OnceLock::new();

/// How many CLIPBOARD ownership changes have been seen since startup. The very first call
/// starts the watcher thread and returns 0; a bump appears within milliseconds of the next
/// copy anywhere on the display, including repeated copies by the same owner.
pub(crate) fn sequence() -> u32 {
    WATCHER.get_or_init(start_watcher);
    SEQUENCE.load(Ordering::Relaxed)
}

fn start_watcher() {
    let Ok((conn, screen)) = x11rb::connect(None) else {
        // No display (yet): stay silent, the counter stays 0 like everywhere else without X.
        return;
    };
    let spawned = std::thread::Builder::new().name("clipboard-watcher".into()).spawn(move || watch(conn, screen));
    if spawned.is_err() {
        crate::log::line("LazyPoe2: could not start the clipboard change watcher.");
    }
}

/// Selects CLIPBOARD ownership-change events on this connection and counts them until the
/// connection dies. One bump per SetSelectionOwner of CLIPBOARD — including sets by whoever
/// already owns it, which is how repeated copies inside the game stay visible.
fn watch(conn: RustConnection, screen: usize) {
    let root = conn.setup().roots[screen].root;
    // Negotiate the extension before selecting: without a successful version query the server
    // rejects SelectSelectionInput, and the failure would otherwise look like a lost event.
    if xfixes::query_version(&conn, 5, 0).ok().and_then(|cookie| cookie.reply().ok()).is_none() {
        crate::log::line("LazyPoe2: no XFixes on this X server; clipboard changes will not be counted.");
        return;
    }
    // CLIPBOARD is not a predefined atom on every server (a bare Xvfb answered atom 0 for
    // only_if_exists=true), so ask for creation: the first caller creates it, every later one
    // gets the same global atom back.
    let Ok(cookie) = conn.intern_atom(false, b"CLIPBOARD") else { return };
    let Ok(interned) = cookie.reply() else { return };
    let selected = xfixes::select_selection_input(&conn, root, interned.atom, SelectionEventMask::SET_SELECTION_OWNER)
        .ok()
        .and_then(|cookie| cookie.check().ok());
    if selected.is_none() {
        crate::log::line("LazyPoe2: could not select CLIPBOARD change events; the clipboard counter stays 0.");
        return;
    }
    crate::log::line("Clipboard change watcher running.");
    loop {
        match conn.wait_for_event() {
            Ok(x11rb::protocol::Event::XfixesSelectionNotify(event)) => {
                if event.selection == interned.atom {
                    SEQUENCE.fetch_add(1, Ordering::Relaxed);
                }
            }
            Ok(_) => {}
            Err(_) => break, // connection gone: stop instead of spinning on a dead socket
        }
    }
}
