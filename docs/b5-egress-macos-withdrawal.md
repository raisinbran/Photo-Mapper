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

## Throttled rerun, 2026-12-13 UTC

**PASS for the three qualifying withdrawal and revival observations.**
Each time, two more PNGs appeared after the first off reading. The same
two connections remained open with unchanged sampled counters after the
last completions. Re-enabling reused them and produced only zoom-4 PNGs.
Cache clearing was not repeated.

Fresh clone, main unchanged at the commit above. Built PR head
`6c14818212e5933a9e5eeea02c12ac6da7200a2a` by the same locked procedure
on macOS 27.0.1 (26A434), arm64. Clean tree, matching notices, ad-hoc
signature verified, expected Gatekeeper rejection. Executable SHA-256
`d74fda40d0171c078477378cfd2b8bc9f832a34c1bdb406b3e42c2d152aa25f0`.

**0 — PASS.** At 08:36:37 both tools matched the same curl socket to
example.com (HTTP 200, 162 ms, 3978 bytes in and 530 out sampled).

**1 — PASS.** Resolved tile.openstreetmap.org immediately before loading
a temporary PF anchor. One shared dnctl pipe limited inbound and outbound
TCP traffic on remote port 443 for the resolved IPv4 and IPv6 addresses
to 64 kbit/s. Only the IPv6 peer appeared in the app samples. IP matching
can also affect other HTTPS traffic sharing those addresses. No interception
or TLS changes. Removed the anchor rules and pipe and released the PF enable
reference. The before and after snapshots matched exactly.

| State | Before | After |
|---|---|---|
| PF / starter references | Disabled / none | Disabled / none |
| Filter and scrub | Empty filter anchor and system scrub anchor | Same |
| NAT, redirect, dummynet | System anchor points only | Same |
| Pipes | None | None |

Each launch used a new empty temporary profile, built-in synthetic points
and the foreground release window. Same external tools and process scope
as above. Median intervals were 52 ms for sqlite3 -readonly plus cache
enumeration, 122 ms for lsof and 302 ms for nettop in the qualifying runs.
The first attempt used 77 ms TCP sampling. Only the app showed sockets.
Times below omit 08 hours. Settings time marks dispatch of the click,
not the instant the view changed. Off is the first completed off sample.
The preceding on samples ended 50, 54 and 56 ms earlier respectively.

**2 — PASS in each qualifying run.** After the initial level loaded, zoomed
to uncached level 3. The last two completed nettop samples before Settings
showed increasing combined received bytes in every run. A and B identify
each run's two connections in ascending local port order.

| Run | Received bytes at last two sample times | Settings | Off | All files at off → settled | New PNGs while off and first seen |
|---|---|---|---|---|---|
| 1 | 106161 at 41:31.715 → 109010 at 41:32.016 | 41:32.312 | 41:33.016 | 38 → 42 | `3/4/2.png` 41:34.328, `3/5/4.png` 41:34.699 |
| 2 | 101470 at 42:22.614 → 104126 at 42:22.917 | 42:23.209 | 42:23.899 | 36 → 40 | `3/5/2.png` 42:24.853, `3/4/4.png` 42:25.057 |
| 3 | 108234 at 43:20.516 → 111697 at 43:20.821 | 43:21.055 | 43:21.723 | 38 → 42 | `3/4/4.png` 43:21.771, `3/6/4.png` 43:22.613 |

Each PNG has an expiry file. No new socket appeared while off. Cumulative
received/sent bytes below compare the first TCP sample after off with
the final change before re-enable. Both counters then stayed unchanged
in the samples until re-enable.

| Run | First TCP sample after off | A | B | Last change | On again |
|---|---|---|---|---|---|
| 1 | 41:33.222 | 57049/3910 → 66439/3910 | 59191/8134 → 60573/8498 | 41:34.731 | 41:42.166 |
| 2 | 42:24.133 | 62411/5548 → 67066/5548 | 48372/7946 → 52538/7946 | 42:25.334 | 42:32.464 |
| 3 | 43:21.731 | 64764/4398 → 66274/4398 | 53440/4008 → 59174/4008 | 43:22.637 | 43:29.240 |

**3 — PASS by file observation.** Zoomed in once while off, then enabled
maps. No further level-3 PNG appeared. Runs 1 and 2 each added only
`4/10/7.png` and `4/9/7.png`. Run 3 added 12 PNGs, all at level 4
(x 8 through 11, y 6 through 8).

**4 — PASS for observation.** Neither original socket disappeared on
re-enable. Both carried more bytes and remained visible until quit.
The last paired lsof readings were 41:47.345, 42:39.581 and 44:05.532
(5.2, 7.1 and 36.3 seconds after re-enable). The first empty readings
during quit were 41:47.492, 42:40.178 and 44:05.664. Exact TCP close
times are unknown.

**Earlier attempt — INCONCLUSIVE.** The last two pre-Settings readings
at 40:40.024 and 40:40.099 both showed 22768 received bytes before the
40:40.154 click. Initial level 2 was still loading. After off at 40:40.912,
`2/2/1.png` and `2/3/3.png` appeared. Only level 4 followed re-enable.
Replaced this attempt with a fresh run and used a longer TCP interval
to measure progress across gaps between packets.

Polling cannot prove request start times, distinguish queue cancellation
from a view change or rule out brief sockets and requests without a file
write. The results cover the observed windows only. Deleted all four
profiles, their matching WebKit stores and temporary measurement logs.
