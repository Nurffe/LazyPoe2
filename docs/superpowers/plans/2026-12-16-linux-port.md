# LazyPoe2 Linux port Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** LazyPoe2 runs on Nurffe's CachyOS/KDE desktop next to Path of Exile 2 under Steam/Proton, and the Windows build is unchanged.

**Architecture:** `win.rs` stays the Windows backend. On Linux, `mod win` points at a new `linux/` module with the same functions, written against X11 (XWayland) with `x11rb`. Scattered Win32 calls move into `win.rs` behind neutral functions, so the rest of the code is shared.

**Tech Stack:** Rust (edition 2024), Tauri 2, Vue 3 + Vite + Vitest, `x11rb` 0.13 (xtest, xfixes, xinput, randr), GTK 3 via Tauri on Linux.

**Spec:** `docs/superpowers/specs/2026-12-16-linux-port-design.md`

## Global Constraints

- Linux target is X11 through XWayland only. `main.rs` sets `GDK_BACKEND=x11` and `WEBKIT_DISABLE_DMABUF_RENDERER=1` when they are unset.
- Windows behaviour is unchanged: Win32 code moves into `win.rs` verbatim, only its signatures become neutral. `cargo check --target x86_64-pc-windows-gnu` passes after every task.
- No new crates. `x11rb` 0.13 and `libc` 0.2 are already in `Cargo.lock`; add them as Linux-only direct dependencies.
- Keys are Windows VK codes (`u16`) everywhere. The settings and backup formats don't change.
- GGG rules hold: one key press sends at most one Ctrl+C, and the clipboard is read once, after the change counter moved.
- The game window is found by WM_CLASS `steam_app_2694490` or, failing that, the exact title `Path of Exile 2`.
- Coordinates are physical pixels (the XWayland root is 6400x2160 on the desktop).
- Every X11 function returns its "nothing" value (`None`, `false`, `0`, zero rect) when there is no X display or a request fails. Never panic.
- Window calls that touch GTK run on the main thread (`AppHandle::run_on_main_thread`).
- Work on branch `linux-port`, one commit per task, never push.
- Comments follow the repo style: plain English, one line on why.

## Review Focus

1. **GTK called from a worker thread.** `watch_cursor` hides the overlay from its own thread, and hotkey threads show it. The overlay must hide and show without a crash or a GTK warning. Task 4 dispatches to the main thread, and checkpoint A tests a cursor-away close.
2. **The game's copy doesn't move the clipboard counter.** Wine may stay the CLIPBOARD owner between copies. Two copies in a row must both count. Task 3's test sets the clipboard twice from the same owner and expects two bumps; checkpoint A copies two items in a row.
3. **Alt held through the copy.** The copy sends a fake Alt release while the user still holds Alt. The overlay must stay open until the real release. Task 6's test checks that an XTest release doesn't clear "released by copy" and a real one does.
4. **No game, no display, lost connection.** With the game closed or `DISPLAY` unset, every function returns nothing and the app keeps running. Task 2's test runs the functions with no matching window and with no display.
5. **Second monitor and edges.** The hot corner at x = 6399 on the right monitor and an overlay near a monitor edge must pick the right monitor. Task 2's `pick_monitor` test covers both monitors and the shared edge.

---

## Phase 0: setup

### Task 0: Sandbox toolchain and baseline

No code changes. Gives every later task the same build and test commands.

- [x] **Step 1: Install build dependencies in the sandbox**

```bash
sudo apt-get update && sudo apt-get install -y build-essential curl wget file pkg-config \
  libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  libx11-dev libxtst-dev libxi-dev xvfb xdotool x11-utils mingw-w64
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal -c clippy,rustfmt
. ~/.cargo/env && rustup target add x86_64-pc-windows-gnu
cd /home/nurffe/git/pi-git/LazyPoe2 && npm ci
```

- [x] **Step 2: Record the baseline**

