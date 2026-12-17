//! Overlay window behaviour, modelled on Exiled Exchange 2:
//! - shown over the game without taking keyboard focus;
//! - placed on the same side of the game window as the cursor, next to the game's side panel;
//! - hidden on a click outside it, when the cursor moves away from where the hotkey was
//!   pressed (unless the keep-open key is held or the cursor is over the overlay), with the
//!   close shortcut, or when the game loses focus.
//!
//! One overlay window is "current": it shows the checks. When it is pinned and the user wants
//! pinned overlays kept (Options → Overlay), the next check goes to another overlay window,
//! prepared hidden as soon as the overlay was pinned, which becomes the current one; the pinned
//! window stays on screen, on its own, until its close button (or unpin) closes it.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::sleep;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::keys::{LBUTTON, RBUTTON};
use crate::settings;
use crate::win::{self, Rect, cursor_pos, foreground, is_key_down};

pub const OVERLAY_LABEL: &str = "overlay";
/// Cursor distance, in logical pixels, that hides the overlay (EE2: 2.5rem).
const CLOSE_DISTANCE: f64 = 40.0;
const WATCH_INTERVAL: Duration = Duration::from_millis(16);

/// Where the hotkey was pressed, captured before showing the overlay.
#[derive(Clone, Copy)]
pub struct Anchor {
    pub cursor: (i32, i32),
    pub game: Rect,
    /// Opened with the "stays open" mod check: moving the mouse away doesn't close it.
    pub sticky: bool,
    /// Opened with a price check shortcut (the panel when sticky, the trade site otherwise).
    pub trade: bool,
}

pub struct OverlayState {
    /// The overlay window that shows the checks.
    current: Mutex<String>,
    /// A hidden overlay window prepared for the next check, while the current one is pinned.
    spare: Mutex<Option<String>>,
    /// Overlay windows whose page is loaded (listening for checks).
    ready: Mutex<HashSet<String>>,
    next_id: AtomicU64,
    anchor: Mutex<Option<Anchor>>,
    /// Bumped on each show/hide; stops stale cursor watchers.
    generation: AtomicU64,
    /// Pinned by the user: stays open until closed with its close button.
    pinned: AtomicBool,
    visible: AtomicBool,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            current: Mutex::new(OVERLAY_LABEL.into()),
            spare: Mutex::new(None),
            ready: Mutex::new(HashSet::new()),
            next_id: AtomicU64::new(1),
            anchor: Mutex::new(None),
            generation: AtomicU64::new(0),
            pinned: AtomicBool::new(false),
            visible: AtomicBool::new(false),
        }
    }
}

pub fn current_label(app: &AppHandle) -> String {
    app.state::<OverlayState>().current.lock().unwrap().clone()
}

fn is_current(app: &AppHandle, window: &WebviewWindow) -> bool {
    window.label() == current_label(app)
}

/// Every overlay window: the current one and the pinned ones left on screen.
fn overlay_windows(app: &AppHandle) -> Vec<WebviewWindow> {
    app.webview_windows().into_iter().filter(|(label, _)| label.starts_with(OVERLAY_LABEL)).map(|(_, w)| w).collect()
}

/// The overlay window a new item goes to. The current one, unless it is pinned and the user
/// keeps pinned overlays: then the prepared window takes over and the pinned one is left as is.
pub fn target_for_new_item(app: &AppHandle) -> String {
    let state = app.state::<OverlayState>();
    let keep = settings::current(app).overlay.pinned_stays;
    if keep && state.pinned.load(Ordering::SeqCst) && state.visible.load(Ordering::SeqCst) {
        let spare = state.spare.lock().unwrap().clone();
        match spare {
            Some(spare) if state.ready.lock().unwrap().contains(&spare) => {
                let mut current = state.current.lock().unwrap();
                crate::debug::line(format!("[overlay] {} stays pinned; new checks go to {spare}", *current));
                *current = spare;
                *state.spare.lock().unwrap() = None;
                // The pinned window lives on by itself: no watcher, no longer "the overlay".
                state.generation.fetch_add(1, Ordering::SeqCst);
                state.pinned.store(false, Ordering::SeqCst);
                state.visible.store(false, Ordering::SeqCst);
            }
            _ => crate::debug::line("[overlay] pinned, but no other overlay window is ready yet: the pinned one is reused"),
        }
    }
    current_label(app)
}

