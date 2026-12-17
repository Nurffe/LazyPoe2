# WP-06 Upstream: report that the 2.54 backport of the 324543 fix is incomplete

**Outward-facing.** Posting publishes text under the user's account, so the user decides
whether to send it and where. Nothing has been posted.

## Hypothesis
- The 2.54 cherry-pick of 324966@main (`5ba8d8f48f94`, in 2.54.4) kept
  `m_surface->clear({ })` at the top of `NonCompositedFrameRenderer::updateRendering()`.
  Main had replaced that line in 321596@main (`0c8007223d9f`), which was never
  backported.
- On 2.54, `AcceleratedSurface::clear()` still does a whole-canvas Skia clear when
  `m_useSkia` is set.
- So transparent non-composited views lose everything outside the damage in 2.54.4 and
  2.54.5 too.
- A one-line fix on `webkitglib/2.54` would reach every distro in 2.54.6 and make the
  app-side workaround unnecessary.

## Exact change (draft comment for bugs.webkit.org 324543, or a new bug blocking it)
> The 2.54 backport (5ba8d8f48f94, "Cherry-pick 324966@main") is incomplete. On
> webkitglib/2.54 (and in 2.54.4/2.54.5), NonCompositedFrameRenderer::updateRendering()
> still calls `m_surface->clear({ })` before `canvas->save()`. On 2.54 that is still the
> Skia whole-canvas clear (321596@main, which replaced it in main, was not backported). So
> the per-rect clear added by the cherry-pick runs after the whole target has already
> been wiped, and transparent non-composited web views still lose everything outside the
> damage. Reproduced with attachment 481652 on WebKitGTK 2.54.<x> (Arch/CachyOS), GTK 3,
> X11/XWayland. Removing that line, as main does, fixes it.

Fill in `<x>` and the result from WP-00's repro before posting. Optionally ping the
CachyOS/Arch packagers with a link, since they could carry the one-line patch.

## Why it addresses the mechanism
It removes the full clear at the source, for everyone.

## Verify
A 2.54.6 NEWS entry, or `git show webkitglib/2.54:Source/WebKit/WebProcess/WebPage/CoordinatedGraphics/NonCompositedFrameRenderer.cpp`
without the `m_surface->clear({ })` line. Then WP-00's `noncomposited` mode keeps the
tiles.

## Cost / risk
15 minutes. The fix lands on upstream's timeline, so it is no substitute for WP-02.

## Rollback
n/a

## Early refutation
A maintainer shows the line is harmless on 2.54. Re-check against WP-00's result.
