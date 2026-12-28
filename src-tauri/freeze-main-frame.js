// Stands in for Tauri's `freezePrototype`, which WebView2 also runs inside subframes: Google's
// embedded map stops with a frozen Object.prototype. See docs/freeze-prototype-review.md.
if (window === window.top) Object.freeze(Object.prototype);