Run: `npm test` → all pass.
Run: `cd src-tauri && cargo check --target x86_64-pc-windows-gnu` → passes. If it can't (a C build script fails), write down the error and use `cargo check --target x86_64-pc-windows-msvc` instead; if neither works, Windows checks fall back to reviewers reading the diff and the user building on Windows.
Run: `cd src-tauri && cargo check` → fails with `windows` crate errors (expected today).

- [x] **Step 3: Create the branch**

```bash
git switch -c linux-port
```

**Review gate for every later task** (reviewers run all of it):
`cargo fmt --check`, `cargo clippy --all-targets` (Linux), `cargo check --target x86_64-pc-windows-gnu`, `cargo test`, `xvfb-run -a cargo test -- --include-ignored`, `npm test`, `npx vue-tsc --noEmit`, plus `git diff main -- src-tauri/src/win.rs` read against the moved code.

---

## Phase 1: compiles on both

### Task 1: Platform seam and Linux stubs

**Files:**
- Modify: `src-tauri/Cargo.toml` (move `windows`, `windows-future` under `[target.'cfg(windows)'.dependencies]`; add `[target.'cfg(not(windows))'.dependencies] x11rb = { version = "0.13", features = ["xtest", "xfixes", "xinput", "randr"] }`, `libc = "0.2"`)
- Modify: `src-tauri/src/lib.rs` (`#[cfg_attr(not(windows), path = "linux/mod.rs")] mod win;`, `mod keys;`)
- Create: `src-tauri/src/keys.rs`
- Create: `src-tauri/src/linux/mod.rs` (stubs)
- Modify: `src-tauri/src/win.rs`, `item_copy.rs`, `chat_command.rs`, `overlay.rs`, `labels.rs`, `hotkeys.rs`, `hot_corner.rs`, `log.rs`, `diagnostics.rs`, `ocr.rs`, `trade_session.rs`

**Interfaces:**
- Produces, in both `win.rs` and `linux/mod.rs`:

```rust
pub type WindowId = isize;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect { pub left: i32, pub top: i32, pub width: i32, pub height: i32 }   // existing
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 } // replaces RECT
pub fn find_game_window() -> Option<WindowId>;
pub fn foreground() -> WindowId;
pub fn is_game_focused() -> bool;
pub fn game_client_rect() -> Option<Rect>;
pub fn window_rect(id: WindowId) -> Bounds;
pub fn cursor_pos() -> (i32, i32);
pub fn monitor_rect(x: i32, y: i32) -> Bounds;
pub fn is_key_down(vk: u16) -> bool;
pub fn send_key(vk: u16, up: bool);                  // one event, no delay
pub fn clipboard_sequence() -> u32;
pub fn window_id(window: &tauri::WebviewWindow) -> Option<WindowId>;
pub fn show_no_activate(window: &tauri::WebviewWindow, click_through: bool); // show, topmost, never focused
pub fn hide_window(window: &tauri::WebviewWindow);
pub fn is_shown(window: &tauri::WebviewWindow) -> bool;
pub fn ui_scale(window: &tauri::WebviewWindow) -> f64; // Windows: window.scale_factor()
pub fn local_time() -> (i32, u32, u32, u32, u32, u32); // year, month, day, hour, minute, second
pub fn system_name() -> String;                       // "System:" line of the diagnostics
```

- Produces `keys.rs`: `pub const LBUTTON: u16 = 0x01; RBUTTON = 0x02; RETURN = 0x0D; SHIFT = 0x10; CONTROL = 0x11; MENU = 0x12; C = 0x43; V = 0x56;`
- `overlay::hide_for_capture(app) -> Vec<tauri::WebviewWindow>` and `overlay::show_after_capture(&[tauri::WebviewWindow])` replace the `isize` versions.

