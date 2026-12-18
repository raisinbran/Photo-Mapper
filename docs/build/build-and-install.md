# Build and install

Photo Mapper is built from source on the computer that will run it. There is no download or signed
installer yet. These steps build the app for Windows (x64) and macOS (Apple chip). The full procedure,
with tool checks and how to verify the result, is in
[docs/b4-build-procedure.md](../b4-build-procedure.md).

## What to install first

- [Node.js](https://nodejs.org/) with npm. Node 22 and 26 have been used.
- [Rust](https://rustup.rs/) with Cargo, 1.80 or newer.
- [Git](https://git-scm.com/).
- Windows: Microsoft C++ Build Tools (MSVC) and the WebView2 runtime.
- macOS: Xcode Command Line Tools (`xcode-select --install`).

Download each tool from its official site. The Tauri build tool comes with the project, so don't
install it separately.

## Get the code

```sh
git clone https://github.com/raisinbran/Photo-Mapper.git
cd Photo-Mapper
npm ci
npx tauri --version    # should print 2.13.0
```

## Windows (PowerShell)

```powershell
npx tauri build --no-bundle -- --locked
```

The app is `src-tauri\target\release\photo-mapper.exe`. Double-click it to run. A copy you built
yourself opens directly. It is not signed with a paid certificate.

To make installers instead (setup `.exe` and `.msi`):

```powershell
npx tauri build --bundles nsis,msi -- --locked
```

They land under `src-tauri\target\release\bundle\`. They have been built and inspected, but
installing from them has not been tested.

## macOS (Apple chip)

```sh
npx tauri build --bundles app -- --locked
```

The app is `src-tauri/target/release/bundle/macos/Photo Mapper.app`. Open it to run. A copy you built
yourself opens directly. It is not notarized and has no paid Apple signature.

To make a `.dmg` disk image instead:

```sh
npx tauri build --bundles app,dmg -- --locked
```

It lands in `src-tauri/target/release/bundle/dmg/`. It has been built and inspected, but installing
from it has not been tested.

## Linux (untested)

Linux is used only for automated checks and early trials, and these steps have not been tried end to
end. On Ubuntu or Debian, the build needs these packages first:

```sh
sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev \
  libayatana-appindicator3-dev libssl-dev build-essential pkg-config
```

After that, `npx tauri build -- --locked` should build the app and a `.deb` package under
`src-tauri/target/release/bundle/`.

## Good to know

- Don't use plain `cargo build --release`. It builds an app that looks for a development server.
- `--locked` stops the build instead of changing `src-tauri/Cargo.lock`. After a build,
  `git status` should show no changes.
- For developer commands (tests, hot reload), see the Commands section of [AGENTS.md](../../AGENTS.md).
