# Live security cameras per company

**Status:** specified, decided (A1–A14 and B1–B15 answered by the user on 2026-11-23; A9 waits for the user's field test; the ADR comes before any code) · **Backlog:** #55 · **Modules:** new `monitoring`, `party` (permission catalog), `notification` (slice 3), `audit`, `app` (wiring, the media authorization route, jobs, new environment variables), `shared_kernel` (events), the infrastructure (a separate media server, linked to the API by Tailscale), CI (license gate) · **Company kinds:** `Farm`, `GrainMerchant`

Source: the user's request of 2026-11-23 ("comprei câmeras para adicionar na fazenda e na cerealista"), version 3 (AI event detection is future work, not in this project: slices 1–3 only prepare the ground), written with names from another project; and the user's answers. Decisions: [decisions, 2026-11-23 #55 request v3, and #55 answers A1–A14, B1–B15](../../delivery/decisions.md). The module's rules go into `backend/crates/monitoring/CLAUDE.md`, created by the Software Architect and `backend-dev` from [Decisions](#decisions) below.

Rules this spec is checked against: [backend](../../../backend/CLAUDE.md) (Boundary rules, Authorization, Company kinds, Audit, Events, Gateways, Changing what is already in production, Conventions), [app](../../../backend/app/CLAUDE.md) (Environment variables, Middleware, RequestHandled), [party](../../../backend/crates/party/CLAUDE.md) (Member, permissions, Company kinds, Purging a company), [auth](../../../backend/crates/auth/CLAUDE.md) (IntegrationKey: secret shown once, stored as a hash), [notification](../../../backend/crates/notification/CLAUDE.md) (How a message is sent, Templates), [audit](../../../backend/crates/audit/CLAUDE.md) (RequestRecord, Anonymization), [weighing](../../../backend/crates/weighing/CLAUDE.md) (Alerts: the scale's responsible), [frontend](../../../frontend/CLAUDE.md).

## Problem

The user bought IP cameras for the farm and for the grain merchant. They want to watch them live in the browser, from the system, with recording on the server and an alert when a camera goes offline. The first real use: one camera at the farm, watched from the grain merchant's office.

Field facts given by the user (non-negotiable):

- Both sites use Starlink behind CGNAT: nothing on the internet can connect *into* a site. **The camera pushes its stream out** to the media server over RTMP; the server never pulls.
- Camera: Intelbras VIPW 1230 B (Wi-Fi, 1080p, RTSP, RTMP push, ONVIF, H.265/H.264, main and extra stream, microphone, micro SD up to 256 GB). Other Intelbras/Dahua-family cameras behave the same, so the model is never hardcoded.
- Upload is metered and shared: the camera pushes the **extra stream** (≤ 720p, 0.5–1 Mbit/s, **H.264**) 24/7; full quality stays on the camera's micro SD. Main stream ~2 Mbit/s ≈ 650 GB/month per camera; extra stream ~0.5 Mbit/s ≈ 160 GB/month.
- H.264 only on the pushed stream (browser WebRTC support for H.265 is unreliable).
- Audio: the camera sends AAC, which WebRTC can't play, and the server doesn't transcode. Audio is off on the camera. The microphone would capture workers' conversations (LGPD).
- RTMP is unencrypted: an accepted risk for farm-yard cameras (recorded in the ADR); the upgrade path is a VPN instead of public RTMP.

## Who

| Who | Needs |
|---|---|
| Owner of a farm or grain merchant | register the company's cameras, watch them live, see the recordings, know when one is offline |
| A member granted camera permissions | watch live (`camera:watch`), see recordings (`camera_recording:read`) |
| The user (Luan), as the platform's operator | set up each camera in the field with the URL the system gives; keep the media server's disk from filling |

## Slices

Each slice starts only after the previous one is accepted by the user.

| Slice | Delivers | Needs |
|---|---|---|
| 1 Live view | register a camera, its push URL shown once, rotate the key, the media authorization check, online/offline status, the viewer token and the live player; groundwork AC-44–AC-48 | the ADR (media server, credential placement after the A9 test, viewer token, Tailscale link, deploy, routes); the CI license gate |
| 2 Recording and playback | recordings kept `retention_days` per camera, a day/hour timeline, playback (also by timestamp), the disk estimate and the disk check; groundwork AC-49–AC-50 | slice 1 |
| 3 Offline alerts | one alert per outage after N minutes, and on recovery, to the camera's responsible by WhatsApp | slice 1; `notification` (#3) |

## User stories

- **US-1** As an owner, I want to register a camera with a name and where it is, so that it shows on the company's camera screen.
- **US-2** As an owner, I want the system to give me the URL to paste in the camera's panel, shown once with a copy button, and a short checklist, so that I set the camera up in the field without asking anyone.
- **US-3** As an owner, I want to generate a new key for a camera, so that a leaked or lost URL stops working at once.
- **US-4** As a member allowed to watch, I want a grid of the company's cameras with Online / Offline status, and to open one live in full screen, so that I see the farm from the office.
- **US-5** As a viewer, I want a clear message when the camera is offline, instead of an endless spinner.
- **US-6** As an owner, I want each camera's recordings kept for a number of days and shown on a day/hour timeline, so that I can see what happened last night. (slice 2)
- **US-7** As the responsible for a camera, I want to be told once when it has been offline for more than N minutes, and again when it is back, so that I fix the Wi-Fi or the power without being flooded on every Starlink drop. (slice 3)
- **US-8** As the platform's operator, I want to be warned before the media server's disk fills with recordings, and when a new camera or a longer retention would fill it. (slice 2)

## Acceptance criteria

Texts in pt-BR are provisional: the `ux-ui-designer` writes the screens' texts and the user approves them. Each AC points to the decision that holds its rule ([Decisions](#decisions)).

### Slice 1: register, key, media authorization (US-1, US-2, US-3)

- **AC-1** Given an owner or a member with `camera:create` (B1), when they register a camera with a name (required, not empty, unique among the company's cameras not removed) and an optional location (free text, up to 100 characters; A6, B4), then the camera is created active, and the response carries, **this once only**, the ready-to-paste RTMP URL with the publish credential (placement by the ADR after the A9 field test). The credential is ≥ 32 random bytes, URL-safe, stored only as a hash (as `auth`'s integration keys), and never shown again.
- **AC-2** Given the registration was saved, then the screen shows the URL with a copy button, the warning "Esta URL aparece só agora. Guarde-a ou gere uma nova chave depois." and the field checklist ([Field setup checklist](#field-setup-checklist)).
- **AC-3** Given a camera, when an owner or a member with `camera:update` generates a new key ("Gerar nova chave", confirmed with an `AlertDialog`), then the new URL is shown once, the old credential stops working at once (whether a live publish is cut at once is for the ADR; recommended yes), and the rotation is audited (`monitoring.camera.rotate_key`, with who and when; never the secret).
- **AC-4** The media server asks the API's authorization route (over Tailscale only, A7) for every `publish`, `read`, `playback`, and `api` action; deny by default. A `publish` is allowed only when the credential matches an **active** camera of a company not removed, and is mapped to that camera's internal path; otherwise denied, with a `publish_rejected` stream event when the credential identifies a camera. A `read` or `playback` is allowed only with a valid viewer token (AC-10) for that camera and action, not expired. The `internal_service` reader (AC-45) is denied while disabled. Tests first: the decision table (A12).
- **AC-5** Given a publish whose video is not H.264, then it is refused (B13) with a `publish_rejected` event with the codec, and the camera's detail shows "A câmera está enviando H.265. Configure o fluxo extra em H.264."
- **AC-6** The publish secret is never visible to the browser in any URL, path, or response, except the one registration or rotation response (AC-1, AC-3), and never in a log, an audit record, or an event; no media server internal path reaches the browser either (A7 hard constraint; [backend, Audit](../../../backend/CLAUDE.md#audit)).

### Slice 1: status and live view (US-4, US-5)

- **AC-7** Given a camera pushing H.264 with a valid credential, then it shows **Online** for its company within 10 s. Status is derived (from the latest stream event, checked against the media server's list of live paths), never stored as a field.
- **AC-8** Given the camera stops pushing, then it shows **Offline** within 30 s, with "Offline há {X} min", and the open player shows "Câmera offline. A imagem volta sozinha quando a câmera reconectar." instead of a spinner.
- **AC-9** Given an Online camera, when a user with `camera:watch` opens it, then it plays in current Chrome, Edge, and Safari over WebRTC (WHEP), with **< 2 s** latency on a normal connection; if WebRTC doesn't connect within a timeout (ADR), the player falls back to HLS (`hls.js`, A3). Full screen is available.
- **AC-10** Video goes from the media server to the browser, never through the API (A7). To watch, the browser asks the API for a short-lived signed **viewer token** for the camera (the API checks the session, the active company, and `camera:watch`, or `camera_recording:read` for playback); then it connects directly to the media server (HTTPS through its Caddy, WebRTC media over UDP), and the media server validates the token on every read and playback through AC-4. HLS playlists and segments carry the signed token too, so segment fetches never reach the API (A10).
- **AC-11** The viewing-session start is audited through the API: the token request is a request record (user, camera, time), readable by the owner and `request_record:read` (B5, A10). No route is left out of the request audit (A10).
- **AC-12** Given a user of company A, then they can't list, see, or get a viewer token for a camera of company B (404 `not_found`), and a token for one camera is refused for another camera and after it expires. Isolation tests cover the list, the detail, the token route, and the authorization route's decisions (A1, A12).
- **AC-13** Given a company is a `Farm` or a `GrainMerchant`, then the module serves it (B2). The people at the grain merchant's office watch the farm's camera as members of the farm with `camera:watch`, switching the active company (B3); a camera is never shared with another company.
- **AC-14** Given an integration key, then it can't reach any camera route, and camera permissions can't be given to a key (B11).
- **AC-15** No audio is played (B6).

### Slice 1: lifecycle and LGPD

- **AC-16** Given a camera is removed (soft), then its credential stops working at once and it leaves the grid; its recordings stay until their retention ends (B15). Given the company is removed, then all its cameras' credentials stop working (as `auth` revokes integration keys on `CompanyRemoved`).
- **AC-17** Given `CompanyPurged`, then the module deletes the company's cameras, stream events, and recordings on the media server at once (B15). Recordings don't go into the company's data export; the export lists the cameras only (B14).
- **AC-18** Given `UserPurged`, then nothing of that user stays in the module in plain form: rotation records carry the user's id in `subject_ids`, and `audit` anonymizes them.
- **AC-19** Stream events keep the camera's `remote_ip`, as personal data in the audit, deleted with the company (A13).

### Slice 1: infrastructure (verified in the deploy checklist)

- **AC-20** The media server runs on its own server (Cloud VPS 4: 4 vCPU, 8 GB RAM, 100 GB SSD, Ubuntu 24.04 LTS, São Paulo if available) with Docker Compose and its own Caddy; the API stays on EasyPanel untouched, apart from its new environment variables (in `app`'s table and `.env.example`). Configuration comes from environment variables only; no secret in the repository (A7).
- **AC-21** The API and the media server talk only over Tailscale, never the open internet: the API's media authorization route and the media server's API, playback, and internal read ports are reachable only on the private link or localhost. Public on the media server: 443/tcp (Caddy), 1935/tcp (RTMP ingest), and the WebRTC UDP port (A7, A11).
- **AC-22** Nothing runs against production (migrations, configuration on the live servers) before the user's explicit "pode aplicar".
- **AC-44** (groundwork, future detection, item 1) The media server has CPU headroom, and its Compose file leaves room for one more internal service. The ADR documents the expected future load: ~1 vCPU per 1–2 cameras at 1–2 frames per second on CPU.
- **AC-45** (groundwork, item 2) The media server offers RTSP/RTMP **read** on the internal network interface only. The decision table (AC-4) has an `internal_service` reader principal (a service token plus a source address check), **disabled by default**, with tests: denied when disabled; when enabled, allowed only from the internal network with the token.
- **AC-46** (groundwork, item 4) Camera, stream-event, and recording logic stay inside `monitoring`, behind interfaces a future detection submodule can depend on. No detection tables, enums, routes, or UI placeholders are created.
- **AC-47** (groundwork, item 6; A14) GitHub Actions runs on pull requests to `main` (configured by the Software Architect), with a license check over the backend's Rust dependencies and the frontend's, ready to cover a future worker: it **fails** on AGPL, GPL, and SSPL; LGPL and MPL are **reported only**, and each new one needs the user's approval.
- **AC-48** (groundwork, item 7) The media ADR has a short section "Future: detection" with the target design and the decisions in [Future: AI detection](#future-ai-detection).

### Slice 2: recording and playback (US-6, US-8)

- **AC-23** Given an Online camera, then the media server records it, on its own disk, in 1-hour fMP4 segments, and deletes each segment older than the camera's `retention_days`: default 7, from 1 to 30, changed by an owner or `camera:update` (B7). Every camera records; there is no switch. Lowering the retention deletes the older segments at the next cleanup, after a confirmation that says so.
- **AC-24** The recordings list is derived from the media server's playback list for the camera and period; segments are never mirrored in the database.
- **AC-25** Given a user with `camera_recording:read`, when they open a camera's "Gravações", then they see a day/hour timeline of the hours with recording, and play any hour with a playback viewer token, as in AC-10 and AC-12.
- **AC-49** (groundwork, item 3) Playback accepts a camera and a timestamp and starts at that moment, so a future event can open the recording where it happened; a timestamp without recording answers that there is no recording at that time.
- **AC-50** (groundwork, item 5) The retention cleanup (AC-23) and the company's deletion (AC-17) work over a list of media artifact kinds (only recordings today), so another kind (snapshots) is added later without rewriting them.
- **AC-51** (A7) The system estimates the media disk's use as the sum over active cameras of bitrate × retention (bitrate: 1 Mbit/s unless the ADR keeps a measured or declared one per camera). Given registering a camera or raising a retention would take the estimate above ~80% of the media disk, then the platform's operator is warned (B12); see Q-D1.
- **AC-52** (B12) Given the media disk's real use passes 80%, then the platform's operator is warned, outside the product: a message to a contact set in an environment variable, from a job; no company gets it.

### Slice 3: offline alerts (US-7)

- **AC-26** Each camera has a responsible: a member of the company with `camera:read`; with none (or one who left or lost the permission), the alert goes to the company's owners (B8). Given a camera with no publish for more than N minutes (default 10, from 5 to 120, per camera; B10) during its expected hours (always, by default, or one optional daily window per camera in Brasília time; B9), then one alert goes to the responsible **by WhatsApp** (B8): provisional text "Câmera {camera_name} ({company_name}) está offline desde {HH:mm}. Confira a energia e o Wi-Fi no local." `monitoring` detects and publishes an event; `notification` only sends, as with `TicketsAwaitingStockDetected` (A8).
- **AC-27** Given the same outage goes on, then no second alert is sent (one per outage). Given the camera comes back, then one recovery message: "Câmera {camera_name} ({company_name}) voltou a funcionar às {HH:mm}, depois de {duration} offline." A drop shorter than N minutes sends nothing.
- **AC-28** In the app, the outage shows on the grid's status badge; there is no in-app notification center (A8).

## Field setup checklist

For the operator in the field; shown on screen after registering a camera (AC-2) and kept in the docs. Texts in pt-BR, provisional:

1. Ligue a câmera perto do roteador Starlink e conecte-a ao Wi-Fi (app Intelbras SIM Next, ou IP Utility e o painel web da câmera). Crie uma senha forte de administrador e atualize o firmware.
2. Vídeo:
   - fluxo principal em H.264, 1080p, gravando no cartão micro SD (use um cartão de alta resistência, "High Endurance");
   - fluxo extra em **H.264**, até 720p, de 512 a 1024 kbps;
   - áudio desligado.
3. Rede → RTMP: ative, escolha o **fluxo extra** e cole a URL que o sistema mostrou.
4. Instale a câmera no lugar definitivo; proteja os conectores do cabo (caixa de passagem ou fita autofusão); confira o sinal do Wi-Fi no ponto final.
5. Confira no sistema que a câmera aparece **Online**.

Plus the LGPD reminders (B6): "Coloque uma placa visível na área filmada: Ambiente monitorado por câmeras." and "Entregue aos funcionários um aviso por escrito sobre as câmeras." No consent screen in the system, pending the company lawyer's confirmation.

## Disk sizing (slice 2)

Per camera: `bit/s × 86 400 × days ÷ 8` bytes. Target 0.5–1 Mbit/s per camera (extra stream).

| Extra stream | Per day | 7 days | 30 days |
|---|---|---|---|
| 0.5 Mbit/s | ~5.4 GB | ~38 GB | ~162 GB |
| 1 Mbit/s | ~10.8 GB | ~76 GB | ~324 GB |

The media server starts with 100 GB SSD, so ~80 GB usable at the 80% mark: about 2 cameras at 0.5 Mbit/s or 1 camera at 1 Mbit/s for 7 days. Disk is the binding constraint; more storage comes later from the provider (A7). The estimate (AC-51) and the real-use check (AC-52) warn before it fills. Upload on the site is separate and metered: ~160 GB/month per camera at 0.5 Mbit/s, ~325 GB/month at 1 Mbit/s, 24/7, whether or not anyone watches.

## Decisions

Answered by the user on 2026-11-23 ([decisions](../../delivery/decisions.md)); all as recommended except A7, A10, B6, and A14, written as the user answered.

### A. The request against this repository

| # | Decision |
|---|---|
| A1 | No Postgres RLS: companies are isolated in the application (every usecase filters by `actor.company_id()`, module-owned schemas, composite FKs with `company_id`); the isolation tests (AC-12) test the API, the repositories, and the authorization route |
| A2 | Module `monitoring` (crate and schema), the camera as its first entity, room for GPS trackers later; shared types and events in `shared_kernel`; the UI says "Câmeras" |
| A3 | Frontend as it is (Next.js App Router); a native `RTCPeerConnection` WHEP client; `hls.js` accepted only for the HLS fallback; the CSP in `next.config` allows the media server's origin |
| A4 | Pipeline: `product-owner`, Software Architect (ADR, contracts, CI), Database Architect, `backend-dev`/`backend-qa`, `ux-ui-designer`, `frontend-dev`/`frontend-qa`, `security-qa`; the user approves between stages |
| A5 | Append-only by the module's rules (no update usecase on stream events), no `REVOKE`, so `CompanyPurged` deletes them; UUID v7 as everywhere |
| A6 | No location entity: an optional free-text `location` on the camera |
| A7 | A separate media server (Docker Compose + its own Caddy); the API stays on EasyPanel untouched. Server: Cloud VPS 4 (4 vCPU, 8 GB RAM, 100 GB SSD, 200 Mbit/s, unlimited traffic fair use), São Paulo if available, Ubuntu 24.04 LTS; more storage later. Private link API ↔ media server: Tailscale, never the open internet. Video goes to the browser from the media server, with a short-lived signed viewer token from the API; the media server validates every read and playback with the API over the private link. The publish secret is never visible to the browser (how: ADR, after A9). Recordings on the media server's disk. The system estimates disk use and warns the admin when a new camera or a retention change would pass ~80% |
| A8 | Alerts through `notification` by WhatsApp; "in-app" is the grid's status badge; a notification center is another feature |
| A9 | Credential placement (RTMP path or query string): the ADR, after the user's test on the camera |
| A10 | Short-lived signed tokens or URLs for HLS playlists and segments, so segment fetches don't reach the API's request audit; the viewing-session start is audited through the API; no route is left out of the audit |
| A11 | The authorization route is reachable only from the media server over Tailscale; how (a second listener or a shared secret) and its audit: the ADR |
| A12 | The decision-table tests and the isolation tests are written with slice 1, an explicit exception to "end-to-end tests later" |
| A13 | `remote_ip` kept on stream events, personal data in the audit, deleted with the company |
| A14 | GitHub Actions on pull requests to `main`, set up by the Software Architect; fails on AGPL, GPL, SSPL; LGPL and MPL report only, each new one approved by the user |

### B. Business rules

| # | Decision |
|---|---|
| B1 | Permissions `camera:create`, `camera:read` (grid, status, detail), `camera:update` (name, location, retention, alert settings, a new key), `camera:delete`, `camera:watch` (live), `camera_recording:read` (playback). Owners have all; `Restricted` members those granted |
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
| B13 | A non-H.264 publish is refused, with a codec message on the camera's detail |
| B14 | Recordings are deleted with the company and don't go into the data export; the export lists the cameras |
| B15 | A removed camera's recordings stay until their retention ends; a company purge deletes them at once |

### Still open

- **Q-D1 The disk estimate's warning (AC-51).** The user said the system "warns the admin" when a new camera or a retention change would pass ~80%. Read here as the platform's operator (B12), with the camera still saved. Also show the person registering or changing it a notice ("O disco de gravações está quase cheio; avise o suporte.")? Recommendation: yes, a notice, never blocking.
- **A9** waits for the user's field test.

## Future: AI detection

Not in this project (request v3). The user intends to add automatic event detection later; slices 1–3 only prepare the ground (AC-44 to AC-50). No detection, model, worker, zone UI, or detection table is built now. Decisions taken by the user, not to reopen ([decisions, 2026-11-23 #55 request v3](../../delivery/decisions.md)):

- **Target design:** a separate detection worker reads each camera's stream from the media server over the internal network, runs an object-detection model on 1–2 frames per second, applies zones and rules per camera, and posts append-only events to the backend; clicking an event opens the recording at that moment (AC-49).
- **License:** the system will be sold to other companies, so no Ultralytics/YOLO (AGPL-3.0), and no AGPL, GPL, or SSPL code or model weights anywhere in the product without the user's explicit approval. Candidates: Apache-2.0 models (RF-DETR, YOLOX) through ONNX Runtime (MIT), with `supervision` (MIT) for zones and tracking. The license of both the code and the pretrained weights is checked.
- **Rule kinds:** first, off-hours intrusion, vehicle entry/exit count, and a person in a danger zone. Behind a flag, off by default until the company lawyer's written opinion: cell-phone use and person dwell time. Never: face recognition, person identification, linking detections to employee records, per-employee productivity scores.
- **Runtime:** the worker runs on the separate media server, never on the main system host. If Python, it lives isolated in `workers/detector`, with its own CI (lint, tests, dependency audit) and pinned dependencies.
- **Data:** snapshots with people are personal data, with the recordings' retention and company-deletion rules (AC-50); every event carries a `model_version`.

## Out of scope

PTZ control, AI or object detection (future, see [Future: AI detection](#future-ai-detection); only the groundwork AC-44 to AC-50 is in scope), face recognition or person identification, two-way audio, a mobile app, transcoding, scaling over several media servers, playing audio, alerts by e-mail or any channel other than WhatsApp, a notification center in the app, sharing a camera with another company, a view-session table, mirroring recordings in the database, recordings in the data export, GPS trackers (a future feature; `monitoring` leaves room for them).

## Needs for other roles

- **Software Architect (ADR before any code):** MediaMTX pinned v1.x vs xiu (read the pinned version's docs); credential placement after the A9 test, keeping the secret away from the browser; the viewer token (format, lifetime, how the media server checks it, HLS segments); the Tailscale link and the authorization route (A11); stream events from hooks vs polling; retention per camera (per-path config vs a cleanup job) over media artifact kinds; the disk estimate's bitrate (AC-51) and the operator alert job (AC-52); the media server's Compose and Caddy; the GitHub Actions license gate (A14); the route contracts; AC-44 to AC-50; the section "Future: detection".
- **Database Architect:** the `monitoring` schema, append-only stream events without `REVOKE` (A5).
- **ux-ui-designer:** `/cameras` grid, camera detail (Ao vivo, Gravações, Configuração), the registration form with the URL shown once and the checklist with the LGPD reminders, the player's states, the retention and alert settings, the disk notice (Q-D1).
