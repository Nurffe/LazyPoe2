# WP-05 Conditional: force full frames in composited mode (`UseDamagingInformationForCompositing` off)

Use this only if WP-01 variant C shows composited mode is active (green damage overlay)
and stale or missing regions still appear. It has no effect in non-composited mode: on
the CPU path `NonCompositedFrameRenderer::resetFrameDamage()` uses damage
unconditionally, and the feature is read only by `LayerTreeHost`. So it was never a
candidate for today's bug.

## Hypothesis
- The 2.54 composited path paints only `priorTargetDamage ∪ frameDamage` when the testable
  feature `UseDamagingInformationForCompositing` is on. It is on by default for GTK
  (`UnifiedWebPreferences.yaml`).
- Turning it off makes `paintToSkiaCanvas` pass `priorTargetDamage = nullopt`. Every
  frame then repaints the whole target.
- This is the fix Rayburst shipped (`AnInsomniacy/rayburst` v4.1.2, `src-tauri/src/webkit.rs`).

## Exact change
New Linux-only function, e.g. `linux::force_full_frames(window: &WebviewWindow)`:
1. `window.with_webview(|pw| …)`: `pw.inner()` is the `webkit2gtk::WebView`, and
   `WebViewExt::settings()` gives the `WebKitSettings`.
2. Walk `webkit_settings_get_all_features()`, match
   `webkit_feature_get_identifier() == "UseDamagingInformationForCompositing"`, then call
   `webkit_settings_set_feature_enabled(settings, feature, 0)` and
   `webkit_feature_list_unref`.
   - The `webkit2gtk-sys` 3.1.0 already in `Cargo.lock` declares all four. Check its
     feature gate (`v2_42`).
   - Or resolve them with `dlsym` the way Rayburst does, so the app still starts on
     WebKitGTK older than 2.42.

Call it for `overlay`, `labels` and every `prepare_spare` window.

**Timing risk.** `LayerTreeHost` reads the setting once, when the web page's compositor
is created (`LayerTreeHost.cpp:115-122`). `with_webview` runs after wry has already
called `load_uri`, and a reload keeps the same `WebPage`. The setting may therefore
arrive too late for windows built from `tauri.conf.json`, and Tauri 2.13 has no Linux
pre-load settings hook. Options, cheapest first:
- (a) Verify whether it still lands: is the green overlay with `WEBKIT_SHOW_DAMAGE=1` now
  whole-window on every frame?
- (b) Mark the overlay/labels windows `"create": false` in `tauri.conf.json`. Build them
  in `setup` with `WebviewUrl::App("about:blank")`, apply the feature, then `navigate()`
  to the real URL. Check that this gives a fresh `WebPage`; if not, the feature has to be
  set before the first load.

## Why it addresses the mechanism
It takes the damage optimisation out of composited mode. Undamaged pixels no longer
depend on swap-chain damage bookkeeping.

## Verify on the user's machine
Run the WP-01 protocol with `WEBKIT_SHOW_DAMAGE=1`. Expect the whole window to tint green
on every change, not just the changed area, and no holes.

## Cost / risk / UX
- GPU repaints the full surface each frame. Small for the overlay; for the game-sized
  labels window it costs GPU time only while labels change.
- Medium code. The timing risk above is real.

## Rollback
Remove the call. It is a per-web-view setting with no persistent state.

## Early refutation
The green damage overlay still shows only partial rects after the change: the setting did
not land (timing). Holes with full-window green: the problem is not damage. Go to WP-07
and WP-06 with the evidence.
