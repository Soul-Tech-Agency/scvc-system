# ADR: media architecture for live cameras (#55)

**Status:** proposed (2026-11-23), for the user's approval · **Feature:** [live cameras](../product/features/live-cameras.md) · **Decisions it builds on:** [decisions, 2026-11-23 "#55 request v3" and "#55 answers A1–A14, B1–B15"](../delivery/decisions.md) · **Contract of slice 1:** [cameras-slice-1-contract.md](cameras-slice-1-contract.md)

Nothing here runs against production. Every step on a server (VPS, DNS, Tailscale, EasyPanel) waits for the user's "pode aplicar" (AC-21).

## 1. Context

Cameras at the farm and the grain merchant sit behind Starlink CGNAT, so they push RTMP out to a server; nothing pulls from them. The user decided (A7) that video runs on a **separate media VPS** (Docker Compose, its own Caddy), the API stays on EasyPanel untouched, the two talk over **Tailscale**, the browser receives video **directly from the media VPS** with a **short-lived signed viewer token** issued by the API, and the media server validates **every** read and playback against the API over the private link. A10: no API route is exempted from the request audit; HLS segments bypass it because they never reach the API. A9: the camera's RTMP field may or may not accept a query string; the field test comes later (the camera hasn't arrived), so both credential forms work from slice 1.

## 2. Decision summary

