# WP-02 Ship composited mode: stop disabling the DMA-BUF renderer

Do this only after WP-01 passes. Use the variant that passed (A or B).

## Hypothesis
Same as WP-01. Nothing on record shows that `WEBKIT_DISABLE_DMABUF_RENDERER=1` was ever
needed on this machine:
- It came in with the port plan (`18da05e`, `885e24e`) as the usual Tauri-on-Linux
  default.
- The "accelerated compositor presents nothing" premise of 16g was really the unmapped
  web view that 16h fixed.
- While it is set, every web view goes through the renderer that has the bug.

## Exact change
1. `src-tauri/src/main.rs`, `main()`:
   ```diff
   -        for (key, value) in [
   -            ("GDK_BACKEND", "x11"),
   -            ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
   -        ] {
   +        for (key, value) in [
   +            ("GDK_BACKEND", "x11"),
   +            // only if WP-01 variant B won:
   +            // ("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1"),
   +        ] {
   ```
   Rewrite the comment above the loop. It should say that DMA-BUF must stay on, because
   switching it off (or `WEBKIT_DISABLE_COMPOSITING_MODE`) sends WebKitGTK 2.54 into its
   non-composited renderer. That renderer wipes transparent windows outside the damage
   (bugs.webkit.org 324543, unfixed in 2.54.x). Drop the false "fixed in
   repaint-kick.ts" sentence.
2. Delete `src/repaint-kick.ts` and its call sites. The README shows it is a no-op:
   - `src/views/OverlayView.vue`: the import on line 3, `const stopRepaintKick = …` on
     line 281, `stopRepaintKick()` on line 349.
   - `src/views/LabelsView.vue`: the import on line 7, lines 109 and 125.
3. Diagnostics, so the next report shows the render path. In
   `src-tauri/src/diagnostics.rs::summary`, under `#[cfg(not(windows))]`, add one line
   with `tauri::webview_version()` and the `WEBKIT_DISABLE_DMABUF_RENDERER`,
   `WEBKIT_DISABLE_COMPOSITING_MODE` and `WEBKIT_DMABUF_RENDERER_FORCE_SHM` values
   (`std::env::var`). If either `DISABLE_*` variable is set to something other than
   `"0"`, add "(non-composited: transparent windows lose pixels on WebKitGTK 2.54)". A
   session-wide variable would otherwise bring the bug back unnoticed.
4. `src-tauri/src/debug.rs`: header to `diagnostic build 2026-12-17b`.
5. `docs/superpowers/plans/2026-12-16-linux-port.md` line 15: drop the DMA-BUF claim. This
   is a doc-only edit.

## Why it addresses the mechanism
It keeps every web view (overlay, spare overlays from `prepare_spare`, labels, main) off
`NonCompositedFrameRenderer`, the only 2.54 path that clears the whole transparent target
before a partial repaint.

## Verify on the user's machine
1. Build with `npm run tauri build`.
2. Run the WP-01 protocol with **no** env overrides, problem recording on.
3. Recording header `diagnostic build 2026-12-17b`. The diagnostics line shows WebKitGTK
   2.54.x and no `DISABLE_*` variable.
4. Overlay and labels stay whole for 60 s with the dot blinking.

Run the unit tests (`npm test` and `xvfb-run cargo test --lib`) for the frontend and
Rust compile; they cannot exercise the bug.

## Cost / risk / UX
- A small diff, and no UX change.
- Risk: users on drivers where WebKit's DMA-BUF path fails (NVIDIA proprietary is the
  classic case: "Failed to create GBM buffer") get blank views. That is why
  `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` is worth defaulting to if B passed as well as A:
  it avoids GBM and costs one copy per frame, which is negligible at overlay sizes.

## Rollback
Revert the commit. Users can also start the app with
`WEBKIT_DISABLE_DMABUF_RENDERER=1` again: an env var set by the user always wins.

## Early refutation
- Holes return in the built app while WP-01 passed: something sets the variable anyway.
  Check the diagnostics line and the session env.
- Blank views reported by other machines: add FORCE_SHM (step 1) before anything else.
