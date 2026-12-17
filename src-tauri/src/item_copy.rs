//! Copies the hovered item's text from Path of Exile 2.
//!
//! GGG compliance: one user key press triggers exactly one in-game action,
//! the game's own item copy (Ctrl+C, advanced text included), and the clipboard is read once:
//! "Reading from the screen or clipboard may only be performed once per manual key press."
//! We never read game memory or network traffic; the only data source is the clipboard.
//!
//! The copy is detected with Windows' clipboard sequence number, which goes up whenever
//! anything is copied: checking it doesn't read the clipboard. Only once it changed is the
//! text read, a single time. Nothing is saved, cleared or put back: after a check the item's
//! text stays on the clipboard, as after the game's own Ctrl + C.

use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::keys::{C, CONTROL, MENU, SHIFT};
use crate::win;

const COPY_TIMEOUT: Duration = Duration::from_millis(1000);
/// How often the sequence number (not the clipboard) is checked.
const SEQUENCE_POLL: Duration = Duration::from_millis(10);
/// Once the number moved, how long it must hold still (the game done writing) before the one read.
const SETTLE: Duration = Duration::from_millis(60);

/// Sends Ctrl+C to the game and returns the copied item text (one clipboard read).
pub fn copy_hovered_item(shortcut_keys: &[u16]) -> Result<String, String> {
    let waited = wait_modifiers_released();
    if crate::debug::on() && !waited.is_zero() {
        crate::debug::line(format!("[copy] waited {} ms for the held modifier(s) to lift", waited.as_millis()));
    }

    crate::hotkeys::forget_released_keys();
    release_held(shortcut_keys);
    // Synthetic keys go to whichever window holds the *X* keyboard focus, which can lag behind
    // the compositor: hand the focus to the game so the Ctrl+C cannot land somewhere else.
    match win::focus_game_window() {
        Ok(()) => crate::debug::line("[copy] keyboard focus moved to the game"),
        Err(e) => crate::debug::line(format!("[copy] keyboard focus NOT moved to the game ({e})")),
    }
    // Read the counter as late as possible: anything touching the clipboard while the modifiers
    // lifted would otherwise look like the game's copy.
    let before = win::clipboard_sequence();
    if crate::debug::on() {
        crate::debug::line(format!(
            "[copy] clipboard counter {before}; held before the copy: Ctrl {}, Alt {}, Shift {}, shortcut keys {:?}",
            win::is_key_down(CONTROL),
            win::is_key_down(MENU),
            win::is_key_down(SHIFT),
            shortcut_keys.iter().filter(|&&vk| win::is_key_down(vk)).collect::<Vec<_>>()
        ));
    }
    send_copy();

    let started = Instant::now();
    let mut seen = win::clipboard_sequence();
    while seen == before {
        if started.elapsed() > COPY_TIMEOUT {
            crate::log::line(format!("Mod check: the game copied nothing in {} ms.", COPY_TIMEOUT.as_millis()));
            if crate::debug::on() {
                diagnose_no_copy(before);
            }
            return Err("No item text on the clipboard (is the cursor over an item?)".to_string());
        }
        sleep(SEQUENCE_POLL);
        seen = win::clipboard_sequence();
    }
    // The game may write in several steps (a long unique): wait until the number holds still.
    let mut still = Instant::now();
    while still.elapsed() < SETTLE && started.elapsed() < COPY_TIMEOUT * 2 {
        sleep(SEQUENCE_POLL);
        let now = win::clipboard_sequence();
        if now != seen {
            seen = now;
            still = Instant::now();
        }
    }

    // The one read of this key press.
    let text = arboard::Clipboard::new().and_then(|mut c| c.get_text()).map_err(|e| format!("The clipboard couldn't be read ({e})"))?;
    if text.starts_with("Item Class:") || text.starts_with("Classe d") {
        crate::log::line(format!("Mod check: copied in {} ms ({} lines).", started.elapsed().as_millis(), text.lines().count()));
        Ok(text)
    } else {
        // Only its size in the log: it may be anything the user had copied.
        Err(format!("The game copied something that isn't an item's text ({} characters)", text.chars().count()))
    }
}