| Topic | Decision |
|---|---|
| Media server | **MediaMTX v1.21.4** (MIT), image `bluenviron/mediamtx:1.21.4`, pinned by digest at deploy. Not xiu (section 3) |
| Topology | API on EasyPanel (unchanged) ↔ Tailscale ↔ media VPS (Docker Compose: `mediamtx`, `caddy`, later `detector`) |
| Public ports on the media VPS | `1935/tcp` (RTMP ingest), `443/tcp` (Caddy: WHEP signaling, HLS, later playback), `80/tcp` (Caddy: ACME and redirect only), `8189/udp` (WebRTC ICE). Nothing else |
| Private ports | MediaMTX Control API `9997` and playback `9996`: bound to the media VPS's Tailscale address only. WebRTC HTTP `8889`, HLS `8888`, RTSP `8554`: Docker network only (Caddy and future internal services). SRT, MoQ, metrics, pprof: disabled |
| Publish credential | Per camera, 32 random bytes base64url, SHA-256 hash stored, shown once, rotatable. Two URL forms, both accepted from slice 1: **query** (`?user=&pass=`, preferred) and **secret in the path** (relayed to the camera's public path by MediaMTX's `forward`). The secret never reaches a browser |
| Viewer access | API issues an HMAC-signed viewer token (60 s to start a session; scoped to camera, company, user, action). Browser sends it to the media VPS; MediaMTX's HTTP auth asks the API's internal auth route over Tailscale; the API answers with `expireAt` to cap the session at 15 min |
| Internal route | `POST /internal/media/auth` on a **second listener** of the API, reachable only through Tailscale, protected by a shared secret (HTTP Basic in MediaMTX's `authHTTPAddress`), audited like every route |
| Stream events | A job in the API **polls the Control API every 5 s** and writes transitions (`publish_started`, `publish_stopped`, `publish_rejected`). No `runOnOnline`/`runOnOffline` hooks |
| Codecs | H.264 only. H.265 (or any other video codec) is detected by the poll, the publisher is kicked, a `publish_rejected` (`codec_not_supported`) is recorded, and new publishes of that camera are refused for 60 s |
| Audio | Not transcoded, never played in slice 1 (WebRTC can't carry AAC; the player stays muted on HLS). Off on the camera by default. LGPD (section 9) |
| RTMP in clear | Accepted risk; upgrade path: Tailscale at the site, closing public `1935` (section 10) |
| Retention (slice 2) | MediaMTX `recordDeleteAfter: 30d` as a safety net, plus an API job deleting each camera's segments older than its `retention_days` through the Control API |
| Disk | Estimate `Σ cameras kbps × 125 × 86 400 × retention_days` bytes against the media disk; warn the operator above 80% (section 11) |

## 3. MediaMTX vs xiu

| | MediaMTX v1.21.4 | xiu v0.14.0 |
|---|---|---|
| License | MIT | MIT |
| Maturity | ~20.7k stars, monthly releases (1.19 → 1.21.4 in 2026), large user base | ~2.3k stars, one maintainer; v0.13.0 (2024-08) → v0.14.0 (2026-10), a two-year gap |
| RTMP ingest → WebRTC (WHEP) for browsers | yes, H.264 without transcoding | WHEP documented for streams published with WHIP; RTMP → WebRTC not documented |
| HLS / LL-HLS | yes, with sessions authenticated once each | HLS (TS), no LL-HLS |
| Recording + playback server | fMP4 segments, `/list` and `/get` by time (AC-49 needs this) | records HLS files only; no playback-by-time server |
| External authorization per action | HTTP auth on `publish`, `read`, `playback`, `api`, with `expireAt` | static token keys in config |
| Control API (paths, kick, recordings delete) | yes (`/v3/...`) | limited |
| Language | Go (a separate process; no linking into our Rust code) | Rust (no practical gain: it is also a separate process here) |

**Decision: MediaMTX.** The two deciding points the user named, WebRTC maturity and built-in recording/playback, both favor it, and only MediaMTX has the per-request external authorization that A7/A10 require. Revisit only if MediaMTX's license changes (the CI license gate doesn't scan container images; section 13 lists it as a manual check per upgrade).

**Pinning.** `v1.21.4` (2026-11-15) over `v1.21.3` because 1.21.4 stops writing HTTP-auth request bodies (passwords and tokens) to the debug log (#6379) and redacts more secrets in Control API output (#6482–6484). Upgrades are a task of their own: read that version's release notes and `mediamtx.yml`, rerun the deploy checklist.

### Option names: the request vs v1.21.4

| The request says | v1.21.4 has | Notes |
|---|---|---|
| `runOnReady` / `runOnNotReady` | `runOnAvailable` / `runOnUnavailable`, and `runOnOnline` / `runOnOffline` | "ready" is deprecated (`ready`/`readyTime` in the Control API too, replaced by `available`/`online`). Not used anyway: we poll (section 7) |
| "auth webhook" | `authMethod: http`, `authHTTPAddress`, `authHTTPExclude` | payload: `user`, `password`, `token`, `ip`, `action`, `path`, `protocol`, `id`, `query`, `userAgent`; any 2xx allows; optional body `{"expireAt": RFC3339}` closes the session at that time |
| WHEP/HLS "on 127.0.0.1" | `webrtcAddress`, `hlsAddress` | bound inside the container; reached only by Caddy on the Docker network (the API no longer proxies them, A7) |
| per-path retention | `recordDeleteAfter` (global or per path) | per-path config through the Control API isn't persisted across restarts; hence the API cleanup job (section 11) |
| "Control API path list" | `GET /v3/paths/list` (`online`, `onlineTime`, `source`, `tracks2`) and `GET /v3/rtmp/conns/list`, `POST /v3/rtmp/conns/kick/{id}` | |
| "proxies WHEP signaling + HLS" (Axum) | — | superseded by A7: the browser talks to Caddy on the media VPS |

## 4. Topology

```
 Site (Starlink CGNAT)                 Media VPS (Docker Compose)                         EasyPanel host
 ┌─────────┐ RTMP push :1935  ┌──────────────────────────────────────────┐   Tailscale    ┌──────────────────────┐
 │ Camera  ├─────────────────►│ mediamtx  ─ HTTP auth ───────────────────┼───────────────►│ tailscale (sidecar)  │
 └─────────┘                  │   ▲  ▲  rtsp :8554, webrtc :8889,        │                │   serve → api:8081   │
                              │   │  │  hls :8888 (Docker net only)       │                │ api :8080 (Traefik)  │
 Browser ──HTTPS :443────────►│ caddy ─┘                                  │◄───────────────┤ api :8081 internal   │
        ──UDP :8189 (ICE)────►│ mediamtx                                  │ Control API    │  (Tailscale only)    │
        ──HTTPS api.<domain>──┼──────────────────────────────────────────┼────────────────►│ (viewer tokens)      │
                              │ 9997 api, 9996 playback: Tailscale IP only│                └──────────────────────┘
                              │ (later) detector: reads rtsp internally   │
                              └──────────────────────────────────────────┘
```

- **Media VPS** (A7: Cloud VPS 4, 4 vCPU, 8 GB, 100 GB SSD, Ubuntu 24.04, São Paulo if available): Tailscale on the host; Docker Compose with `mediamtx` and `caddy`, and room for one more internal service (`detector`, future, section 12). Host firewall (`ufw`) allows only 22 (or Tailscale SSH), 80, 443, 1935/tcp, 8189/udp. Docker publishes only those; `9996`/`9997` are published bound to the host's Tailscale address (`100.x.y.z:9997:9997`), never `0.0.0.0` (Docker bypasses `ufw` for published ports, so binding is the control, not the firewall).
- **EasyPanel host:** the API service is untouched except a second listener (`MEDIA_INTERNAL_BIND_ADDRESS`, e.g. `0.0.0.0:8081`) that is **not** published and not routed by Traefik. A `tailscale/tailscale` container in the same EasyPanel project (userspace networking, tagged `tag:scvc-api`) makes it reachable from the tailnet with `tailscale serve --tcp 8081 tcp://<api service>:8081`, and gives the API an outbound proxy to the tailnet (`--outbound-http-proxy-listen`), used by the API's media gateway (`MEDIA_PROXY_URL`). Nothing changes on the EasyPanel host itself and the "exactly one proxy in front of the API" rule (Traefik) still holds for public traffic. If EasyPanel can't run that container, the alternative is Tailscale on the EasyPanel host plus a published port bound to its Tailscale address (a host change: needs the user).
- **Tailscale ACL:** `tag:media` → `tag:scvc-api:8081` only; `tag:scvc-api` → `tag:media:9996,9997` only. No other tailnet device reaches either.
- **Caddy (media VPS)**, `media.<domain>`: automatic TLS; routes `/{camera path}/whep` and WHEP session URLs to `mediamtx:8889`, `/{camera path}/index.m3u8` and HLS files to `mediamtx:8888`, and (slice 2) `/playback/get` to `mediamtx:9996`. Everything else 404. Access logs drop the query string (it may carry a viewer token). Caddy here is not in front of the API, so the API's client-IP rule (Q-A7) is unaffected.
- **WebRTC:** `webrtcLocalUDPAddress: :8189`, `webrtcIPsFromInterfaces: false` (so Docker and Tailscale addresses are never offered to browsers), `webrtcAdditionalHosts: [<media public IP>]`, no TCP ICE, no TURN. Browsers on networks that block UDP fall back to HLS (AC-9). `webrtcTrustedProxies`/`hlsTrustedProxies`: Caddy's Docker subnet, so `ip` in the auth payload is the browser's.
- **HLS:** `hlsVariant: lowLatency` (HTTPS at Caddy satisfies Apple's LL-HLS requirement), `hlsAllowOrigins`/`webrtcAllowOrigins`: the frontend origin only.
- **Paths:** a camera's MediaMTX path is `cam/<camera_id>`. It holds no secret, so the browser may address it; the camera id is already in the browser's URL. (AC-6 forbids exposing an internal path that carries a credential; under this design no readable path does. The PO should reword AC-6 accordingly: open question Q1.) `overridePublisher: false`, so a second publisher with a leaked key can't take over a live stream; a camera reconnecting after a drop waits at most `readTimeout` (10 s) for the old connection to expire.

## 5. Publish credential (A9)

- Generated on `register` and `rotate_key`: 32 bytes from `OsRng`, base64url without padding (43 characters); stored as SHA-256 (`publish_secret_hash`), compared in constant time, as `auth`'s integration keys. Never logged, never in an event or audit record (backend Audit rule).
- **Both URL forms work for every camera, from slice 1;** the response of `register`/`rotate_key` returns both, once, and the screen shows the query form first, with the path form as "se a câmera não aceitar o endereço acima":
  1. **Query (preferred):** `rtmp://media.<domain>:1935/cam/<camera_id>?user=scvc&pass=<secret>`. MediaMTX passes `user`/`password` to the auth route. The camera publishes straight to `cam/<camera_id>`.
  2. **Secret in the path:** `rtmp://media.<domain>:1935/in/<camera_id>/<secret>`. A MediaMTX path entry `~^in/([0-9a-f-]{36})/(.+)$` accepts the publish (authorized by the API from the path's secret) and **forwards** it with `forward: [{dest: rtsp://127.0.0.1:8554/cam/$G1}]` to `cam/<camera_id>`: a copy, no transcoding. Reading any `in/...` path is always denied, and only `cam/...` is recorded, so the secret-bearing path is never exposed. The relay's own publish to `cam/<id>` is authorized as principal `relay` (protocol `rtsp`, source `127.0.0.1`/`::1`, which only MediaMTX itself can be inside its container; section 6).
- What the field test (A9) decides is only which form the user pastes; it is **a check before go-live, not a blocker** (deploy checklist, section 14). If the camera splits the URL into "server" and "stream key" fields, the screen text explains where each part goes (UX task).
- Known leak surfaces of the path form, accepted: the secret is in MediaMTX's own log lines (`logLevel: info` logs the path) and in Control API answers to the API. Mitigations: media VPS logs are treated as secret (local, rotated, never shipped); the API's poller discards `in/` path names after use and never logs them. Prefer the query form whenever it works.
- **Rotation (AC-3):** the old secret stops working at once for new connections (the hash changes in the same transaction). A live publish is cut at once: after commit, the usecase asks the media gateway to kick the camera's RTMP connection (best effort); if that call fails, the poller kicks any `cam/<id>` (or `in/<id>/...`) publisher whose `onlineTime` is earlier than the camera's `secret_rotated_at` or whose camera is removed, within 5 s.
- **Rejected attempts:** a publish with a wrong credential for an identifiable camera records `publish_rejected` with the reason and the remote IP, at most one per camera per reason per minute (derived from the latest event, so a flood writes one row a minute). MediaMTX already delays failed authentications.

## 6. Authorization: the internal auth route and the decision table

MediaMTX: `authMethod: http`, `authHTTPAddress: http://mediamtx:<MEDIA_AUTH_SECRET>@<api tailnet name>:8081/internal/media/auth` (Go's HTTP client sends the URL's user info as HTTP Basic; verify in the dev compose, section 14), `authHTTPExclude: [{action: api}]`.

**Why `api` is excluded:** the poller calls the Control API every 5 s; if `api` went through HTTP auth, each poll would call back into the API and write two request records every 5 s (~35k a day) for no information. The Control API is instead protected by the network: bound to the media VPS's Tailscale address, reachable only by `tag:scvc-api` (ACL). `metrics` and `pprof` are disabled, and denied if ever asked.

**The internal listener** (`MEDIA_INTERNAL_BIND_ADDRESS`): its own Axum router with the request-id and audit layers (so every call is a `RequestHandled`, A10: not exempt), then a service-auth layer (HTTP Basic, user `mediamtx`, password compared in constant time with `MEDIA_AUTH_SECRET`; anything else 401 with no body), then only the internal routes. No CORS, no cookies, no CSRF, no Caller/Actor from sessions; the client IP is the connection's (no proxy header). The public listener doesn't mount `/internal/*` (404). The request record's actor is `Anonymous` and the route `/internal/media/auth` tells them apart: no change to `audit` (open question Q4). The handler and its request type never log or `Debug` `password`, `token`, or `query`.

**Answers:** `200` with `{"expireAt": ...}` or an empty body to allow; `401` when the request carried no credential at all (RTSP clients send credentials only after a 401); `403` for every other denial. MediaMTX treats any non-2xx as a denial. Deny by default: any action, protocol, path shape, or principal not in the table is `403`.

**Principals**

| Principal | Presents | Exists from |
|---|---|---|
| `camera` | `password` (query form) or the secret in the path (path form) | slice 1 |
| `relay` | nothing; `protocol: rtsp`, `ip` loopback, path `cam/<id>` | slice 1 |
| `viewer` | viewer token in `token` (`Authorization: Bearer`, from the WHEP client and hls.js) or `vt` in `query` (Safari's native HLS, slice-2 playback URLs) | slice 1 (`read`), slice 2 (`playback`) |
| `api_service` | `user: scvc-api`, `password: MEDIA_API_SECRET` (constant time), `ip` in `MEDIA_API_NETWORKS` (the API's tailnet address) | slice 2 (playback `/list`) |
| `internal_service` | `user: detector`, `password: MEDIA_INTERNAL_READER_TOKEN`, `ip` in `MEDIA_INTERNAL_NETWORKS` (the media Compose network) | slice 1, **disabled** (`MEDIA_INTERNAL_READER_ENABLED=false`) |

**Decision table** (rows checked in order; "camera ok" = the camera exists, isn't removed; the company's removal removes its cameras, section 8)

| # | action | protocol | path | principal / conditions | Result | Stream event |
|---|---|---|---|---|---|---|
| 1 | publish | rtmp | `cam/<id>` | camera ok, `password` matches its hash, no codec cooldown | allow | — (the poller writes `publish_started`) |
| 2 | publish | rtmp | `in/<id>/<secret>` | camera ok, `<secret>` matches, no codec cooldown | allow | — |
| 3 | publish | rtmp | `cam/<id>` or `in/<id>/…` | camera exists (even removed), credential missing or wrong | deny 403 (401 if no credential at all) | `publish_rejected` `invalid_credential` (≤ 1/min) |
| 4 | publish | rtmp | as 1–2 | credential matches a removed camera | deny | `publish_rejected` `camera_removed` (≤ 1/min) |
| 5 | publish | rtmp | as 1–2 | latest event of the camera is `publish_rejected` `codec_not_supported` less than 60 s ago | deny | none (cooldown) |
| 6 | publish | rtsp | `cam/<id>` | `relay`: `ip` is `127.0.0.1` or `::1`, camera ok | allow | — |
| 7 | publish | any other, or any other path, or unknown camera | — | — | deny | none (no camera identified) |
| 8 | read | webrtc, hls | `cam/<id>` | `viewer`: token valid (signature, `exp`, `act = read`, `cam = <id>`), camera ok, camera's company = token's company | allow, `expireAt` = now + 15 min | — |
| 9 | read | webrtc, hls | `cam/<id>` | token missing, expired, forged, other camera, other action, other company, camera removed | deny | — |
| 10 | read | rtsp, rtmp | `cam/<id>` | `internal_service` enabled, password matches, `ip` in `MEDIA_INTERNAL_NETWORKS` | allow | — |
| 11 | read | rtsp, rtmp | any | `internal_service` disabled, or wrong token, or `ip` outside the internal networks; or any other principal | deny (401 when no credential) | — |
| 12 | read | any | `in/…` | anyone | deny | — |
| 13 | playback | — | `cam/<id>` | slice 1: everyone (playback server disabled) | deny | — |
| 14 | playback | — | `cam/<id>` | slice 2: `viewer` token with `act = playback`, as row 8; or `api_service` | allow (`expireAt` = token `exp` + 1 h for `/get` streams) | — |
| 15 | api | — | — | excluded in MediaMTX config; if it ever arrives | deny | — |
| 16 | metrics, pprof, anything else | — | — | — | deny | — |

Tests first (Q-A12): every row is a unit test of the decision usecase with fakes, plus `internal_service` denied when disabled, allowed only from the internal network with the token, denied from outside with the right token.

## 7. Stream events: polling the Control API

**Choice: polling, not hooks.** `WatchStreamsUseCase` (job in `app`, every 5 s, advisory lock) calls `GET /v3/paths/list` and `GET /v3/rtmp/conns/list` through the media gateway, and compares with each camera's latest stream event:

- `cam/<id>` online and the latest event isn't `publish_started` → `publish_started` with the codec (`tracks2`) and the publisher's remote IP (the RTMP connection, or for the path form the `in/<id>/…` connection).
- `cam/<id>` online with a video codec other than H.264 → kick the publisher, `publish_rejected` `codec_not_supported` with the codec (once per publish), starting the 60 s cooldown of row 5.
- a publisher that started before the camera's `secret_rotated_at`, or of a removed camera → kick (section 5).
- latest is `publish_started` and the path is gone → `publish_stopped`.
- three polls in a row fail (≥ 15 s) → `publish_stopped` with reason `media_server_unreachable` for every camera whose latest event is `publish_started`; when the media server answers again, live paths produce `publish_started`.

**Why not `runOnOnline`/`runOnOffline`:** hooks run a shell command inside the container (the minimal image has no `curl`), are fire-and-forget (a hook lost while the API restarts leaves a camera Online forever), and give no remote IP or codec. Polling is one integration (the Control API) that repairs itself, and meets AC-7 (Online ≤ 10 s: ≤ 5 s poll after MediaMTX marks the path online) and AC-8 (Offline ≤ 30 s: MediaMTX's `readTimeout` 10 s + ≤ 5 s poll). Cost: two small HTTP calls every 5 s over Tailscale; not audited (they are the API's own outgoing calls, and `api` is excluded from HTTP auth).

**Status is derived** (never stored): `online` when the latest event is `publish_started`; otherwise `offline`, `since` the latest `publish_stopped` (or `null`: never connected). The poller keeps it current, so a status read doesn't call the media server.

## 8. Lifecycle

- **Camera removed** (soft): its hash stops matching row 1–2 at once (row 4), the publisher is kicked (gateway, then the poller as backstop), readers end with the stream.
- **`CompanyRemoved`:** the module removes all the company's cameras (as `auth` revokes integration keys), one `ActionPerformed` `monitoring.company_removed` with counts.
- **`CompanyPurged`:** deletes the company's cameras and stream events; from slice 2, also every media artifact of each camera, by kind (section 12, item 5). Recordings don't go into the export (B14); the export lists the cameras.
- **`UserPurged`:** nothing: the module keeps no user id (who registered or rotated is in `audit`; B5 (a): view starts are request records).

## 9. Codecs, audio, and LGPD

- **H.264 only** on the pushed stream (B13): refused as in section 7. MediaMTX doesn't transcode (out of scope). WebRTC also fails on H.264 with B-frames: the field checklist sets the extra stream's profile to Baseline/Main without B-frames where the camera allows (UX text; check in the field test).
- **Audio:** the camera sends AAC; MediaMTX's WebRTC can't carry AAC, so WebRTC viewers get video only; HLS could carry it. Slice 1 plays no audio (AC-14): the player is muted with no unmute control. A camera found publishing an audio track is not refused (the request allows audio "later, over HLS only"); its detail shows a warning to switch the microphone off. If the user later enables audio, it is HLS-only, needs the company lawyer's confirmation, and recordings would keep it (open question Q6).
- **LGPD:** images are personal data of workers and visitors; the company is the controller. Controls in this design: who watches is a permission (`camera:watch`); every view start is a request record (user, camera, time, IP) through `POST /cameras/{id}/viewer-tokens`; nothing is shared across companies; recordings kept `retention_days` (1–30) and deleted with the company; stream events carry the site's IP, marked personal and purged with the company. Signage and the employees' written notice (B6) are on the company, prompted by the checklist.

## 10. RTMP without encryption: accepted risk

Between the site and the media VPS, RTMP is clear text: anyone on the path (the Starlink network, transit providers) can read the publish secret and the video. Accepted by the user for farm-yard cameras. Limits of the damage: the secret only publishes to its own camera's path, can't hijack a live stream (`overridePublisher: false`), shows up as `publish_rejected`/unexpected IPs, and is rotated in one click. The secret never grants reading.

**Upgrade path:** a small device at each site (the Starlink router can't run it) runs Tailscale as a subnet router; the camera pushes to the media VPS's tailnet address; public `1935` closes. RTMPS (`rtmpEncryption: optional`, port 1936) is the other route if the camera firmware supports it (check in the field test).

## 11. Recording, retention, and disk (slice 2, designed now)

- `record: yes` on `cam/` paths only, `recordFormat: fmp4`, `recordSegmentDuration: 1h`, `recordPath: /recordings/%path/%Y-%m-%d_%H-%M-%S-%f`, `recordDeleteAfter: 30d` (the maximum retention, B7, as a safety net). Recordings stay on the media VPS disk (A7).
- **Per-camera retention:** a daily API job lists each camera's segments (`GET /v3/recordings/get/cam/<id>`) and deletes those older than `retention_days` (`DELETE /v3/recordings/segments/delete?path=&start=`). Chosen over per-path config because Control API path config isn't persisted and a file per camera would need the API to write the media server's config.
- **Recordings list** from the playback server's `/list` (called by the API as `api_service`); never mirrored in Postgres (AC-23).
- **Playback by timestamp (AC-49):** `POST /cameras/{id}/viewer-tokens` with `action: playback` and `start`; the API checks `/list` covers `start` (else 422 `no_recording_at_time`, "Não há gravação neste horário.") and returns `https://media.<domain>/playback/get?path=cam/<id>&start=<start>&duration=3600&format=mp4&vt=<token>`.
- **Disk estimate (A7):** `estimated_bytes = Σ over cameras not removed (kbps × 125 × 86 400 × retention_days)`, with `kbps = MEDIA_ASSUMED_KBPS` (default 1024, the top of the target range). When a camera's `register` or a retention change makes `estimated_bytes > 0.8 × MEDIA_DISK_BYTES`, the change still succeeds and the operator is warned (B12: outside the product, to the address in an environment variable). Examples: 1 Mbit/s × 7 days ≈ 77 GB per camera; 0.5 Mbit/s × 7 days ≈ 39 GB. With ~90 GB usable on the 100 GB disk, the 80% line is crossed by the first camera at 1 Mbit/s and 7 days; so the target is 0.5 Mbit/s, or extra storage (A7). The user should see this before slice 2 (Q7).
- **Real usage:** a host timer on the media VPS posts `df` of the recordings volume every 10 min to `POST /internal/media/disk-usage` (same listener and Basic secret); the API warns the operator above 80%, once per crossing.

## 12. Future: detection

Not built in this project (request v3). The intended direction and the decisions the user marked as taken:

- **Target design:** a `detector` service on the **media VPS** (never on the API host) reads each camera's stream from MediaMTX over the internal Docker network (RTSP `cam/<id>`), runs an object-detection model at 1–2 fps on CPU, applies per-camera zones and rules, and posts append-only events to the API; an event opens the recording at its moment (playback by timestamp).
- **Load:** ~1 vCPU per 1–2 cameras at 1–2 fps; the Cloud VPS 4 (4 vCPU, 8 GB) leaves room for MediaMTX plus 2–4 cameras of detection. The Compose file reserves the service slot (a commented `detector` service, the internal network, no published port).
- **License:** no Ultralytics/YOLO (AGPL-3.0); no AGPL, GPL, or SSPL code or model weights without the user's explicit approval. Candidates: Apache-2.0 models (RF-DETR, YOLOX) on ONNX Runtime (MIT), `supervision` (MIT); both the code's and the pretrained weights' licenses are checked. If Python, it lives in `workers/detector` with its own CI (lint, tests, `pip-audit`, `pip-licenses` with the same fail list) and pinned dependencies.
- **Rules:** first off-hours intrusion, vehicle entry/exit count, person in a danger zone; behind a flag, off until the company lawyer's written opinion: phone use, dwell time; never face recognition, person identification, links to employee records, per-employee scores.
- **Data:** snapshots with people are personal data, with the recordings' retention and company deletion; every event carries `model_version`.
- **Groundwork in slices 1–3:** (1) the VPS sizing and Compose slot above; (2) the `internal_service` reader principal, disabled by default, RTSP/RTMP read only from the internal network (rows 10–11), tested; (3) playback by timestamp (section 11); (4) camera, stream-event, and recording logic inside `monitoring`, behind the `MediaServer` gateway and the module's usecases, which a future `detection` submodule can depend on; no detection tables, enums, routes, or UI; (5) retention cleanup and company purge iterate a list of media artifact kinds (`Recording` only, slice 2), so `Snapshot` is one more entry; (6) the CI license gate (section 13); (7) this section.

## 13. License gate (A14)

GitHub Actions workflow `.github/workflows/license-gate.yml`, on pull requests to `main`: `cargo-deny check licenses` with `backend/deny.toml` (its allow-list has no AGPL/GPL/SSPL, so any of them fails; MPL-2.0 is allowed and listed), and a pnpm license check of `frontend/` that fails on AGPL, GPL, SSPL and lists LGPL/MPL, skipped cleanly while `frontend/package.json` doesn't exist. A future `workers/detector` adds its own job. Container images (MediaMTX MIT, Caddy Apache-2.0, Tailscale BSD-3-Clause) aren't dependencies of the code and aren't scanned: their licenses are checked by hand at each version change.

## 14. Deploy checklist (before go-live, with the user's "pode aplicar")

1. Media VPS up; Tailscale on it (`tag:media`) and the sidecar in EasyPanel (`tag:scvc-api`); ACL as section 4.
2. From the internet: only 80, 443/tcp, 1935/tcp, 8189/udp answer (`nmap` from outside); 8888, 8889, 8554, 9996, 9997, 8081 don't (AC-19).
3. From the tailnet: the API reaches `9997`; MediaMTX reaches `/internal/media/auth`; MediaMTX's call carries the Basic credential (a call without it gets 401).
4. In the dev Compose, before production: the path form (`in/<id>/<secret>` → `forward` → `cam/<id>`) plays in the browser and the `relay` row authorizes it; the query form likewise.
5. **A9 field test:** paste the query-form URL in the camera; if it doesn't connect, use the path form. Record the result in the module doc. Also check: extra stream H.264 without B-frames, audio off, RTMPS support.
6. AC-1 to AC-20 on the real stack: Online ≤ 10 s, latency < 2 s on Chrome/Edge/Safari, Offline ≤ 30 s, rotation cuts the live publish, H.265 refused, isolation between companies.
7. No secret in the repository; `docker compose up` on a clean VPS with only the `.env` (AC-20).

## 15. Open questions (for the user, through the Maestro)

1. **Q1 AC-6 wording.** With the browser connecting to the media VPS (A7), it necessarily addresses a media path. The path is `cam/<camera_id>` and carries no secret. Recommendation: reword AC-6 as "no browser-visible response, URL, or log contains a publish credential or a path that carries one".
2. **Q2 Session cap.** Live sessions are closed after 15 min (`expireAt`) and the player renews them seamlessly, so a removed member or a revoked permission stops watching within 15 min. Recommendation: 15 min.
3. **Q3 Audit timing of view starts.** The view start is the request record of `POST /cameras/{id}/viewer-tokens`; for non-GET requests `app` writes it after the response and only logs a failure. Recommendation: `app` writes this route's record before answering, as for GET, so no view goes unrecorded.
4. **Q4 Actor of the internal route.** Its request records are `Anonymous`, told apart by the route. Recommendation: keep (no change to `audit`); a `MediaServer` actor kind is possible later.
5. **Q5 Stream-event retention.** Events grow forever and hold the site's IP. Recommendation: a daily job deletes events older than 90 days, keeping each camera's latest.
6. **Q6 Audio in recordings (slice 2).** If a camera sends audio, recordings would keep conversations. MediaMTX can't drop the audio track without transcoding. Options: (a) from slice 2, a publish with an audio track is refused like H.265 (the camera stays Offline with the microphone message); (b) record audio, with the company lawyer's confirmation. Recommendation: (a). Needs the user.
7. **Q7 Disk vs bitrate.** At 1 Mbit/s × 7 days one camera already passes 80% of the 100 GB disk. Recommendation: field setup at 512 kbps, or extra storage before slice 2.
8. **Q8 Tailscale on EasyPanel.** Sidecar container (recommended, no host change) or Tailscale on the EasyPanel host (host change).
