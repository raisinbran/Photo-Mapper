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
2. It runs without any policy dialog when built locally, but a copy with a simulated Mark-of-the-Web (a Zone.Identifier stream written locally, not a real download) triggered an "Unknown Publisher" prompt. A real download may behave differently, and behaviour after Run and any SmartScreen reputation check were not observed. A real download was tested on 2026-12-07 (see `b4-real-download-results.md`): SmartScreen blocks it with More info > Run anyway.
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

## Follow-up: truncated packet capture of the idle process tree (online maps off)

Follow-up to the 443 connection that the previous section could not attribute. This one used the built-in `pktmon` (admin) with a 64-byte packet snapshot (`--pkt-size 64`). That option truncates each packet to 64 bytes; it does not strip payloads, so short packets can include payload bytes, and the capture is host-wide, so it may have collected truncated packets of unrelated processes. Only remote IP, port, protocol and packet counts for traffic matching the sampled process-tree ports were extracted and analyzed; raw captures were deleted and never committed. Evidence is a capture of a few runs on one machine. It is not a security audit.

### What was done

- Local `--no-bundle` build of `origin/main` at `bcfb020` (6,621,696 bytes, SHA-256 `8C1D6FCDF8E9F25E709EF3E6AD75CC87421B8DAE26598527EE5B09AA54D0F0CB`). The exe was built after that commit was checked out. It was not rebuilt just before these runs.
- 5 idle runs of 90 s, each with a new empty `PHOTO_MAPPER_PROFILE` temp folder and online maps off (the default). The app was launched and not touched.
- Capture: `pktmon start --capture --pkt-size 64`, all components, no filter. This truncates each packet to its first 64 bytes; truncation does not strip payloads, so short packets can include payload bytes. It is host-wide, so other programs' packets are in it. Raw captures and text conversions were deleted after analysis and never committed.
- Elevation: a helper script started with elevation ran only `pktmon start`, `pktmon stop`, `pktmon etl2txt` and, at the end, `pktmon reset`. No firewall, Defender, adapter, proxy, DNS or logging setting was changed and nothing was installed.
- Sampling: about every 0.5 to 1.5 s, `Get-NetTCPConnection` and `Get-NetUDPEndpoint` for the app and every `msedgewebview2.exe` whose command line contained that run's profile folder, plus `Win32_Process` command lines.
- Attribution rule: from the converted text I kept only packets whose source or destination port equalled a local port sampled for that process tree in that run, and recorded remote IP:port, protocol, direction and packet counts. This is a port match, not process attribution. Another program that happened to use the same port number in the same run would be counted. No flow-level link to the process was available from `pktmon`.
- Packet counts below are the highest count at any single `pktmon` component, because one packet is logged at several components. They are approximate.
- Reverse DNS (`Resolve-DnsName` PTR) was run for each remote IP seen. A PTR query can send the address to the configured DNS resolver over the network, so those queries were external traffic. The DNS client cache was read, not cleared. No WHOIS/RDAP lookup was made during the capture session itself (a registry lookup was made later, from another machine; see below).

### Process tree

Same as before in all 5 runs: the app, plus six `msedgewebview2.exe` (browser, gpu-process, renderer, two utility processes `network.mojom.NetworkService` and `storage.mojom.StorageService`, crashpad-handler). Only the network-service utility process owned any sampled TCP/UDP endpoint. The app process owned none. The effective flags (names only) included `--disable-features`, `--embedded-browser-webview`, `--user-data-dir`. No `--disable-background-networking`, `--disable-component-update`, `--proxy-*` or `--enable-features` flag was present. The values of `--disable-features` were not recorded.

### Results

Sampled endpoints of the network-service utility process, and remote endpoints that matched them in the capture:

| Run | Sampled TCP to a remote | Sampled UDP socket | Remote endpoints with matching packets (approx. packets in / out) |
| --- | --- | --- | --- |
| 1 | `150.171.28.11:443` Established, seen 60 s to 88 s; one `SynSent` to `52.123.249.192:443` in the first sample (t=0) | unconnected, seen 0 s to 30 s | TCP `150.171.28.11:443` (38 / 28); TCP `52.123.249.192:443` (16 / 12); UDP `52.123.249.192:443` (26 / 26) |
| 2 | `150.171.27.11:443` Established, 60 s to 89 s | unconnected, seen 0 s to 30 s | TCP `150.171.27.11:443` (38 / 26); UDP `52.123.249.181:443` (26 / 26) |
| 3 | `150.171.28.11:443` Established, 60 s to 89 s | none seen | TCP `150.171.28.11:443` (38 / 28) |
| 4 | `150.171.28.11:443` Established, 60 s to 89 s | unconnected, seen 2 s to 29 s | TCP `150.171.28.11:443` (39 / 28); UDP `52.123.249.154:443` (26 / 26) |
| 5 | `150.171.27.11:443` Established, 60 s to 89 s | unconnected, seen 0 s to 29 s | TCP `150.171.27.11:443` (38 / 28); UDP `52.123.249.150:443` (26 / 28) |

What was observed:

