# macOS tile withdrawal and cache clear (#142)

**Cache clear passed. Active withdrawal and queue handling remain inconclusive.**
In all three zooms, both TCP counters and cache growth settled before the first
read of off. No new connection appeared while off.

## Build and observation

Fresh main `14ff7295163c8164ff23690887f9e9d8b545423b`, macOS 27.0.1
(26A434), arm64, Photo Mapper 0.4.0, system WebKit. Node 22.23.5,
npm 10.9.9, Rust and Cargo 1.100.1. Ran `npm ci`, verified Tauri CLI
2.13.0 and ran `npx tauri build --bundles app -- --locked`. Clean tree,
matching bundled notice, strict deep signature verification passed.
Gatekeeper rejected the ad-hoc bundle as expected. Executable SHA-256
`c1dcb3c35b764d2df854ac1719057a83de324ca901ab2e27514f2c6cb04ca463`.

One launch with an empty temporary PHOTO_MAPPER_PROFILE. Used the enlarged
foreground window and built-in synthetic points. No photos imported.
Times are UTC on 2026-12-13. Sampling began at 08:15:19.887 before opt-in
and continued through exit around 08:16:38.7. This excludes startup.
Tracked the app and the GPU, WebContent and Networking processes that appeared
at launch. Only the app showed internet sockets.

- Read online_maps from setting with sqlite3 -readonly and counted files
  recursively in tiles-osm. Median interval 54 ms, maximum 311 ms.
- Sampled per-connection TCP bytes with nettop -x -m tcp -L 1 -n
  (median 80 ms, maximum 305 ms) and internet sockets with lsof -nP -i
  (median 125 ms, maximum 342 ms), filtered by process.
- Times mark sample completion. Off means first observed stored value,
  with file counting included in that sample. Polls can miss brief connections.
  TCP counters cannot identify HTTPS requests, queue entries or admission times.
  Leaving Map for Settings can itself stop requests. No interception, app
  changes, harness or security changes. Deleted the profile, matching WebKit
  store and temporary logs after quitting.

## Results

**0 — PASS.** At 07:53:52 both tools saw the same curl process and local
port for https://example.com (HTTP 200, 311 ms). nettop saw 321 outbound
bytes in one sample. The control demonstrates detection, not complete accounting.

**1 — INCONCLUSIVE.** Tile-only throttling was authorized but required an
interactive admin password. No network settings changed. The large-window
fallback produced short bursts that ended too soon.

**2 — INCONCLUSIVE in each run.** Enabled maps, zoomed into an uncached
level and switched off in Settings. A and B are the same two app TCP
connections to distinct IPv6 peers on port 443 throughout these runs.
Counters are cumulative bytes received/sent. Times below omit the hour (08).

| Run | On | Last counter change | First off | Files before zoom → off | A | B |
|---|---|---|---|---|---|---|
| 1 | 15:23.233 | 15:26.729 | 15:27.296 | 32 → 92 | 159859/6020 | 84256/3654 |
| 2 | 15:40.281 | 15:41.456 | 15:41.576 | 92 → 152 | 387241/9123 | 241597/6026 |
| 3 | 15:53.542 | 15:54.705 | 15:54.839 | 152 → 206 | 701315/12067 | 419067/8050 |

Last growth samples were 15:26.709, 15:41.462 and 15:54.677.
No growth observed while off. Up to two admitted downloads may finish.
These observations cannot establish whether any were running or waiting
at withdrawal or exclude a new request between samples.

**3 — INCONCLUSIVE.** An additional on/off cycle at 08:15:47.734–49.248
had no confirmed zoom, unchanged counters and 152 files. No backlog was
apparent. Without a demonstrated queue, revival of old work remains untested.

**4 — PASS.** With maps off, Settings reported deleting 103 tiles (1.0 MiB).
The 103 PNGs and 103 expiry files fell to 167 files during deletion and zero
by 08:16:02.191. Panning showed no base imagery. No new socket appeared.
After enable at 08:16:26.544 two new connections appeared, replacing A and B.
By 08:16:26.860 there were 40 files at zoom 5 only. The base map returned
and the new connections reached 157707 and 172701 received bytes.

**5 — PASS for the observation.** Both connections remained visible with
unchanged sampled counters during each off period, including the roughly
31.7 seconds after run 3 covering deletion and panning. This does not prove
absence of all network activity.
