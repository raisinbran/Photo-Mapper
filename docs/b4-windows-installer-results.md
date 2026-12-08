# B4 Windows installer notice check

Issue #13. One run on one developer Windows x64 machine, 2026-12-07. The installers were built and
inspected, **not run or installed**. For local testing only: build-tool provenance was not re-verified.

## Result

Neither installer is set up to ship any third-party licence or notice text. The generated Windows
candidate notice file is not wired into either bundle.

## Build

Commit `a20422342505e192684df6c8c066c8ce7af4a4d0`. Node 26.13.0, npm 11.20.0, Rust and Cargo 1.99.1,
tauri-cli 2.13.0, Python 3.13.0.

```powershell
npm ci
npx tauri build --bundles nsis,msi -- --locked
```

Both succeeded and `git status` stayed clean. `bundle.targets` in `tauri.conf.json` lists only `deb`
and `app`; `--bundles` on the command line was enough. The CLI used an already cached NSIS 3.13 and
downloaded `wix314-binaries.zip` from the `wixtoolset/wix3` GitHub release, reporting a hash check.

| File | Bytes | SHA-256 | Authenticode |
| --- | --- | --- | --- |
| `Photo Mapper_0.1.0_x64-setup.exe` (NSIS) | 2,975,250 | `2791C71F68F245E0F161EBB77987918743FD8E658B887855FA155EB1BA4D3ED9` | NotSigned |
| `Photo Mapper_0.1.0_x64_en-US.msi` | 3,825,664 | `82899F06AF37BC5B8072691DC170CEFD6F7097CE5C12C87669A2796EA1694281` | NotSigned |
| `photo-mapper.exe` (`target\release`) | 6,751,744 | `F059B62D806F1C36D9F1096089B560320FC21BDC85274FCDE1E80B03C0A83556` | NotSigned |
| `photo-mapper.exe` (extracted from MSI) | 6,751,744 | `C09C266DE413A6C90AE32038015F2EA261AAC4528BF89170EEB01C9F4339EBDD` | NotSigned |

The CLI log says it patches the executable with the bundle type before each bundle, so the two
executable hashes differ. Hashes are not asserted to be reproducible.

## Contents

### MSI

```powershell
msiexec /a <msi> /qn TARGETDIR=<empty temp dir> /l*v <log>
```

Exit 0, no elevation prompt. Extracted: `PFiles\Photo Mapper\photo-mapper.exe` and the administrative
copy of the `.msi`. Read from the MSI database:

- `File` table: `photo-mapper.exe` only.
- `Binary` table: `WixUIWixca` and six `WixUI_*` bitmaps and icons. `Icon` table: `ProductIcon`.
- A `LicenseAgreementDlg` exists whose text is WiX's "Lorem ipsum" placeholder. The generated
  `main.wxs` skips from the welcome dialog to the folder dialog. It is not a notice.

Install scope in `main.wxs` is `perMachine`.

### NSIS

7-Zip is not installed and nothing was added, so **the setup file was not extracted**. This is read
from the generated `installer.nsi` and its includes:

- Installed files: `photo-mapper.exe` and a generated `uninstall.exe`. No resources or external
  binaries.
- `LICENSE` is empty, so there is no licence page.
- The script calls the `nsis_tauri_utils`, `NSISdl` and `System` plugins.
- Install mode is `currentUser`; compression is solid LZMA.

### WebView2

Neither installer embeds the WebView2 runtime or its bootstrapper (`downloadBootstrapper` mode). If
the runtime is missing, each is scripted to download the bootstrapper from Microsoft at install time.

## Candidate notice set

```powershell
cargo fetch --locked --manifest-path src-tauri\Cargo.toml
python tools/gen_licenses.py --platform windows --out <file>
python tools/check_bundle_crates.py <exe> --candidate <file>
```

- 577,848 bytes, 268 packages, 189 distinct texts. SHA-256
  `7533C2D6AAB8558C8C7E6D649B50FD0FF3B786BA7B1E14CE0680EE881FB21029`.
- Unavailable, no licence file, empty, unreadable, invalid UTF-8: 0 each.
- Upstream-repository text: 5. Standard text instead of the package's own: 1 (`selectors`). Emails
  replaced: 5.
- Crate check, both the `target\release` and the MSI-extracted executable: 65 crates seen, 0 missing,
  exit 0. As before, this is partial evidence.

## Still open

- Decide how the notice file ships (for example as a bundle resource, which would install it beside
  the executable) and add it, then repeat this inspection.
- The candidate set covers app dependencies only. Installer components (the NSIS stub and plugins,
  the WiX custom action library and UI images) are not in it, and their notice obligations were not
  assessed.
- The frontend bundle keeps a MapLibre `@license` line that links to the licence rather than carrying
  its text.
- The NSIS payload has not been verified by extraction.
- Installing, uninstalling, SmartScreen and Smart App Control behaviour were not tested.

## Rebuilt with notice resource (main fa50fff)

Same machine and commands, from a fresh clone of `fa50fffdd52bf2ecbccf4d6bf6ba22011873fe86`.
`npm ci` and the build succeeded and `git status` stayed clean. The installers were **not run or
installed**.

| File | Bytes | SHA-256 | Authenticode |
| --- | --- | --- | --- |
| `Photo Mapper_0.1.0_x64-setup.exe` (NSIS) | 3,022,401 | `CC0B4A0F23C6C4A257C2D6DE0A583672BF38E27066CBD6335F8217488A431D07` | NotSigned |
| `Photo Mapper_0.1.0_x64_en-US.msi` | 3,952,640 | `354B283B3C8A9054DAC99478847CEE07AB432E35A9A3D1F1C10E62EA98A6A6DC` | NotSigned |

- MSI: `msiexec /a` exited 0 and extracted `THIRD_PARTY_LICENSES.txt` beside `photo-mapper.exe` in
  `PFiles\Photo Mapper`. It is 1,073,891 bytes with SHA-256
  `335A5EDEA1F77FFEA47D370C54E80EDB08E21739C18A6F66CC3627395DD6F9CF`, equal to the repository file.
  The extracted executable is also NotSigned.
- NSIS: the generated `x64\installer.nsi` installs the repository file as
  `THIRD_PARTY_LICENSES.txt` under "Copy resources" and deletes it on uninstall. The setup file was
  not extracted.
- This shows the file is packaged, not that it is sufficient. Its own header calls it a "PARTIAL,
  REDACTED REVIEW COPY" and "NOT a distribution notice". It is not the Windows candidate set above,
  and `gen_licenses.py --check` was not run.
