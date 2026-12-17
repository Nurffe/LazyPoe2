// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(not(windows))]
    {
        // GTK must render through X11 (not Wayland) so the overlay shares the game's display,
        // and WebKit must keep accelerated compositing ON: its non-composited renderer wipes a
        // transparent web view outside the damaged rects each frame (WebKit bug #324543, still
        // broken across 2.54.x). Disabling DMABUF alone made GBM allocation fail under XWayland
        // ("Failed to create GBM buffer"), so buffers go through shared memory instead. Verified
        // on CachyOS/KDE 2026-12-17. Set only when the user has not chosen otherwise. Edition
        // 2024 makes `set_var` unsafe; this runs before any thread starts, so it is sound here.
        for (key, value) in [
            ("GDK_BACKEND", "x11"),
            ("WEBKIT_DISABLE_DMABUF_RENDERER", "0"),
            ("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1"),
        ] {
            if std::env::var_os(key).is_none() {
                // SAFETY: single-threaded at startup, per the comment above.
                unsafe { std::env::set_var(key, value) };
            }
        }
    }
    lazy_poe2_lib::run()
}
