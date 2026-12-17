# WP-99 Directions weighed and dropped

| Direction | Why dropped |
|---|---|
| GTK-side forced damage: `queue_draw` / `queue_draw_area` on the toplevel or web view at ~10 Hz | The holes are already in the web process's SHM buffer: the alpha 0 comes from `NonCompositedFrameRenderer`'s full clear. The UI process already queues a draw of the whole widget on every frame (`AcceleratedBackingStore` → `m_fenceMonitor` → `gtk_widget_queue_draw`) and paints the committed buffer over the clip. Redrawing a buffer full of holes changes nothing. |
| koma PR #244 trick: a `connect_draw` handler that widens the cairo clip | Same reason: it changes what GTK copies, not what WebKit rendered. Their analysis put the cause in the UI-side clip, but the 2.54.5 source puts it in the buffer contents. |
| XDamage / `DamageDestroy`, `_GTK_FRAME_EXTENTS`, `KWIN_DRM_NO_DIRECT_SCANOUT`, `LIBGL_ALWAYS_SOFTWARE` | They act on XWayland, KWin and GL layers that only display the already-holed buffer. The last two were tested and failed, as this predicts. |
| `WEBKIT_DISABLE_COMPOSITING_MODE` (either value) while `WEBKIT_DISABLE_DMABUF_RENDERER=1` | With DMA-BUF disabled, `HardwareAccelerationManager` forces compositing off anyway. The variable is read only in the `else` branch. Tested twice; no effect, as predicted. |
| `WEBKIT_USE_SKIA_FOR_COMPOSITION=0` (Rayburst's suggestion) | Applies only to composited mode, and then swaps in the TextureMapper path. Irrelevant to today's non-composited bug. Worth a try only if WP-01's composited mode misbehaves and WP-05 fails. |
| bugs.webkit.org 329871 workarounds (near-zero window alpha, `GDK_BACKEND=x11`) | Different bug: a GTK 4 window on native Wayland that never maps. We already run X11 and GTK 3. |
| Toggling transparency at run time from `tauri.conf.json` / `.transparent()` | A GTK window's visual cannot change after it is realized, and Tauri 2.13 has no API for it. The working lever is the web view background colour, which WP-04 uses. |
| Render the overlay natively (GTK drawing, a helper process, a portal) | Rewrites both UIs, the Vue panel and the labels, for a bug with a one-variable fix (WP-02) and an upstream fix already in main and 2.55.1. Not proportionate. |
| Ship a bundled older WebKitGTK | Packaging a browser engine outside the distro takes on its security updates. WP-07 covers the local experiment instead. |
