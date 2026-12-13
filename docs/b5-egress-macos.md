# B5 native egress check, macOS (issue #100)

One run on a macOS machine (Apple silicon, macOS 27.0.1), 2026-12-12. Build: `main` at `8f832d3`, fresh clone, `npm ci`, `npx tauri build --no-bundle` (succeeded). Synthetic data only: three fabricated JPEGs (64x64, EXIF GPS at Paris, London and New York), no real photos. No elevation, no paid services. One machine and one session; these are observations, not a security audit.

## Method

- The release binary was wrapped in a temporary `.app` with its own bundle id so it could be driven through the window. It ran with `PHOTO_MAPPER_PROFILE` pointing at an empty folder inside the temp directory (a fresh profile; online maps off by default). The wrapper, profile, WebKit data and preferences were deleted afterwards.
- The three JPEGs were imported through the native Open panel, one at a time. The result read "3 photos in the library, 3 with a location".
- Sockets were watched from outside the app with `lsof -nP -i -a -p <pid>` and `nettop -x -m tcp -p <pid> -L 1 -n` (per-process byte counters), for the app process and for the three WebKit helpers (GPU, WebContent, Networking) that were started with it. The setting was read from the profile's `setting` table every ~50 ms, and the tile cache folder was counted, to time events.
- The window must be in front for the map to draw: a background window does not paint the map and requests no tiles (the same is true when it is covered). Checks 2 and 3 were run with the window in front.

## Results

| # | Check | Result |
| --- | --- | --- |
| 1 | Fresh profile, online maps off, photos imported, map open, 60 s | **Pass.** 12 rounds of `lsof` (every 5 s) over the app and the 3 helpers, 48 readings: no internet socket in any. `nettop -P -L 1` showed no connection rows. |
| 2 | Online maps on, pan and zoom | **Pass.** The only remote endpoint was `[2a04:4e42:2f::347]:443`, which is what `tile.openstreetmap.org` resolves to (a Fastly address; its A record is `151.101.201.91`). Two long-lived TLS connections, opened by the app process itself (the Rust tile client); the WebKit helpers never had a socket. No other host appeared. Tiles arrived in bursts of about one every 65 ms and were written to the profile's tile cache. |
| 3 | Turn online maps off while tiles are loading | **Inconclusive for the withdrawal race.** Last bytes received 01:18:16.106, setting stored as off at 01:18:16.434 (about 0.3 s later, poll resolution ~70 ms). After that, the sampled byte counters, cache file count and sockets did not change (watched for over 30 s), and no new tile connection was observed. Because the last bytes arrived before the switch, the run did not show that a request was still active when maps were turned off. See notes. |
| 4 | Back up with maps on, restore, restart | **Pass.** The backup file contained `online_maps = on`. After staging and restarting, the restored library read `online_maps = off`, with all 3 photos. A 45 s watch (9 rounds over the app and its 3 helpers): no internet socket; the map drew the photo markers with no base map. |

Restore marker (`restore-consent-reset`): not present after staging (before the restart) and not present after the restart. It was seen once, by a 10 ms poll of the profile folder, at the moment of the restart (the restore is applied during start-up), and it was gone by the time the window had drawn. The old library was kept in a `previous-<timestamp>` folder.

## Notes

- **Check 3 is not a clean isolation of the toggle.** The switch lives in Settings, so the map view is left a moment before the box is unticked. That may by itself have stopped the page requesting more tiles. Tile traffic had already stopped about 0.3 s before the setting was stored, so this run says nothing about how quickly the backend stops a request that is active at the switch; it only shows that nothing further was observed afterwards. The backend's own behaviour (a request admitted before withdrawal may finish; a queued one is dropped; a re-enable does not revive an old request) is covered by the unit tests in `tiles.rs` and was not re-measured here. Tile bursts last about 1.5 s on this network, which made a precise race hard to stage by hand.
- **Two HTTPS connections to the tile host stayed open after online maps were turned off** (still `ESTABLISHED` more than 30 s later, with unchanged sampled byte counters in `nettop`; that does not rule out traffic between samples). They belong to the app process's tile client. The socket to the host is not closed by the toggle. Whether to drop the pool on withdrawal is a product decision; the issue text says "no new tile connections", which this meets. They went away when the app quit.
- With online maps off the map drew the photo markers on a plain background. Cached tiles from earlier remained on disk and, per the Settings text, are not shown until maps are turned on again.
- The first launch with online maps off, and every later launch until the box was ticked, showed no internet sockets for the app or its helpers. The consent box is the only prompt (no separate dialog appeared).

## Not covered

- Windows (separate report).
- A packet capture or a proxy: results come from `lsof`/`nettop` polling at 50 ms to 5 s, so a connection shorter than the poll interval could be missed in checks 1 and 4. The per-process byte counters (checks 2 and 3) are cumulative for the TCP connections `nettop` listed; they are sampled, cover those connections only, and are not proof against every short-lived connection or other protocol.
- Other macOS versions, Intel, a proxy or VPN, IPv4-only networks.
