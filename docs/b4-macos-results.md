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
- A real-download test was done on 2026-12-07 (see `b4-real-download-results.md`): blocked on first open, runs after the manual override.
- Ad-hoc signing, even when verified, does not promise that a downloaded copy will open: `spctl` still
  rejected the re-signed copy. Developer ID signing and notarization are not available here and no
  signing or security setting was changed.
- Other B4 items still open, so this report is evidence of a packaging blocker, not B4 acceptance: the
  complete upstream licence notices (`THIRD_PARTY_LICENSES.txt` is a partial, redacted review copy), the
  remaining build-tool provenance checks (pinned tool versions, sources and hashes), and acceptance of
  an installed app on a synthetic library (import, filters, previews, reopened catalog, themes,
  scaling, keyboard access).

## Ad-hoc signing config result

Branch `claude/b4-adhoc-signing` at `0b11bae` adds `bundle.macOS.signingIdentity: "-"`. Rebuilt on the same
machine (macOS 27.0.1 arm64, same tool versions as above) with `npm ci` and
`npx tauri build --bundles app` (57 s, 6.00 MiB). Tauri skipped notarization (no Apple credentials set).

- Bundle now has `Contents/_CodeSignature/CodeResources` besides the binary, Info.plist and icon.
- `codesign -dv --verbose=4`: `Signature=adhoc`, flags `0x10002(adhoc,runtime)`, `Info.plist entries=15`,
  `Sealed Resources version=2 rules=13 files=1`, `TeamIdentifier=not set`.
