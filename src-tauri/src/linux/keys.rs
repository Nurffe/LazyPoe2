//! Key state and synthetic key presses over X11. Bindings speak Windows virtual-key codes, so
//! each one maps to an X keycode here; "is it held" is read from the server's key map, and
//! presses are faked through XTEST so they reach the focused window exactly like real typing.

use x11rb::protocol::xproto::{ConnectionExt as _, KeyButMask};
use x11rb::protocol::xtest;

use crate::keys::{CONTROL, LBUTTON, MENU, RBUTTON, SHIFT};

/// Windows VK for the middle mouse button (X pointer button 2); the shared `keys` module has
/// only left and right because nothing else on any platform needs the middle one.
const MBUTTON: u16 = 0x04;

/// Physical keycode pairs whose two sides fold into one modifier VK (Ctrl, Shift, Alt; see
/// vk_to_keycode). Releasing a folded modifier releases both sides, so neither sticks.
const MODIFIER_SIDES: [(u8, u8); 3] = [(37, 105), (50, 62), (64, 108)];

/// Core event codes carried by an XTEST FakeInput request: 2 is KeyPress, 3 is KeyRelease.
const FAKE_KEY_PRESS: u8 = 2;
const FAKE_KEY_RELEASE: u8 = 3;

/// X keycode for each letter A..Z, indexed by `vk - b'A'` (QWERTY positions).
const LETTER_KEYCODES: [u8; 26] =
    [38, 56, 54, 40, 26, 41, 42, 43, 31, 44, 45, 46, 58, 57, 32, 33, 24, 27, 39, 28, 30, 55, 25, 53, 29, 52];

/// The X keycode of a Windows virtual-key code, or `None` when there is no such key.
///
/// On every PC keyboard in use the X keycode equals the Linux evdev scancode plus 8; the table
/// below was checked against a live US-layout X server. Note that the numpad digits sit at
/// their classic positions (KP_1 = 87 … KP_0 = 90), not in one contiguous run.
pub(crate) fn vk_to_keycode(vk: u16) -> Option<u8> {
    Some(match vk {
        0x41..=0x5A => LETTER_KEYCODES[(vk - 0x41) as usize], // A .. Z
        0x30 => 19,                                           // 0
        0x31..=0x39 => (10 + (vk - 0x31)) as u8,              // 1 .. 9
        0x70..=0x79 => (67 + (vk - 0x70)) as u8,              // F1 .. F10
        0x7A => 95,                                           // F11
        0x7B => 96,                                           // F12
        0x7C..=0x87 => (191 + (vk - 0x7C)) as u8,             // F13 .. F24
        // Modifiers, both sides: one entry per physical key.
        SHIFT | 0xA0 => 50, // Shift left
        0xA1 => 62,         // Shift right
        CONTROL | 0xA2 => 37, // Ctrl left
        0xA3 => 105,        // Ctrl right
        MENU | 0xA4 => 64,  // Alt left
        0xA5 => 108,        // Alt right
        0x08 => 22,         // Backspace
        0x09 => 23,         // Tab
        0x0D => 36,         // Return
        0x1B => 9,          // Escape
        0x20 => 65,         // Space
        0x21 => 112,        // Prior (Page up)
        0x22 => 117,        // Next (Page down)
        0x23 => 115,        // End
        0x24 => 110,        // Home
        0x25 => 113,        // Left
        0x26 => 111,        // Up
        0x27 => 114,        // Right
        0x28 => 116,        // Down
        0x2D => 118,        // Insert
        0x2E => 119,        // Delete
        0xC0 => 49,         // grave / tilde (VK_OEM_3)
        0xBA => 47,         // ; :
        0xBB => 21,         // = +
        0xBC => 59,         // , <
        0xBD => 20,         // - _
        0xBE => 60,         // . >
        0xBF => 61,         // / ?
        0xDB => 34,         // [ {
        0xDC => 51,         // backslash / pipe
        0xDD => 35,         // ] }
        0xDE => 48,         // ' "
        0x61 => 87,         // numpad 1 -- classic positions: KP_1 = 87 … KP_9 = 81
        0x62 => 88,
        0x63 => 89,
        0x64 => 83,
        0x65 => 84,
        0x66 => 85,
        0x67 => 79,
        0x68 => 80,
        0x69 => 81,
        0x6A => 63,  // numpad *
        0x6B => 86,  // numpad +
        0x6D => 82,  // numpad -
        0x6E => 91,  // numpad . (also deletes with NumLock off)
        0x6F => 106, // numpad /
        0x60 => 90,  // numpad 0
        _ => return None,
    })
}

