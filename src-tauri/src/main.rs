// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(not(windows))]
    {
        // GTK must render through X11 (not Wayland) so the overlay shares the game's display,
        // and WebKitGTK's accelerated compositing corrupts the overlay over a fullscreen game:
        // regions stop repainting and vanish until hovered again (recording 2026-12-17). The
        // build-16g test of these flags was void -- back then the webview never mapped at all.
        // Set only when the user has not chosen otherwise. Edition 2024 makes `set_var` unsafe;
        // this runs before any thread starts, so it is sound here.
        for (key, value) in [
            ("GDK_BACKEND", "x11"),
            ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
            ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
        ] {
            if std::env::var_os(key).is_none() {
                // SAFETY: single-threaded at startup, per the comment above.
                unsafe { std::env::set_var(key, value) };
            }
        }
    }
    lazy_poe2_lib::run()
}