- [x] **Step 1: Move Win32 code into `win.rs`.** `send_key` is today's `key()` + `SendInput`. `show_no_activate` is today's unsafe block from `overlay.rs` (`WS_EX_NOACTIVATE`), plus `WS_EX_TRANSPARENT | WS_EX_LAYERED` when `click_through` (from `labels.rs`). `local_time` wraps `GetLocalTime`. `system_name` is `diagnostics::windows_version`. `item_copy.rs`, `chat_command.rs`, `overlay.rs`, `labels.rs`, `hot_corner.rs`, `log.rs`, `diagnostics.rs` and the non-hook parts of `hotkeys.rs` call only `win::` and `keys::`. The mouse/keyboard hooks in `hotkeys.rs` and their `start_mouse_hook` get `#[cfg(windows)]`; on Linux `start_mouse_hook` is an empty function for now.
- [x] **Step 2: Gate the Windows-only modules.** `ocr.rs`: the Windows parts get `#[cfg(windows)]`; `Line`, `Image`, `read_both`'s merge helpers stay shared; on Linux `capture` and `read` return `Err("Screen read isn't available on Linux yet.".into())`. `trade_session.rs`: `protect` gets `#[cfg(windows)]`; on Linux it returns `Some(data.to_vec())` until Task 7. Its DPAPI test gets `#[cfg(windows)]`.
- [x] **Step 3: Write the Linux stubs** in `linux/mod.rs`: every function above returns its "nothing" value; `ui_scale` returns `window.scale_factor().unwrap_or(1.0)`; `local_time` returns UTC from `SystemTime` for now; `system_name` returns `"Linux"`.
- [x] **Step 4: Verify**

Run: `cargo check` and `cargo check --target x86_64-pc-windows-gnu` → both pass.
Run: `cargo test` → existing Rust tests pass on Linux (settings, backup, supporter).
Run: `npm run tauri build -- --no-bundle` → a Linux binary builds.

- [x] **Step 5: Commit** `git commit -am "Platform seam: Windows code behind win.rs, Linux stubs"`

---

## Phase 2: works on the desktop

### Task 2: X11 windows, focus, cursor and monitors

**Files:**
- Create: `src-tauri/src/linux/x11.rs` (shared connection), Modify: `src-tauri/src/linux/mod.rs`, `src-tauri/src/main.rs`
- Test: `src-tauri/src/linux/mod.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: the Task 1 signatures.
- Produces: `x11::conn() -> Option<&'static (x11rb::rust_connection::RustConnection, usize)>` (connection and screen number, opened once in a `OnceLock`, `None` without a display); `pub(crate) fn pick_monitor(monitors: &[Bounds], x: i32, y: i32) -> Bounds` (the monitor containing the point, else the nearest, else zero).

- [x] **Step 1: Write the tests**

```rust
#[test]
fn pick_monitor_cases() {
    let left = Bounds { left: 0, top: 0, right: 3840, bottom: 2160 };
    let right = Bounds { left: 3840, top: 0, right: 6400, bottom: 1440 };
    assert_eq!(pick_monitor(&[left, right], 6399, 0), right);
    assert_eq!(pick_monitor(&[left, right], 3839, 100), left);
    assert_eq!(pick_monitor(&[left, right], 3840, 100), right);
    assert_eq!(pick_monitor(&[left, right], 5000, 2000), right); // below the shorter monitor: nearest
    assert_eq!(pick_monitor(&[], 10, 10), Bounds::default());
}

#[test]
#[ignore] // needs X: xvfb-run -a cargo test -- --include-ignored
fn finds_and_measures_the_game_window() {
    // Create a 800x600 window at 100,50 with WM_NAME "Path of Exile 2" and
    // WM_CLASS "steam_app_2694490\0steam_app_2694490\0", map it, set input focus, warp the pointer to 120,70.
    assert!(find_game_window().is_some());
    assert!(is_game_focused());
    assert_eq!(game_client_rect(), Some(Rect { left: 100, top: 50, width: 800, height: 600 }));
    assert_eq!(cursor_pos(), (120, 70));
}

#[test]
#[ignore]
fn nothing_found_without_the_game() {
    assert_eq!(find_game_window(), None);
    assert!(!is_game_focused());
    assert_eq!(game_client_rect(), None);
}
```