/// The Windows virtual-key code of an X keycode: the reverse of `vk_to_keycode`. Each physical
/// modifier answers with its side-specific VK (the caller folds left and right into one);
/// every other key answers with the VK `vk_to_keycode` maps to it.
pub(crate) fn keycode_to_vk(code: u8) -> Option<u16> {
    match code {
        // Modifiers: one entry per physical key, matching `vk_to_keycode`'s side entries.
        50 => Some(0xA0),  // Shift left
        62 => Some(0xA1),  // Shift right
        37 => Some(0xA2),  // Ctrl left
        105 => Some(0xA3), // Ctrl right
        64 => Some(0xA4),  // Alt left
        108 => Some(0xA5), // Alt right
        9 => Some(0x1B),   // Escape
        22 => Some(0x08),  // Backspace
        23 => Some(0x09),  // Tab
        36 => Some(0x0D),  // Return
        65 => Some(0x20),  // Space
        19 => Some(0x30),  // 0
        10..=18 => Some(0x31 + (code - 10) as u16), // 1 .. 9
        67..=76 => Some(0x70 + (code - 67) as u16), // F1 .. F10
        95 => Some(0x7A),  // F11
        96 => Some(0x7B),  // F12
        191..=202 => Some(0x7C + (code - 191) as u16), // F13 .. F24
        112 => Some(0x21), // Prior (Page up)
        117 => Some(0x22), // Next (Page down)
        115 => Some(0x23), // End
        110 => Some(0x24), // Home
        113 => Some(0x25), // Left
        111 => Some(0x26), // Up
        114 => Some(0x27), // Right
        116 => Some(0x28), // Down
        118 => Some(0x2D), // Insert
        119 => Some(0x2E), // Delete
        49 => Some(0xC0),  // grave / tilde
        47 => Some(0xBA),  // ; :
        21 => Some(0xBB),  // = +
        59 => Some(0xBC),  // , <
        20 => Some(0xBD),  // - _
        60 => Some(0xBE),  // . >
        61 => Some(0xBF),  // / ?
        34 => Some(0xDB),  // [ {
        51 => Some(0xDC),  // backslash / pipe
        35 => Some(0xDD),  // ] }
        48 => Some(0xDE),  // ' "
        87..=89 => Some(0x61 + (code - 87) as u16), // numpad 1 .. 3 (classic positions)
        83..=85 => Some(0x64 + (code - 83) as u16), // numpad 4 .. 6
        79..=81 => Some(0x67 + (code - 79) as u16), // numpad 7 .. 9
        63 => Some(0x6A),  // numpad *
        86 => Some(0x6B),  // numpad +
        82 => Some(0x6D),  // numpad -
        91 => Some(0x6E),  // numpad .
        106 => Some(0x6F), // numpad /
        90 => Some(0x60),  // numpad 0
        // Letters: ask `vk_to_keycode` itself, so the single table stays the source of truth.
        _ => (0x41u16..=0x5A).find(|&vk| vk_to_keycode(vk) == Some(code)),
    }
}