/// Recording only: why the copy wasn't seen. The counter never moved, so the clipboard wasn't
/// read yet: this is this key press's one read. It tells "the game copied but the change went
/// unnoticed" (an item's text is there) from "the game never got Ctrl + C". Only the kind and
/// size of the text are written, never the text.
fn diagnose_no_copy(before: u32) {
    let now = win::clipboard_sequence();
    let held = format!(
        "Ctrl {}, Alt {}, Shift {}",
        win::is_key_down(CONTROL),
        win::is_key_down(MENU),
        win::is_key_down(SHIFT)
    );
    let content = match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        Ok(text) if text.starts_with("Item Class:") || text.starts_with("Classe d") => {
            format!("an item's text ({} lines): the game copied, but the change wasn't noticed", text.lines().count())
        }
        Ok(text) => format!("something else ({} characters): the game didn't copy", text.chars().count()),
        Err(e) => format!("unreadable ({e})"),
    };
    crate::debug::line(format!("[copy] no change seen: counter {before} -> {now}; held now: {held}; the clipboard holds {content}"));
}

/// Time between the injected key events. Sent all at once, the game (which reads the keyboard
/// once per frame) can miss the Alt release: it then believes Alt is still held and leaves the
/// item's detailed tooltip open and stuck. Same keys, same single copy, just spaced out.
pub(crate) const KEY_GAP: Duration = Duration::from_millis(25);

/// How long the copy waits for physically held modifiers to lift, and how often it looks.
const MODIFIER_RELEASE_WAIT: Duration = Duration::from_millis(500);
const MODIFIER_POLL: Duration = Duration::from_millis(10);

/// Waits until Shift and Alt are really off the keyboard. A synthetic key-up cannot end their
/// auto-repeat while a finger rests on the key: the server keeps repeating the press, and a
/// repeat landing between the spaced-out Ctrl and C turns the game's Ctrl+C into Ctrl+Alt+C,
/// which the game ignores. Waiting for the real release stops the repeats for good; the cap
/// keeps a deliberately held modifier (the keep-open key) from stalling the copy forever.
fn wait_modifiers_released() -> Duration {
    let started = Instant::now();
    while started.elapsed() < MODIFIER_RELEASE_WAIT && (win::is_key_down(SHIFT) || win::is_key_down(MENU)) {
        sleep(MODIFIER_POLL);
    }
    started.elapsed()
}

/// Releases the shortcut's own key if the user still holds it (key-up only, nothing pressed):
/// otherwise its key repeats reach the game once Alt joins the held keys (D moves the character).
fn release_held(keys: &[u16]) {
    for &vk in keys {
        if win::is_key_down(vk) {
            crate::hotkeys::released_by_copy(vk);
            win::send_key(vk, true);
        }
    }
}

/// Presses Ctrl+C once, as Exiled Exchange 2 does: the game now puts the advanced text (modifier
/// headers, tiers, ranges) in its plain copy, and it answers Ctrl+C on items where it ignores
/// Ctrl+Alt+C (a Vaal unique such as Zerphi's Genesis). Alt and Shift still held from the user's
/// shortcut (Alt + V) are released first, else the game would get Ctrl+Alt+C again; a held Ctrl is
/// reused and left down.
fn send_copy() {
    let ctrl_held = win::is_key_down(CONTROL);

    let mut events = Vec::new();
    for vk in [SHIFT, MENU] {
        if win::is_key_down(vk) {
            crate::hotkeys::released_by_copy(vk);
            events.push((vk, true));
        }
    }
    if !ctrl_held {
        events.push((CONTROL, false));
    }
    events.push((C, false));
    events.push((C, true));
    if !ctrl_held {
        events.push((CONTROL, true));
    }

    if crate::debug::on() {
        let keys: Vec<String> = events.iter().map(|(vk, up)| format!("{vk:#04x} {}", if *up { "up" } else { "down" })).collect();
        crate::debug::line(format!("[copy] keys sent: {}", keys.join(", ")));
    }
    for (i, (vk, up)) in events.iter().enumerate() {
        if i > 0 {
            sleep(KEY_GAP);
        }
        win::send_key(*vk, *up);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore] // needs a keyboard-free X: xvfb-run -a cargo test -- --include-ignored
    fn nothing_to_wait_for_when_no_modifier_is_held() {
        // With no key held the wait returns immediately instead of burning the whole cap.
        assert!(wait_modifiers_released() < MODIFIER_RELEASE_WAIT);
    }
}
