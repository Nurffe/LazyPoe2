# WP-01 A/B: today's binary in composited mode, no rebuild

## Hypothesis
The holes come from `NonCompositedFrameRenderer`'s full clear (WebKit bug 324543,
unfixed in 2.54.x). We only end up on that renderer because `main.rs` sets
`WEBKIT_DISABLE_DMABUF_RENDERER=1`. With the DMA-BUF renderer allowed, WebKit uses
`LayerTreeHost` and the Skia compositor. Its `SkiaCompositingLayer::paint()` limits the
transparent clear to the damage region, so undamaged pixels survive.

## Exact change
None. `main.rs` only sets variables that are unset, and WebKit reads `"0"` as "not
disabled" (`g_strcmp0(value, "0")`). So the existing HEAD binary can be overridden from
the shell. Quit any running instance first (single-instance plugin).

```sh
B=src-tauri/target/release/lazy-poe2
# A: composited, DMA-BUF buffers
WEBKIT_DISABLE_DMABUF_RENDERER=0 $B 2>&1 | tee wp01-A.log
# B: composited, buffers through shared memory (safer on NVIDIA / odd GBM setups)
WEBKIT_DISABLE_DMABUF_RENDERER=0 WEBKIT_DMABUF_RENDERER_FORCE_SHM=1 $B 2>&1 | tee wp01-B.log
# C (only if A or B is ambiguous): A plus WebKit's damage overlay. Green tint marks damaged areas.
# It is drawn only by the composited path, so green proves composited mode is active.
WEBKIT_DISABLE_DMABUF_RENDERER=0 WEBKIT_SHOW_DAMAGE=1 $B 2>&1 | tee wp01-C.log
```

Protocol for each variant (the same one that fails today):
1. Price-check an item over the game. Leave the overlay up for 30 s.
2. Hover several rows and buttons, then move away.
3. Turn on problem recording. The blinking red dot is now a continuous partial repaint,
   which is the worst case for this bug.
4. Wait 30 s.
5. Trigger a screen read so the labels window shows, and wait 30 s.
6. Screen-record the whole run.

## Why it addresses the mechanism
- In composited mode, `ThreadedCompositor::paintToSkiaCanvas` passes the clear colour to
  `SkiaCompositingLayer::paint()`. That paints `kSrc` only over the damage region
  (`damageRegion->fillCanvasInDeviceSpace`), and uses a whole-canvas clear only when it
  repaints the whole target. This is the code in 2.54.0–2.54.5.
- In non-composited mode, `updateRendering()` wipes the whole target first.

## Verify on the user's machine
**Pass:**
- The overlay and labels stay complete for the whole recording, dot blinking included.
- `wp01-*.log` has no "Disabled hardware acceleration because GTK failed to initialize
  GL" and no "Failed to create GBM buffer".

Pick A if both pass; B if only B passes.

**Watch for:** a blank or black web view, a much slower overlay, or the main window
misbehaving. The main window also moves to composited mode.

## Cost / risk / UX
- Ten minutes, no build.
- Composited mode uses the GPU for the web views: slightly more VRAM, and less CPU than
  today's CPU raster.

## Rollback
Run the binary without the variables.

## Early refutation
- **GL init warning in the log, and C shows no green:** WebKit fell back to
  non-composited mode, so this test proves nothing. Fix the GL issue (check WP-00's
  `env`), or go to WP-03.
- **C shows green (composited) but holes remain:** the composited path loses pixels too.
  Try B; if B fails too, go to WP-05, then WP-03.
- **A and B blank/black:** composited mode is unusable on this stack. Go to WP-03, and
  WP-04 for the overlay.
