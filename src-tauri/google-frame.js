// Hides the "Keyboard shortcuts" button and "Report a map error" link on Google's map while it is
// shown live: the app's own map takes every click, so they can never work there. Google's logo and
// its data copyright are never touched. The page is named "pm-live" by the app; a page loaded for a
// print has no name and keeps Google's whole row, which native code reads (print/google.rs).
// The rules go by structure and address, not by words, so they work in every language. If Google
// changes its page, a rule stops matching and the control shows again; nothing else is hidden.
if (window !== window.top && window.name === 'pm-live' && location.origin === 'https://www.google.com' && location.pathname.startsWith('/maps')) {
  for (const control of [
    // The shortcuts button is alone in its item; the data credit's button has the credit beside it.
    'div.gm-style-cc:has(> div > button:only-child)',
    'div.gm-style-cc:has(> div > a[href*="rapsrc="])',
  ]) {
    try {
      const sheet = new CSSStyleSheet();
      sheet.insertRule(`${control} { display: none !important; }`);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    } catch {
      // An older web view without these features shows the control as before.
    }
  }
}