/// Prepares a hidden overlay window for the next check (when the current one gets pinned).
fn prepare_spare(app: &AppHandle) {
    let state = app.state::<OverlayState>();
    if state.spare.lock().unwrap().is_some() {
        return;
    }
    let label = format!("{OVERLAY_LABEL}-{}", state.next_id.fetch_add(1, Ordering::SeqCst));
    *state.spare.lock().unwrap() = Some(label.clone());
    let app = app.clone();
    // Not on the command's thread: building a window there can deadlock on Windows.
    std::thread::spawn(move || {
        let built = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html?view=overlay".into()))
            .title("LazyPoe2 Overlay")
            .inner_size(460.0, 600.0)
            .min_inner_size(280.0, 120.0)
            .visible(false)
            .transparent(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .resizable(true)
            .shadow(false)
            .build();
        match built {
            Ok(window) => {
                crate::debug::line(format!("[overlay] {} prepared for the next check", window.label()));
                // X11 reports no scale factor: zoom to the desktop DPI like the startup
                // windows. Only off Windows, whose webviews the OS already scales.
                #[cfg(not(windows))]
                let _ = window.set_zoom(win::ui_scale(&window));
            }
            Err(e) => {
                crate::debug::line(format!("[overlay] could not prepare another overlay window: {e}"));
                *app.state::<OverlayState>().spare.lock().unwrap() = None;
            }
        }
    });
}

/// An overlay window's page is loaded and listening for checks.
#[tauri::command]
pub fn overlay_ready(app: AppHandle, window: WebviewWindow) {
    app.state::<OverlayState>().ready.lock().unwrap().insert(window.label().to_string());
}

/// Closes a pinned overlay left on screen (not the current one).
fn close_left_behind(app: &AppHandle, window: &WebviewWindow) {
    crate::debug::line(format!("[overlay] {} closed", window.label()));
    app.state::<OverlayState>().ready.lock().unwrap().remove(window.label());
    let _ = window.close();
}

pub fn is_visible(app: &AppHandle) -> bool {
    app.state::<OverlayState>().visible.load(Ordering::SeqCst)
}

/// True when an overlay window itself is in front (the user clicked into it).
pub fn is_focused(app: &AppHandle) -> bool {
    let fg = foreground();
    overlay_windows(app).iter().filter_map(win::window_id).any(|id| id == fg)
}

pub fn set_anchor(app: &AppHandle, anchor: Anchor) {
    *app.state::<OverlayState>().anchor.lock().unwrap() = Some(anchor);
}

fn overlay_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window(&current_label(app)).ok_or_else(|| "overlay window missing".into())
}

/**
 * Hides the overlays on screen for a screen capture (so their own text isn't read), without
 * changing their state: `show_after_capture` puts them back. Returns the ones hidden.
 */
pub fn hide_for_capture(app: &AppHandle) -> Vec<WebviewWindow> {
    let mut hidden = Vec::new();
    for (label, window) in app.webview_windows() {
        if !label.starts_with("overlay") && label != crate::labels::LABELS {
            continue;
        }
        if win::is_shown(&window) {
            win::hide_window(&window);
            hidden.push(window);
        }
    }
    hidden
}

pub fn show_after_capture(hidden: &[WebviewWindow]) {
    for window in hidden {
        // Shown again without taking the focus, exactly as before the capture.
        win::show_no_activate(window, false, false);
    }
}

fn mouse_button_down() -> bool {
    is_key_down(LBUTTON) || is_key_down(RBUTTON)
}

/// Height, in logical pixels, available to the overlay (the game window's height).
#[tauri::command]
pub fn overlay_max_height(app: AppHandle) -> Result<f64, String> {
    let window = overlay_window(&app)?;
    let anchor = app.state::<OverlayState>().anchor.lock().unwrap().ok_or("no anchor")?;
    let scale = win::ui_scale(&window);
    Ok(anchor.game.height as f64 / scale)
}

/// Positions and shows the overlay, sized to its content (logical pixels).
#[tauri::command]
pub fn show_overlay(app: AppHandle, window: WebviewWindow, content_width: f64, content_height: f64) -> Result<(), String> {
    if !is_current(&app, &window) {
        return Ok(()); // A pinned overlay left on screen: it stays where the user put it.
    }
    let state = app.state::<OverlayState>();
    let anchor = state.anchor.lock().unwrap().ok_or("no anchor")?;
    let scale = win::ui_scale(&window);
    let game = anchor.game;

    // The game's side panels (inventory/stash) are 370/600 of the game height wide.
    let panel = game.height * 370 / 600;
    let width = ((content_width * scale).round() as i32).min(game.width).max(1);
    let height = ((content_height * scale).ceil() as i32).min(game.height).max(1);
    let (x, y) = match settings::current(&app).overlay.position {
        // Where the user last put it, kept inside the game window.
        Some(p) => (
            (game.left + p.x).clamp(game.left, (game.left + game.width - width).max(game.left)),
            (game.top + p.y).clamp(game.top, (game.top + game.height - height).max(game.top)),
        ),
        // Default: same side as the cursor, next to the game's side panel.
        None if anchor.cursor.0 - game.left > game.width / 2 => (game.left + game.width - panel - width, game.top),
        None => (game.left + panel, game.top),
    };
    let (x, y) = beside_pinned(&app, &window, (x, y), width, height, game);

    crate::debug::line(format!(
        "[overlay] shown{}: {width}x{height} at {x},{y} (content {content_width:.0}x{content_height:.0}, display scale {scale}, position {})",
        if state.pinned.load(Ordering::SeqCst) { " (pinned, kept as is)" } else { "" },
        if settings::current(&app).overlay.position.is_some() { "saved by the user" } else { "default" }
    ));
    // A pinned overlay keeps the position and size the user gave it.
    if !state.pinned.load(Ordering::SeqCst) {
        window.set_size(PhysicalSize::new(width, height)).map_err(|e| e.to_string())?;
        window.set_position(PhysicalPosition::new(x, y)).map_err(|e| e.to_string())?;
    }
    // Shown and raised without taking the focus: the game keeps it.
    win::show_no_activate(&window, false, true);

    state.visible.store(true, Ordering::SeqCst);
    let generation = state.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || watch_cursor(app, generation, anchor, scale));
    Ok(())
}