- **Remote addresses did appear in all 5 idle runs.** With online maps off and no user action, the WebView2 network-service process had a TCP connection to port 443 on `150.171.27.11` or `150.171.28.11` in every run. A port-443 connection of the kind seen earlier appeared in 5 of 5 runs, first sampled about 60 s after launch.
- In 4 of 5 runs a UDP socket in the same process, with no remote address in the sample, was followed in the capture by packets in both directions between that local port and one `52.123.249.x:443` address. In run 1 a TCP connection attempt to the same `52.123.249.192:443` also appeared. UDP on port 443 is commonly QUIC, but the truncated capture was not analyzed for the protocol.
- These are small packet counts (tens). Payload and host names (SNI) were not analyzed and total byte counts were not reported (the capture may contain some of those bytes), so the content, purpose and trigger are unknown. The 60 s timing and the early UDP exchange are observations, not explanations.
- Reverse DNS returned no PTR record for any of the 6 addresses. The DNS client cache held no entry for them. Nothing in this run shows who operates these addresses (PTR queries were made, and no WHOIS/RDAP lookup was made during the capture). They are **unattributed** by the capture itself. This report does not call this traffic harmless, Microsoft-owned or unrelated to the app.
- The previous section's runs (A and B) did not see this connection in 7 of 7 runs and sampled 61 s each. These runs lasted 90 s and saw it at about 60 s, which fits a late-starting connection, but the earlier runs may also have differed in other ways (build, time of day, network). Whether the original observation was the same connection is not shown.

### Not done

- The planned run that imports 3 synthetic EXIF-GPS JPEGs through the UI, opens a preview, quits and restarts with the same profile was **not run**. It needs desktop control of the app, and the access request was not answered. Import, preview and restart traffic and persistence are therefore not observed.
- No run with online maps on, and no run with the WebView2 flags that disable background networking.

### Process notes

- Elevation on this PC is silent: `ConsentPromptBehaviorAdmin=0`, so a UAC prompt is not a safeguard here. The elevated launch of the capture helper showed no prompt.
- An earlier attempt finished 3 idle captures and then stopped. Those captures were deleted without being analysed, so they carry no results. `pktmon reset` had not been run after that stop. This run's helper ran `pktmon stop` after every run and `pktmon reset` at the end. The helper's log then read "All counters reset to 0." and "Packet Monitor is not running."

### Status

- Offline-privacy acceptance for the WebView2 process tree stays **open**. The idle tree contacts remote addresses on port 443 on this machine, and destination ownership, trigger and data are unknown.
- Limits: truncated (64-byte) host-wide capture, only matching traffic analyzed, port-matched attribution, polling snapshots, 5 runs on one machine and one WebView2 runtime build, 90 s per run, and the earlier connection may not be the same one.
- Registry lookup (owner authorized, done afterwards from a separate machine): ARIN RDAP for `150.171.28.11` returned Microsoft Corporation, `150.171.0.0/16`, direct allocation; `52.123.249.192` returned Microsoft Corporation, `52.120.0.0/14`, direct allocation. The other four observed addresses fall in the same two registered ranges (`150.171.27.11` in `150.171.0.0/16`; `52.123.249.150`, `.154` and `.181` in `52.120.0.0/14`) but were not queried one by one. Only IP addresses were sent. This shows who the address blocks are registered to, not which Microsoft service answered, what triggered the traffic, or what data it carried, and it does not show the traffic is harmless or unrelated to the app. The traffic stays unexplained.
- Next steps, each needing explicit approval: try the WebView2 flags that disable background networking and component updates and check whether the connection disappears, capture a longer idle period and the import flow, and attribute traffic per process (for example ETW network events), then confirm required offline behaviour.

## Follow-up: UI import run and WebView2 flag control (truncated capture)

Same method and limits as the previous section: built-in `pktmon` (admin) with `--pkt-size 64`, a host-wide capture that is truncated to 64 bytes per packet, not header-only, so it can contain payload bytes and unrelated host traffic. Only remote IP, port, protocol and packet counts for traffic whose port matched a sampled local port of the app's process tree were extracted. Raw captures and text conversions were deleted and never committed. Matching ports against a truncated capture is not true per-process attribution: another program using the same port number in the same window would be counted. No PTR, WHOIS or RDAP lookup was made in this follow-up.

### What was done

- Build: `--no-bundle` build of `origin/claude/b4-webview2-capture` at `e1c6d1b` (6,621,696 bytes, SHA-256 `1C8C1781EE857A32FAAEE73DF60B5E1912FB33722F5CB8D390B8ACE87746405F`). It differs from the previous section's build (`bcfb020`).
- Every run used a new existing isolated `PHOTO_MAPPER_PROFILE` folder in the temp directory and online maps off (the default).
- Sampling about every 0.5 s plus the query time (so roughly 1 s per cycle): `Get-NetTCPConnection` and `Get-NetUDPEndpoint` for the app and every `msedgewebview2.exe` whose command line contained the run's profile folder, and `Win32_Process` command lines. Offsets below are seconds from sampler start; the app was launched about 2 s after it.
- Elevation was a helper started with elevation by BC's authorization in the thread, running only `pktmon start`, `stop`, `etl2txt` and `reset`. No firewall, Defender, adapter, proxy, DNS or logging setting was changed and nothing was installed. No security prompt appeared.
- Packet counts are the highest count at any single `pktmon` component for TCP lines, approximate.

