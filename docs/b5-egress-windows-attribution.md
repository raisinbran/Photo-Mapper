# Windows WebView2 traffic attribution (issue #142)

**INCONCLUSIVE for R10.** A static WebView2 page reproduced both external HTTP request categories seen in Photo Mapper's fresh-profile NetLog. The runtime can generate them without Photo Mapper. Two browser sockets to a destination seen only with the reopened app remain unattributed. No app-specific external request was established. The captures cannot exclude disclosure of app data.

First attempt stopped after TCP passed and the disabled DNS Client log yielded no matching event.

## Build and scope

- Main remained at `14ff7295163c8164ff23690887f9e9d8b545423b`. Reused the fresh-clone release after rechecking its SHA-256. Photo Mapper 0.4.0, Windows 11 x64 26H2 build 26300.10248, WebView2 158.0.4370.61 verified from each browser executable.
- Node 26.13.0, npm 11.20.0, Cargo 1.99.1. `npm ci`, `npx tauri --version` (tauri-cli 2.13.0), `npx tauri build --no-bundle -- --locked`.
- Release SHA-256 `348B396C9A4AC537366C8CCA1F7D3C053D93D4DB1C421758A464BAE09FE3CCCA`.
- One Windows machine and network, unchanged settings, maps off. Launch, idle and normal window close only. Empty libraries, no photos imported or user files opened. No claim about workflows involving photos.
- A temporary x64 C# WinForms host outside the repository used Microsoft WebView2 SDK 1.0.2903.40 and the installed runtime. It displayed an embedded HTML paragraph through NavigateToString. The positive control's one fetch was removed from source and the host recompiled before the pairs. No native network code.
- Each launch received its own new temporary PHOTO_MAPPER_PROFILE directory. Verified the browser command line referenced that profile. Pairs 1 and 2 started empty. For pair 3, copied each closed pair-1 WebView2 store into its corresponding new directory before launch. This tested reused browser state at a new path, with a fresh app database.

## Instrumentation controls

| Check | Result | Evidence |
| --- | --- | --- |
| TCP | PASS | Dedicated PowerShell child connected to example.com on TCP 443 for four seconds. Seven established observations in 20 combined polls over the child's 10.47 s lifetime. |
| UDP | PASS | Same child sent one example.com A query to a configured DNS server and held the socket four seconds. Seven observations of one local port. Checked PID and creation time for both controls. No assertion about a reply. |
| OS DNS | NOT RUN | No OS DNS events. DNS Client Operational was disabled before and after. Left unchanged. |
| Default NetLog positive control | PASS | One credential-free fetch to example.com. Resolver job and system task at +1.99 s returned addresses, TCP connected at +2.00 s and HTTP/2 headers went out at +2.02 s. Initiator null. This verifies resolver visibility, not a wire DNS packet. |

The hidden NetLog positive-control window needed a targeted normal close message after the first close request failed. Observation lasted 50.27 s (59 polls, 403,559 bytes of NetLog, 745 events). NetLog also showed two configuration GETs. Polling caught one configuration endpoint and the example.com endpoint. All subsequent windows were normal.

## Matched pairs

**PASS for collection.** Three control-then-app pairs, starting the clock before launch, requesting close after 180 seconds and continuing until the host and observed descendants were gone. No sampled nonzero remote port belonged to either native host. All 20 sampled remote TCP sockets were WebView2 on port 443. No UDP binding was sampled in any pair.

PowerShell followed parent PIDs recursively with Win32_Process, recording PID, creation time, type and utility subtype. Each poll queried Get-NetTCPConnection and Get-NetUDPEndpoint for those PIDs only. Counted distinct TCP sockets by owner, both endpoints and creation time. A socket seen repeatedly counts once. D1–D5 are consistent anonymous remote-address labels across runs. Times below are first observations in seconds from launch. N means network-service utility, B means browser without a type argument.

| Pair | Host | Seconds to exit | Polls | Largest poll gap (s) | Processes incl. host | TCP sockets by destination and first observation |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| 1 | Control | 181.93 | 214 | 2.01 | 8 | N D1 at 61.96, 153.03 |
| 1 | App | 181.15 | 214 | 1.39 | 8 | N D2 at 2.53, D3 at 61.41, 103.36, 123.52 |
| 2 | Control | 181.64 | 226 | 1.35 | 8 | N D2 at 2.20, D1 at 61.42, 102.71, 148.19 |
| 2 | App | 181.52 | 235 | 1.27 | 7 | N D1 at 61.55, 102.83, D3 at 123.06 |
| 3 | Control | 181.24 | 246 | 1.22 | 8 | B D4 twice at 4.00, N D3 at 60.99, 65.45 |
| 3 | App | 181.30 | 249 | 1.25 | 8 | B D5 twice at 4.76, N D3 at 61.28 |

Every pair run had a browser, crash handler, renderer, network and storage utilities and one or two GPU processes. App 3 also had an unzip utility. Only the browser and network utility showed remote sockets.

