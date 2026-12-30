// Splits Google's live map in two, so the app can move the map without telling Google where to.
// The app loads each view twice. "pm-live-map" keeps only Google's map (the first child of
// `.gm-style`): the app shifts and magnifies that frame itself. "pm-live" lies still on top, clear
// except for Google's logo, data copyright and Terms link, so those stay as Google drew them. In it
// the controls that can never work (the app's own map takes every click) are hidden too: the camera
// button, the map type button, "Keyboard shortcuts", "Report a map error" and the "Open in Maps" card. Google's logo, its
// data copyright and its Terms link are never touched. A page loaded for a print has no name and
// keeps everything, as native code reads Google's whole links row (print/google.rs). The rules go by
// structure and address, not by words, so they work in every language. It also tells the app that
// the split worked (the app shows no page that has not).
const part = { 'pm-live': 'credit', 'pm-live-map': 'map' }[window.name];
if (window !== window.top && part && location.origin === 'https://www.google.com' && location.pathname.startsWith('/maps')) {
  const hide = 'display: none';
  const report = 'div.gm-style-cc:has(> div > a[href*="rapsrc="])';
  for (const [control, how] of [
    // "Open in Maps" lies outside the map, so it came into view as the map's frame was shifted.
    ['embed-place-card-element', hide],
    ['gmp-internal-camera-control', hide],
    ['button.gm-inset-map', hide],
    // The shortcuts button is alone in its item; the data credit's button has the credit beside it.
    ['div.gm-style-cc:has(> div > button:only-child)', hide],
    // In a right-to-left language the row starts at the page's left edge, part of which the app cuts
    // off. The report link's place is kept there, so that the credit does not move into that part.
    [`${report}:not([dir="rtl"] *)`, hide],
    // It is widened to the strip cut off, which the app tells the page (`--pm-cut`).
    [`[dir="rtl"] ${report}`, 'visibility: hidden; min-width: var(--pm-cut, 0px)'],
    // The map alone, or everything but the map. `opacity` cannot be undone by anything inside.
    part === 'map' ? ['.gm-style > :not(:first-child)', 'opacity: 0'] : ['.gm-style > div:first-child', 'opacity: 0'],
    ...(part === 'credit' ? [[':has(.gm-style), .gm-style', 'background: transparent']] : []),
  ]) {
    try {
      const sheet = new CSSStyleSheet();
      sheet.insertRule(`${control} { ${how} !important; }`);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    } catch {
      // An older web view without these features shows the control as before.
    }
  }
  let ready = false;
  window.addEventListener('message', (e) => {
    const cut = e.source === window.parent && e.data?.pmCut;
    if (Number.isFinite(cut)) document.documentElement.style.setProperty('--pm-cut', `${cut}px`);
  });
  const split = setInterval(() => {
    if (!document.querySelector('.gm-style > div:first-child')) return;
    clearInterval(split);
    window.parent.postMessage({ pmReady: true }, '*');
  }, 500);
}
