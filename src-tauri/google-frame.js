// Hides the controls on Google's map that can never work while it is shown live, because the app's own
// map takes every click: the camera button, the map type button, "Keyboard shortcuts" and "Report a
// map error". Google's logo, its data copyright and its Terms link are never touched. The page is
// named "pm-live" by the app; a page loaded for a print has no name and keeps everything, as native
// code reads Google's whole links row (print/google.rs) and leaves out the edges with the buttons.
// The rules go by structure and address, not by words, so they work in every language. If Google
// changes its page, a rule stops matching and the control shows again; nothing else is hidden.
// It also tells the app where the Terms link sits, for the tooltip that says why it does nothing: its
// width and place depend on Google's language.
if (window !== window.top && window.name === 'pm-live' && location.origin === 'https://www.google.com' && location.pathname.startsWith('/maps')) {
  const hide = 'display: none';
  const report = 'div.gm-style-cc:has(> div > a[href*="rapsrc="])';
  for (const [control, how] of [
    ['gmp-internal-camera-control', hide],
    ['button.gm-inset-map', hide],
    // The shortcuts button is alone in its item; the data credit's button has the credit beside it.
    ['div.gm-style-cc:has(> div > button:only-child)', hide],
    // In a right-to-left language the row starts at the page's left edge, part of which the app cuts
    // off. The report link's place is kept there, so that the credit does not move into that part.
    [`${report}:not([dir="rtl"] *)`, hide],
    [`[dir="rtl"] ${report}`, 'visibility: hidden'],
  ]) {
    try {
      const sheet = new CSSStyleSheet();
      sheet.insertRule(`${control} { ${how} !important; }`);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    } catch {
      // An older web view without these features shows the control as before.
    }
  }
  let last = '';
  setInterval(() => {
    const link = document.querySelector('.gm-style-cc a[href*="/help/terms_maps"]')?.closest('.gm-style-cc');
    const box = link?.getBoundingClientRect();
    const terms = box?.width ? { right: innerWidth - box.right, width: box.width } : null;
    const now = JSON.stringify(terms);
    if (now === last) return;
    last = now;
    window.parent.postMessage({ pmTerms: terms }, '*');
  }, 500);
}
