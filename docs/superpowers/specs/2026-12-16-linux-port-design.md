# LazyPoe2 on Linux (KDE Plasma, Steam/Proton): design

## Why

Nurffe plays Path of Exile 2 on CachyOS (KDE Plasma 6 on Wayland, NVIDIA) through Steam and Proton,
and wants LazyPoe2 there. The fork (`Nurffe/LazyPoe2`) should stay easy to rebase on upstream
(`andyanthoine/LazyPoe2`, which releases often), so the Windows build keeps working and Windows code
moves as little as possible.

## Facts measured on the desktop (2026-12-16)

- With no launch options, Proton 11.0-3 runs the game as an X11 window under XWayland:
  `0x5e00001 "Path of Exile 2": ("steam_app_2694490" "steam_app_2694490")`.
- Gamescope hides the game from other X11 clients. It must not be in the launch options.
- The XWayland root is 6400x2160 (3840 + 2560): X11 coordinates are physical pixels, the same
  model the Windows code uses.
- The game was windowed at 3840x2136+0+24 under the Plasma panel. A KWin window rule (class
  `steam_app_2694490`, Fullscreen: Force Yes) or the game's Windowed Fullscreen mode fixes it. It
  doesn't affect LazyPoe2, which reads the game's real area.

## Approaches

1. **X11 through XWayland (chosen).** LazyPoe2 forces `GDK_BACKEND=x11`, so the game and the
   overlay share one X server. Every Win32 call has a direct X11 counterpart: EWMH for windows and
   focus, `QueryPointer`, XTest for Ctrl+C, XFixes for the clipboard change counter, `QueryKeymap`
   for key state, XInput2 raw events for real key releases, RandR for monitors. The game needs no
   changes beyond "no gamescope".
2. Native Wayland, KDE-specific (layer-shell overlays, KWin scripts over D-Bus, `/dev/uinput`,
   portal screenshots). Rejected: several times the work, needs the `input` group, and window
   placement next to the cursor is fragile. Only worth it if the game ever has to run as a Wayland
   window (HDR).
3. A separate Linux app reusing only the Vue frontend. Rejected: it forks the whole backend and
   breaks rebasing.

## Design

- **One platform seam.** `src-tauri/src/win.rs` stays the Windows backend. On Linux, `mod win` points
  at `src-tauri/src/linux/mod.rs` (`#[cfg_attr(not(windows), path = "linux/mod.rs")]`), which exports
  the same functions with the same neutral types. Callers keep calling `win::...`. Win32 calls that
  are scattered today (`item_copy.rs`, `chat_command.rs`, `overlay.rs`, `labels.rs`, `log.rs`,
  `diagnostics.rs`) move into `win.rs` unchanged, behind neutral functions.
- **Keys stay Windows virtual-key codes** (`u16`). The settings file and backups don't change and stay
  portable. Linux maps a VK to a physical evdev key code (X keycode = evdev + 8), so a Finnish layout
  works like a US one.
- **Overlay windows on Linux** go through GTK on the main thread: no focus on show, keep-above, and
  `set_ignore_cursor_events` for the click-through labels window.
- **HiDPI.** At 1.4 scale, X11 apps get scale 1 and must scale themselves. Linux reads `Xft.dpi` and
  zooms every webview by `dpi / 96`. The overlay's physical size uses that factor where Windows uses
  `scale_factor()`.
- **Trade login (POESESSID) on Linux** is a file readable only by the user (mode 0600). DPAPI on
  Windows protects against other users and is readable by any process of the same user. The 0600
  file gives the same protection without a keyring dependency. The Options text says so truthfully.
- **Packaging:** an Arch `PKGBUILD` that builds the committed checkout with `makepkg -si`. No AppImage,
  no in-app updater on Linux (update checks are skipped; you update with `git pull` and `makepkg`).

## Goals

- Mod check, price check, trade site, map check, item check, keep-open/close behaviour, hot corner,
  tray, autostart and chat commands work on the desktop with the game under Proton.
- The Windows build compiles and behaves the same.

## Non-goals (for now)

- Native Wayland game windows (HDR via Proton's Wayland driver), gamescope.
- Screen read (OCR) and mouse-button shortcuts: later, optional tasks with their own desktop checks.
- Other distros, AppImage, the in-app updater on Linux, macOS.

## Anti-goals

- Breaking GGG's rules: still one Ctrl+C per key press, the clipboard read once, no game memory.
- A settings format that differs between Windows and Linux.
- Needing root, the `input` group or `/dev/uinput`.

## Left to the builder

The exact X11 calls inside each Linux function, the XWayland quirks found while testing, and the
French translations of the few changed texts.
