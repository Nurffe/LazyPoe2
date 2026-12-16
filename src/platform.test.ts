// platform.ts reads navigator.userAgent at import time: stub it and reset the module cache before
// each dynamic import.
import { afterEach, expect, it, vi } from "vitest";

afterEach(() => vi.unstubAllGlobals());

async function isLinuxWith(userAgent: string): Promise<boolean> {
  vi.stubGlobal("navigator", { userAgent });
  vi.resetModules();
  return (await import("./platform")).isLinux;
}

it("sees the WebKitGTK user agent as Linux", async () => {
  const linux = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)";
  expect(await isLinuxWith(linux)).toBe(true);
});

it("sees the Windows WebView2 user agent as not Linux", async () => {
  const windows = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
  expect(await isLinuxWith(windows)).toBe(false);
});