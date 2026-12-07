# B4 real-download test (2026-12-07)

Issue #13. One build, downloaded through a real browser on each OS, to see what a first-time user meets.
Build: commit 1544beb, GitHub Actions run 47875373226, a **push** to the temporary branch `claude/b4-dist-build`
(the workflow then also triggered on that branch; the merged `.github/workflows/dist-build.yml` is manual
`workflow_dispatch` only, with 3-day artifacts and read-only contents permission). Repository checks, not this
workflow, scan pull requests. The workflow is for synthetic test builds only and does not authorize public
distribution. The Mac app is ad-hoc signed (`signingIdentity "-"`); the Windows exe is unsigned. Each run used an
empty temporary profile (`PHOTO_MAPPER_PROFILE`) and imported nothing; both showed the synthetic "Fixture
points". The build log SHA-256 values matched the downloaded files.

## macOS (Apple silicon, macOS 27.0.1, Gatekeeper on, Chrome download)

- The app carried `com.apple.quarantine` from Chrome. `codesign --verify --deep --strict` passed; `spctl`
  said rejected (expected).
- First open: **"Photo Mapper" Not Opened**. "Apple could not verify "Photo Mapper" is free of malware that
  may harm your Mac or compromise your privacy." Buttons: Move to Trash (highlighted) and Done. Same wording
  as the simulated test.
- Override: System Settings > Privacy & Security > Open Anyway, then the user's password. The app launched
  (app-translocated) on the Fixture points. The wording of the Privacy & Security line and of any dialog
  between Open Anyway and the password prompt was not captured; right-click > Open was not tried.
- Finding: the temporary profile does not isolate the web view's own data on macOS. The run wrote
  `~/Library/WebKit/app.photomapper.desktop` (local storage with UI preferences: theme, list scope, show
  missing). No library data is involved, but a test run can share or change those preferences.

## Windows (Windows 11 Pro for Workstations 26H2, build 26300.9974; not Windows 10)

- Sophos Intercept X is the active antivirus and Smart App Control is off (not changed, so SAC behaviour is
  untested). The zip and exe carried `ZoneId=3` after the browser download and Extract All.
- First open: **"Windows protected your PC"**. "Microsoft Defender SmartScreen prevented an unrecognized app
  from starting. Running this app might put your PC at risk." Link "More info"; button "Don't run".
- After More info: the same text plus App: photo-mapper.exe, Publisher: Unknown publisher; buttons "Run
  anyway" and "Don't run".
- After Run anyway the app launched on the Fixture points; the internet mark was then gone from the exe.
- Data: the library and WebView2 data went to the temporary profile. The existing installed copy's
  `%LOCALAPPDATA%\app.photomapper.desktop` (197 files) and library were unchanged. No Defender or application
  log detections; the Sophos console was not checked. The browser used and whether it warned on download were
  not recorded.

## Reading

An ad-hoc signed Mac build and an unsigned Windows exe are both blocked at first open, and both can be run
through the OS's own override. Neither result says anything about other machines, other macOS or Windows
versions, Smart App Control, other antivirus products, or a SmartScreen reputation that may change with
download volume. Intel Macs, the `.app` as an installer, and an installer package were not tested. Nothing
here changes the project rule of no paid signing.

## Follow-ups

- macOS: the temporary profile does not isolate `~/Library/WebKit/app.photomapper.desktop` (UI preferences
  only). A fix (per-profile WebKit data store via `profile_identifier`, macOS 14+, derived from the profile path) is in the follow-up PR for isolated profiles; older macOS keeps the default store. Verified on macOS 27.0.1 with a raw binary and a bundled app: only a new `WebsiteDataStore/<uuid>` (the id derived from the profile path) was added; no existing WebKit or library file changed. macOS older than 14 was not tested. This result is not full B4 acceptance.
