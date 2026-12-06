# B4 macOS packaging check

Mac17,4 (Apple M5, arm64), macOS 27.0.1 (26A434), 2026-12-06. Head `6c9bc5a` (main after PR #42).
node 22.23.5, npm 10.9.9, rustc/cargo 1.100.1, tauri-cli 2.13.0. Built in a fresh detached
worktree with `npm ci` (under 1 s) and `npx tauri build --bundles app` (54 s, release profile
compile 52 s). Output: `Photo Mapper.app`, 6.04 MiB.

## Bundle

Three files: `Contents/MacOS/photo-mapper` (6,262,160 B, thin arm64), `Contents/Resources/icon.icns`
(65,753 B), `Contents/Info.plist` (1,069 B). No frameworks or helpers are embedded.

Info.plist keys: CFBundleIdentifier `app.photomapper.desktop`, CFBundleExecutable `photo-mapper`,
CFBundleName/DisplayName `Photo Mapper`, CFBundleShortVersionString/CFBundleVersion `0.1.0`,
CFBundleIconFile `icon.icns`, CFBundlePackageType `APPL`, CFBundleDevelopmentRegion `English`,
CFBundleInfoDictionaryVersion `6.0`, LSApplicationCategoryType `public.app-category.photography`,
LSMinimumSystemVersion `10.13` (a Tauri default written into the plist; it is not a tested or supported minimum, only macOS 27.0.1 was run), LSRequiresCarbon, NSHighResolutionCapable, CSResourcesFileMapped.

`otool -L` links only system libraries: AppKit, WebKit, ApplicationServices, CoreGraphics, Carbon,
CoreVideo, CoreFoundation, QuartzCore, UniformTypeIdentifiers, Foundation, ColorSync,
CoreServices, libSystem, libobjc, libiconv.

## Signature and hashes

- SHA-256 of `Contents/MacOS/photo-mapper`: `9691cc62e2f1c87668841737d27f5651014b970c8568dfdc5a5494a49e2e97af`
- SHA-256 of `ditto -c -k --keepParent` zip (3,357,504 B): `2ddcef0f8f457c0aa41fd736bdfe1310db67ff710b16ebfea6756ad337807b1f`
  (zip metadata may vary between runs; the binary hash is the stable one for the same build).
- `codesign -dv --verbose=4`: `Signature=adhoc`, flags `0x20002(adhoc,linker-signed)`,
  `Info.plist=not bound`, `Sealed Resources=none`, `TeamIdentifier=not set`, no internal requirements.
- `codesign --verify --deep --strict`: fails, exit 1: `code has no resources but signature indicates they must be present`.
- `spctl --assess --type execute -vv`: same message, exit 1.

The Tauri bundler keeps the linker's ad-hoc signature on the binary and does not seal the bundle,
so the `.app` as built is not a validly signed bundle.

## Simulated download (quarantined copy)

The zip was unzipped in a temp folder, then `xattr -w com.apple.quarantine "0081;<time>;Safari;"`
was set on the `.app` and it was started with `open`, with an isolated profile.

- macOS app-translocated it (it ran from an `AppTranslocation` path) and showed a dialog:
  "“Photo Mapper” is damaged and can't be opened. You should move it to the Trash." Detail line:
  "Safari downloaded this file today at 7:27 AM." Buttons: Move to Trash, Cancel.
- The user cancelled the dialog; no security prompt was approved. The process was still alive but
  showed no window until then.
- Limit: the quarantine flag was written by `xattr`, not by a real browser download, so a true
  download may differ (for example no download-event record). The wording is still what Gatekeeper
  showed for this bundle.

Follow-up on a scratch copy only (not launched): `codesign --force --deep -s -` replaces the
signature with flags `0x2(adhoc)`, `Info.plist entries=15`, `Sealed Resources version=2`;
`codesign --verify --deep --strict` then passes ("valid on disk", "satisfies its Designated
Requirement") and `spctl --assess` says `rejected` (expected without Developer ID and notarization).
Whether the re-signed copy still gets the "damaged" dialog when quarantined was not tested.

## Plain launch (no quarantine)

Only `com.apple.provenance` is present on the built bundle. Launched with `open -n --env
PHOTO_MAPPER_PROFILE=<isolated folder in the user temp dir>`; it created `library.sqlite3` and
`webview` in that folder only and the normal library was not used. A window titled "Photo Mapper"
(1280x800, on screen) appeared, the process stayed up for the 35 s of observation (about 99 MB RSS
for the app process at 5 s), and it quit cleanly on a quit request.

## Network sockets, 30 s idle launch, online maps off (default)

`lsof -nP -i` at about 5 s and 30 s showed no internet or local network sockets for the app process or
for its WebKit helpers (GPU, WebContent, Networking). A single `nettop -P -L 1` sample listed no row
for the app or its Networking helper.

Limits: snapshots only, not a packet capture; a short connection between samples would be missed;
the machine also ran other WebKit apps, so helpers were matched by launch time and parent. This
checks idle behaviour with online maps off only, not map tile requests with the setting on.

## Blockers for distribution

- The bundle is not validly signed, so a quarantined copy is reported as damaged. Fix candidates: ad-hoc
  re-sign the bundle after build (`signingIdentity: "-"` in the Tauri macOS config, to be tested), or a
  Developer ID signature plus notarization.
- A launch of a re-signed, quarantined copy still needs a real-download test.
- Ad-hoc signing, even when verified, does not promise that a downloaded copy will open: `spctl` still
  rejected the re-signed copy. Developer ID signing and notarization are not available here and no
  signing or security setting was changed.
- Other B4 items still open, so this report is evidence of a packaging blocker, not B4 acceptance: the
  complete upstream licence notices (`THIRD_PARTY_LICENSES.txt` is a partial, redacted review copy), the
  remaining build-tool provenance checks (pinned tool versions, sources and hashes), and acceptance of
  an installed app on a synthetic library (import, filters, previews, reopened catalog, themes,
  scaling, keyboard access).
