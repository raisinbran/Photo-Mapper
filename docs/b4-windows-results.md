# B4 Windows packaging check

Issue #13. One run on a developer Windows machine. Evidence is snapshots, not a security audit.

## Limits

- Mark-of-the-Web (MotW) was simulated by adding a `Zone.Identifier` stream (`ZoneId=3`) to a copy of the exe. A real browser download may differ.
- The downloaded-copy test stopped at the first prompt. The "Run" path was not exercised, so behaviour after approval is unknown, and SmartScreen reputation checks were not observed.
- Network data is a 30 s snapshot (7 samples, 5 s apart) of TCP/UDP endpoints. No packet capture, no DNS or SNI attribution.
- No installer was built or tested (`--no-bundle`). No code signing (no paid signing, per owner rule).
- One machine, one OS build. Nothing was installed or changed on it.

## Environment

| Item | Value |
| --- | --- |
| Commit | `bdd4b20d8b35645049c1b77809ffb17cce41c3f5` (origin/main, detached) |
| OS | Windows 11 Pro for Workstations, build 26300, x64 |
| Node / npm | v26.13.0 / 11.20.0 |
| Rust / Cargo | 1.99.1 / 1.99.1 |
| MSVC toolset | 14.44.35207 (Build Tools) |
| tauri-cli | 2.13.0 (`tauri` crate 2.13.0) |
| WebView2 runtime (registry `pv`) | 158.0.4370.61 (folders 158.0.4370.45 and 158.0.4370.61 present, system-wide install) |

## Build

- `npm ci`: about 12 s, 0 vulnerabilities reported.
- `npx tauri build --no-bundle`: about 159 s wall clock (Cargo reported 2m 31s), from a cold `target/`.
- Output `photo-mapper.exe`: 6,621,696 bytes (about 6.3 MiB), x64, Windows GUI subsystem.
- SHA-256: `D06049EB1C529FBC21C03F963D548F7D8D9A14B0CF5BB59FE9B6E2B715B26335`
  (a local build; not asserted to be reproducible).
- Authenticode status: `NotSigned`. File version `0.1.0`.

### Linked DLLs (`dumpbin /dependents`)

All are Windows system libraries or UCRT API sets. There is no `VCRUNTIME140`/`MSVCP140` dependency, so on the tested machine no Visual C++ redistributable was needed for these direct imports (indirect dependencies and other machines were not checked).

`shell32`, `combase`, `kernel32`, `comctl32`, `oleaut32`, `ole32`, `shlwapi`, `ntdll`, `bcryptprimitives`, `user32`, `gdi32`, `msimg32`, `dwmapi`, `advapi32`, `imm32`, `bcrypt`, `ws2_32`, and API sets `api-ms-win-core-synch-l1-2-0`, `api-ms-win-core-winrt-error-l1-1-0`, `api-ms-win-crt-{math,string,convert,heap,utility,time,runtime,stdio,locale}-l1-1-0`.

`WebView2Loader.dll` is not linked; the loader is statically linked or loaded at run time. WebView2 itself comes from the installed runtime.

## Launch (local build, isolated profile)

Launched with `PHOTO_MAPPER_PROFILE` pointing at an empty temp directory.

- No SmartScreen, Smart App Control or other policy dialog appeared.
- A window titled "Photo Mapper" appeared within 8 s.
- The process was still running at 35 s, with a WebView2 process tree under it (browser, GPU, network utility, one more utility, renderer, crashpad handler).
- Closing the main window exited the app, and no WebView2 processes remained for that profile.
- The WebView2 user-data folder was created inside the isolated profile.

## Downloaded-copy simulation

A copy of the exe in a separate temp folder got `[ZoneTransfer]` / `ZoneId=3`, then was started with `Start-Process`.

- The app did not start. A dialog titled **"Open File - Security Warning"** appeared, with the text: "The publisher could not be verified. Are you sure you want to run this software?" It showed Publisher "Unknown Publisher", Type "Application", and the buttons "Run" and "Cancel". The footer read: "This file does not have a valid digital signature that verifies its publisher. You should only run software from publishers you trust."
- This is the Windows attachment-execution prompt, not SmartScreen. I did not click Run. I used Cancel to dismiss the dialog so the shell was not left blocked. No process was started.
- Limit: this was a simulated Mark-of-the-Web, not a real download. A real download may behave differently, and behaviour after Run and any SmartScreen reputation check were not observed.

## Idle network snapshot (online maps off)

Seven samples over 30 s, covering the app process and its `msedgewebview2.exe` children for that profile.

- App process: no TCP connections and no UDP endpoints.
- UDP endpoints: none for any of the processes.
- WebView2 network-service utility process: one established TCP connection to a remote address on port 443 in 6 of 7 samples, plus a bound listener-style entry on the same local port with no remote. Nothing else.
- This connection is **unattributed**: the destination, host name, trigger and data flow are unknown. The address was not verified as belonging to anyone, and process ownership does not show that it is harmless or unrelated to the app. Whether the app triggers it, or whether it would occur with no app page loaded, was not isolated.
- No connection from the app's own process was seen in this window. Offline/privacy acceptance for the whole process tree stays **open**: it needs a capture that identifies destination, trigger and data flow, and a check of required offline behaviour. That investigation can be a separate task.

## Findings and follow-ups

