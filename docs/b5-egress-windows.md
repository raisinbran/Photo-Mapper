# Windows network egress check (issue #100, 2026-12-12)

Process-level check of which remote connections Photo Mapper and its WebView2 processes make, on a Windows machine. Synthetic data only. One session, unelevated tools, no packet capture. These are observations from one run, not a security audit.

## What was tested

- `main` at `bc27311e97c9e8d82c5f8fe9843d60d7a4c76661`, built in a fresh clone with `npx tauri build --no-bundle` (unsigned release exe, app version 0.2.0).
- Windows 11 build 26300, x64. WebView2 runtime 158.0.4370.61.
- An isolated profile: `PHOTO_MAPPER_PROFILE` pointing at an empty folder inside the OS temp directory. The app reported "Isolated temporary profile" in Settings, and its WebView2 processes had their `--user-data-dir` inside that folder. No normal Photo Mapper data was touched.
- Three fabricated JPEGs (1x1 pixel, hand-built EXIF GPS tags for three well-known coordinates), imported through the app's own Import picker. "3 photos in the library, 3 with a location."
- The app was driven through its window (accessibility actions and window messages); it was in front for the map checks.

## Method

A PowerShell loop sampled every 1 to 2 seconds: the app process (`photo-mapper.exe`) plus every descendant process (all of its `msedgewebview2.exe` children, found by parent process id), and listed each TCP connection (`Get-NetTCPConnection`) whose owning process is in that set and whose remote address is not loopback. Each distinct process and remote endpoint was logged with first and last time seen. `Get-NetTCPConnection -OwningProcess` also gives each connection's creation time, which was read separately for the connections that stayed open. Remote names were resolved with `Resolve-DnsName`.

Limits: this sees TCP connections only, not UDP or traffic volume, and it cannot see the host name a WebView2 connection was made for (no capture, no admin). A sampler that lists endpoints once cannot tell a second connection to an endpoint it has already seen from the first; creation times were used where that mattered.

## Results

| # | Check | Result |
| --- | --- | --- |
| 1 | Online maps OFF, import, open map, 60 s | **Observed: none.** No non-loopback TCP connection from the app or any WebView2 child in 30 samples of the sampled process tree |
| 2 | Online maps ON, zoom in and out | **Pass.** One remote endpoint from the app process: `146.75.93.91:443`, which is what `tile.openstreetmap.org` resolves to (Fastly). Two connections, both owned by `photo-mapper.exe`, not by a WebView2 process. See the WebView2 note below |
| 3 | Switch online maps OFF while tiles load | **Inconclusive for the withdrawal race.** No connection with a later creation time was observed after the switch-off. The two tile connections had been created about 6 s before it and were still established at the end of the 150 s run (2.5 minutes after the switch-off); their activity is unknown, because traffic volume was not measured and 1 to 2 s polling cannot rule out a connection that opened and closed between samples. Whether a request was in flight at the switch-off was not shown |
| 4 | Backup with maps ON, restore, restart | **Observed: maps came back off, no tile connection.** See below |

### Check 3 detail

- Zoom actions at about 02:23:01 to 02:23:04 (session clock); both tile connections created 02:23:01; checkbox cleared about 02:23:07.
- Seen to the end of sampling at 02:25:31: the same two established connections to the tile host. No other endpoint, and no connection with a later creation time.
- So the two tile connections stay established for at least 2.5 minutes after the setting is turned off, activity unknown. The Mac run saw the same pattern. They belong to the app process's own HTTP client, which is where the tile requests are made.

### Check 4 detail

- The backup was written with online maps ON; the backup file's `setting` table held `online_maps = on`.
- After choosing the backup in Settings (restore staged): the profile folder held `restore-pending.sqlite3` next to the live library. The `restore-consent-reset` marker file did **not** exist. The pending copy already had `online_maps = off`, while the live library still had `on`.
- After the app was stopped and started again: the pending file was gone, the old library had been moved to a `previous-<timestamp>` folder, the new `library.sqlite3` had `online_maps = off`, and the `restore-consent-reset` marker file did **not** exist. The marker is only meant to exist briefly during the apply, so this is consistent with the design; its existence mid-apply was not observed.
- The map after restart was blank (no tiles) even after three zoom-ins, and sampling for 75 s from launch observed **no connection to the tile host** and none from the app process.

### WebView2 connections to a Microsoft address (the B4 finding)

The earlier B4 finding was an unattributed port-443 connection from a WebView2 process at startup. It appears here too:

- After the restart (online maps OFF), `msedgewebview2.exe` (the WebView2 browser process for the isolated profile) held an established connection to `52.96.104.226:443` from about 6 s after launch until sampling ended at 75 s. Its network-service child process also held a short connection (about 15 s) to an IPv6 address `2620:1ec:33::11` on port 443.
- In check 2 (maps ON) the browser process held a connection to `52.96.57.114:443` from the start of sampling to its end (88 s), and it was gone by the next sample. Checks 1 and 3 saw none.
- The addresses have no reverse DNS and are not in the DNS cache. By the first octets they look like Microsoft-operated ranges, but that was not confirmed with a registry lookup, and the host name behind them is unknown without a packet capture. They were observed with online maps both on and off, including the run that did nothing but restart the app. Owning process and address do not establish what started them, which service they reach or what they carry; their cause remains unknown.
- They are owned by WebView2's own processes, not by `photo-mapper.exe`. The app process held no sampled connection with maps off. Whether the WebView2 runtime's background connection can be switched off with a documented option was not investigated.

So "no remote connections with maps off" was observed for the app process in every sampled run, but not for the WebView2 processes during the restart run, and they also held a connection in one maps-on run.

## Other observations

- The restore picker and the backup folder picker are native dialogs. Choosing "Select Folder" with an empty folder box chose the dialog's starting folder (Documents) and the backup was written there. That is the picker's normal behaviour, noted because it happened during this test; the file held synthetic data only and was moved into the test folder.
- After clicking the window's Close button, the `photo-mapper.exe` process was still running 10 s later, with no window, and had to be stopped by process id. B4 saw the app exit on close. This run had a restore staged, and the close was an accessibility "invoke" rather than a mouse click, so it is not established that normal closing behaves differently. Not investigated further.
- The app starts with 1000 synthetic "Fixture points" on a fresh profile; they were replaced by the imported photos and the map showed only the three imported points.

## Not covered

- UDP, DNS lookups made by the WebView2 runtime, and traffic volume.
- The host names behind the Microsoft-range connections.
- Print-to-PDF and export flows.
- A machine without a WebView2 runtime, or on a restricted network.
- Anything over a longer period than a few minutes.
