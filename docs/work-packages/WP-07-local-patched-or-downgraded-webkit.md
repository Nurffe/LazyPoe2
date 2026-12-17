# WP-07 Decisive local experiment: patched or downgraded WebKitGTK (user machine only)

Use this only if WP-01 and WP-03 give contradictory or ambiguous results. It proves or
refutes the 324543 mechanism without touching the app. Nothing here ships to users.

## Hypothesis
If the full clear in `NonCompositedFrameRenderer::updateRendering()` is the cause, then
removing it fixes today's unmodified build in today's mode (DMA-BUF disabled):
- with the one-line patch, or
- by going back to 2.52.x, whose non-composited path drew `UpdateInfo` bitmaps through
  `DrawingAreaProxyCoordinatedGraphics::paint` with no clear.

## Exact change
Pick one.

- **Patch (cleanest evidence):**
  1. `pkgctl repo clone --protocol=https webkit2gtk-4.1` (Arch; on CachyOS use their
     PKGBUILD if it differs).
  2. Add a patch that deletes the `m_surface->clear({ });` line, plus the blank line after
     it, in `Source/WebKit/WebProcess/WebPage/CoordinatedGraphics/NonCompositedFrameRenderer.cpp`.
     That is line 219 in 2.54.5.
  3. `makepkg -si`. Expect hours of compile time and about 20 GB of disk.
- **Downgrade (fast, riskier on a rolling distro):**
  1. `sudo pacman -U https://archive.archlinux.org/packages/w/webkit2gtk-4.1/webkit2gtk-4.1-2.52.<y>-<rel>-x86_64.pkg.tar.zst`
     plus the matching `javascriptcoregtk-4.1`.
  2. Temporarily add both to `IgnorePkg`. Soname bumps (ICU and others) since then can
     stop it from loading. If it fails to start, roll back at once.

## Why it addresses the mechanism
It changes only the suspected line, or the whole renderer generation, and keeps the app
and its env identical.

## Verify
Run the WP-01 protocol with the HEAD binary and **no** env overrides. Pass: no holes. Also
run WP-00's repro in `noncomposited` mode: the tiles stay.

## Cost / risk
- Patch: hours of build time.
- Downgrade: dependency breakage on a rolling system.
- Both leave the machine on a non-repo WebKit until it is reverted.

## Rollback
`sudo pacman -Syu webkit2gtk-4.1 javascriptcoregtk-4.1`, and remove them from
`IgnorePkg`.

## Early refutation
Holes persist with the line removed: 324543 is not (or not the only) cause. Collect a
WP-01 variant C recording and go back to the drawing board with that evidence.
