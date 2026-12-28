# B4 local build and launch procedure (internal beta)

Issue #13. This is the trusted local-build route for macOS arm64 and Windows x64. It is written from the
recorded runs in `b4-macos-results.md` and `b4-windows-results.md`. The commands below were assembled from
those runs and the repository configuration; the full sequence as written here has not been executed end
to end. It does not describe a public installer, signing with a paid identity, or automatic updates.

## Stop conditions

Stop and do not distribute or test-launch anything if any of these fails. Do not work around a failed
check, and do not disable system security.

- A prerequisite below is not verified.
- `npm ci` or the Cargo build fails, or `package-lock.json` / `src-tauri/Cargo.lock` would change.
- A required verification (signature, hash recording) fails.

## Prerequisites (must be verified before building)

An unverified toolchain is **not** approved for beta delivery. The full provenance inventory of the build
tools is a separate open B4 item; until it is done, this procedure may only be used for local testing on a
machine whose owner has verified the tools as follows.

1. Provision Node, Rust (`rustup`/Cargo), `git`, and the platform toolchain (Xcode Command Line Tools on
   macOS; Microsoft C++ Build Tools / MSVC on Windows) only from their official distribution, and verify
   each download's published checksum or vendor signature **before running or installing it**. If the
   checksum or signature is unavailable or does not match, stop.
2. Record the versions you ended up with (`node --version`, `npm --version`, `rustc --version`,
   `cargo --version`). Versions recorded as working: Node 22.23.5 / npm 10.9.9 (macOS) and Node 26.13.0 /
   npm 11.20.0 (Windows); Rust and Cargo 1.100.1 (macOS) and 1.99.1 (Windows); crate minimum
   `rust-version = "1.80"`; Windows MSVC 14.44.35207. Other versions are untested.
3. The Tauri CLI is the project-pinned one (`@tauri-apps/cli` 2.13.0 in `package.json`), installed by
   `npm ci` from the lockfile. Always run it as `npx tauri`; do not install a global Tauri CLI. After
   `npm ci`, `npx tauri --version` must report 2.13.0 or the procedure stops.
4. Windows only: the WebView2 runtime must be present (158.0.4370.61 was installed on the tested
   machine; behaviour without it was not tested). macOS uses the system WebKit.
5. Check out one exact commit and record it: `git rev-parse HEAD`. `git status` must be clean.

## Build

Run from the repository root. Cargo must resolve from the lockfile (`--locked` makes Cargo fail instead of
changing `src-tauri/Cargo.lock`). `npm ci` installs exactly `package-lock.json`.

macOS arm64:

```sh
npm ci
npx tauri --version                       # must print 2.13.0
npx tauri build --bundles app -- --locked
git status --porcelain                    # must print nothing (lockfiles unchanged)
```

Output: `src-tauri/target/release/bundle/macos/Photo Mapper.app`.

Windows x64 (PowerShell):

```powershell
npm ci
npx tauri --version                       # must print 2.13.0
npx tauri build --no-bundle -- --locked
git status --porcelain                    # must print nothing (lockfiles unchanged)
```

Output: `src-tauri\target\release\photo-mapper.exe`.

Do not use plain `cargo build --release`: it points at the dev server. Executable artifacts stay out of
Git. No Apple credentials are set, so notarization is skipped; the macOS bundle gets an ad-hoc signature
from `bundle.macOS.signingIdentity: "-"`.

## Verify

macOS (from the repository root):

```sh
APP="src-tauri/target/release/bundle/macos/Photo Mapper.app"
codesign -dv --verbose=4 "$APP"                       # expect Signature=adhoc
codesign --verify --deep --strict --verbose=2 "$APP"  # must succeed; a failure is a signature problem: stop
spctl --assess --type execute -vv "$APP"              # expected: rejected (no Developer ID or notarization)
shasum -a 256 "$APP/Contents/MacOS/photo-mapper"      # hash of the executable inside the bundle
ditto -c -k --keepParent "$APP" /tmp/photo-mapper-app.zip && shasum -a 256 /tmp/photo-mapper-app.zip
```

The `spctl` rejection is the expected Gatekeeper result for an ad-hoc-signed, non-notarized app and is not a
signature failure; `codesign --verify` failing is a signature failure and stops the procedure. Record both
hashes together with the commit (a `.app` is a directory, so hash the inner executable and the archive
separately).

