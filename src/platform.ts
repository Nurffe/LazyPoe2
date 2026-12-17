// Some texts name Windows and the updater is Windows-only: both differ on Linux. Checked once,
// from the webview's user agent (WebKitGTK on Linux, WebView2 on Windows).
export const isLinux: boolean = navigator.userAgent.includes("Linux");