Also a plain test that runs with `DISPLAY` removed in a child process (`std::process::Command` on the test binary with `env_remove("DISPLAY")` and a filter) and asserts `find_game_window() == None` and `cursor_pos() == (0, 0)`.

- [x] **Step 2: Run them**: `xvfb-run -a cargo test linux -- --include-ignored` → FAIL (stubs).
- [x] **Step 3: Implement.** `find_game_window`: windows from the root's `_NET_CLIENT_LIST`, falling back to `QueryTree` of the root when there is no window manager (Xvfb); match WM_CLASS first, then exact `_NET_WM_NAME`/`WM_NAME`. `foreground`: root `_NET_ACTIVE_WINDOW`, falling back to `GetInputFocus`. `game_client_rect`: `GetGeometry` + `TranslateCoordinates` to the root. `window_rect`: the same, as `Bounds`. `cursor_pos`: `QueryPointer` on the root. `monitor_rect`: RandR `GetMonitors` → `pick_monitor`. `main.rs`: under `#[cfg(not(windows))]`, set `GDK_BACKEND=x11` and `WEBKIT_DISABLE_DMABUF_RENDERER=1` when unset, before `run()` (edition 2024: `unsafe { std::env::set_var(..) }`, single-threaded at that point).
- [x] **Step 4: Run them**: same command → PASS.
- [x] **Step 5: Commit** `"Linux: game window, focus, cursor and monitors over X11"`

### Task 3: Keys, the item copy and the clipboard counter

**Files:**
- Create: `src-tauri/src/linux/keys.rs`, `src-tauri/src/linux/clipboard.rs`; Modify: `src-tauri/src/linux/mod.rs`

**Interfaces:**
- Produces: `pub(crate) fn vk_to_keycode(vk: u16) -> Option<u8>` (X keycode = evdev code + 8; letters, digits, F1–F24, Shift/Ctrl/Alt with their left/right VKs 0xA0–0xA5, Enter, Escape, Tab, Space, Backspace, arrows, Insert/Delete/Home/End/PageUp/PageDown, the US OEM punctuation keys, numpad); mouse VKs 0x01/0x02/0x04 map to pointer buttons in `is_key_down` through the `QueryPointer` mask. `is_key_down` for 0x10/0x11/0x12 is true when either side is down.

- [x] **Step 1: Write the tests**

```rust
#[test]
fn vk_table_uses_physical_keys() {
    assert_eq!(vk_to_keycode(0x41), Some(38)); // A
    assert_eq!(vk_to_keycode(0x43), Some(54)); // C
    assert_eq!(vk_to_keycode(0x56), Some(55)); // V
    assert_eq!(vk_to_keycode(0x11), Some(37)); // Ctrl (left)
    assert_eq!(vk_to_keycode(0x12), Some(64)); // Alt (left)
    assert_eq!(vk_to_keycode(0x10), Some(50)); // Shift (left)
    assert_eq!(vk_to_keycode(0x0D), Some(36)); // Enter
    assert_eq!(vk_to_keycode(0x1B), Some(9));  // Escape
    assert_eq!(vk_to_keycode(0x74), Some(71)); // F5
    assert_eq!(vk_to_keycode(0xFF), None);     // unknown: the binding is ignored, no panic
}

#[test]
#[ignore]
fn send_key_reaches_the_focused_window_and_shows_as_held() {
    // Focused test window selecting KeyPress/KeyRelease.
    send_key(0x43, false);
    assert!(is_key_down(0x43));
    send_key(0x43, true);
    assert!(!is_key_down(0x43));
    // The window received KeyPress then KeyRelease with detail 54.
}

#[test]
#[ignore]
fn every_clipboard_change_moves_the_counter() {
    let before = clipboard_sequence();
    arboard::Clipboard::new().unwrap().set_text("one").unwrap();
    // wait up to 500 ms
    assert!(clipboard_sequence() > before);
    let mid = clipboard_sequence();
    arboard::Clipboard::new().unwrap().set_text("two").unwrap(); // same owner process again
    assert!(clipboard_sequence() > mid);
}
```