- **Shared, consistent with runtime traffic.** All eight app network-service sockets used destinations also sampled in the static control across the three pairs. D1 and D3 occurred in both hosts near or after 60 s. D2 occurred at startup. Timing and endpoint matches cannot identify individual unlogged requests.
- **INCONCLUSIVE for D4 and D5.** Two distinct local ports per browser connected at nearly the same time and remained observable until roughly 113–114 s. D4 appeared only in the control and D5 only in Photo Mapper. The pattern recurred in both. Neither reopened run had NetLog. No hostname, service, payload or app trigger can be assigned to either address.

## Separate Default NetLogs

**PASS for the Photo Mapper diagnostic.** Fresh profile, 181.58 s, 248 polls, 666,554 bytes, 1,513 events. Verified both process-local log flags in the WebView2 command line and Default in the log. The app retained its autoplay, language and disable-features flags. The app's pre-existing Wry default included `msWebOOUI,msPdfOOUI,msSmartScreenProtection` in disable-features. The control lacked that switch. No security flags were added or changed. Effective protection was not tested.

**INCONCLUSIVE for full supplemental control coverage.** A separate fresh static control also carried both flags. A new descendant had no readable executable path at 120.80 s, interrupting sampling after 160 polls. Closed the window normally. The valid Default log extended to +137.33 s (637,409 bytes, 1,435 events). Compare only observed events. This interruption did not affect the six timed runs.

Parsed locally by NetLog source ID, event type and phase. Converted ticks using the log offset against the prelaunch clock. Times are request starts in seconds. Both hosts recorded the following HTTPS categories with URL_REQUEST_START_JOB initiator `not an origin`, TLS, HTTP/2 send headers and response headers.

| Logged host and path category | App | Fetch-free control |
| --- | --- | --- |
| config.edge.skype.com, GET /config/Edge | 0.49, 1.65 | 0.57, 1.76 |
| edge.microsoft.com, POST /componentupdater/api | 60.51, 77.13, 97.73, 122.39, 151.15 | 60.62, 64.91, 73.26, 85.68, 102.20, 122.78 |

- Each log recorded four successful external TCP connections. Two to D2 for configuration in each, then D1 and D3 in the app and D3 twice in the control for component updates. Polling caught three and two respectively. Service categories come from logged URLs and HTTP/2 sessions only. The POSTs sent data. Their content and any app-derived fields remain unknown.
- Both had three successful system resolver tasks for those external hosts and five unsuccessful proxy auto-discovery lookups. The app logged eight UDP_CONNECT starts and the static control nine, all targeting the same anonymous destination on port 443. The fetch control also logged three there. No UDP send events or established QUIC sessions were identified. UDP_CONNECT alone cannot establish packet transmission. The endpoint sampler missed these short-lived operations.
- **App only, local.** Two preconnect controllers for tauri.localhost led to six failed loopback TCP attempts on port 80 at +0.62 s (error -102). Neither control logged these attempts. They did not establish an external connection.

## Authorized event 5156 pair

**PASS for collection and restoration.** After an earlier elevation cancellation, the owner authorized a retry. Saved the output of `auditpol /get /subcategory:"Filtering Platform Connection"` before changing anything. Two preliminary helper attempts stopped before changing policy. The working helper enabled only success auditing, verified Success, ran one control-then-app pair and restored No Auditing in a finally block. The enable-through-verification interval was 363.93 s. The before and after outputs were byte-identical. DNS Client Operational remained off.

Both hosts ran unelevated in normal windows with fresh isolated profiles, the same build and runtime, maps off and no NetLog flags. Windows generated system-wide Security events while auditing was active. After restoration the helper queried only event 5156 for observed test PIDs from each process start through its run end, checked the executable name and correlated protocol and both endpoints with the sampler. All 17 matching records were outbound TCP allows for the WebView2 network-service utility. None were for either native host. No UDP allows or sampled UDP bindings appeared.

| Host | Seconds to exit | Polls / largest gap | Processes | External TCP 443 allows by destination at seconds from launch | Loopback TCP 80 allows |
| --- | ---: | --- | ---: | --- | --- |
| Static control | 181.75 | 230 / 2.49 s | 8 | W1 at 0.69, 1.89 · W2 at 60.58, 79.58 · W3 at 120.90, 166.17 | 0 |
| Photo Mapper | 181.43 | 244 / 1.22 s | 9 | W1 at 0.51, 1.72 · W2 at 60.53, 102.01 · W3 at 122.71 | 6 at 0.586–0.592 s |

W1–W3 are anonymous labels local to this pair. **All five external app allows had control counterparts.** The first W1 allow in each run escaped polling. The other five control and four app external records matched sampled TCP sockets by PID and endpoint tuple. The six app-only loopback allows were absent from polling and consistent with the separate diagnostic's failed local preconnects. An allow does not establish connection success or bytes sent. This pair supplies no hostnames or payloads. Short-lived processes missed by the sampler would be missing from the event query too. Fresh profiles do not resolve the earlier D4/D5 question.

## Limits and cleanup

Polling can miss short processes, endpoint transitions and sockets between samples. UDP endpoint polling gives local bindings only. Browser NetLog cannot inventory all native traffic. No packet capture, interception, remote debugging or payload inspection. These results leave R10 open. A paired diagnostic using reopened WebView2 stores would target the unresolved browser sockets.

Deleted all temporary profiles, raw socket and process records, filtered audit extracts, NetLogs and the temporary control project. Verified the temporary directory was gone. No raw logs were uploaded. Windows Security log records were left intact.