### Run A: import, preview, quit and restart (about 7 minutes of capture)

The run did not go cleanly, so it is a messy observation, not a controlled one:

- 3 synthetic EXIF-GPS JPEGs (64x48, made on the spot, no real photos) were imported through the native picker from a temp folder. The first import took one file; a second took two. The library then showed 3 photos with locations, and a preview of one opened.
- My first attempt to quit and restart left the first app instance running (cause not investigated). A relaunch with the same profile and one launched without the profile (through the desktop-control tool, so it used the default profile and showed the 1000 fixture points) ran at the same time, so up to 3 app instances overlapped for about 50 s (sampler offsets about 193 s to 241 s). All three were then closed with a normal window-close request.
- After that restart the app showed fixture points and the profile database held 0 photo rows (read from a copy of the database files). The earlier imports were not there; why is unknown and was not investigated. I imported all 3 again ("3 new photos added"), closed the window, read the database copy again (3 photo rows), restarted with the same profile and the list showed the same 3 photos. So persistence across a clean quit and restart held on the second attempt. The first attempt's loss is unexplained and is left open.
- The sampler followed only the profile's WebView2 processes and, for the app, any process of that exe, so the default-profile instance's WebView2 processes were not sampled. Its traffic, if any, is in the host-wide capture.

Remote endpoints sampled for the profile's network-service process:

| Remote | Sampled TCP state and offsets | Matching capture packets (TCP, approx. out / in) |
| --- | --- | --- |
| `150.171.27.11:443` | first tree: Established 63 s to 241 s; second tree (started 256 s): Established 316 s to 407 s | about 91 / 103 |
| `199.232.214.172:80` | first tree only: Established 148 s to 241 s | about 134 / 3,077 |

- The port-443 connection to `150.171.27.11` appeared about 61 s after each of the two profile-A app starts that had a network-service process I could sample, matching the idle runs in the previous section.
- The port-80 connection to `199.232.214.172` was new: it was not in the 5 idle default runs. It began about 146 s after launch, which was around when I was in the import and preview steps, but I did not timestamp UI actions, so no link to import or preview is established. It carried far more inbound packets than the 443 connection (thousands, truncated, so sizes and content are unknown). Its purpose, owner and trigger are unknown. The previous section's registry lookup covers only the `150.171.0.0/16` and `52.120.0.0/14` blocks, not this address.
- No UDP endpoint was sampled for the tree in this run. The capture also matched a UDP multicast send to `239.255.255.250:3702` on a port equal to a sampled local port. Since the tree had no sampled UDP socket, this is probably a port-number coincidence with another program, but that is not shown.
- The converted capture text listed a second set of matching lines at exactly twice the TCP counts for the same remotes. I read those as duplicate header lines of the same packets (no UDP endpoint was sampled), not as UDP traffic, but did not verify that.

### Runs B1 to B3: idle 90 s with flags

Env `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--disable-background-networking --disable-component-update --disable-sync --disable-default-apps"`, online maps off, app launched and not touched, sampler about 97 s each.

| Process type | All four flags on its command line? |
| --- | --- |
| `browser` | yes (3 of 3 runs) |
| `gpu-process`, `renderer`, both `utility` (network, storage), `crashpad-handler` | no (3 of 3 runs) |
| app | no (the app does not take WebView2 flags) |

Whether child processes honour the flags without carrying them on their command lines was not checked.

| Run | TCP/UDP endpoints sampled for the tree | Port-443 TCP at about 60 s | UDP exchange |
| --- | --- | --- | --- |
| B1 | none | not seen | not seen |
| B2 | none | not seen | not seen |
| B3 | none | not seen | not seen |

- In these 3 runs no remote TCP connection and no UDP endpoint was sampled for the tree at all, so there was no port to match and the capture analysis had nothing to extract. The capture was not scanned for unrelated traffic.
- Previous section: the port-443 connection appeared in 5 of 5 default idle runs and a UDP exchange in 4 of 5. With the flags it appeared in 0 of 3. That is a difference in this small sample (8 runs, one machine, one runtime), and the two sections used different builds, times of day and networks. It does not show which flag, if any, matters, that the flags remove all background traffic, or that the connection is harmless. These flags are not proposed as a production fix.
- Polling snapshots can miss short connections, and the capture saw nothing to match.

### Status

- Offline-privacy acceptance for the WebView2 process tree stays **open.** The default tree still connects to `150.171.27.11:443` about 60 s after launch, including after an import and restart, and a port-80 connection to `199.232.214.172` was seen once during the import run. Ownership, trigger and data are unknown for the latter.
- Limits: truncated (64-byte) host-wide capture, port-matched attribution, polling snapshots, one machine and one WebView2 runtime, one messy UI run, 3 flag runs, and different builds between sections.
- Open items: why the first import did not persist across the multi-instance restart; what the port-80 connection is; whether the flags or something else explains the missing connection; a per-process method such as ETW network events.