- [x] **Step 2: Run them**: `xvfb-run -a cargo test keys clipboard -- --include-ignored` → FAIL.
- [x] **Step 3: Implement.** `send_key`: XTest `FakeInput` (KeyPress/KeyRelease) on the root, then flush; unknown VKs do nothing and write a debug line. `is_key_down`: `QueryKeymap` bit test. `clipboard_sequence`: a thread started on first use that selects XFixes `SetSelectionOwner` events for `CLIPBOARD` on the root and bumps an `AtomicU32` per event. It uses its own connection, since it blocks on `wait_for_event`. The first call starts the thread and returns 0.
- [x] **Step 4: Run them**: → PASS. `cargo test` → item_copy and chat_command compile unchanged.
- [x] **Step 5: Commit** `"Linux: key state, XTest key presses and the clipboard change counter"`

### Task 4: Overlay and labels windows

**Files:**
- Modify: `src-tauri/src/linux/mod.rs` (window functions)

**Interfaces:**
- Consumes: Task 1 `show_no_activate`, `hide_window`, `is_shown`, `window_id` signatures.

- [x] **Step 1: Implement.** `window_id`: the Xlib window from `window.window_handle()` (`raw-window-handle` 0.6, `RawWindowHandle::Xlib`). `show_no_activate`: on the main thread through `app_handle().run_on_main_thread`, take `window.gtk_window()`, then `set_accept_focus(false)`, `set_keep_above(true)` and `show()`; when `click_through`, also `window.set_ignore_cursor_events(true)`. `hide_window`: `gtk_window().hide()` on the main thread. `is_shown`: `window.is_visible()`.
- [x] **Step 2: Verify**: `cargo clippy --all-targets` is clean. Build with `npm run tauri build -- --no-bundle`, then `timeout 10 xvfb-run -a src-tauri/target/release/lazy-poe2 2>&1 | grep -c -i 'critical\|panicked'` prints `0`. The real show/hide test is checkpoint A.
- [x] **Step 3: Commit** `"Linux: overlay and labels windows shown without taking focus"`

### Task 5: HiDPI scale

**Files:**
- Create: `src-tauri/src/linux/scale.rs`; Modify: `src-tauri/src/linux/mod.rs`, `src-tauri/src/overlay.rs` (the three `window.scale_factor()` calls become `win::ui_scale(&window)`), `src-tauri/src/lib.rs` (setup: zoom existing windows), `src-tauri/src/overlay.rs::prepare_spare` (zoom the new window)

**Interfaces:**
- Produces: `pub(crate) fn xft_dpi(resources: &str) -> Option<f64>`; `ui_scale` on Linux = `xft_dpi(root RESOURCE_MANAGER) / 96`, else 1.0, cached once.

- [x] **Step 1: Write the test**

```rust
#[test]
fn reads_xft_dpi() {
    assert_eq!(xft_dpi("Xft.antialias:\t1\nXft.dpi:\t134\n"), Some(134.0));
    assert_eq!(xft_dpi("Xft.dpi: 96"), Some(96.0));
    assert_eq!(xft_dpi("Xcursor.size: 24\n"), None);
    assert_eq!(xft_dpi("Xft.dpi:\tabc\n"), None);
}
```

- [x] **Step 2: Run**: `cargo test xft_dpi` → FAIL. **Step 3: Implement**: read the property, parse, and call `set_zoom(ui_scale)` on every webview window at setup and on each one built later. **Step 4: Run** → PASS.
- [x] **Step 5: Commit** `"Linux: webviews zoomed to the desktop scale (Xft.dpi)"`

### 🧑 USER CHECKPOINT A (on the desktop, by Nurffe)

The sandbox has no game. Nurffe runs this on the desktop and reports back:

```
cd ~/git/pi-git/LazyPoe2 && git switch linux-port && npm ci && npm run tauri dev
```

With PoE2 running (no gamescope):

1. Tray icon shows; the main window opens from it at a readable size.
2. Hover a rare item, Alt + V: the overlay appears next to the inventory, the game keeps focus (keeps moving with the mouse, sound not muted).
3. Move the cursor away: the overlay closes. Two different items in a row both show (Review Focus 2).
4. Alt + F (price check) shows prices; Escape closes it.
5. Hold Alt after Alt + V and move away: note whether it stays open (fixed in Task 6).
6. Options → Help → "Copy diagnostic info" and the debug report, pasted back.

Failures go back into the plan as fix tasks before Phase 3.

### Task 6: Real key releases (keep-open with Alt)

**Files:**
- Create: `src-tauri/src/linux/input.rs`; Modify: `src-tauri/src/hotkeys.rs` (`start_mouse_hook` on Linux starts `win::watch_real_key_releases`; `KEYBOARD_HOOK` set when it runs)

**Interfaces:**
- Produces: `pub fn watch_real_key_releases(on_release: fn(u16))` in `linux/mod.rs`: a thread with its own connection selecting XInput2 `RawKeyRelease` on the root; events whose `sourceid` is the XTest device ("Virtual core XTEST keyboard") are skipped; others map keycode → VK (reverse of `vk_to_keycode`, sides folded with `either_side`) and call `on_release`. `pub(crate) fn keycode_to_vk(code: u8) -> Option<u16>`.
- `hotkeys.rs` passes a function that clears `RELEASED_BY_COPY[vk]`, exactly what `keyboard_proc` does on Windows.

- [x] **Step 1: Write the tests**

```rust
#[test]
fn keycode_round_trip() {
    for vk in [0x41u16, 0x43, 0x56, 0x74, 0x1B] {
        assert_eq!(keycode_to_vk(vk_to_keycode(vk).unwrap()), Some(vk));
    }
    assert_eq!(keycode_to_vk(64), Some(0xA4)); // left Alt; hotkeys folds it to 0x12
}

#[test]
#[ignore]
fn xtest_releases_are_not_real_releases() {
    // Start the watcher with a callback recording VKs into a static Mutex<Vec<u16>>.
    send_key(0x12, false);
    send_key(0x12, true);
    // wait 200 ms
    assert!(recorded().is_empty());
}
```

- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [x] **Step 5: Commit** `"Linux: real key releases tracked, so keys released by the copy still count as held"`

### Task 7: Log time, system name and the trade login file

**Files:**
- Modify: `src-tauri/src/linux/mod.rs`, `src-tauri/src/trade_session.rs`

**Interfaces:**
- Produces: `local_time` from `libc::localtime_r`; `system_name()` = `PRETTY_NAME` from `/etc/os-release` + `", "` + `XDG_SESSION_TYPE` + `" session, X11 via "` + `DISPLAY`. Example: `CachyOS Linux, wayland session, X11 via :0`. `trade_session::store` on Linux writes the file with mode 0600 (`OpenOptionsExt::mode(0o600)`, and `set_permissions` when the file already exists); `protect` stays the identity on Linux.

- [x] **Step 1: Write the tests**

```rust
#[test]
#[cfg(not(windows))]
fn trade_login_file_is_private() {
    // write_private(path, b"abc") into a temp dir
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::read(&path).unwrap(), b"abc");
}

#[test]
fn local_time_is_sane() {
    let (y, mo, d, h, mi, s) = local_time();
    assert!(y >= 2026 && (1..=12).contains(&mo) && (1..=31).contains(&d) && h < 24 && mi < 60 && s < 61);
}
```

Extract `fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()>` in `trade_session.rs` (on Windows it is plain `fs::write`) so the test needs no `AppHandle`.

- [x] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [x] **Step 5: Commit** `"Linux: local log time, system name, private trade login file"`

### Task 8: Frontend texts and update checks on Linux

