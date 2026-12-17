//! The Windows platform seam: every Win32 call the app makes, behind neutral functions and
//! types, so the rest of the code compiles unchanged on other platforms.
//! Read-only queries about windows and input state; nothing touches the game process.
//! On non-Windows targets `mod win` points at `linux/mod.rs`, which has these same signatures.

use tauri::WebviewWindow;
use windows::Win32::Foundation::{HWND, POINT, RECT, SYSTEMTIME};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, GWL_EXSTYLE,
    HWND_TOPMOST,
    IsWindowVisible, SetWindowLongPtrW, SetWindowPos, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::{HSTRING, w};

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

/// The game's main window, found by its title.
pub fn find_game_window() -> Option<WindowId> {
    // SAFETY: plain Win32 call with a static wide string.
    unsafe { FindWindowW(None, w!("Path of Exile 2")) }.ok().map(|h| h.0 as isize)
}

/// Handle of the window in front.
pub fn foreground() -> WindowId {
    // SAFETY: plain Win32 call.
    unsafe { GetForegroundWindow() }.0 as isize
}

/// True when `window` belongs to this process (native popups such as a <select>'s menu).
pub fn is_own_window(window: WindowId) -> bool {
    // SAFETY: plain Win32 call with an out-pointer.
    unsafe {
        let mut pid = 0u32;
        let thread = GetWindowThreadProcessId(HWND(window as _), Some(&mut pid));
        thread != 0 && pid == GetCurrentProcessId()
    }
}

/// True when the game window is in front.
pub fn is_game_focused() -> bool {
    find_game_window().is_some_and(|game| game == foreground())
}

/// The game window's client area, on screen.
pub fn game_client_rect() -> Option<Rect> {
    let hwnd = find_game_window()?;
    let mut rect = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: valid window handle and out-pointers.
    unsafe {
        GetClientRect(HWND(hwnd as _), &mut rect).ok()?;
        ClientToScreen(HWND(hwnd as _), &mut origin).ok().ok()?;
    }
    Some(Rect { left: origin.x, top: origin.y, width: rect.right - rect.left, height: rect.bottom - rect.top })
}

/// Outer rectangle of a window, on screen.
pub fn window_rect(id: WindowId) -> Bounds {
    let mut rect = RECT::default();
    // SAFETY: window handle and out-pointer; an invalid handle just leaves the rect empty.
    let _ = unsafe { GetWindowRect(HWND(id as _), &mut rect) };
    Bounds { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
}

/// Where the mouse pointer is, in physical pixels.
pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: valid out-pointer.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Bounds of the screen the point is on.
pub fn monitor_rect(x: i32, y: i32) -> Bounds {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: plain Win32 calls; the struct size is set as required.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    Bounds { left: info.rcMonitor.left, top: info.rcMonitor.top, right: info.rcMonitor.right, bottom: info.rcMonitor.bottom }
}

/// True while a key or mouse button (Windows virtual-key code) is held down.
pub fn is_key_down(vk: u16) -> bool {
    // SAFETY: plain Win32 call.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// One keyboard event (key down, or `up` for key up), sent with no delay around it.
pub fn send_key(vk: u16, up: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: a fully initialised keyboard event.
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

/// The clipboard's sequence number: goes up whenever anything is copied, so checking it
/// doesn't read the clipboard (GGG's rule allows reading only after it moved).
pub fn clipboard_sequence() -> u32 {
    // SAFETY: plain Windows call, no arguments.
    unsafe { GetClipboardSequenceNumber() }
}

/// Gives the keyboard focus to the game window before keys are synthesized. On Windows the game
/// already holds the real focus whenever `is_game_focused` says so, so there is nothing to move;
/// the Linux seam uses this because X focus can lag behind the compositor's.
pub fn focus_game_window() -> Result<(), String> {
    Ok(())
}

/// A Tauri window's native handle, if it has one yet.
pub fn window_id(window: &WebviewWindow) -> Option<WindowId> {
    window.hwnd().ok().map(|h| h.0 as isize)
}

/// Shows a window over everything without ever taking the focus (the game keeps it):
/// `WS_EX_NOACTIVATE` also keeps clicks on the window from activating it. With `click_through`
/// the mouse goes through the window too (the price labels).
/// Shows without activating (WS_EX_NOACTIVATE: clicks don't activate either, so the game stays in
/// front and its "mute in background" option doesn't cut the sound). `raise` puts it topmost.
pub fn show_no_activate(window: &WebviewWindow, click_through: bool, raise: bool) {
    let Some(id) = window_id(window) else { return };
    // SAFETY: a live window handle of this app.
    unsafe {
        let hwnd = HWND(id as _);
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut wanted = WS_EX_NOACTIVATE.0 as isize;
        if click_through {
            wanted |= (WS_EX_TRANSPARENT | WS_EX_LAYERED).0 as isize;
        }
        if style & wanted != wanted {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | wanted);
        }
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if raise {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// Hides a window (through Win32, like it was shown: Tauri's own hide would be a no-op).
pub fn hide_window(window: &WebviewWindow) {
    let Some(id) = window_id(window) else { return };
    // SAFETY: a live window handle of this app.
    let _ = unsafe { ShowWindow(HWND(id as _), SW_HIDE) };
}

/// Whether a window is shown on screen.
pub fn is_shown(window: &WebviewWindow) -> bool {
    // SAFETY: a live window handle of this app; an invalid one just reads false.
    window_id(window).is_some_and(|id| unsafe { IsWindowVisible(HWND(id as _)).as_bool() })
}

/// The display scale of a window's monitor (physical pixels per logical pixel).
pub fn ui_scale(window: &WebviewWindow) -> f64 {
    window.scale_factor().unwrap_or(1.0)
}

/// The local date and time: year, month, day, hour, minute, second (for the log).
pub fn local_time() -> (i32, u32, u32, u32, u32, u32) {
    // SAFETY: plain Win32 call, no arguments.
    let t: SYSTEMTIME = unsafe { GetLocalTime() };
    (t.wYear as i32, t.wMonth as u32, t.wDay as u32, t.wHour as u32, t.wMinute as u32, t.wSecond as u32)
}

/// The "System:" line of the diagnostic report.
pub fn system_name() -> String {
    let product = registry_string("ProductName").unwrap_or_else(|| "Windows".into());
    let display = registry_string("DisplayVersion").unwrap_or_default();
    let build = registry_string("CurrentBuildNumber").unwrap_or_default();
    // Windows 11 still reports "Windows 10" as its product name; the build number tells them apart.
    let product = if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        product.replace("Windows 10", "Windows 11")
    } else {
        product
    };
    format!("{product} {display} (build {build})")
}

/// A string value under HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion.
fn registry_string(name: &str) -> Option<String> {
    let mut buffer = [0u16; 128];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the buffer and its size in bytes are passed together.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result.is_err() {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..len]))
}