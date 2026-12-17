# WP-00 Ground truth: stack facts (+ optional standalone repro)

## Hypothesis
The source analysis (README) only applies if the user's machine meets three conditions:
- WebKitGTK is 2.54.x.
- No session-wide `WEBKIT_*` variable forces non-composited mode.
- GTK 3 can create a GL context under XWayland, which composited mode needs.

## Exact change
None. The user runs these commands:

```sh
pacman -Q webkit2gtk-4.1 gtk3 mesa nvidia-utils 2>&1
lspci -nnk | grep -A3 -E 'VGA|3D'
env | grep -E '^(WEBKIT|GDK|LIBGL|GSK|__GL|__EGL)' ; grep -rs WEBKIT /etc/environment /etc/environment.d ~/.config/environment.d ~/.config/plasma-workspace/env
```

What to look for:
- A session-wide `WEBKIT_DISABLE_DMABUF_RENDERER=1` or `WEBKIT_DISABLE_COMPOSITING_MODE=1`
  would bring the bug back whatever the app does. `main.rs` only sets variables that are
  unset.
- NVIDIA proprietary means WP-01 variant B (FORCE_SHM) is the likely winner.

### Optional standalone repro (no game, no LazyPoe2)
This is adapted from the GTK 3 test attached to WebKit bug 324543 (attachment 481652). It
shows the mechanism on the user's exact stack in under a minute. It needs `python-gobject`
(`sudo pacman -S --needed python-gobject`). Save it as `transparent-repaint.py`:

```python
#!/usr/bin/env python3
"""Does this WebKitGTK wipe a transparent view outside the repainted area? (WebKit bug 324543)

  python3 transparent-repaint.py noncomposited   # LazyPoe2 today: DMA-BUF renderer off
  python3 transparent-repaint.py composited      # DMA-BUF renderer on: accelerated compositing
  python3 transparent-repaint.py composited-shm  # same, buffers passed through shared memory

Expected: four tiles, a note and a ticking counter stay visible. With the bug, only the
counter (and whatever the mouse hovers) stays visible.
"""
import os
import sys

MODES = {
    "noncomposited": {"WEBKIT_DISABLE_DMABUF_RENDERER": "1"},
    "composited": {"WEBKIT_DISABLE_DMABUF_RENDERER": "0"},
    "composited-shm": {"WEBKIT_DISABLE_DMABUF_RENDERER": "0", "WEBKIT_DMABUF_RENDERER_FORCE_SHM": "1"},
}
mode = sys.argv[1] if len(sys.argv) > 1 else "noncomposited"
if mode not in MODES:
    raise SystemExit("mode must be one of: " + ", ".join(MODES))
# Same display path as LazyPoe2 (XWayland); env must be set before WebKit loads.
os.environ["GDK_BACKEND"] = "x11"
os.environ.pop("WEBKIT_DISABLE_COMPOSITING_MODE", None)
os.environ.update(MODES[mode])

import gi  # noqa: E402

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import Gdk, Gtk, WebKit2  # noqa: E402

PAGE = """<!DOCTYPE html><meta charset="utf-8"><style>
html, body { margin: 0; background: transparent; font: 600 18px/1.3 sans-serif; }
.tile { position: absolute; width: 240px; height: 100px; border-radius: 14px; display: flex;
  align-items: center; justify-content: center; color: white; font-size: 28px; }
.tile:hover { outline: 6px solid white; outline-offset: -6px; }
#note { position: absolute; left: 24px; top: 256px; width: 380px; padding: 10px 14px;
  border-radius: 10px; color: white; background: rgba(0, 0, 0, 0.6); }
#counter { position: absolute; left: 448px; top: 256px; width: 60px; padding: 10px 14px;
  border-radius: 10px; color: black; background: white; text-align: center; }
</style>
<div class="tile" style="left: 24px; top: 24px; background: #d32f2f">A</div>
<div class="tile" style="left: 288px; top: 24px; background: #388e3c">B</div>
<div class="tile" style="left: 24px; top: 140px; background: #1976d2">C</div>
<div class="tile" style="left: 288px; top: 140px; background: #7b1fa2">D</div>
<div id="note">All four tiles and this note should stay visible. Only the counter changes.</div>
<div id="counter">0</div>
<script>let n = 0; setInterval(() => { document.getElementById("counter").textContent = ++n; }, 250);</script>
"""

version = f"{WebKit2.get_major_version()}.{WebKit2.get_minor_version()}.{WebKit2.get_micro_version()}"
print(f"WebKitGTK {version}, mode {mode}")
window = Gtk.Window(title=f"repaint test: {mode} (WebKitGTK {version})")
window.set_default_size(552, 336)
visual = window.get_screen().get_rgba_visual()
if visual is None:
    raise SystemExit("No RGBA visual: needs a compositing window manager.")
window.set_visual(visual)
window.set_app_paintable(True)
view = WebKit2.WebView()
view.set_background_color(Gdk.RGBA(red=0, green=0, blue=0, alpha=0))
view.load_html(PAGE, None)
window.add(view)
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
```

## Why it addresses the mechanism
It runs the exact WebKit path (GTK 3, XWayland, a transparent web view, non-composited vs.
composited) without the game, KWin layering or our code.

## Verify on the user's machine
Run all three modes and take one screenshot of each. Prediction on 2.54.x:
- `noncomposited`: only the counter stays.
- `composited` and `composited-shm`: everything stays.

Also save the terminal output. It shows the version, and any GL/GBM warnings such as
"Disabled hardware acceleration because GTK failed to initialize GL".

## Cost / risk
Minutes. Installing `python-gobject` is the only system change.

## Rollback
`sudo pacman -Rs python-gobject` if it was not installed before.

## Early refutation
- `noncomposited` stays intact: the user's WebKit does not have the 2.54 full clear, and
  the cause lies elsewhere. Re-read README point 3 against `pacman -Q`.
- `composited` also loses the tiles: composited mode is broken here too. Skip WP-01/02 and
  go to WP-03, and report it upstream.
