# Vanishing overlay content on Linux: work packages

Written 2026-12-17 against HEAD `1ecea8e` (build 2026-12-17a). Nothing in `src/` or
`src-tauri/` was changed to write these.

**STATUS 2026-12-17:** WP-01 variant A failed with "Failed to create GBM buffer"; variant B
(`WEBKIT_DISABLE_DMABUF_RENDERER=0 WEBKIT_DMABUF_RENDERER_FORCE_SHM=1`) fixed the bug on the
user's machine. WP-02 shipped as build 2026-12-17b: new env defaults in `main.rs`, repaint-kick
deleted, WebKit flags logged into every recording header. WP-03..WP-07 are no longer needed unless
the fix regresses.

## Verdict

The idea behind the old theory holds: WebKitGTK 2.54 repaints only the damaged part of a
frame, and in a transparent view the rest is left at alpha 0. The details were wrong in
ways that matter, and the repaint kick that failed never tested the idea.

1. **Wrong bug.** bugs.webkit.org #329871 is a different bug: a GTK 4 window on native
   Wayland never maps when no monitor covers (0,0). `GDK_BACKEND=x11` avoids it. The
   `rgba(0,0,0,0.004)` data point in that report is about getting GTK to attach a buffer at
   all. The bug that matches our symptom is **#324543**: "[Damage][Skia] Non-composited
   rendering wipes everything outside the damage when the web view background is not
   opaque".
2. **We switch on the broken path ourselves.** `main.rs` sets
   `WEBKIT_DISABLE_DMABUF_RENDERER=1`. In 2.54 that empties
   `AcceleratedBackingStore::rendererBufferTransportMode()`, so
   `HardwareAccelerationManager` turns accelerated compositing off. Every web view then
   renders through `NonCompositedFrameRenderer`, on the CPU, into a swap chain of
   shared-memory (SHM) buffers.
3. **The bug is in that renderer, in every 2.54 release.**
   `NonCompositedFrameRenderer::updateRendering()` (2.54.0 through 2.54.5, and the
   `webkitglib/2.54` branch head) calls `m_surface->clear({ })`. On a transparent page that
   runs `canvas->clear(SK_ColorTRANSPARENT)` over the whole buffer, and then only the
   damage rects are repainted. On the CPU path the damage is always used, so the
   `UseDamagingInformationForCompositing` feature does not apply here.
   - Main fixed it in 324966@main (2026-10-28). The fix is in 2.55.1.
   - The 2.54 cherry-pick (`5ba8d8f48f94`, shipped in 2.54.4) is incomplete. It added a
     clear per damage rect but kept the full clear at the top, because the prerequisite
     321596@main was not backported. So no stable release fixes it.
4. **Every env-flag test was bound to fail:**
   - `WEBKIT_DISABLE_COMPOSITING_MODE`: compositing was already off.
   - `LIBGL_ALWAYS_SOFTWARE`, `KWIN_DRM_NO_DIRECT_SCANOUT`: they act on the wrong layer.
     The holes are already in the web process's SHM buffer before GTK, XWayland or KWin
     touch it.
   - The UI process queues a draw of the whole widget on every frame
     (`AcceleratedBackingStore`'s `m_fenceMonitor` calls `gtk_widget_queue_draw`), so a
     GTK-side invalidate cannot help either.
5. **The repaint kick was a no-op.**
   - WebKit stores legacy `rgba()` colours as 8-bit (`CSSParserFastPaths::parseRGBAlphaValue`
     calls `convertFloatAlphaTo<uint8_t>`, which is `lround(a*255)`). Both 0.004 and 0.005
     round to alpha 1/255, so after the first tick the style never changes and nothing is
     damaged.
   - In the labels window the inline style also loses to
     `html.labels { background: transparent !important }`.
   - So the failed 17a build does **not** refute the damage theory.
6. **Why the recordings were so bad.** While problem recording is on, the overlay shows the
   blinking `.recording` dot (`animation: blink 1.2s infinite`). In non-composited mode
   that repaints a small rect every frame, and each of those frames wipes everything else.
   That fits "whole panel gone except a few ghost lines". Without recording, expect holes
   after hovers and value updates rather than a constant wipe.
7. **Two notes in the repo are wrong.** The 16g commit message ("the accelerated compositor
   presents nothing") and the `main.rs` comment ("fixed in the frontend's repaint-kick.ts")
   are both false. Correct them when the fix lands.

Sources: WebKit tags `webkitgtk-2.54.0`–`2.54.5`, `2.55.1`, `main`; commits
`bfae1a7b27ec` (324966@main), `0c8007223d9f` (321596@main), `5ba8d8f48f94` (2.54
cherry-pick); bugs.webkit.org 324543 (with a GTK 3 Python test case, attachment 481652);
AnInsomniacy/rayburst #650/#705 (maintainer: "with DMA-BUF off, unchanged regions are
lost"); aula-id/koma #242 and PR #244; julyx10/lap #554.

## Order of attack (confidence × cheapness)

| # | File | What | Cost |
|---|------|------|------|
| 00 | `WP-00-ground-truth.md` | Stack facts, plus an optional standalone repro | 2 min |
| 01 | `WP-01-env-ab-test-composited-mode.md` | **Run today's binary with `WEBKIT_DISABLE_DMABUF_RENDERER=0`**, no build | 10 min |
| 02 | `WP-02-ship-composited-mode.md` | Ship it: stop disabling the DMA-BUF renderer, drop the dead kick | small diff |
| 03 | `WP-03-working-repaint-kick.md` | Fallback that keeps non-composited mode: a kick that really changes the style | small diff |
| 04 | `WP-04-opaque-overlay-linux.md` | Fallback for the overlay only: opaque web view background | small diff, UX loss |
| 05 | `WP-05-disable-damage-compositing-feature.md` | Only if composited mode still shows stale regions | medium, timing risk |
| 06 | `WP-06-upstream-report.md` | Tell WebKit the 2.54 backport is incomplete (outward-facing: user decides) | 15 min |
| 07 | `WP-07-local-patched-or-downgraded-webkit.md` | Decisive local experiment, user machine only | hours |
| 99 | `WP-99-rejected-directions.md` | Directions weighed and dropped, with reasons | — |

Recommended path: 00 → 01 → 02. Go to 03 only if 01 shows that composited mode cannot be
used on this machine (GL or GBM failures, blank views). 04 is the last resort for the
overlay, and it does not fix the labels.