Windows (PowerShell, from the repository root):

```powershell
$exe = "src-tauri\target\release\photo-mapper.exe"
(Get-AuthenticodeSignature $exe).Status      # expect NotSigned (no paid signing)
(Get-FileHash -Algorithm SHA256 $exe).Hash   # record with the commit
```

Recorded hashes in the results documents come from different commits and machines. They are not expected
to match yours. [Rebuild comparison](build/reproducibility.md) says how to compare two builds of one commit
and keeps the record for the V1 candidate; it has not been run yet.

## Notice set for the build

After `npm ci` and `cargo fetch --locked`, generate the candidate third-party notice file for the platform
being packaged (macos or windows) and keep it beside the build; it is not committed:

```sh
python3 tools/gen_licenses.py --platform macos --out /tmp/third-party-macos.txt
```

It lists the crates in that target's normal dependency tree and the npm packages that are not dev-only or
that a frontend build with source maps bundled (it runs `vite build` for this, so `npm ci` must have run). It is
a candidate, not a verified distribution notice: the binary comparison below is partial evidence only, and
packages offered under a licence choice are used under the MIT option. Within that subset the macOS and
Windows sets have no package without a licence text at the time of writing; `selectors` carries the standard MPL-2.0 text. The
file also reports texts in which email addresses were replaced. See `THIRD_PARTY_NOTICES.md`.

After building, compare the candidate set with the crates the binary actually contains:

```sh
python3 tools/check_bundle_crates.py "$APP/Contents/MacOS/photo-mapper" --candidate /tmp/third-party-macos.txt
python3 tools/check_bundle_crates.py src-tauri/target/release/photo-mapper.exe --candidate third-party-windows.txt
```

Use `--candidate` with the candidate you saved above, so the binary is compared with that saved candidate
(a per-platform review file that is never shipped); `--platform macos|windows` regenerates a candidate instead
and can differ from the saved one. This comparison does not verify the notice that ships: see "Bundled notice
file" below. Exit
status: 0 nothing missing, 1 crates in the binary are missing from the candidate, 2 usage or read error, or
a binary with no embedded crate paths (stripped or path-trimmed), which is inconclusive. It scans the executable for the embedded `registry/src/.../name-version/` source paths and exits 1 if a
crate is in the binary but not in the candidate set. Only crates with an embedded path are visible
(74 of the roughly 300 crates in the Linux build, which found none missing), so a clean result is
evidence, not proof. Windows x64 (the bare `photo-mapper.exe`, not an installer): 65 crates seen, none
missing. macOS arm64: 73 crates seen, none missing. macOS x86_64 (cross-built on arm64, never run): 73
crates seen, none missing. The macOS `.dmg` contents (historical, at main a204223) are in
`b4-macos-results.md`; the Windows NSIS/MSI contents (historical, same commit) are in
`b4-windows-installer-results.md`. Both predate the notice resource added in PR #78. Rebuilt at main
fa50fff, the macOS `.app`/`.dmg` and the Windows MSI (extracted) hold `THIRD_PARTY_LICENSES.txt` (the bundled
file, SHA-256 `335a5ede...f9cf`, identical to the repo file); the NSIS installer script lists it but the
setup was not extracted. The bundled file is not the per-platform candidate, which is never shipped.

### Bundled notice file

What ships is the repository's `THIRD_PARTY_LICENSES.txt` and `THIRD_PARTY_NOTICES.md` (resources in
`src-tauri/tauri.conf.json`; Settings > About names both), not the candidate. To verify a built package, compare the installed copy with the repository file and check that it
carries the appended section:

```sh
shasum -a 256 "$APP/Contents/Resources/THIRD_PARTY_LICENSES.txt" THIRD_PARTY_LICENSES.txt   # macOS
shasum -a 256 "$APP/Contents/Resources/THIRD_PARTY_NOTICES.md" THIRD_PARTY_NOTICES.md
grep -c "^ADDITIONAL NOTICES" "$APP/Contents/Resources/THIRD_PARTY_LICENSES.txt"            # expect 1
```

