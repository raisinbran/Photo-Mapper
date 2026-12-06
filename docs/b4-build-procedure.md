# B4 local build and launch procedure (internal beta)

Issue #13. This is the trusted local-build route for macOS arm64 and Windows x64. It is a procedure
written from the recorded runs in `b4-macos-results.md` and `b4-windows-results.md`, not a new test. It
does not describe a public installer, signing with a paid identity, or automatic updates.

## Before you build

- Check out one exact commit and record it (`git rev-parse HEAD`). Use the lockfiles in the tree
  (`package-lock.json`, `src-tauri/Cargo.lock`); do not update them for a build.
- Tools recorded as working: Node 22.23.5 / npm 10.9.9 (macOS) and Node 26.13.0 / npm 11.20.0 (Windows);
  Rust and Cargo 1.100.1 (macOS) and 1.99.1 (Windows), crate minimum `rust-version = "1.80"`;
  `tauri-cli` 2.13.0; Windows also MSVC Build Tools 14.44.35207. Other versions are untested.
- Windows needs the WebView2 runtime. 158.0.4370.61 was already installed on the tested machine; behaviour
  without it was not tested. macOS uses the system WebKit.
- Provenance of the build tools themselves (Node, Rust toolchain, MSVC, Xcode tools) has **not** been
  verified here (source, signature or checksum). Install them from their official sources and record the
  versions; that provenance check is still open.
- Build-time downloads (`npm ci`, Cargo crates) come from the locked manifests. The app's own runtime has
  online maps off by default; see the privacy notes in the results documents.

## Build

From the repository root on the target machine:

| Platform | Command | Output |
| --- | --- | --- |
| macOS arm64 | `npm ci` then `npx tauri build --bundles app` | `src-tauri/target/release/bundle/macos/Photo Mapper.app` |
| Windows x64 | `npm ci` then `npx tauri build --no-bundle` | `src-tauri/target/release/photo-mapper.exe` |

Do not use plain `cargo build --release`: it points at the dev server. Executable artifacts stay out of Git.
No Apple credentials are set, so notarization is skipped; the macOS bundle gets an ad-hoc signature from
`bundle.macOS.signingIdentity: "-"`.

## Verify

- macOS: `codesign -dv --verbose=4 "Photo Mapper.app"` should show `Signature=adhoc`; `codesign --verify --deep
  --strict --verbose=2 "Photo Mapper.app"` should pass. `spctl --assess --type execute -vv` is expected to
  report `rejected` (no Developer ID or notarization).
- Windows: the exe is unsigned (`Get-AuthenticodeSignature` reports `NotSigned`).
- Record the SHA-256 of the artifact you tested (`shasum -a 256` on macOS, `Get-FileHash` on Windows).
  Recorded values, each from a different commit and machine, are in the results documents. They are not
  expected to match across machines, and a rebuild comparison to show reproducibility has not been run.

## Launch

- Use an isolated profile for any test run so a real library is not opened or migrated: set
  `PHOTO_MAPPER_PROFILE` to an empty temporary directory before starting the app. On macOS use
  `open -n --env PHOTO_MAPPER_PROFILE=<dir> "Photo Mapper.app"`.
- A locally built, non-quarantined copy launches directly on both systems. A copy that carries a download
  flag is blocked by Gatekeeper (macOS) or shows an Unknown Publisher prompt (Windows); only simulated
  flags were tested. Do not disable system security to get past either, and do not tell testers what a real
  download will do until that is checked.

## Known limitations

- No Developer ID, notarization or Authenticode signing (project rule: no paid services).
- No installer or auto-update was built or tested.
- Complete upstream licence notices are not yet collected; `THIRD_PARTY_LICENSES.txt` is a partial,
  redacted review copy (see `THIRD_PARTY_NOTICES.md`).
- An unattributed WebView2 network connection was seen once on Windows and did not reproduce; Windows
  offline-privacy acceptance remains open (`b4-windows-results.md`).
- Native results come from one Mac and one Windows PC; Linux is a CI and feasibility platform only.
