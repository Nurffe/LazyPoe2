//! Chat commands (Options → Chat commands): one key types a chat command (/hideout) in the game
//! and sends it, like Exiled Exchange does.
//!
//! NOT compliant with GGG's rule "one key press = one action in the game": it presses Enter,
//! pastes the command and presses Enter again. Off by default; the user turns it on, after a
//! warning, at their own risk. The rest of LazyPoe2 keeps to the rule.

use std::thread::sleep;
use std::time::Duration;

use crate::item_copy::KEY_GAP;
use crate::keys::{CONTROL, MENU, RETURN, SHIFT, V};
use crate::win;

/// Time for the game to read the pasted text before the clipboard gets the user's text back.
const PASTE_DELAY: Duration = Duration::from_millis(150);

/// Types `command` in the game's chat and sends it. The user's clipboard text is restored afterwards.
pub fn send(command: &str) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let previous = clipboard.get_text().ok();
    clipboard.set_text(command.to_string()).map_err(|e| e.to_string())?;

    let mut events = Vec::new();
    // Modifiers still held from the user's shortcut would change the keys (Alt + Enter: full screen).
    for vk in [CONTROL, MENU, SHIFT] {
        if win::is_key_down(vk) {
            events.push((vk, true));
        }
    }
    events.extend([(RETURN, false), (RETURN, true), (CONTROL, false), (V, false), (V, true), (CONTROL, true), (RETURN, false), (RETURN, true)]);
    for (i, (vk, up)) in events.iter().enumerate() {
        if i > 0 {
            sleep(KEY_GAP);
        }
        win::send_key(*vk, *up);
    }

    sleep(PASTE_DELAY);
    if let Some(previous) = previous {
        let _ = clipboard.set_text(previous);
    }
    Ok(())
}
