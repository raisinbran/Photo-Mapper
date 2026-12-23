# Security review: freezing `Object.prototype` in the app's page only (2026-12-16)

Written by the change's author. It is not the independent review.

## Change

- `freezePrototype` in `tauri.conf.json` goes from `true` to `false`.
- `src-tauri/freeze-main-frame.js`, added to the window as a startup script, freezes
  `Object.prototype` only when `window === window.top`.

## Why

`freezePrototype` is part of Tauri's startup script, and Wry documents that WebView2 runs startup
scripts in every subframe. The only frame the app allows is Google's map
(`frame-src https://www.google.com/maps`). Google's script assigns `toString` on an object, which a
frozen prototype forbids, so both Google maps were blank on Windows.

## What the setting protects, and what stays

The freeze stops script in a document from polluting `Object.prototype`, chiefly so that a
compromised dependency cannot redirect the app's own objects, including its calls to native code.

| | Before | After |
|---|---|---|
| App's page | Frozen | Frozen, still before any of the page's own scripts. It now runs after Tauri's startup code instead of at its start. |
| Google's frame, Windows | Frozen (map broken) | Not frozen |
| Google's frame, macOS and Linux | Not frozen where Wry keeps startup scripts to the main frame (macOS maps worked) | Not frozen |
| A worker | Not frozen | Not frozen |

## What this exposes inside Google's frame

Only Google's own objects in Google's own JavaScript realm, which is how the page runs in any
browser. The frame is another origin, so it cannot reach the app page's objects or prototype, and it
is sandboxed (`allow-scripts allow-same-origin`, no pop-ups, forms or top navigation).

On Windows, Tauri's other startup code also runs inside the frame, before and after this change, so
Google's script can see `window.__TAURI_INTERNALS__` and try to call a command. Those calls are
refused by Tauri's access control in native code, which decides by the calling origin and does not
depend on the prototype freeze. `capabilities/default.json` has no `remote` entry, so no web origin
is granted anything.

Checked in the running Windows build with this change:

- The app's page: `Object.isFrozen(Object.prototype)` true. Google's frame: false, and the map drew.
- From inside the frame, `app_info`, `list_points`, `online_maps`, `set_online_maps`, `map_keys`,
  `list_roots`, `list_drawings`, `backup_library`, `prepare_print`, `capture_google_view`,
  `plugin:app|version`, `plugin:fs|read_text_file` and `plugin:event|listen` were each refused with
  "not allowed by ACL".

## Why this is acceptable

The protection the setting was chosen for, the app's own page, is unchanged. What is given up is a
freeze on a third party's page that the app never relied on and that no other platform applies.

## The app's own script in Google's frame (added 2026-12-23)

`src-tauri/google-frame.js` is a second startup script, added for all frames. It acts only in a frame
the app named `pm-live` whose address is `https://www.google.com/maps…`, and only adds style
rules there, which hide the Google controls that cannot work under the app's map. It
also reads where Google's Terms link sits and posts two numbers to the app's page, its width and its
distance from the right edge, for a tooltip. The app takes them only from the window of a Google frame
it opened, at Google's origin, and only as finite numbers that place an empty box; anything else is
ignored. The frame gets nothing to call.

## Limits

- A future same-origin or blank subframe would not be frozen. The app creates none today.
- The guard is checked by `src/lib/freeze.test.ts`, which runs the script in separate JavaScript
  realms. No automated test loads a real WebView.
- Not checked on macOS or Linux with this change.
- Whether Tauri's startup code should run in third-party frames at all is Wry's behaviour on
  Windows and is not changed here.