/// The overlays left pinned on screen: the new one goes beside them rather than over them
/// (right of the one it would cover, or left of it when there's no room), inside the game.
fn beside_pinned(app: &AppHandle, window: &WebviewWindow, at: (i32, i32), width: i32, height: i32, game: Rect) -> (i32, i32) {
    let others: Vec<win::Bounds> = overlay_windows(app)
        .iter()
        .filter(|w| w.label() != window.label() && w.is_visible().unwrap_or(false))
        .filter_map(win::window_id)
        .map(win::window_rect)
        .collect();
    let overlaps = |x: i32, y: i32, r: &win::Bounds| x < r.right && x + width > r.left && y < r.bottom && y + height > r.top;
    let (mut x, y) = at;
    for _ in 0..others.len() {
        let Some(hit) = others.iter().find(|r| overlaps(x, y, r)) else { break };
        x = if hit.right + width <= game.left + game.width { hit.right } else { (hit.left - width).max(game.left) };
    }
    (x, y)
}

/// Saves the overlay's current position (relative to the game window) for next time.
#[tauri::command]
pub fn remember_overlay_position(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if !is_current(&app, &window) {
        return Ok(()); // A pinned overlay left on screen: its place is its own.
    }
    let game = win::game_client_rect().ok_or("game window not found")?;
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let mut current = settings::current(&app);
    current.overlay.position = Some(settings::Offset { x: pos.x - game.left, y: pos.y - game.top });
    settings::persist(&app, current)
}

