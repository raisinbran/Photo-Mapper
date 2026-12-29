# B1 native verification (macOS first, then Windows)

Run these steps on the owner's own machines to check PR #12's shell in the native WebView. Everything
here is free and stays local. Never point the app at a real library: always use a temporary profile.

## macOS (Apple silicon)

### One-time setup

```sh
xcode-select --install                     # Apple command line tools, if missing
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
# Node 22 LTS from nodejs.org or an existing manager; check: node --version (needs >= 22.12)
```

### Build and check

Quit Safari, Mail and any other WebKit apps first; otherwise their WebKit helpers can be counted.

```sh
git clone https://github.com/raisinbran/Photo-Mapper.git && cd Photo-Mapper
git checkout claude/project-thread-civ89g   # PR #12 head; record: git rev-parse HEAD
npm ci && npm run check
(cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)
CARGO_BUILD_JOBS=4 npx tauri build --bundles app,dmg
python3 tools/measure_b1.py src-tauri/target/release/photo-mapper 3 | tee b1-macos.txt
du -sh "src-tauri/target/release/bundle/macos/Photo Mapper.app" src-tauri/target/release/bundle/dmg/*.dmg
sw_vers; sysctl -n machdep.cpu.brand_string; system_profiler SPDisplaysDataType | grep -E 'Chipset|Resolution|Refresh'
```

What the measurement shows:

- `rendered=` above 0: MapLibre's bundled worker started under `tauri://localhost` and built the
  clusters. 0 means the worker failed; open the app with `npx tauri dev`, right-click > Inspect
  Element, and copy the console error.
- `webgl2=true`, `launch_to_map_ms`, frame `p50/p95/max` (record the display refresh rate and
  scaling, since the frame floor is 8.3 ms at 120 Hz and 16.7 ms at 60 Hz).
- Memory: `rss` and `footprint` (phys_footprint, Activity Monitor's Memory column) summed over the
  app and the WebKit helpers that appeared after launch. The process names are listed; check that
  only `photo-mapper` and `com.apple.WebKit.*` appear.
- Open internet sockets after load: expect 0. This is a snapshot, not full egress proof.

### Manual checks (about 5 minutes)

Launch with a temporary profile: `PHOTO_MAPPER_PROFILE=$(mktemp -d) src-tauri/target/release/photo-mapper`

1. Map shows clusters with counts; click a cluster zooms in; click a point selects it in the list.
2. Click a list row: the map flies there with a ring. Arrow keys, Page Up/Down, Home/End move the
   selection; Enter flies the map. Tab reaches the scope buttons and the Flag button.
3. Flag a point, quit, relaunch with the same profile path: it is still flagged.
4. Resize the window to minimum and full screen: no layout break, map fills its card.
5. Switch macOS Appearance (System Settings > Appearance) between Light and Dark with Settings >
   Theme on System: the app and map follow without restart.
6. Settings > Run 5-second test: the result appears when Settings returns.
7. Turn Wi-Fi off and launch again: the app behaves the same.
8. Bad profile: `PHOTO_MAPPER_PROFILE=/tmp/does-not-exist src-tauri/target/release/photo-mapper`
   must stop at once, and `~/Library/Application Support/app.photomapper.desktop` must not be created.
9. Open the .dmg and launch the .app from it. Unsigned builds show a Gatekeeper warning; record
   the exact wording and the steps needed. Do not disable Gatekeeper globally.

## Windows (later)

Same steps in PowerShell with the Visual Studio Build Tools (C++ workload) and WebView2 (preinstalled
on Windows 11). `tools/measure_b1.py` does not yet support Windows memory; until it does, use Task
Manager's Details tab and add Memory (private working set) for `photo-mapper.exe` and every
`msedgewebview2.exe` whose command line contains the app's identifier. Record the WebView2 version
shown in Help > About > Details for bug reports > Web view (the `Edg/` part). Windows serves the app from
`http://tauri.localhost`, so the worker check (`rendered` > 0) matters there too.

## Report

Post on issue #9: head commit, OS and hardware, display refresh and scaling, toolchain versions
(`rustc -V`, `node -v`, `npx tauri info`), the `b1-macos.txt` output, bundle sizes, each manual check
as pass/fail with notes, and anything that could not be run.