1. Local release exe builds cleanly on current Windows with MSVC, is small, and on the tested machine its direct DLL imports needed no VC++ redistributable (indirect dependencies and other machines were not checked).
2. It runs without any policy dialog when built locally, but a copy with a simulated Mark-of-the-Web (a Zone.Identifier stream written locally, not a real download) triggered an "Unknown Publisher" prompt. A real download may behave differently, and behaviour after Run and any SmartScreen reputation check were not observed. Do not tell testers what a real download will do until that is checked.
3. WebView2 runtime must be present. It was already installed here (158.0.4370.61). Behaviour on a machine without it was not tested.
4. The WebView2 background connection should be confirmed with a packet capture or firewall log if the "no network by default" claim is to be made for the whole process tree, not only the app process.

## Follow-up: WebView2 port-443 connection attribution (idle, online maps off)

Follow-up to the "unattributed" connection above. Non-invasive only: no admin tools, no packet capture, no firewall or security changes, no installs. Evidence is polling snapshots, not packet capture.

### Method and limits

- Fresh `--no-bundle` build of `origin/main` at `e258c62` (SHA-256 `98F76A4CBE33E059C612111678CAB3E32911898D05B72BF6D3AED4FF61F79B41`, 6,621,696 bytes, local build, not asserted to be reproducible). Same machine, OS build and WebView2 runtime as above.
- Each run used a new, empty `PHOTO_MAPPER_PROFILE` temp directory and a 61 s window with online maps off (default). The app was launched idle and not touched.
- Sampling: `Get-NetTCPConnection` and `Get-NetUDPEndpoint`, filtered to the app process and every `msedgewebview2.exe` whose command line contains that run's profile directory. Process types came from the command line (`--type=`, `--utility-sub-type=`) via `Get-CimInstance Win32_Process`. Samples at roughly 1 s intervals for the first 10 s, then roughly 2 s. In practice the process query made each cycle 1.5 to 2.5 s, so the interval was not exactly 2 s. The first sample was at about 0.2 s, when only 2 processes existed; the next was at 2.6 to 2.8 s with the full 7-process tree.
- Connections shorter than the interval, or opened and closed between samples, could be missed. Connections in a closed state are owned by no process on Windows and would not be attributed to the tree.
- `Get-DnsClientCache` was read (not cleared) before and after every run.
- No reverse DNS lookup and no external WHOIS/RDAP lookup was made, because no remote address was observed in this follow-up (see below). No external lookup was performed by this investigation. This says nothing about traffic the app or WebView2 may have sent on its own, which snapshots could not rule out.
- Run A (default): 5 runs. Run B (control): 2 runs with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--disable-background-networking --disable-component-update --disable-sync --disable-default-apps"`. Run B did not check that the runtime honoured those flags (for example by reading the process command lines for them). Too few runs to estimate rates.
- No SmartScreen, Defender, firewall or other security prompt appeared in any run.

### Process tree (all runs)

Seven processes: the app, and six `msedgewebview2.exe` of types `browser`, `gpu-process`, `renderer`, `utility` (network service, `network.mojom.NetworkService`), `utility` (storage service, `storage.mojom.StorageService`) and `crashpad-handler`.

### Results

| Run | Env | Samples | TCP seen | UDP seen |
| --- | --- | --- | --- | --- |
| A1 | default | 27 | none | network service, `0.0.0.0` bound, no remote, in 14 samples (2.8 s to 29.4 s) |
| A2 | default | 28 | none | none |
| A3 | default | 28 | none | none |
| A4 | default | 28 | none | network service, `0.0.0.0` bound, no remote, in 15 samples (2.6 s to 30.3 s) |
| A5 | default | 28 | none | none |
| B1 | control flags | 28 | none | none |
| B2 | control flags | 28 | none | none |

- **The earlier TCP port-443 connection did not reproduce in any of the 7 runs.** Its remote address, trigger and owner therefore remain unknown. It is still unattributed. A single earlier observation cannot be explained by these runs.
- The app's own process had no TCP connections and no UDP endpoints in any run.
- In 2 of 5 default runs the network-service process held an unconnected UDP socket bound to `0.0.0.0` on an ephemeral port for roughly 27 s. A socket with no remote address shows no destination, so these snapshots cannot say what it is for or whether it sent anything. It did not appear in the 2 control runs, but 2 of 5 versus 0 of 2 is too little data to say the flags had any effect.
- DNS client cache: no new entries appeared in any run, so there was no host name to associate with any process in the tree. This does not show that no lookup happened (a cache read would not show short-lived entries or lookups that do not use the system cache).
- Because no remote address was seen, no hostname or ownership evidence exists. This report does not claim the earlier connection, or the UDP socket, is harmless, Microsoft-owned or unrelated to the app.

### Status

- The earlier 443 connection: **still unattributed.** One earlier observation, 0 of 7 reproductions.
- Control comparison: **inconclusive** (the connection did not occur in the default runs, so there was nothing for the flags to remove).
- Offline-privacy acceptance for the WebView2 process tree: **stays open.** Closing it needs a capture that identifies destination, trigger and data flow, ideally taken while the connection is occurring. Possible next steps, each needing explicit approval because they exceed the non-invasive scope: a Windows Firewall log or an ETW/packet capture (admin), a longer idle observation, and a run just after a WebView2 runtime update. The last is only a hypothesis from the two runtime folders noted in the Environment table, not something this follow-up tested.