**Files:**
- Create: `src/platform.ts`; Modify: `src/components/WindowSettings.vue`, `src/components/TradeLoginSettings.vue`, `src/components/ShortcutSettings.vue`, `src/updates.ts`, `src/i18n.ts`
- Test: `src/platform.test.ts`

**Interfaces:**
- Produces: `export const isLinux: boolean` (from `navigator.userAgent.includes("Linux")`).

Texts shown on Linux (each needs its French entry in `src/i18n.ts`):
- "Start with Windows" → "Start at login"
- "Automatic (Windows language)" → "Automatic (system language)"
- Trade login: "LazyPoe2 keeps it on this PC in a file only your user account can read, sends it only to pathofexile.com, and never writes it in its logs or diagnostic info."
- Shortcut warning: "{key} is Windows' own …" → "{key} is the usual \"{action}\" shortcut: …" with the rest unchanged.
- `dailyUpdateCheck` returns at once on Linux. `checkForUpdate(true)` sets the message "On Linux, update with git pull and makepkg." and returns.

- [x] **Step 1: Write the test** `platform.test.ts`: with `navigator.userAgent` stubbed to a WebKitGTK Linux string, `isLinux` is true; with a Windows WebView2 string, false (`vi.stubGlobal` + `vi.resetModules()` before importing).
- [x] **Step 2: Run** `npx vitest run src/platform.test.ts` → FAIL. **Step 3: Implement.** **Step 4: Run** `npm test` (includes `i18n-coverage`) and `npx vue-tsc --noEmit` → PASS.
- [x] **Step 5: Commit** `"Linux: texts that named Windows, no update checks"`

### Task 9: Arch package

**Files:**
- Create: `packaging/arch/PKGBUILD`, `packaging/arch/lazypoe2.desktop`

- [x] **Step 1: Write the PKGBUILD.** `pkgname=lazypoe2-git`, `source=("lazypoe2::git+file://$startdir/../..")` (the committed checkout), `pkgver()` from `git describe --tags --long` or `0.3.15.r<count>.<hash>`. `depends=(webkit2gtk-4.1 gtk3 libayatana-appindicator xdotool)` (unverified list: check with `namcap`), `makedepends=(rust npm git)`. `build()`: `npm ci && npm run tauri build -- --no-bundle`. `package()`: binary to `/usr/bin/lazypoe2`, `src-tauri/icons/128x128.png` to `/usr/share/icons/hicolor/128x128/apps/lazypoe2.png`, the desktop file to `/usr/share/applications/`. Header comment: how to build (`cd packaging/arch && makepkg -si`), how to update (`git pull` then the same), how to remove (`sudo pacman -R lazypoe2-git`).
- [x] **Step 2: Verify in the sandbox**: `bash -n packaging/arch/PKGBUILD`; `desktop-file-validate packaging/arch/lazypoe2.desktop` if available.
- [x] **Step 3: Commit** `"Arch package for the Linux build"`

### 🧑 USER CHECKPOINT B (on the desktop)

```
cd ~/git/pi-git/LazyPoe2/packaging/arch && makepkg -si
```

Then start LazyPoe2 from the app menu and repeat checkpoint A, plus: hold Alt after Alt + V (stays open), the hot corner on both monitors, "Start at login" survives a re-login, F5 /hideout with chat commands on, and a trade login saved and used for "Travel to hideout".

---

## Phase 3: optional, after checkpoint B

### Task 10: Screen read (OCR)

Desktop check first. With the game showing an item, Nurffe runs `xwd -id <game window id> -out /tmp/poe.xwd && magick /tmp/poe.xwd /tmp/poe.png` and looks at the PNG. If it is black, stop and re-plan with the portal screenshot instead.

**Files:** Modify `src-tauri/src/ocr.rs` (Linux `capture` and `read`); Create `src-tauri/src/linux/ocr.rs`.

