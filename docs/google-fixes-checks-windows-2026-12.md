# Windows checks of the Google resize and offline-publish fixes (2026-12-22)

Native run of two fixes that were merged without one: #249 (Google's page follows a window resize)
and #253 (no PDF when Google's map did not load). One developer machine, synthetic photos only
(shared generator, set `places`, one photo imported), an isolated profile.

Environment: Windows 11 build 26300, x64, 100 percent scaling, app 0.8.1 release exe built from
main f7652c9 (SHA-256 `CF94B02AB53F17B08EE024A1A9C503DC3C8EEB431FC6379E84103C12E0AC10E5`).

Method: the app was driven through its WebView2 debugging port and the native file dialogs; the
window was resized with Win32 calls. **Offline was simulated**: the web view alone used a local
proxy that was cut (refused) or stalled. Wi-Fi stayed on, so this is not a real network loss.

## #249: resize

| Check | Result | Evidence |
| --- | --- | --- |
| Live resizes, map 778, 711, 714, 719, 723, 726, 728, 778, 980, 711, 778 px wide | PASS | Each time a new page for the new size: 780 px wide under 724 px (strip 69 to 57 px), strip 56 px from 726 px up. Screenshots at 711, 719, 723, 728, 778 and 980 px: camera button greyed, logo whole, links row with "Terms" visible, no layers button. |
| Height-only resize (777 to 717 px) | PASS | Page height followed (833 to 773 px). |
| Preview started while the page reloads after a resize | PASS | Network stalled, height changed, preview started: no picture was taken in 5 s; after release the preview finished (1 page, 868 KB) with full imagery. |

Not covered: the print moved to zoom 18 while the screen was at 17, so the exact case in
`e2e/google-resize.spec.ts` (same address, only the size differs, during capture) was not
reproduced natively. 150 percent scaling and macOS were not rerun.

## #253: offline publish

| Check | Result | Evidence |
| --- | --- | --- |
| Cut after the map drew: satellite (cache kept, and HTTP cache cleared), street, terrain | PASS | Each refused in about 3 s: "Google's map did not load for page 1, so no PDF was made." |
| Cut, 16-area set | PASS | Same refusal, no PDF. |
| Network on: satellite, street map, terrain | PASS, one exception | Street 435 KB, terrain 565 KB, satellite 0.9 to 1.1 MB. See below for the exception. |
| Network on: 16-area satellite set, saved | PASS | 16 pages, 256 pictures, 17.4 MB; saved through the native dialog. |

**One refusal with the network on.** The first satellite preview of the run was refused with the
"did not load" message, with the map showing in the window. It did not happen again in 13 later
satellite previews, including 6 first previews after a fresh start. The failing picture was not
kept, so the cause is unknown: it may have been a picture taken before Google's page had drawn, or
the credit check refusing a real credit bar. The proxy was in place for every run.

## Timing of a 16-page Google satellite print

16 areas (current view, panned between each), no key page, HTTP cache cleared first, one photo in
the library.

| Stage | Time |
| --- | --- |
| Whole capture (256 pictures, 16 per page) | 672 s (11 min 12 s) |
| One picture | median 2.6 s (2.4 to 3.2 s) |
| of which Google's page loading, plus the app's 0.4 s wait | median 0.55 s (0.49 to 1.1 s) |
| of which the rest (the app's fixed 1.5 s wait, then taking the picture) | about 2.0 s |
| Making the PDF after the last picture | under 5 s |

About 1.9 s of each 2.6 s picture is the two fixed waits in `src/lib/MapView.svelte`
(`embedLoaded`, `EMBED_SETTLE_MS`), or about 8 of the 11 minutes. A one-page preview at the default
window also takes 16 pictures, about 40 s.
