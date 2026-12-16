//! Real key releases over XInput2 raw events.
//!
//! The item copy releases Alt with XTEST while the user still holds it, so "is the key held"
//! alone goes false mid-copy. This module watches every *real* key release on its own
//! connection (selecting XInput2 events plus blocking in `wait_for_event` cannot share the
//! request/reply connection) and reports each one back as a Windows VK, folded to the generic
//! Ctrl/Alt/Shift codes the bindings use. Events whose source is the XTEST virtual keyboard —
//! our own faked presses, including the copy's fake Alt release — are skipped. Like everywhere
//! else in this module, a failed connection simply means no reports, never a panic.

use x11rb::connection::Connection as _;
use x11rb::protocol::xinput::{self, DeviceId, EventMask, XIEventMask};
use x11rb::rust_connection::RustConnection;

/// The device name XTEST reports for the virtual keyboard its fake events come from.
const XTEST_KEYBOARD: &[u8] = b"Virtual core XTEST keyboard";

/// Spawns the release watcher on its own X11 connection; `on_release` is called with the VK of
/// every key a real device releases. Does nothing when there is no display or no XInput2.
pub(crate) fn watch_real_key_releases(on_release: fn(u16)) {
    let Ok((conn, screen)) = x11rb::connect(None) else {
        // No display: stay silent, no releases to report (same rule as the rest of the module).
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("key-release-watcher".into())
        .spawn(move || watch(conn, screen, on_release));
    if spawned.is_err() {
        crate::log::line("LazyPoe2: could not start the key release watcher.");
    }
}

/// Selects XInput2 raw key releases on the root window and reports them until the connection dies.
fn watch(conn: RustConnection, screen: usize, on_release: fn(u16)) {
    let root = conn.setup().roots[screen].root;
    // Negotiate the extension before selecting: without a successful version query the server
    // rejects the selection, and the failure would otherwise look like missing events.
    if xinput::xi_query_version(&conn, 2, 0).ok().and_then(|cookie| cookie.reply().ok()).is_none() {
        return;
    }
    let Some(xtest_device) = xtest_keyboard_id(&conn) else {
        return;
    };
    let masks = [EventMask { deviceid: 0, mask: vec![XIEventMask::RAW_KEY_RELEASE] }];
    if xinput::xi_select_events(&conn, root, &masks).is_err() {
        return;
    }
    loop {
        match conn.wait_for_event() {
            Ok(x11rb::protocol::Event::XinputRawKeyRelease(event)) => {
                if let Some(vk) = release_vk(event.detail, event.sourceid, xtest_device) {
                    on_release(vk);
                }
            }
            Ok(_) => {}
            Err(_) => break, // connection gone: stop instead of spinning on a dead socket
        }
    }
}

/// The device id of the XTEST virtual keyboard, whose raw events are synthetic and skipped.
fn xtest_keyboard_id(conn: &RustConnection) -> Option<DeviceId> {
    let reply = xinput::list_input_devices(conn).ok()?.reply().ok()?;
    reply
        .devices
        .iter()
        .zip(reply.names.iter())
        .find(|(_, name)| name.name == XTEST_KEYBOARD)
        .map(|(device, _)| u16::from(device.device_id))
}

/// The VK a raw key release reports, or `None` when it must not count: synthetic events (those
/// whose `sourceid` is the XTEST keyboard, i.e. our own faked presses) and keycodes with no
/// binding-facing VK. Modifiers answer with their side folded into the generic Ctrl/Alt/Shift
/// code, the same mapping `hotkeys::either_side` uses.
fn release_vk(detail: u32, sourceid: DeviceId, xtest_device: DeviceId) -> Option<u16> {
    if sourceid == xtest_device {
        return None;
    }
    let vk = super::keys::keycode_to_vk(detail as u8)?;
    Some(crate::hotkeys::either_side(vk as u32) as u16)
}