**Interfaces:** Same `capture(area: Rect) -> Result<Image, String>` (X11 `GetImage` of the root, BGRA, alpha forced to 255) and `read(image, language, scale, origin) -> Result<Vec<Line>, String>` (writes a PNG to a temp file and runs `tesseract <png> - -l eng|fra --psm 11 tsv`; TSV rows grouped by `block/par/line` into `Line` boxes divided by `scale` and offset by `origin`). New desktop dependency: `tesseract tesseract-data-eng tesseract-data-fra` (add to the PKGBUILD `optdepends`). Experimental note in Options and Help says "Tesseract" on Linux.

- [ ] Test `parses_tesseract_tsv` on a fixed TSV string with two lines → two `Line`s with the right boxes; then the existing screen-read frontend tests stay green. Commit.

### Task 11: Mouse-button shortcuts

**Files:** `src-tauri/src/linux/input.rs`, `src-tauri/src/hotkeys.rs`.

**Interfaces:** `pub fn sync_button_grabs(bindings: &[(u8 /*X button*/, u16 /*modifier mask*/)])`: `GrabButton` on the root for the active mouse bindings (re-synced in `sync_keyboard_shortcuts`' loop, so they only apply while the game is in front), the events dispatched to `run_action`. Codes: MouseLeft 1, MouseMiddle 2, MouseRight 3, MouseBack 8, MouseForward 9. `action_button_held` true between the grabbed press and release.

- [ ] Test `mouse_code_to_button` table (pure), an Xvfb test that a grabbed button 8 press calls the handler, then commit.

---

## Execution notes for the orchestrator

- Tasks run in order: each depends on the Task 1 seam, and Tasks 3–7 all edit `linux/mod.rs`. Run one implementer at a time in a single worktree.
- After each task, a fresh reviewer runs the review gate (Task 0) and checks the task against this plan and the Global Constraints. The reviewer gets the task text, the spec, and `git diff HEAD~1`.
- Stop at each user checkpoint and wait for Nurffe's report.

## Revisions (as built)

- Task 1: `show_no_activate(window, click_through, raise)` has a `raise` flag. `show_after_capture` passes `raise = false` (the old Windows behaviour); the overlay and labels pass `true`.
- Ruling: `cargo fmt` is not run on files this work didn't touch (the upstream tree is not fmt-clean). Changed files should be fmt-clean.
- The plan file lives in the repo; references to `src-tauri/src/linux/mod.rs` mean the Linux `win` module (`crate::win`).
- Task 4: added Linux-only direct deps `raw-window-handle = "0.6"` and `gtk = "0.19"` (both already in Cargo.lock via tauri). `window_id` reads `HasWindowHandle` → `RawWindowHandle::Xlib`; `show_no_activate`/`hide_window` hop to the main thread with `app.run_on_main_thread`; `set_keep_above(raise)` and `set_ignore_cursor_events(true)` only when `click_through`.
- Task 5: `ui_scale` reads the root `RESOURCE_MANAGER` property once (OnceLock); `set_zoom` is called only under `cfg(not(windows))` (Windows webviews are already scaled by the OS; labels is a configured window created at startup, so the setup loop covers it).
- Task 6: `either_side` is compiled on all platforms (`pub(crate)`); `start_mouse_hook` on Linux starts `win::watch_real_key_releases` and sets `KEYBOARD_HOOK`. `input.rs` selects XInput2 `XIEventMask::RAW_KEY_RELEASE` on deviceid 0 (all) and takes the XTEST keyboard id from `list_input_devices` names.
- Task 7: `/etc/os-release` PRETTY_NAME, `XDG_SESSION_TYPE`, `DISPLAY`; missing parts fall back to "Linux", "unknown", "no display". `write_private` on Windows is plain `fs::write`.
- Task 8: `isLinux = navigator.userAgent.includes("Linux")`; new EN strings got 5 FR entries.
- Task 9: `depends=(webkit2gtk-4.1 gtk3 libayatana-appindicator)`, `license=('GPL-3.0-only')`, no xdotool; pkgname `lazypoe2-git`.