- `codesign --verify --deep --strict --verbose=2`: passes ("valid on disk", "satisfies its Designated
  Requirement"). Before the change it failed.
- `spctl --assess --type execute -vv`: `rejected` (exit 3), as expected without Developer ID and notarization.
- SHA-256 of the binary: `a5116f77acd94a714b77421b1852c1fe90b1de019d85c4eeda38255a9c7950c1`; of the
  `ditto -c -k --keepParent` zip (3,323,001 B): `5ed54801a13271eeb1098bc28f41c52f3cddce21c42b3d98db038b23f51e81a4`.
- Simulated download (quarantine flag set with `xattr`, started with `open` and an isolated profile): the
  app was translocated and macOS showed a dialog titled "“Photo Mapper” Not Opened": "Apple could not
  verify “Photo Mapper” is free of malware that may harm your Mac or compromise your privacy." Buttons:
  Move to Trash (default) and Done. The user chose Done and the app did not open. The wording changed from
  "damaged and can't be opened" (unsigned bundle) to the standard unverified-developer wording, so the bundle
  is no longer reported as damaged.

Limits: the quarantine flag was written by `xattr`, not by a real browser download, so a real download is not
proven to behave the same. The dialog offers no Open button, so opening such a copy needs the user's own
action in System Settings (Privacy & Security), which was not tried or recommended here.

Project rule: no paid services, and no Developer ID or notarization is planned unless the owner decides to
pay. That is a project decision, not a finding. The simulated quarantine result does not show how every
downloaded copy behaves, and it does not show that a manual override will be permitted on every machine or
policy. Distribution acceptance stays open; the supported route today is a trusted local build and launch
(`npx tauri build --bundles app` on the target Mac, then open the resulting app). Signature validity
(`codesign --verify`) and Gatekeeper approval (`spctl`, notarization) are different things: the first now
passes, the second does not.

The launch of the ad-hoc-signed bundle is recorded below.

## Signed-bundle local launch result

Build: `npx tauri build --bundles app` from a clean checkout of d938d5a (`npm ci` first), arm64.
- `codesign -dv --verbose=4`: `Signature=adhoc`, CodeDirectory `flags=0x10002(adhoc,runtime)`, TeamIdentifier not
  set, Identifier `app.photomapper.desktop`.
- `codesign --verify --deep --strict`: valid on disk, satisfies its Designated Requirement.
- Launched with `open -n --env PHOTO_MAPPER_PROFILE=<isolated temp dir>`, no quarantine flag (trusted local build
  route). The isolated profile was accepted and its library and webview folders were created there.
- The window appeared (1280x800) and the WebView rendered: window screenshot (`screencapture -l`) shows the sidebar,
  the Map/Import/Settings UI, the offline tiles-off grid, cluster and single-point markers and the fixture list.
  The app process and its WebKit helper processes (WebContent, GPU, Networking) stayed up for well over 35 s, and
  the app quit cleanly on request.

Import and preview, second run (build of 206d059, same ad-hoc signature, isolated profile, no quarantine): the
Import button opened the native file picker. Three synthetic JPEGs with EXIF GPS (generated, 320x240, no real
photos) were selected and opened. The app reported "Import finished for 3 selected files. 3 new photos added.
3 photos in the library, 3 with a location." The map showed 3 markers and the list showed the 3 photos with
the right coordinates. Selecting a photo loaded its preview image in the side panel and centered the map on it.
The preview image shown was the synthetic photo's solid color. This covers one import and one preview load; it
is not a wider test. The first run could not import (screen-control access was not granted then); the picker
also needed full-screen control for the folder-path shortcut.

## DMG contents and Intel cross-build

Commit `a204223`, macOS 27.0.1 arm64, same tool versions as above, 2026-12-07. Neither build was run.

```sh
CI=true npx tauri build --bundles app,dmg -- --locked
rustup target add x86_64-apple-darwin
CI=true npx tauri build --target x86_64-apple-darwin --bundles app,dmg -- --locked
python3 tools/gen_licenses.py --platform macos --out third-party-macos.txt
python3 tools/check_bundle_crates.py "<app>/Contents/MacOS/photo-mapper" --candidate third-party-macos.txt
```

`CI=true` makes the DMG script skip the Finder window layout, so no window opens; a DMG built without it
may differ in layout.

| | arm64 | x86_64 |
| --- | --- | --- |
| `.app` / `.dmg` size | 6.10 MiB / 3.23 MiB | 6.73 MiB / 3.52 MiB |
| `lipo -info` | thin arm64 | thin x86_64 |
| Minimum OS in the executable | 11.0 | 10.13 |
| `codesign` on the `.app` | ad-hoc, runtime; `--verify --deep --strict` passes | same |
| `codesign` on the `.dmg` | not signed | not signed |
| `spctl --assess` on the `.app` | rejected (expected) | rejected (expected) |
| Crates seen / missing from candidate | 73 / 0 | 73 / 0 |

The minimum OS values are build settings, not tested support; `Info.plist` says 10.13 on both. The normal
dependency trees of the two targets are identical, so the arm64 candidate file (its header names only
`aarch64-apple-darwin`) covers the same packages for x86_64: 239 crates and 27 npm packages.

Each DMG holds `.VolumeIcon.icns`, an `Applications` link and `Photo Mapper.app`, which is identical to
the built bundle: `Contents/Info.plist`, `Contents/MacOS/photo-mapper`, `Contents/Resources/icon.icns`,
`Contents/_CodeSignature/CodeResources`. It has no licence agreement.

### Notice gaps

Historical: these findings are for main a204223. PR #78 (merged since) bundles `THIRD_PARTY_LICENSES.txt`
as a resource and appends the std, `ring` fiat, `regex-syntax` Unicode and MPL source notices. A rebuilt
macOS `.app` and `.dmg` have not yet been inspected to confirm that the file lands in
`Contents/Resources`.

- No notice file is in the `.app` or the `.dmg`. `THIRD_PARTY_LICENSES.txt`, `THIRD_PARTY_NOTICES.md` and
  the generated candidate are not bundled, and `tauri.conf.json` declares no resources. Before
  distribution a notice file has to be added to the bundle (for example through `bundle.resources`, which
  lands in `Contents/Resources`) or shipped beside the app in the DMG.
- The candidate file does not yet contain:
  - the Rust standard library's notices (the toolchain ships them in
    `share/doc/rust/COPYRIGHT-library.html` under `rustc --print sysroot`);
  - `third_party/fiat/LICENSE` of `ring` 0.17.14 (fiat-crypto; `ring`'s C code includes it);
  - `src/unicode_tables/LICENSE-UNICODE` of `regex-syntax` 0.8.12;
  - where to get the source of the MPL-2.0 crates.
  `gen_licenses.py` reads only the top folder of each package, which is why the two nested files are
  missed. `check_bundle_crates.py` compares crate names and cannot detect any of these.
- The candidate's existing limits still apply: redacted emails, supplemented texts and one generic
  MPL-2.0 text.


## Rebuilt with notice resource (main fa50fff)

macOS 27.0.1 arm64, Rust 1.100.1, Node 22.23.5, 2026-12-07. The build was not run. This is the inspection the
historical note above left open, for arm64 only; x86_64 was not rebuilt.

```sh
npm ci
(cd src-tauri && cargo fetch --locked)
python3 tools/gen_licenses.py --check
CI=true npx tauri build --bundles app,dmg -- --locked
```

- `Contents/Resources/THIRD_PARTY_LICENSES.txt` is in the `.app` and in the `.app` inside the `.dmg`
  (mounted read-only). Both are 1,073,891 bytes, identical to the repository file, SHA-256
  `335a5edea1f77ffea47d370c54e80edb08e21739c18a6f66cc3627395dd6f9cf`. It ends with the
  `ADDITIONAL NOTICES` section.
- `codesign --verify --deep --strict` passes on both copies of the app (ad-hoc, runtime). The `.dmg` is not
  signed, and `spctl --assess` rejects the app, as before.
- `.app`: 7,468,287 bytes of files (7.12 MiB). Executable: 6,324,880 bytes, SHA-256
  `0c36e1338477c54879f054fef4e1ac20cd23255decbd514727c9805832c39477`.
- `.dmg`: 3,513,523 bytes (3.35 MiB), SHA-256
  `bab2d15d20b657dc48fbb9f29674771bb2c9420747da2babfe5c3174d0129594`.
- `gen_licenses.py --check` fails on this Mac (exit 1): `THIRD_PARTY_LICENSES.txt is out of date; run
  python3 tools/gen_licenses.py`. The output depends on the host: npm installs only the host's platform
  packages, and the differences are in `lightningcss-*`, `fsevents` and the lists of unavailable or
  licence-less packages. The committed file matches a Linux x64 install, so do not regenerate it here.
- The standard library section was written from Rust 1.97.0. The 1.100.1 `COPYRIGHT-library.html` used for
  this build also has an entry, with no file name, for Apache-2.0 WITH LLVM-exception AND (Apache-2.0 OR MIT),
  Copyright 2003-2019 University of Illinois at Urbana-Champaign, which that section does not list.
