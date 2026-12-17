/**
 * WebKitGTK 2.54 regression workaround (bugs.webkit.org #329871, e.g. koma#242): in an RGBA
 * (transparent) window its compositor repaints only damaged regions and drops everything else
 * to alpha 0, so parts of the overlay vanish until the cursor invalidates them again. Toggling
 * an almost-invisible colour on <html> dirties the whole viewport every tick, leaving no stale
 * region behind. Runs on Linux only; does nothing elsewhere. Returns the stop function.
 */
const TICK_MS = 100;

export function startRepaintKick(): () => void {
  if (!/\bLinux\b/.test(navigator.userAgent)) return () => {};
  const root = document.documentElement;
  let odd = false;
  const id = window.setInterval(() => {
    odd = !odd;
    root.style.backgroundColor = odd ? "rgba(0, 0, 0, 0.004)" : "rgba(0, 0, 0, 0.005)";
  }, TICK_MS);
  return () => {
    window.clearInterval(id);
    root.style.removeProperty("background-color");
  };
}
