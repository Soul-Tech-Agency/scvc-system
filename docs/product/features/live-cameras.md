# Live security cameras per company

**Status:** ready for slice 1, decided (A1–A14 and B1–B15 answered on 2026-11-23; ADR questions Q1–Q9, Q-S1, G1–G3 and the publish secret's form on 2026-11-24; ADR 0033's Q-P1 to Q-P13 and the Q1 read-back on 2026-11-25; ADR 0036's Q-R1 to Q-R3 (recordings storage) on 2026-11-30; Q163, Q163-b, Q164 and Q164-a on 2026-11-30; [decisions](../../delivery/decisions.md)); ported 2026-11-24 from the archived lineage (`archive-main-2026-11-20`, old backlog #55) and adapted to this lineage. The cameras ADR ([0033](../../adr/0033-live-cameras-media.md)) approved 2026-11-25. The user's field test (A9, Q7) is a check before go-live; Q-D1 (slice 2) open · **Backlog:** #85 · **Modules:** new `monitoring`, `party` (permission catalog), `notification` (slice 3), `audit`, `app` (wiring, the media authorization route, jobs, new environment variables, assistant classification), `shared_kernel` (events), the infrastructure (a separate media server, linked to the API by Tailscale), CI (license gate) · **Company kinds:** `Farm`, `GrainMerchant`

Source: the user's request of 2026-11-23 ("comprei câmeras para adicionar na fazenda e na cerealista"), version 3 (AI event detection is future work, not in this project: slices 1–3 only prepare the ground), written with names from another project; and the user's answers. The module's rules go into `backend/crates/monitoring/CLAUDE.md`, created with the module from [Decisions](#decisions) below and the ADR.

Checked against: [backend](../../../backend/CLAUDE.md) and its docs ([authorization](../../../backend/docs/authorization.md), [events and queries](../../../backend/docs/events-and-queries.md), [gateways and audit](../../../backend/docs/gateways-and-audit.md), [production data](../../../backend/docs/production-data.md), [http](../../../backend/docs/http.md)), [app](../../../backend/app/CLAUDE.md) (environment variables, middleware, `RequestHandled`, the assistant's operation classes), [party](../../../backend/crates/party/CLAUDE.md) (members, permissions, company purge), [auth](../../../backend/crates/auth/docs/integration-keys.md) (a secret shown once, stored as a hash), [notification](../../../backend/crates/notification/CLAUDE.md) (How a message is sent), [audit](../../../backend/crates/audit/CLAUDE.md) (`RequestRecord`, anonymization), [weighing, Alerts](../../../backend/crates/weighing/docs/stock.md) (the scale's responsible), [frontend](../../../frontend/CLAUDE.md).

## Problem

The user bought IP cameras for the farm and for the grain merchant. They want to watch them live in the browser, from the system, with recording on the server and an alert when a camera goes offline. The first real use: one camera at the farm, watched from the grain merchant's office.

Field facts given by the user (non-negotiable):

- Both sites use Starlink behind CGNAT: nothing on the internet can connect *into* a site. **The camera pushes its stream out** to the media server over RTMP; the server never pulls.
- Camera: Intelbras VIPW 1230 B (Wi-Fi, 1080p, RTSP, RTMP push, ONVIF, H.265/H.264, main and extra stream, microphone, micro SD up to 256 GB). Other Intelbras/Dahua-family cameras behave the same, so the model is never hardcoded.
- Upload is metered and shared: the camera pushes the **extra stream** 24/7 at 512 kbps (Q7); full quality stays on the camera's micro SD.
- The pushed codec follows the field test (Q7): H.265 when the camera pushes it and the browsers decode it, with H.264 as a per-camera fallback; otherwise H.264.
- Audio: the server discards it on ingest (Q6); the microphone is turned off at installation (LGPD: it would capture workers' conversations).
- RTMP is unencrypted: an accepted risk for farm-yard cameras (recorded in the ADR); the upgrade path is a VPN instead of public RTMP.

## Who

| Who | Needs |
|---|---|
| Owner of a farm or grain merchant | register the company's cameras, watch them live, see the recordings, know when one is offline |
| A member granted camera permissions | watch live (`camera:watch`), see recordings (`camera_recording:read`) |
| The user, as the platform's operator | set up each camera in the field with the URL the system gives; keep the recordings storage and the media server's buffer from filling |

## Slices

Each slice starts only after the previous one is accepted by the user.

| Slice | Delivers | Needs |
|---|---|---|
| 1 Live view | register a camera, its push URL shown once, rotate the key, the media authorization check, online/offline status, the viewer token and the live player; groundwork AC-44–AC-48; the CI license gate (AC-47), built in parallel as its own step (Q-P10) | the ADR (approved); the field test (A9, Q7) before go-live |
| 2 Recording and playback | recordings in 10-minute segments kept `retention_days` per camera, segments without motion deleted after 24 h, each segment encrypted on the media server and uploaded to the recordings storage (ADR 0036), upload off until the user's OK (AC-61), a day/hour timeline, playback (also by timestamp), the storage estimate and the usage checks; groundwork AC-49–AC-50 | slice 1 |
| 3 Offline alerts | one alert per outage after N minutes, and on recovery, to the camera's responsible by WhatsApp | slice 1; `notification` (#3, built) |

## User stories

- **US-1** As an owner, I want to register a camera with a name and where it is, so that it shows on the company's camera screen.
- **US-2** As an owner, I want the system to give me the URL to paste in the camera's panel, shown once with a copy button, and a short checklist, so that I set the camera up in the field without asking anyone.
- **US-3** As an owner, I want to generate a new key for a camera, so that a leaked or lost URL stops working at once.
- **US-4** As a member allowed to watch, I want a grid of the company's cameras with Online / Offline status, and to open one live in full screen, so that I see the farm from the office.
- **US-5** As a viewer, I want a clear message when the camera is offline, instead of an endless spinner.
- **US-6** As an owner, I want each camera's recordings kept for a number of days and shown on a day/hour timeline, so that I can see what happened last night. (slice 2)
- **US-7** As the responsible for a camera, I want to be told once when it has been offline for more than N minutes, and again when it is back, so that I fix the Wi-Fi or the power without being flooded on every Starlink drop. (slice 3)
- **US-8** As the platform's operator, I want to be warned before the recordings storage (or the media server's buffer) fills, and when a new camera or a longer retention would fill it. (slice 2)

## Acceptance criteria

Texts in pt-BR are provisional: the `ux-ui-designer` writes the screens' texts and the user approves them. Each AC points to the decision that holds its rule ([Decisions](#decisions)).

### Slice 1: register, key, media authorization (US-1, US-2, US-3)

- **AC-1** Given an owner or a member with `camera:create` (B1), when they register a camera with a name (required, not empty, unique among the company's cameras not removed) and an optional location (free text, up to 100 characters; A6, B4), then the camera is created active, and the response carries, **this once only**, the ready-to-paste RTMP URL with the publish credential, in the query form whenever the camera accepts it (publish secret decision; placement confirmed by the A9 field test). The credential is ≥ 32 random bytes, URL-safe, stored only as a hash (as `auth`'s integration keys), and never shown again.
- **AC-2** Given the registration was saved, then the screen shows the URL with a copy button, the warning "Esta URL aparece só agora. Guarde-a ou gere uma nova chave depois." and the field checklist ([Field setup checklist](#field-setup-checklist)).
- **AC-3** Given a camera, when an owner or a member with `camera:update` generates a new key ("Gerar nova chave", confirmed with an `AlertDialog`), then the new URL is shown once, the old credential stops working at once (whether a live publish is cut at once: the ADR; recommended yes), and the rotation is audited (`monitoring.camera.rotate_key`, with who and when; never the secret).
- **AC-4** The media server asks the API's authorization route (over Tailscale only, A7; the route stays `Anonymous`, protected by the private link, Q4) for every `publish`, `read`, and `playback` action; deny by default. The `api` action (the media server's Control API, which lists live connections and drops them) stays outside the API's authorization, protected by the private network only (Tailscale and isolated networks), each control an item of the deploy checklist (Q-P7; ADR 0033 D4); an `api` request that reaches the route anyway is denied. A `publish` is allowed only when the credential matches an **active** camera of a company not removed, and is mapped to that camera's internal path (`cam/<id>`, which holds no secret, Q1); otherwise denied, with a `publish_rejected` stream event when the credential identifies a camera. A `read` or `playback` is allowed only with a valid viewer token (AC-10) for that camera and action, not expired. The `internal_service` reader (AC-45) is denied while disabled. Tests first: the decision table (A12).
- **AC-5** (Q7, Q-P2) The accepted video codecs follow the field test: H.264 always, plus H.265 when the camera pushes it and current Chrome, Edge, and Safari decode it (enabled for the whole system after the test); otherwise every camera publishes H.264 at 512 kbps. There is no codec field on the camera: a camera's fallback to H.264 is set in the camera's own panel (its extra stream), and the camera's detail shows which codec arrives. A publish in a codec the system doesn't accept is refused, with a `publish_rejected` event with the codec, and the camera's detail says which codec to configure on the extra stream (text by the designer). The ADR records which outcome the test gave.
- **AC-6** (Q1, confirmed 2026-11-25; Q-P8) Apart from the one registration or rotation response (AC-1, AC-3), no browser-visible response, URL, or log outside the media server carries a publish credential, and no audit record or event either; no media server internal path carries a secret. With the path form, the secret may appear in the media server's own logs, an accepted leak surface (ADR 0033 D3): the media VPS is single-purpose with `hidepid=2`, and its logs stay local, rotated, and never shipped (publish secret decision).
- **AC-53** (Q6) Given a camera that sends audio, then the publish is accepted and the media server discards the audio on ingest: it is never recorded nor relayed.

### Slice 1: status and live view (US-4, US-5)

- **AC-7** Given a camera pushing an accepted codec with a valid credential, then it shows **Online** for its company within 10 s. Status is derived (from the latest stream event, checked against the media server's list of live paths), never stored as a field.
- **AC-8** Given the camera stops pushing, then it shows **Offline** within 30 s, with "Offline há {X} min", and the open player shows "Câmera offline. A imagem volta sozinha quando a câmera reconectar." instead of a spinner.
- **AC-9** Given an Online camera, when a user with `camera:watch` opens it, then it plays in current Chrome, Edge, and Safari over WebRTC (WHEP), with **< 2 s** latency on a normal connection; if WebRTC doesn't connect within a timeout (ADR), the player falls back to HLS (`hls.js`, A3). Full screen is available.
- **AC-10** Video goes from the media server to the browser, never through the API (A7). To watch, the browser asks the API for a short-lived signed **viewer token** for the camera (the API checks the session, the active company, and `camera:watch`, or `camera_recording:read` for playback); then it connects directly to the media server (HTTPS through its Caddy, WebRTC media over UDP), and the media server validates the token on every read and playback through AC-4. A live session lasts 15 minutes and the player renews it (Q2). HLS playlists and segments carry the signed token too, so segment fetches never reach the API (A10).
- **AC-11** The viewing-session start is audited through the API: `app` writes the token request's request record before answering (Q3), with user, camera, and time, readable by the owner and `request_record:read` (B5, A10). No route is left out of the request audit (A10).
- **AC-12** Given a user of company A, then they can't list, see, or get a viewer token for a camera of company B (404 `not_found`), and a token for one camera is refused for another camera and after it expires. Isolation tests cover the list, the detail, the token route, and the authorization route's decisions (A1, A12).
- **AC-13** Given a company is a `Farm` or a `GrainMerchant`, then the module serves it (B2). The people at the grain merchant's office watch the farm's camera as members of the farm with `camera:watch`, switching the active company (B3); a camera is never shared with another company.
- **AC-14** Given an integration key, then it can't reach any camera route, and camera permissions can't be given to a key (B11).
- **AC-15** No audio is played (B6, Q6).
- **AC-55** (Q-P3) Given the assistant (Claude, through MCP) on a member's connection, then it may list and read the company's cameras (name, location, Online/Offline status) only when the member has `camera:read`, held or implied by `camera:watch` (Q163-b); registering, updating, removing a camera, generating a new key, and asking a viewer token stay closed to it (they show the publish secret or open the video) (ADR 0033 D9).
- **AC-56** (Q-P12) No response shows the IP a camera connected from, to the owner or anyone: the camera list and detail carry no IP; the IP lives only on the stream events (AC-19).

### Slice 1: permissions screen (frontend, with the server rules it shows)

- **AC-59** (Q163) Given a member granted `camera:watch` ("Assistir às câmeras"), then the server treats them as also holding `camera:read` ("Ver câmeras"): the implication is derived when authorization is checked, on every path (the screens, the API, the assistant), and `camera:read` is never stored as a separate grant. In the permissions screen, while "Assistir às câmeras" is checked, "Ver câmeras" shows checked and locked; unchecking "Assistir às câmeras" unlocks it and shows it as it is stored. Granting `camera:watch` through any path (the member form, the API, the SCVC MCP connector, a role import or copy) gives the same access, with no step that adds `camera:read`. The implication is applied before the assistant's permission cut too (Q163-b): through a read-only (`read`) assistant connection, a member with only `camera:watch` lists and reads the cameras (AC-55).
- **AC-60** (Q164, Q164-a) Given the cameras feature is on (`FEATURE_CAMERAS=true`) and the video server isn't configured yet (the `MEDIA_*` variables missing), then the camera permissions stay in the permission catalog (`GET /permissions`) and in the permissions screen, with the badge "Ainda não ligadas", so an admin can grant them ahead of time, and a removed or broken configuration never hides grants that still exist. The catalog doesn't depend on the runtime configuration. Given the feature is off (`FEATURE_CAMERAS` off: the system doesn't have the feature), then the camera permissions stay hidden from the catalog and the screen, as the service contracts' are with their flag off.

### Slice 1: lifecycle and LGPD

- **AC-16** Given a camera is removed (soft), then its credential stops working at once and it leaves the grid; its recordings stay until their retention ends (B15). Given the company is removed, then all its cameras' credentials stop working (as `auth` revokes integration keys on `CompanyRemoved`).
- **AC-17** Given `CompanyPurged`, then the module deletes the company's cameras, stream events, and recordings at once (B15): in the recordings storage and in the media server's local buffer. A segment uploaded in the seconds after the purge is removed by the next daily cleanup (within 24 h, an encrypted file with no camera), and the playback cache, which can no longer be served, expires within 2 h (ADR 0036 R5). Recordings don't go into the company's data export; the export lists the cameras only (B14).
- **AC-18** Given `UserPurged`, then nothing of that user stays in the module in plain form: the module keeps no user id; a rotation's change record carries the rotating user as its actor (not in `subject_ids`), and `audit` anonymizes the actor (ADR 0033 D10).
- **AC-19** Stream events keep the camera's `remote_ip`, as personal data, deleted with the company (A13). The IP stays out of the audit records of those events (their change record holds the kind, the reason, and the codec, never the IP), so the event is the only place it lives (Q-P1). A daily job deletes stream events older than 90 days, keeping each camera's latest (Q5); the retained latest event of a camera has its IP erased once it is older than 90 days, the event itself kept (Q-S1).

### Slice 1: infrastructure (verified in the deploy checklist)

- **AC-20** The media server runs on its own server (Cloud VPS 4: 4 vCPU, 8 GB RAM, 100 GB SSD, Ubuntu 24.04 LTS, São Paulo if available) with Docker Compose and its own Caddy, single-purpose; the API stays on EasyPanel, unchanged apart from its new environment variables (in `app`'s table and the env example) and a Tailscale sidecar container next to it (Q8). Configuration comes from environment variables only; no secret in the repository (A7).
- **AC-21** The API and the media server talk only over Tailscale, never the open internet: the API's media authorization route and the media server's API, playback, and internal read ports are reachable only on the private link or localhost. Public on the media server: 443/tcp (Caddy), 1935/tcp (RTMP ingest), and the WebRTC UDP port (A7, A11).
- **AC-22** Nothing runs against production (migrations, configuration on the live servers) before the user's explicit "pode aplicar".
- **AC-54** (Q9) The media server runs the image `bluenviron/mediamtx:1.21.4-ffmpeg` (GPL FFmpeg as a separate program on our own server), after confirming the build has no `--enable-nonfree`; the ADR states the decision is revisited if the system is ever installed on a customer's server instead of hosted by us. The license gate (AC-47), built in slice 1 (Q-P10), records this image as the approved exception; container images are still checked by hand per version.
- **AC-44** (groundwork, future detection, item 1) The media server has CPU headroom, and its Compose file leaves room for one more internal service. The ADR documents the expected future load: ~1 vCPU per 1–2 cameras at 1–2 frames per second on CPU.
- **AC-45** (groundwork, item 2) The media server offers RTSP/RTMP **read** on the internal network interface only. The decision table (AC-4) has an `internal_service` reader principal (a service token plus a source address check), **disabled by default**, with tests: denied when disabled; when enabled, allowed only from the internal network with the token.
- **AC-46** (groundwork, item 4) Camera, stream-event, and recording logic stay inside `monitoring`, behind interfaces a future detection submodule can depend on. No detection tables, enums, routes, or UI placeholders are created.
- **AC-47** (groundwork, item 6; A14, G1–G3) GitHub Actions runs a license check over the backend's Rust dependencies (`backend/deny.toml`) and the frontend's (an allow-list like `deny.toml`, anything outside fails until the user approves it; 0BSD allowed), ready to cover a future worker: it **fails** on AGPL, GPL, and SSPL; LGPL and MPL only **warn** (Q-P6: the Rust allow-list, which fails on them today, is adjusted so), each new one approved by the user. For now it runs on every push to the production branch `build/first-round`, and to `main` once `main` is the default branch, as an alert (G1 b, Q-P6); with paying customers, pull requests with a required check (G1 a). Built in slice 1, in parallel with the rest, as its own step with its owner and a security review (Q-P10). Changing the gate files (`.github/`, `backend/deny.toml`) needs the user's approval and a security review.
- **AC-48** (groundwork, item 7) The cameras ADR has a short section "Future: detection" with the target design and the decisions in [Future: AI detection](#future-ai-detection).

### Slice 2: recording and playback (US-6, US-8)

- **AC-23** Given an Online camera, then the media server records it continuously in 10-minute fMP4 segments (Q-P11), encrypts each closed segment on the media server and uploads it to the recordings storage (Contabo Object Storage, EU, Q-R1; ADR 0036), once upload is allowed (AC-61); a segment in which a simple analysis on the media server finds no motion (judged before upload, ADR 0036 R2) is kept 24 hours after it was recorded, then deleted (Q7 option ii, Q-P5); and each segment older than the camera's `retention_days` is deleted: default 7, from 1 to 30, changed by an owner or `camera:update` (B7). Every camera records; there is no switch per camera. Lowering the retention deletes the older segments at the next cleanup, after a confirmation that says so. An unplanned restart of the media server can lose up to 10 minutes of recording per camera (plus any segment still waiting for upload); a planned restart waits for the uploads first (ADR 0036 R2).
- **AC-57** (Q-P9, Q-R2; LGPD: recordings are images of people, and the system may be sold to other companies) Every recording is encrypted on the media server before upload, so the recordings storage only ever holds ciphertext; the key that opens them (the playback key) is kept off the media server's disk, the API and the storage provider (the method: ADR 0036 R3). The media server's local buffer (segments waiting for upload, the playback cache) is encrypted with a new random key at each boot. Given the media server restarts, then recording and upload resume by themselves, and playback stays unavailable ("Gravações temporariamente indisponíveis.", AC-25) until the platform's operator loads the playback key by hand (Q-R2), with an alert to the operator while it isn't loaded. Checked in the deploy checklist before slice 2 goes live.
- **AC-58** (Q-P4, Q-R1) Recordings live only in the recordings bucket (Contabo Object Storage, EU, in a Contabo account used only for them) and are not backed up: losing the bucket or the playback key loses them. The camera's screen or docs never promise a backup.
- **AC-61** (Q-R3; LGPD Art. 33) Storing recordings in the EU is an international transfer, so recording upload has two switches, both **off by default**: the media server's (`RECORDINGS_UPLOAD_ENABLED`: off, nothing is recorded nor uploaded) and the API's (`MEDIA_RECORDINGS_ENABLED`: off, no recordings routes, playback tokens, nor recordings jobs). Turning either on in production needs the user's explicit OK, given after the company lawyer approves the transfer, recorded in `docs/delivery/decisions.md` and stated in the task of whoever turns it on; no agent turns them on from a general "pode aplicar". Turning the media server's switch off stops the transfer at once; what is already stored stays until its retention or the company's purge (ADR 0036 R9).
- **AC-24** The recordings list is derived from a listing of the camera's objects in the recordings storage for the period (each object's name carries its start and duration); segments are never mirrored in the database.
- **AC-25** Given a user with `camera_recording:read`, when they open a camera's "Gravações", then they see a day/hour timeline of the hours with recording, and play any hour with a playback viewer token, as in AC-10 and AC-12. Given the playback key isn't loaded after a media server restart (AC-57), then the screen shows "Gravações temporariamente indisponíveis." (text by the designer).
- **AC-49** (groundwork, item 3) Playback accepts a camera and a timestamp and starts at that moment, so a future event can open the recording where it happened; a timestamp without recording (none made, or deleted for having no motion) answers that there is no recording at that time; while the playback key isn't loaded, it answers "Gravações temporariamente indisponíveis." (AC-57).
- **AC-50** (groundwork, item 5) The retention cleanup (AC-23) and the company's deletion (AC-17) work over a list of media artifact kinds (only recordings today), so another kind (snapshots) is added later without rewriting them.
- **AC-51** (A7) The system estimates the recordings storage's use as the sum over active cameras of bitrate × retention (bitrate: 512 kbps unless the ADR keeps a measured or declared one per camera; the motion deletion is not counted, so the estimate errs high), against the capacity bought for the recordings bucket (ADR 0036 R8). Given registering a camera or raising a retention would take the estimate above ~80% of that capacity, then the platform's operator is warned (B12); see Q-D1.
- **AC-52** (B12) Given the recordings bucket's real use passes 80% of the bought capacity, or the media server's buffer shows trouble (past 50% full, uploads stuck for 30 minutes, a segment dropped, a segment that failed to encrypt, the playback key not loaded), then the platform's operator is warned, outside the product: a message to a contact set in an environment variable, from a job; no company gets it (ADR 0036 R8).

### Slice 3: offline alerts (US-7)

- **AC-26** Each camera has a responsible: a member of the company with `camera:read`; with none (or one who left or lost the permission), the alert goes to the company's owners (B8). Given a camera with no publish for more than N minutes (default 10, from 5 to 120, per camera; B10) during its expected hours (always, by default, or one optional daily window per camera in Brasília time; B9), then one alert goes to the responsible **by WhatsApp** (B8): provisional text "Câmera {camera_name} ({company_name}) está offline desde {HH:mm}. Confira a energia e o Wi-Fi no local." `monitoring` detects and publishes an event; `notification` only sends, as with the scale's alerts (A8).
- **AC-27** Given the same outage goes on, then no second alert is sent (one per outage). Given the camera comes back, then one recovery message: "Câmera {camera_name} ({company_name}) voltou a funcionar às {HH:mm}, depois de {duration} offline." A drop shorter than N minutes sends nothing.
- **AC-28** In the app, the outage shows on the grid's status badge; there is no in-app notification center (A8).

## Field setup checklist

For the operator in the field; shown on screen after registering a camera (AC-2) and kept in the docs. Texts in pt-BR, provisional; the codec line follows the field test (Q7):

1. Ligue a câmera perto do roteador Starlink e conecte-a ao Wi-Fi (app Intelbras SIM Next, ou IP Utility e o painel web da câmera). Crie uma senha forte de administrador e atualize o firmware.
2. Vídeo:
   - fluxo principal em 1080p, gravando no cartão micro SD (use um cartão de alta resistência, "High Endurance");
   - fluxo extra no codec indicado na tela da câmera (H.265 ou H.264), até 720p, a 512 kbps;
   - microfone desligado.
3. Rede → RTMP: ative, escolha o **fluxo extra** e cole a URL que o sistema mostrou.
4. Instale a câmera no lugar definitivo; proteja os conectores do cabo (caixa de passagem ou fita autofusão); confira o sinal do Wi-Fi no ponto final.
5. Confira no sistema que a câmera aparece **Online**.

Plus the LGPD reminders (B6): "Coloque uma placa visível na área filmada: Ambiente monitorado por câmeras." and "Entregue aos funcionários um aviso por escrito sobre as câmeras." No consent screen in the system, pending the company lawyer's confirmation.

## Storage sizing (slice 2)

Per camera: `bit/s × 86 400 × days ÷ 8` bytes, before the motion deletion (which only lowers it; the last 24 hours are always kept whole, Q-P5).

| Extra stream | Per day | 7 days | 30 days |
|---|---|---|---|
| 512 kbps | ~5.5 GB | ~39 GB | ~166 GB |

Recordings live in the recordings bucket (Contabo Object Storage, EU, Q-R1), bought in 250 GB steps (~€2.50–3 each, ~€10 per TB, list prices of 2026-11-30): at 80%, about 20 cameras per TB for 7 days of continuous recording, ~65 when 80% of the segments are deleted for having no motion, ~5 for 30 days (ADR 0036 R11). Capacity grows by buying more, with no downtime. The media server's 100 GB disk keeps only a 50 GB encrypted buffer (40 GB for segments waiting for upload, up to 10 GB of playback cache), which rides out an outage of the bucket for ~6.5 days with 1 camera, ~1.3 days with 5. If the image is not good enough to identify, the retention days or the capacity are revisited, never the bitrate (Q7, first answer). The estimate (AC-51) and the usage checks (AC-52) warn before it fills. Upload on the site is separate and metered: ~165 GB/month per camera at 512 kbps, 24/7, whether or not anyone watches; the same ~166 GB/month goes from the media server to the bucket (ADR 0036 R7).

## LGPD notes for the company lawyer (slice 2)

For the lawyer's opinion on recording upload (AC-61, Q-R3); the user decides after it. From ADR 0036.

- **Contabo is a processor (operador).** It stores the recordings for the company in the EU, so the transfer needs a basis under LGPD Art. 33: a data processing agreement (DPA) with Contabo, or the standard contractual clauses. What Contabo offers there is for the lawyer to check.
- **The videos leave Brazil encrypted**: Contabo only ever holds ciphertext, and the key that opens them never leaves the company's control (AC-57).
- **The object names leave Brazil unencrypted**: each holds the camera's UUID, the segment's start time and its duration (`cam/<camera_id>/<start>_<duration_ms>.mp4.age`); no company, name, or place. Because segments without motion are deleted after 24 h, the segments that remain show when there was motion in front of each camera. Encrypting the names is possible at a modest cost (more work on the timeline and the cleanups); whether to do it is the user's call after the lawyer's opinion.

## Decisions

Answered by the user on 2026-11-23, 2026-11-24, and 2026-11-25 ([decisions](../../delivery/decisions.md)).

### A. The request against this repository

| # | Decision |
|---|---|
| A1 | No Postgres RLS: companies are isolated in the application (every usecase filters by `actor.company_id()`, module-owned schemas, composite FKs with `company_id`); the isolation tests (AC-12) test the API, the repositories, and the authorization route |
| A2 | Module `monitoring` (crate and schema), the camera as its first entity, room for GPS trackers later; shared types and events in `shared_kernel`; the UI says "Câmeras" |
| A3 | Frontend as it is (Next.js App Router); a native `RTCPeerConnection` WHEP client; `hls.js` accepted only for the HLS fallback; the CSP allows the media server's origin |
| A4 | Pipeline: `product-owner`, Software Architect (ADR, contracts, CI), Database Architect, `backend-dev`/`backend-qa`, `ux-ui-designer`, `frontend-dev`/`frontend-qa`, `security-qa`; the user approves between stages |
| A5 | Append-only by the module's rules (no update usecase on stream events, except Q-S1's IP erasure), no `REVOKE`, so `CompanyPurged` deletes them; UUID v7 as everywhere |
| A6 | No location entity: an optional free-text `location` on the camera |
| A7 | A separate media server (Docker Compose + its own Caddy); the API stays on EasyPanel. Server: Cloud VPS 4 (4 vCPU, 8 GB RAM, 100 GB SSD, 200 Mbit/s, unlimited traffic fair use), São Paulo if available, Ubuntu 24.04 LTS; more storage later. Private link API ↔ media server: Tailscale, never the open internet. Video goes to the browser from the media server, with a short-lived signed viewer token from the API; the media server validates every read and playback with the API over the private link. The publish secret is never visible to the browser. Recordings on the media server's disk (replaced by Q-R1: the recordings storage). The system estimates disk use and warns the admin when a new camera or a retention change would pass ~80% |
| A8 | Alerts through `notification` by WhatsApp; "in-app" is the grid's status badge; a notification center is another feature |
| A9 | Credential placement (RTMP path or query string): the ADR, after the user's test on the camera; the query form is the default whenever the camera accepts it |
| A10 | Short-lived signed tokens or URLs for HLS playlists and segments, so segment fetches don't reach the API's request audit; the viewing-session start is audited through the API; no route is left out of the audit |
| A11 | The authorization route is reachable only from the media server over Tailscale; how and its audit: the ADR |
| A12 | The decision-table tests and the isolation tests are written with slice 1, an explicit exception to "end-to-end tests later" |
| A13 | `remote_ip` kept on stream events, personal data, deleted with the company (and by Q5, Q-S1); kept out of the audit records (Q-P1) |
| A14 | GitHub Actions license gate, set up by the Software Architect; fails on AGPL, GPL, SSPL; LGPL and MPL report only, each new one approved by the user (when it runs: G1) |

### B. Business rules

| # | Decision |
|---|---|
| B1 | Permissions `camera:create`, `camera:read` (grid, status, detail), `camera:update` (name, location, retention, alert settings, a new key; no codec field, Q-P2), `camera:delete`, `camera:watch` (live), `camera_recording:read` (playback). Owners have all; `Restricted` members those granted. `camera:watch` implies `camera:read` (Q163) |
| B2 | `COMPANY_KINDS`: `Farm`, `GrainMerchant` |
| B3 | Watching another company's camera = being its member with `camera:watch`; no sharing between companies |
| B4 | `location`: optional, up to 100 characters |
| B5 | Who watched: the request records `audit` already keeps (start only); no view-session table |
| B6 | Audio never played; mic off in the checklist; a visible sign at the site; employees receive a written notice about the cameras; no consent screen, pending the company lawyer's confirmation; watching is a permission; short retention |
| B7 | `retention_days` default 7, 1 to 30 per camera, by an owner or `camera:update`; every camera records |
| B8 | Offline alert to the camera's responsible (a member with `camera:read`), falling back to the owners; WhatsApp only; texts approved with the screens |
| B9 | Expected hours: always by default; an optional daily window per camera (Brasília) |
| B10 | Minutes before the alert: default 10, from 5 to 120, per camera |
| B11 | Integration keys never reach cameras |
| B12 | Disk alerts go to the platform's operator (a contact in an environment variable, a job), never to a company |
| B13 | A publish in a codec the camera doesn't accept is refused, with a codec message on the camera's detail (the accepted codecs: Q7) |
| B14 | Recordings are deleted with the company and don't go into the data export; the export lists the cameras |
| B15 | A removed camera's recordings stay until their retention ends; a company purge deletes them at once |

### C. The ADR's questions (2026-11-24)

| # | Decision |
|---|---|
| Q1 | AC-6 reworded: no browser-visible response, URL, or log carries a publish credential; `cam/<id>` holds no secret |
| Q2 | A live session lasts 15 minutes, renewed by the player |
| Q3 | `app` writes the viewer-token request's record before answering |
| Q4 | The internal authorization route stays `Anonymous` |
| Q5 | A daily job deletes stream events older than 90 days, keeping each camera's latest |
| Q6 | Cameras with audio are not refused: the media server discards audio on ingest (never recorded nor relayed); the microphone is turned off at installation. Rejected: refuse the publish; record audio |
| Q7 | Field test first; if the camera pushes H.265 and the browsers decode it, H.265 with H.264 as a per-camera fallback; otherwise H.264 at 512 kbps. Continuous recording, deleting segments without motion from slice 2 (option ii). Rejected: the ADR's option (B). The first answer (2026-11-24: 512 kbps H.265, motion recording if the camera allows; if the image isn't good enough to identify, revisit retention or disk, never the bitrate) is read as still holding where the second doesn't replace it (to confirm) |
| Q8 | Tailscale as a sidecar container next to the API on EasyPanel |
| Q9 | `bluenviron/mediamtx:1.21.4-ffmpeg` accepted, on two conditions: no `--enable-nonfree` in the build; the ADR says to revisit it if the system is ever installed on a customer's server |
| Q-S1 | The IP of each camera's retained latest stream event is erased after 90 days; the event is kept |
| Secret | The protections applied stay (`hidepid=2`, single-purpose media VPS); the query form is the default whenever the camera accepts it |
| G1 | (b) for now: direct push, the gate as an alert after the push; (a) pull requests with a required check when there are paying customers |
| G2 | (a) a frontend allow-list like `deny.toml`; anything outside fails until the user approves it |
| G3 | (a) 0BSD allowed in the frontend |

### D. ADR 0033's questions (2026-11-25)

The questions are in [0033, Questions for the user](../../adr/0033-live-cameras-media.md).

| # | Decision |
|---|---|
| Q-P1 | The camera's IP stays out of the audit records of the stream events; it lives only on the event, 90 days (AC-19) |
| Q-P2 | No codec field: the H.264 fallback is set in the camera's own panel; the system accepts H.264, plus H.265 when enabled, and shows which arrives (AC-5, B1) |
| Q-P3 | The assistant may list and read cameras, with the member's `camera:read`; everything else closed (AC-55) |
| Q-P4 | Recordings not backed up (AC-58); where they live changed with Q-R1: the recordings bucket, no longer the media server's disk |
| Q-P5 | **Changed:** segments without motion are kept 24 h before deletion (AC-23); motion from a simple analysis on the media server (ADR 0033 D12) |
| Q-P6 | The license gate runs on every push to `build/first-round`, and to `main` once it is the default branch; MPL and LGPL warn only (AC-47) |
| Q-P7 | The media server's Control API stays outside the API's authorization, protected by the private network, with the deploy checks (AC-4) |
| Q-P8 | AC-6 reads "no log outside the media server" |
| Q-P9 | **Changed:** recordings encrypted at rest (LGPD for the employees filmed; the system may be sold to other companies) (AC-57); since Q-R1, encrypted on the media server before upload (ADR 0036 R3) |
| Q-P10 | The license gate is built in slice 1, in parallel (AC-47, AC-54) |
| Q-P11 | 10-minute segments (AC-23) |
| Q-P12 | The owner doesn't see the camera's IP; the phrase is removed from the ADR (AC-56) |
| Q1 | Confirmed: the URL with the publish secret is shown only at registration and on key rotation (AC-1, AC-3, AC-6) |
| Q-P13 | **Replaced by Q-R2.** (Was: automatic unlock of the recordings disk at boot.) With the recordings in the bucket, a restart no longer stops recording; only playback waits for the key (AC-57) |

### E. ADR 0036's questions: recordings storage (2026-11-30, night)

The questions are in [0036, Answered 2026-11-30 (night)](../../adr/0036-camera-recordings-storage.md). ADR 0036 replaces ADR 0033 D12.

| # | Decision |
|---|---|
| Q-R1 | Recordings in Contabo Object Storage, EU region, one bucket in a Contabo account used only for recordings (AC-23, AC-58) |
| Q-R2 | The playback key is loaded by hand by the platform's operator after a media server restart; recording and upload go on meanwhile (AC-57) |
| Q-R3 | Recordings may be stored outside Brazil (the application stays in Brazil), each encrypted on the media server before upload; upload stays off in production until the user confirms the lawyer's OK on the international transfer (AC-61) |

### F. Permissions (2026-11-30)

| # | Decision |
|---|---|
| Q163 | `camera:watch` implies `camera:read`, derived by the server when authorization is checked and never stored; the permissions screen shows "Ver câmeras" checked and locked while "Assistir às câmeras" is checked (AC-59). Why: checking it only in the screen leaves a gap on every other path that grants permissions (the API, the SCVC MCP connector, a role import or copy). Rejected: the screen's auto-check alone; a hint alone |
| Q164 | The camera permissions stay in the permission catalog and the permissions screen while the video server isn't configured, with the badge "Ainda não ligadas" (AC-60). Why: admins can grant ahead of time; a removed or broken configuration must not hide grants that still exist; the catalog isn't tied to the runtime configuration. Rejected: leaving `camera:*` out of `GET /permissions` (security QA's INFO-1 option) |
| Q164-a | No: with the feature off (`FEATURE_CAMERAS` off, the system doesn't have the feature) the camera permissions stay hidden, as the service contracts' are; only "feature on, video server not configured yet" shows them with the badge (AC-60) |
| Q163-b | Yes: the implication is applied before the assistant's permission cut, like every other path; a member with only `camera:watch` sees the cameras through a read-only assistant connection (AC-55, AC-59) |
| Q163-a | Settled by the architect in ADR 0033 D17, as the user preferred: member answers carry `permissions` (granted) and `effective_permissions` (granted plus implied), and `GET /permissions` carries `implied`, so the screen locks "Ver câmeras" without holding the rule (AC-59) |
| Q164-b | Settled in ADR 0033 D17: `GET /permissions` carries `not_configured`, the codes whose module is on but whose external service isn't configured; the screen shows "Ainda não ligadas" on them (AC-60) |

### Still open

- **Q-D1 The disk estimate's warning (AC-51).** The user said the system "warns the admin" when a new camera or a retention change would pass ~80%. Read here as the platform's operator (B12), with the camera still saved. Also show the person registering or changing it a notice ("O espaço de gravações está quase cheio; avise o suporte.")? Recommendation: yes, a notice, never blocking. Needed before slice 2.
- **A9 / Q7** wait for the user's field test (a check before go-live).
- **The lawyer's OK on the international transfer (AC-61, Q-R3).** Recording upload stays off in production until the user confirms it. What the lawyer should look at: [LGPD notes for the company lawyer](#lgpd-notes-for-the-company-lawyer-slice-2), including whether to encrypt the object names.

## Future: AI detection

Not in this project (request v3). The user intends to add automatic event detection later; slices 1–3 only prepare the ground (AC-44 to AC-50). No detection, model, worker, zone UI, or detection table is built now. Decisions taken by the user, not to reopen ([decisions, 2026-11-23](../../delivery/decisions.md)):

- **Target design:** a separate detection worker reads each camera's stream from the media server over the internal network, runs an object-detection model on 1–2 frames per second, applies zones and rules per camera, and posts append-only events to the backend; clicking an event opens the recording at that moment (AC-49).
- **License:** the system will be sold to other companies, so no Ultralytics/YOLO (AGPL-3.0), and no AGPL, GPL, or SSPL code or model weights anywhere in the product without the user's explicit approval (Q9's media server image is the one approved exception, as a separate program on our server). Candidates: Apache-2.0 models (RF-DETR, YOLOX) through ONNX Runtime (MIT), with `supervision` (MIT) for zones and tracking. The license of both the code and the pretrained weights is checked.
- **Rule kinds:** first, off-hours intrusion, vehicle entry/exit count, and a person in a danger zone. Behind a flag, off by default until the company lawyer's written opinion: cell-phone use and person dwell time. Never: face recognition, person identification, linking detections to employee records, per-employee productivity scores.
- **Runtime:** the worker runs on the separate media server, never on the main system host. If Python, it lives isolated in `workers/detector`, with its own CI (lint, tests, dependency audit) and pinned dependencies.
- **Data:** snapshots with people are personal data, with the recordings' retention and company-deletion rules (AC-50); every event carries a `model_version`.

## Out of scope

PTZ control, AI or object detection (future, see [Future: AI detection](#future-ai-detection); only the groundwork AC-44 to AC-50 is in scope), face recognition or person identification, two-way audio, a mobile app, transcoding, scaling over several media servers, playing or recording audio, alerts by e-mail or any channel other than WhatsApp, a notification center in the app, sharing a camera with another company, a view-session table, mirroring recordings in the database, recordings in the data export, a backup of the recordings (Q-P4), a per-camera codec setting (Q-P2), showing a camera's connection IP (Q-P12),  GPS trackers (a future feature; `monitoring` leaves room for them).

## Needs for other roles

- **Software Architect (the cameras ADR, before any code):** MediaMTX 1.21.4-ffmpeg (Q9); credential placement after the A9 test, the query form by default; the codec outcome of the field test (Q7; the fallback in the camera's panel, Q-P2); how motion is known for the segment deletion and the 24-hour hold (Q7, Q-P5); the recordings' encryption, storage and playback key (Q-P9, Q-R1 to Q-R3, ADR 0036); audio discarded on ingest (Q6); the viewer token (format, 15-minute live session, how the media server checks it, HLS segments); the Tailscale sidecar and the authorization route (A11, Q4, Q8); stream events from hooks vs polling, their 90-day job and the IP erasure (Q5, Q-S1); retention per camera over media artifact kinds; the disk estimate's bitrate (AC-51) and the operator alert job (AC-52); the media server's Compose and Caddy; the license gate (A14, G1–G3, Q-P6, Q-P10); the assistant classification (Q-P3); the route contracts; AC-44 to AC-50; the section "Future: detection".
- **Database Architect:** the `monitoring` schema, append-only stream events without `REVOKE` (A5).
- **ux-ui-designer:** `/cameras` grid, camera detail (Ao vivo, Gravações, Configuração), the registration form with the URL shown once and the checklist with the LGPD reminders, the codec message (no codec setting, Q-P2), the player's states, the retention and alert settings, the disk notice (Q-D1). The farm's menu (#58) shows "Câmeras" too.