/// True while the key or mouse button behind a Windows virtual-key code is physically held
/// down. Modifier VKs answer "either side": a binding for Ctrl means either physical Ctrl.
/// Mouse buttons are read from the pointer's state mask instead of the key map. `false` when
/// there is no X server to ask — same nothing-value rule as everywhere else in this module.
pub(crate) fn is_key_down(vk: u16) -> bool {
    let Some(shared) = super::x11::conn() else { return false };
    match vk {
        LBUTTON | MBUTTON | RBUTTON => {
            // X pointer buttons: 1 left, 2 middle, 3 right (note the swap relative to the VKs).
            let x_button = match vk {
                LBUTTON => KeyButMask::BUTTON1,
                MBUTTON => KeyButMask::BUTTON2,
                _ => KeyButMask::BUTTON3,
            };
            let Ok(cookie) = shared.0.query_pointer(super::x11::root(shared)) else { return false };
            let Ok(status) = cookie.reply() else { return false };
            u16::from(status.mask) & u16::from(x_button) != 0
        }
        SHIFT => key_code_down(shared, 50) || key_code_down(shared, 62),
        CONTROL => key_code_down(shared, 37) || key_code_down(shared, 105),
        MENU => key_code_down(shared, 64) || key_code_down(shared, 108),
        _ => vk_to_keycode(vk).is_some_and(|keycode| key_code_down(shared, keycode)),
    }
}

/// Sends one synthetic key event through XTEST; it arrives at whichever window holds the
/// keyboard focus, exactly like a real press. Unknown VKs are ignored with a log line so a
/// stale binding can neither panic nor fire the wrong key.
pub(crate) fn send_key(vk: u16, up: bool) {
    let Some(keycode) = vk_to_keycode(vk) else {
        crate::log::line(format!("send_key: unknown virtual-key code {vk:#06x}, ignored"));
        return;
    };
    let Some(shared) = super::x11::conn() else { return };
    let event_type = if up { FAKE_KEY_RELEASE } else { FAKE_KEY_PRESS };
    fake_event(shared, event_type, keycode);
    // Modifiers fold both physical sides into one VK, so releasing "Alt" would otherwise leave
    // the other side's key held in the server's key map forever (and in is_key_down). Release
    // both sides together; presses stay single, releases are what un-stick.
    if up {
        for &(_, other) in MODIFIER_SIDES.iter().filter(|&&(left, _)| left == keycode) {
            fake_event(shared, FAKE_KEY_RELEASE, other);
        }
    }
}

/// Injects one core key event. The root window and zeroed coordinates only name the
/// device-level target; the server routes the event to the focus window. A rejection used to
/// pass unnoticed while debugging keys that never arrived, so it is recorded now.
fn fake_event(shared: &super::x11::Shared, event_type: u8, keycode: u8) {
    let sent = xtest::fake_input(&shared.0, event_type, keycode, x11rb::CURRENT_TIME, super::x11::root(shared), 0, 0, 0)
        .map_err(|e| e.to_string())
        .and_then(|cookie| cookie.check().map_err(|e| e.to_string()));
    if let Err(e) = sent {
        let kind = if event_type == FAKE_KEY_PRESS { "press" } else { "release" };
        crate::debug::line(format!("[keys] XTEST rejected a {kind} of keycode {keycode}: {e}"));
    }
}

/// True when the server's key map currently reports this keycode pressed. The 32-byte key map
/// has one bit per keycode counted from 0 (not from the server's min_keycode).
fn key_code_down(shared: &super::x11::Shared, keycode: u8) -> bool {
    let Some(reply) = shared.0.query_keymap().ok().and_then(|cookie| cookie.reply().ok()) else {
        return false;
    };
    keymap_has(&reply.keys, keycode)
}

fn keymap_has(keys: &[u8], keycode: u8) -> bool {
    let bit = keycode as usize;
    matches!(keys.get(bit / 8), Some(byte) if byte & (1 << (bit % 8)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycode_round_trip() {
        for vk in [0x41u16, 0x43, 0x56, 0x74, 0x1B] {
            assert_eq!(keycode_to_vk(vk_to_keycode(vk).unwrap()), Some(vk));
        }
        assert_eq!(keycode_to_vk(64), Some(0xA4)); // left Alt; either_side folds it to 0x12
    }

    static RECORDED: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());
    fn recorded() -> &'static std::sync::Mutex<Vec<u16>> { &RECORDED }

    #[test]
    #[ignore]
    fn xtest_releases_are_not_real_releases() {
        super::super::input::watch_real_key_releases(|vk| recorded().lock().unwrap().push(vk));
        std::thread::sleep(std::time::Duration::from_millis(200));
        recorded().lock().unwrap().clear();
        send_key(0x12, false);
        send_key(0x12, true);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(recorded().lock().unwrap().is_empty());
    }
}
