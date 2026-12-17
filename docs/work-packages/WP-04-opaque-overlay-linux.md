# WP-04 Last-resort fallback for the overlay only: opaque web view background

## Hypothesis
`AcceleratedSurface::skiaClearColor()` returns a clear colour only when the web view's
background is not opaque. With an opaque web view background there is no clear at all,
so the pixels from earlier frames survive. That is why opaque windows never show the
bug, and why koma (#242) and lap (#554) "fixed" it by going opaque.

**This does not help the labels window.** It is game-sized and has to be see-through, so
it still needs WP-02 or WP-03.

## Exact change
Linux only, at run time. `tauri.conf.json` stays shared. A `tauri.linux.conf.json` would
work, but JSON-merge-patch replaces the whole `windows` array, so all three windows would
have to be duplicated.

- Tauri 2.13 has `WebviewWindow::set_background_color(Option<Color>)`. On Linux it
  reaches `webkit_web_view_set_background_color`, and WebKit re-evaluates opacity at once
  (`AcceleratedSurface::backgroundColorDidChange`).
- The window keeps its RGBA visual. That is harmless.

```rust
// src-tauri/src/overlay.rs: after prepare_spare's build() succeeds, and in setup for the
// "overlay" window from tauri.conf.json:
#[cfg(target_os = "linux")]
let _ = window.set_background_color(Some(tauri::window::Color(20, 17, 14, 255))); // #14110e, the panel colour
```

Frontend, Linux only (the `isLinux` from `platform.ts`, tested in the port plan): in
`OverlayView.vue`, set `border-radius: 0` on `.panel` and drop its translucency. The
`panelStyle` alpha of `settings.overlay.opacity` then has no effect.

Optional, to keep the opacity setting meaningful: set `_NET_WM_WINDOW_OPACITY`
(cardinal, opacity × 0xFFFFFFFF) on the overlay's X window in `linux/x11.rs`. KWin applies
it to the whole window. Unlike on Windows, the text fades with the background.

## Why it addresses the mechanism
With an opaque background the target is never cleared, so stale but correct pixels stay
outside the damage.

## Verify on the user's machine
Run the WP-01 protocol with today's env (DMA-BUF still disabled). The overlay stays whole,
with square corners and a solid background. The labels still show holes, which is
expected and confirms they need another fix.

## Cost / risk / UX
- Loses the overlay's translucency setting on Linux, or replaces it with whole-window
  opacity, and the rounded corners.
- Gives the overlay a hard rectangular edge over the game.
- Small diff, low technical risk.

## Rollback
Remove the `set_background_color` calls and the CSS gate.

## Early refutation
The overlay still shows holes with an opaque background. Then the clear is not the cause.
Stop and run WP-00's repro and WP-07.
