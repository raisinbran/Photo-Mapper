# Windows WebView2 traffic attribution (issue #142)

**INCONCLUSIVE.** The TCP sampler saw the known connection. The DNS Client log was disabled, so it could not corroborate the lookup. The positive control required both. Measurement stopped before either application launched. This run neither attributes earlier WebView2 traffic nor establishes offline privacy. R10 remains open.

## Build and environment

- Fresh clone of main at `14ff7295163c8164ff23690887f9e9d8b545423b`, Photo Mapper 0.4.0. Windows 11 x64 26H2 build 26300.10248. Installed WebView2 executable version 158.0.4370.61. No runtime process launched for this test.
- Node 26.13.0, npm 11.20.0, Cargo 1.99.1. Ran `npm ci`, verified `npx tauri --version` returned `tauri-cli 2.13.0`, then ran `npx tauri build --no-bundle -- --locked`.
- Release `photo-mapper.exe` SHA-256 `348B396C9A4AC537366C8CCA1F7D3C053D93D4DB1C421758A464BAE09FE3CCCA`.

## Positive control

An unelevated PowerShell observer started one dedicated Windows PowerShell child and recorded its PID and start time in memory. After a two-second delay the child called TCP Connect with the hostname `example.com` and port 443, held the socket for four seconds, disposed it and exited successfully. The observer measured 7.38 seconds from just before launch to child exit.

| Scenario | Result | Observation and limits |
| --- | --- | --- |
| TCP visibility | PASS | 13 Get-NetTCPConnection polls with a 125 ms sleep between polls. Filtered to the child PID, Established state, remote port 443 and creation time at or after process start. Eight polls saw the one connection (one distinct local port). This does not establish sensitivity to shorter connections or measure bytes. |
| DNS visibility | FAIL | Zero matching Microsoft-Windows-DNS-Client/Operational events for the child PID, lifetime and query name example.com. The channel was disabled before and after the probe. The hostname resolved sufficiently to connect, but a cache hit, an on-wire lookup and resolver activity under a different PID cannot be distinguished here. |
| Combined instrumentation | FAIL | The required independent DNS observation was missing. This is an instrumentation failure. No app defect was tested or demonstrated. |

## Scenarios skipped at the stop point

Each row below has zero launches and zero seconds of observation. Traffic counts are unavailable.

| Scenario | Result | Missing evidence |
| --- | --- | --- |
| Local static WebView2 control | NOT RUN | No throwaway control built or launched. |
| Three matched pairs, planned 180 seconds per launch | NOT RUN | No fresh or reopened profile comparisons, process trees, TCP or UDP samples, or DNS names for either app. |
| Separate Default NetLog launch | NOT RUN | No flag verification, events, initiators, hostnames, protocol counts or timing. |
| Event 5156 pair | NOT RUN | The authorization step was never reached. No audit settings changed. |

There are no WebView2 connections from this trial to classify as shared or specific to Photo Mapper. No service or payload can be inferred. Before repeating, establish a permitted DNS observation method that passes the same positive control.

## Cleanup

The probe retained counts in memory only and closed its socket. No raw capture files, NetLog, profiles, control project or JPEG fixtures were created, so none required deletion. Online maps were never enabled. No system logging, security or audit policy was changed.