On Windows extract the MSI (`msiexec /a <msi> /qn TARGETDIR=<empty temp dir>`) and compare
`THIRD_PARTY_LICENSES.txt` and `THIRD_PARTY_NOTICES.md` beside `photo-mapper.exe` with `Get-FileHash -Algorithm SHA256`. Each pair of hashes must
match. This confirms the right file is packaged. The file holds the unredacted upstream texts of every lockfile
package (see `THIRD_PARTY_NOTICES.md`); the crate scan above remains partial evidence of what the binary links.

## Launch (isolated profile)

The app only accepts an isolated profile that **already exists** and lies strictly inside the operating
system temporary directory (`src-tauri/src/profile.rs`); otherwise it refuses to start and never falls back
to the normal library. Create a unique empty profile folder first, then launch.

macOS:

```sh
PROFILE="$(mktemp -d)"
open -n --env PHOTO_MAPPER_PROFILE="$PROFILE" "$APP"
# when done: quit the app, then rm -rf "$PROFILE"
```

Windows (PowerShell):

```powershell
$profileDir = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ("pm-" + [guid]::NewGuid()))
$env:PHOTO_MAPPER_PROFILE = $profileDir.FullName
Start-Process -FilePath (Resolve-Path $exe)
# when done: close the app, Remove-Item Env:PHOTO_MAPPER_PROFILE, Remove-Item -Recurse $profileDir
```

Web storage isolation: an isolated profile also separates the web view's own storage. On Windows and Linux
that lives inside the profile folder. On macOS 14 and later it is a per-profile WebKit data store
(`~/Library/WebKit/<bundle id>/WebsiteDataStore/<uuid>`, outside the profile folder), which is NOT removed
when you delete the profile folder. The `<uuid>` is the first 16 bytes of the SHA-256 of the canonical
(symlinks resolved) profile path (`webview_store_id` in `src-tauri/src/profile.rs`). Work it out BEFORE you
delete the temporary profile, and remove only the store with exactly that name; leave any other store alone,
including ones you do not recognise:

```sh
PROFILE_REAL="$(cd "$PROFILE" && pwd -P)"
printf %s "$PROFILE_REAL" | shasum -a 256 | cut -c1-32 \
  | sed -E 's/^(.{8})(.{4})(.{4})(.{4})(.{12})$/\1-\2-\3-\4-\5/'
ls ~/Library/WebKit/*/WebsiteDataStore/    # the printed id should be listed here
```

The listed folder name is the same id in lower case (seen on macOS 27.0.1); if it is not listed, nothing
persisted and there is nothing to delete. Deleting it removes only this test's persistent WebKit store, not every OS trace of the run (logs, caches and
system records are untouched). On macOS older than 14 the app falls back to the shared default store, so an
isolated test run there can read or change the installed app's UI preferences. Do not claim full isolation on
those versions.

A locally built, non-quarantined copy launches directly on both systems. A copy that carries a download
flag is blocked by Gatekeeper (macOS) or shows an Unknown Publisher prompt (Windows); only simulated flags
were tested. Do not disable system security to get past either, and do not tell testers what a real
download will do until that is checked.

## Known limitations

- No Developer ID, notarization or Authenticode signing (project rule: no paid services).
- Build-tool provenance inventory and checksum verification are not yet recorded; see Prerequisites.
- The macOS `.dmg` and the Windows NSIS/MSI installers were built and inspected at main a204223, not
  installed or opened by a user, and carried no third-party notices (`b4-macos-results.md`,
  `b4-windows-installer-results.md`). PR #78 since added `THIRD_PARTY_LICENSES.txt` as a bundle resource;
  rebuilt installers at main fa50fff carry it (macOS and MSI inspected, NSIS script only). Installation and
  launch from an installer were not tested. No auto-update was built or tested.
- The per-platform notice set is generated and partly compared with the built executables (see above),
  but not verified against the full bundle or an installer;
  `THIRD_PARTY_LICENSES.txt` is the unredacted lockfile-wide text set (see `THIRD_PARTY_NOTICES.md`).
- An unattributed WebView2 network connection was seen once on Windows and did not reproduce; Windows
  offline-privacy acceptance remains open (`b4-windows-results.md`).
- Native results come from one Mac and one Windows PC; Linux is a CI and feasibility platform only.
