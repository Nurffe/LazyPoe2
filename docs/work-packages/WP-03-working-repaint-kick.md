# WP-03 Fallback: a repaint kick that really damages the whole view

Use this only if WP-01 shows composited mode is unusable on the user's machine. The app
then stays in non-composited mode and has to stop partial frames from happening.

## Hypothesis
In non-composited mode the holes are the area outside each frame's damage. Any frame
whose damage covers the whole view repaints everything after the full clear, so it has no
holes. The 17a kick never produced such a frame:
- `rgba(0,0,0,0.004)` and `rgba(0,0,0,0.005)` both parse to alpha `lround(a*255)` = 1/255
  (`CSSParserFastPaths::parseRGBAlphaValue` → `convertFloatAlphaTo<uint8_t>`).
- In the labels window the inline style lost to
  `html.labels { background: transparent !important }`.
- It also ran on a 100 ms timer, so the partial frames in between could still wipe.

## Exact change
Replace the body of `src/repaint-kick.ts`. Same export, same call sites:

```ts
// Two values that stay different after WebKit's 8-bit colour rounding (1/255 alpha both, blue 0 vs 255).
export const KICK_COLOURS = ["rgba(0, 0, 0, 0.004)", "rgba(0, 0, 255, 0.004)"] as const;

/** Toggles <html>'s background in every rendering update, so every frame damages the whole view. */
export function startRepaintKick(): () => void {
  if (!/\bLinux\b/.test(navigator.userAgent)) return () => {};
  const root = document.documentElement;
  let odd = false;
  let id = 0;
  const tick = () => {
    odd = !odd;
    // "important": the labels page sets background: transparent !important on <html>.
    root.style.setProperty("background-color", KICK_COLOURS[odd ? 1 : 0], "important");
    id = requestAnimationFrame(tick);
  };
  id = requestAnimationFrame(tick);
  return () => {
    cancelAnimationFrame(id);
    root.style.removeProperty("background-color");
  };
}
```

- rAF puts the change inside the same rendering update as any hover or animation damage,
  so no partial frame ever reaches the screen.
- WebKit throttles rAF in hidden pages, so a hidden window costs nothing.
- At alpha 1/255 the premultiplied colour is 0 in every channel, so the toggle itself is
  invisible.

Cost control for the labels window, which is game-sized (up to 3840×2160 device px): do
not run a frame loop there. Kick once per change instead: in `LabelsView.vue`,
`watch([labels, away], kickOnce, { flush: "post" })`, where `kickOnce` flips the colour
once. Labels have no hover and no animation, so their only repaints are those changes
plus resizes, and a resize repaints everything anyway.

Test: in `src/repaint-kick.test.ts`, assert that the two `KICK_COLOURS` differ after
parsing each channel to 0–255. It guards against a repeat of the 0.004/0.005 mistake.

## Why it addresses the mechanism
It works against the full clear without touching WebKit: when the frame's damage is the
whole view, `renderTargetDamage()` covers the whole target, so the repaint covers
everything the clear wiped.

## Verify on the user's machine
1. Build `2026-12-17c` with this change and `WEBKIT_DISABLE_DMABUF_RENDERER=1`
   unchanged.
2. Run the WP-01 protocol with recording on (the blinking dot is the worst case). The
   overlay and labels must stay whole.
3. Measure the cost while the overlay is up: `top -p $(pgrep -f WebKitWebProcess | paste -sd,)`.
   Note the CPU % with and without the overlay shown.

## Cost / risk / UX
- Overlay: continuous CPU repaints of about 1.1 MP (460×600 logical at zoom 2) at display
  rate while it is shown. Expect roughly 10–30 % of one core.
- If that is too much, trigger the kick instead from `pointermove`/`pointerover` on the
  panel, a `MutationObserver` (subtree, attributes, characterData), and a frame loop only
  while `.recording` is shown. That is more code and more ways to miss a source of
  partial damage.
- No visual change.

## Rollback
Revert. The old no-op kick did nothing, so deleting the file (WP-02 step 2) is also
safe.

## Early refutation
Holes remain with the kick running, and the
`top` / WebKit process shows constant activity, so frames are being produced: full-view
damage does not repaint everything. The mechanism is then not 324543. Run WP-00's repro
and WP-07 before investing more.