/// Pinned overlay whose content changed (a currency ticked…): its height follows the content
/// (logical pixels), as far as the bottom of the game window. Position and width are kept.
#[tauri::command]
pub fn fit_overlay_height(window: WebviewWindow, content_height: f64) -> Result<(), String> {
    let scale = win::ui_scale(&window);
    let pos = window.outer_position().map_err(|e| e.to_string())?;
    let size = window.outer_size().map_err(|e| e.to_string())?;
    let room = win::game_client_rect().map_or(i32::MAX, |game| game.top + game.height - pos.y).max(1);
    let height = ((content_height * scale).ceil() as i32).clamp(1, room) as u32;
    if height != size.height {
        window.set_size(PhysicalSize::new(size.width, height)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_overlay_pinned(app: AppHandle, window: WebviewWindow, pinned: bool) {
    if !is_current(&app, &window) {
        // A pinned overlay left on screen has nothing to come back to: unpinned, it goes.
        if !pinned {
            close_left_behind(&app, &window);
        }
        return;
    }
    app.state::<OverlayState>().pinned.store(pinned, Ordering::SeqCst);
    if pinned && settings::current(&app).overlay.pinned_stays {
        prepare_spare(&app);
    }
}

#[tauri::command]
pub fn hide_overlay(app: AppHandle, window: WebviewWindow) {
    if is_current(&app, &window) {
        hide(&app);
    } else {
        close_left_behind(&app, &window);
    }
}

pub fn hide(app: &AppHandle) {
    if is_visible(app) {
        crate::debug::line("[overlay] hidden");
    }
    let state = app.state::<OverlayState>();
    state.generation.fetch_add(1, Ordering::SeqCst);
    state.pinned.store(false, Ordering::SeqCst);
    state.visible.store(false, Ordering::SeqCst);
    let label = current_label(app);
    let _ = app.emit("overlay-hidden", &label);
    let Some(window) = app.get_webview_window(&label) else { return };
    // We show these windows through the platform seam (never taking the focus), so Tauri
    // doesn't know they are visible and its hide() would be a no-op: hide them the same way.
    win::hide_window(&window);
}

fn watch_cursor(app: AppHandle, generation: u64, anchor: Anchor, scale: f64) {
    let Some(window) = app.get_webview_window(&current_label(&app)) else { return };
    let overlay = win::window_id(&window).unwrap_or_default();
    let game = win::find_game_window().unwrap_or_default();
    // The app's own main window never counts as "interacting with the overlay": Alt-Tabbing
    // to it must close the overlay like any other foreign window.
    let main = app.get_webview_window("main").and_then(|w| win::window_id(&w)).unwrap_or_default();
    let threshold = CLOSE_DISTANCE * scale;
    let current = settings::current(&app);
    // Main and alternate keys alike.
    let sets = [&current.shortcuts, &current.alt_shortcuts];
    let keep_open: Vec<u16> =
        sets.iter().filter(|s| s.keep_open.is_set()).map(|s| s.keep_open.vk as u16).collect();
    // Holding the shortcut that opened the overlay keeps it open too (a mouse button bound to
    // a key, for instance): a mouse button is swallowed by the hook, so the hook tracks it.
    let openers: Vec<&crate::settings::Binding> = sets
        .iter()
        .map(|shortcuts| {
            if anchor.trade {
                if anchor.sticky { &shortcuts.trade_search } else { &shortcuts.trade_site }
            } else if anchor.sticky {
                &shortcuts.mod_check_sticky
            } else {
                &shortcuts.mod_check
            }
        })
        .filter(|b| b.is_set())
        .collect();
    let opener_held = || {
        openers.iter().any(|b| if b.is_mouse() { crate::hotkeys::action_button_held() } else { crate::hotkeys::key_held(b.vk as u16) })
    };
    let state = app.state::<OverlayState>();
    let is_current = || state.generation.load(Ordering::SeqCst) == generation;
    // Ignore a button already down when the overlay appears.
    let mut was_down = mouse_button_down();
    let mut origin = anchor.cursor;
    // A drag that began on the overlay (moving or resizing it) keeps it open until released,
    // even when the cursor goes past its edges.
    let mut drag_from_inside = false;
    // The overlay's place and size: when the app refits it (a currency picked, a list shorter),
    // the cursor may end up outside it without having moved.
    let mut last_rect = win::window_rect(overlay);
    let reason;

    loop {
        sleep(WATCH_INTERVAL);
        if !is_current() {
            return;
        }
        if state.pinned.load(Ordering::SeqCst) {
            // Pinned: only the close button hides it. Once unpinned, measure
            // the "moved away" distance from where the cursor is then.
            origin = cursor_pos();
            was_down = mouse_button_down();
            continue;
        }
        let fg = foreground();
        // A native popup (a <select>'s option menu) is our own window taking focus: stay open.
        let own_popup = fg != game && fg != overlay && fg != main && win::is_own_window(fg);
        if fg != game && fg != overlay && !own_popup {
            reason = "focus left the game"; // Alt-Tab or another window took focus.
            break;
        }
        let (cx, cy) = cursor_pos();
        let rect = win::window_rect(overlay); // Live: the user may have moved or resized it.
        let inside = cx >= rect.left && cx < rect.right && cy >= rect.top && cy < rect.bottom;
        if (rect.left, rect.top, rect.right, rect.bottom) != (last_rect.left, last_rect.top, last_rect.right, last_rect.bottom) {
            // Refitted under the cursor: "moved away" counts from here, not from the hotkey.
            last_rect = rect;
            origin = (cx, cy);
        }
        let down = mouse_button_down();
        let clicked = down && !was_down;
        was_down = down;
        if clicked && !inside && !own_popup {
            // Not while one of our popups is up: its option list may hang below the panel.
            reason = "click outside";
            break;
        }
        if clicked {
            drag_from_inside = true;
        }
        if !down {
            drag_from_inside = false;
        }
        if drag_from_inside {
            // Moved away from the item meanwhile: measure the distance from where the drag ended.
            origin = (cx, cy);
            continue;
        }
        // Released by the copy (Alt, the shortcut's key) but still held: counted as held.
        let held = keep_open.iter().any(|&k| crate::hotkeys::key_held(k)) || opener_held() || crate::mod_check_repeating();
        if fg == overlay || own_popup || inside || anchor.sticky || held {
            continue; // Interacting with the overlay, opened to stay, or a keep-open key held.
        }
        let distance = (((cx - origin.0).pow(2) + (cy - origin.1).pow(2)) as f64).sqrt();
        if distance > threshold {
            reason = "cursor moved away";
            break;
        }
    }
    // Development only (cfg! rather than #[cfg], so release builds don't warn about `reason`).
    if cfg!(debug_assertions) {
        eprintln!("[overlay] hidden: {reason}");
    }
    crate::debug::line(format!("[overlay] closing: {reason}"));
    if is_current() {
        hide(&app);
    }
}
