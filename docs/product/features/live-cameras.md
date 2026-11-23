# Live security cameras per company

**Status:** specified (blocked by the open questions) · **Backlog:** #55 · **Modules:** a new module (name open, Q-C2), `party` (permission catalog), `notification` (slice 3), `audit`, `app` (wiring, internal media routes, jobs), `shared_kernel` (events), the infrastructure (a media server next to the API; slice 4: a detection worker, Q-C1) · **Company kinds:** open (Q-B2; recommended `Farm` and `GrainMerchant`)

Source: the user's request of 2026-11-23 ("comprei câmeras para adicionar na fazenda e na cerealista"), version 2 (adds slice 4, AI event detection, and narrows the out of scope to face recognition and person identification), written with names from another project. Where it conflicts with this repository's rules, the repository's rules win, and each conflict is in [Open questions](#open-questions), section A, undecided. Nothing here is a rule yet: rules go into the new module's `CLAUDE.md` once the user answers.

Rules this spec is checked against: [backend](../../../backend/CLAUDE.md) (Boundary rules, Authorization, Company kinds, Audit, Events, Gateways, Changing what is already in production, Conventions), [app](../../../backend/app/CLAUDE.md) (Environment variables, Middleware, RequestHandled), [party](../../../backend/crates/party/CLAUDE.md) (Member, permissions, Company kinds, Purging a company), [auth](../../../backend/crates/auth/CLAUDE.md) (IntegrationKey: secret shown once, stored as a hash), [notification](../../../backend/crates/notification/CLAUDE.md) (How a message is sent, Templates), [audit](../../../backend/crates/audit/CLAUDE.md) (RequestRecord, Anonymization), [weighing](../../../backend/crates/weighing/CLAUDE.md) (Alerts: the scale's responsible), [frontend](../../../frontend/CLAUDE.md).

## Problem

The user bought IP cameras for the farm and for the grain merchant. They want to watch them live in the browser, from the system, with recording on the server and an alert when a camera goes offline. The first real use: one camera at the farm, watched from the grain merchant's office.

Field facts given by the user (non-negotiable):

- Both sites use Starlink behind CGNAT: nothing on the internet can connect *into* a site. **The camera pushes its stream out** to the server over RTMP; the server never pulls.
- Camera: Intelbras VIPW 1230 B (Wi-Fi, 1080p, RTSP, RTMP push, ONVIF, H.265/H.264, main and extra stream, microphone, micro SD up to 256 GB). Other Intelbras/Dahua-family cameras behave the same, so the model is never hardcoded.
- Upload is metered and shared: the camera pushes the **extra stream** (≤ 720p, 512–1024 kbps, **H.264**) 24/7; full quality stays on the camera's micro SD. Main stream ~2 Mbps ≈ 650 GB/month per camera; extra stream ~0.5 Mbps ≈ 160 GB/month.
- H.264 only on the pushed stream (browser WebRTC support for H.265 is unreliable).
- Audio: the camera sends AAC, which WebRTC can't play, and the server doesn't transcode. Audio is off on the camera by default. The microphone captures workers' conversations (LGPD, Q-B6).
- RTMP is unencrypted: an accepted risk for farm-yard cameras (to be recorded in the ADR); the upgrade path is a VPN instead of public RTMP.

## Who

| Who | Needs |
|---|---|
| Owner of a farm or grain merchant | register the company's cameras, watch them live, see the recordings, know when one is offline |
| A member allowed to (permissions, Q-B1) | watch live; maybe see recordings |
| The user (Luan), as the platform's operator | set up each camera in the field with the URL the system gives; keep the server's disk from filling |

## Slices

Each slice starts only after the previous one is accepted by the user (the user's rule).

| Slice | Delivers | Needs |
|---|---|---|
| 1 Live view | register a camera, its push URL shown once, rotate the key, the publish check, online/offline status, the live player | the ADR (media server, credential placement, internal routes, deploy), Q-A*, Q-B1–B6, B11, B13, B14 |
| 2 Recording and playback | recordings kept `retention_days` per camera, a day/hour timeline, playback through the API, the disk check | slice 1; Q-B7, B12, B14 |
| 3 Offline alerts | an alert per outage after N minutes, and on recovery; debounced | slice 1; Q-A8, Q-B8–B10 |
| 4 AI event detection | zones and rules per camera, a detection worker with a pretrained model, detection events with start and end and a snapshot, the "Eventos" tab, a daily summary | slices 2 and 3; Q-C1–C14 |

## User stories

- **US-1** As an owner, I want to register a camera with a name and where it is, so that it shows on the company's camera screen.
- **US-2** As an owner, I want the system to give me the URL to paste in the camera's panel, shown once with a copy button, and a short checklist, so that I set the camera up in the field without asking anyone.
- **US-3** As an owner, I want to generate a new key for a camera, so that a leaked or lost URL stops working at once.
- **US-4** As a member allowed to watch, I want a grid of the company's cameras with Online / Offline status, and to open one live in full screen, so that I see the farm from the office.
- **US-5** As a viewer, I want a clear message when the camera is offline, instead of an endless spinner.
- **US-6** As an owner, I want each camera's recordings kept for a number of days and shown on a day/hour timeline, so that I can see what happened last night. (slice 2)
- **US-7** As the responsible for a camera, I want to be told once when it has been offline for more than N minutes, and again when it is back, so that I fix the Wi-Fi or the power without being flooded on every Starlink drop. (slice 3)
- **US-8** As the platform's operator, I want to be warned before the server's disk fills with recordings. (slice 2)
- **US-9** As an owner, I want to draw zones over a camera's image (the workshop, the yard's entry), so that events say where they happened. (slice 4)
- **US-10** As an owner, I want rules per camera and zone (a person in the yard at night, a truck crossing the entry line, a person in a zone longer than N minutes, a phone in hand longer than N seconds), so that the system reports operational events. (slice 4)
- **US-11** As an allowed member, I want an "Eventos" tab with a timeline filtered by camera, zone, class, and period, where an event opens the recording at that moment, so that I check what happened without watching hours of video. (slice 4)
- **US-12** As an owner, I want a daily summary per camera (time with people per zone, vehicle entries and exits, phone-use events), labeled as estimates, so that I see the day's operation at a glance. (slice 4)
- **US-13** As an owner, I want a rule to be able to alert me as the offline alert does, so that I know of a night intrusion when it happens. (slice 4; Q-C9)

## Acceptance criteria

Texts in pt-BR are provisional: the `ux-ui-designer` writes the screens' texts and the user approves them. "Module doc" means the new module's `CLAUDE.md`, to be written when the questions are answered; each AC names the section it will hold.

### Slice 1: register, key, publish check (US-1, US-2, US-3)

- **AC-1** Given an owner (or a member with the create permission, Q-B1), when they register a camera with a name (required, not empty, unique among the company's cameras not removed) and an optional location (Q-B4), then the camera is created active, and the response carries, **this once only**, the ready-to-paste RTMP URL (with the publish credential in the place the ADR chooses, Q-A9). The credential is ≥ 32 random bytes, URL-safe, stored only as a hash (as `auth`'s integration keys), and never shown again. (Module doc: Camera, Publish credential.)
- **AC-2** Given the registration was saved, then the screen shows the URL with a copy button, the warning "Esta URL aparece só agora. Guarde-a ou gere uma nova chave depois." and the field checklist ([Field setup checklist](#field-setup-checklist)).
- **AC-3** Given a camera, when an allowed user generates a new key ("Gerar nova chave", confirmed with an `AlertDialog`), then the new URL is shown once, the old credential stops working at once (a camera publishing with it is refused at its next connection; whether a live publish is cut at once is for the ADR, recommended yes), and the rotation is audited (`<module>.camera.rotate_key`, with who and when; never the secret).
- **AC-4** Given the media server asks the API to authorize a `publish`, when the credential matches an **active** camera of a company that is not removed, then it is allowed and mapped to that camera's internal path; anything else (unknown, rotated, inactive or removed camera, removed company) is denied, and a `publish_rejected` stream event is recorded for the camera when the credential identifies one. Every other action (`read`, `playback`, `api`) is denied unless it comes from the API itself (ADR). Deny by default. (Module doc: Publish check; tests first: the decision table.)
- **AC-5** Given a publish whose video is not H.264, then it is refused (Q-B13, recommended) with a `publish_rejected` event with the codec, and the camera's detail shows "A câmera está enviando H.265. Configure o fluxo extra em H.264."
- **AC-6** No response the browser receives, no URL it opens, and no log line contains a publish credential or a media server internal path, except the one registration or rotation response (AC-1, AC-3). The audit records the rotation without the secret ([backend, Audit](../../../backend/CLAUDE.md#audit): key secrets never go into an audit record, an event, or a log).

### Slice 1: status and live view (US-4, US-5)

- **AC-7** Given a camera pushing H.264 with a valid credential, then it shows **Online** for its company within 10 s. Status is derived (from the latest stream event, checked against the media server's list of live paths), never stored as a field.
- **AC-8** Given the camera stops pushing, then it shows **Offline** within 30 s, with "Offline há {X} min", and the open player shows "Câmera offline. A imagem volta sozinha quando a câmera reconectar." instead of a spinner.
- **AC-9** Given an Online camera, when an allowed user opens it, then it plays in current Chrome, Edge, and Safari over WebRTC (WHEP), with **< 2 s** latency on a normal connection; if WebRTC doesn't connect within a timeout (ADR), the player falls back to HLS. Full screen is available.
- **AC-10** The browser talks only to the API: the WHEP signaling and the HLS playlists go through API routes of the camera (`/cameras/{id}/...`, no `/api` prefix: Q-A10), which check the session, the active company, and the permission before proxying to the media server on localhost. The WebRTC media itself flows over UDP to the media server.
- **AC-11** Given a user of company A, then they can't list, see, watch, or proxy a camera of company B: 404 `not_found`, as for any record of another company ([backend, Authorization](../../../backend/CLAUDE.md#authorization)). An integration test covers the list, the detail, and every proxy route.
- **AC-12** Given a company whose kind isn't served by the module (Q-B2), then its routes answer 404 and the menu hides "Câmeras" ([backend, Company kinds](../../../backend/CLAUDE.md#company-kinds)).
- **AC-13** Given an integration key, then it can't reach any camera route (Q-B11, recommended): camera permissions can't be given to a key.
- **AC-14** No audio is played in slice 1 (WebRTC can't play AAC; Q-B6).
- **AC-15** Every view start is on record with user, camera, and time (Q-B5 decides where: the request records `audit` already keeps, or a view-session record of the module).

### Slice 1: lifecycle and LGPD

- **AC-16** Given a camera is removed (soft), then its credential stops working at once and it leaves the grid. Given the company is removed, then all its cameras' credentials stop working (as `auth` revokes integration keys on `CompanyRemoved`).
- **AC-17** Given `CompanyPurged`, then the module deletes the company's cameras, stream events, view records (if any), and recordings on disk ([party, Purging a company](../../../backend/crates/party/CLAUDE.md#purging-a-company)). Whether recordings go into the company's data export is Q-B14 (recommended: no).
- **AC-18** Given `UserPurged`, then nothing of that user stays in the module in plain form (a view-session record, if Q-B5 chooses one, is deleted or anonymized; rotation records carry the user's id in `subject_ids`).

### Slice 1: infrastructure (verified in the deploy checklist)

- **AC-19** The media server's API, playback, WHEP, and HLS ports listen on 127.0.0.1 (or the internal network) only, never public; only RTMP ingest (1935/tcp), HTTPS (443), and the WebRTC UDP port are public. The internal authorization route the media server calls is unreachable from the internet.
- **AC-20** The stack starts on a clean server with configuration from environment variables only; no secret in the repository; the API's new variables go into `app`'s table and `.env.example` ([app, Environment variables](../../../backend/app/CLAUDE.md#environment-variables)). How (EasyPanel or Docker Compose) is Q-A7.
- **AC-21** Nothing runs against production (migrations, configuration on the live server) before the user's explicit "pode aplicar".

### Slice 2: recording and playback (US-6, US-8)

- **AC-22** Given an Online camera, then the server records its stream in 1-hour fMP4 segments, and deletes each segment older than the camera's `retention_days` (default 7; range and who changes it: Q-B7). Lowering the retention deletes the older segments at the next cleanup, after a confirmation that says so.
- **AC-23** The recordings list is derived from the media server's playback list for the camera and period; segments are never mirrored in the database.
- **AC-24** Given an allowed user (Q-B1), when they open a camera's "Gravações", then they see a day/hour timeline of the hours with recording, and play any hour through the API, with the same checks as AC-10 and AC-11.
- **AC-25** Given the recordings disk passes 80% use, then the operator is warned (Q-B12: who and how).

### Slice 3: offline alerts (US-7)

- **AC-26** Given a camera with no publish for more than N minutes (default 10, per camera; Q-B10) during its expected hours (Q-B9), then one alert is sent to its recipients (Q-B8) by WhatsApp (and e-mail, Q-B8): provisional text "Câmera {camera_name} ({company_name}) está offline desde {HH:mm}. Confira a energia e o Wi-Fi no local." The module detects and publishes an event; `notification` only sends, as with `TicketsAwaitingStockDetected` ([notification, How a message is sent](../../../backend/crates/notification/CLAUDE.md#how-a-message-is-sent)).
- **AC-27** Given the same outage goes on, then no second alert is sent (one per outage). Given the camera comes back, then one recovery message: "Câmera {camera_name} ({company_name}) voltou a funcionar às {HH:mm}, depois de {duration} offline." A drop shorter than N minutes sends nothing.
- **AC-28** In the app, the outage shows on the grid's status badge; there is no in-app notification center (Q-A8).

### Slice 4: AI event detection (US-9 to US-13)

The system reports **events**, not judgments about people. Everything here waits for Q-C1–C14, above all the LGPD and labor questions (Q-C2, Q-C3).

- **AC-29** Given an allowed user (Q-C5) on a camera's detail, when they draw a polygon over a current snapshot of the camera and name it, then the zone is saved with normalized coordinates (0–1), unique name among the camera's zones.
- **AC-30** Given a zone, when an allowed user creates a rule (zone, kind, parameters, active hours in Brasília, active), then it is saved per camera. Kinds in this slice: `person` in the zone during hours H; `cell phone` overlapping a `person` for more than N seconds; a vehicle (`car`, `truck`, `motorcycle`, `bus`) crossing a line (entry/exit count); `person` dwell in the zone above N minutes. Class names come from the loaded model, never from a fixed list in the code.
- **AC-31** Given detection is on for a camera, then the worker reads that camera's stream from the media server on the internal network only (never from the camera, never over the internet), with an internal read credential the publish check accepts only from the worker's address (extends AC-4), sampling 1–2 frames per second (configurable), CPU by default.
- **AC-32** Given a person stands in a zone with a dwell rule for 10 minutes, then exactly one event is recorded, with start and end within ±10 s of reality (tracking keeps one track per object).
- **AC-33** Given a truck drives through an entry line once, then the count goes up once, not once per frame.
- **AC-34** Every event carries the camera, rule, zone, class, track, start, end (the end as a separate closing record; Q-A5 applies), the highest confidence, the snapshot, and the **model version** (required, so results of different models are never mixed). The worker sends events to an internal route with a service token and an idempotency key: a retry never creates a duplicate (Q-A11 applies).
- **AC-35** Each event has one JPEG snapshot of its start frame with the boxes drawn, kept with the recordings' retention (Q-C4) and served only through the API with the same checks as AC-10 and AC-11. No face crop, face embedding, or face recognition is ever stored or computed.
- **AC-36** Given the model file is swapped (configuration and a worker restart), then detection works without a code change and new events carry the new model version.
- **AC-37** Given detection is turned off for a camera, then all processing of that camera stops within 10 s.
- **AC-38** Zones, rules, events, and snapshots are isolated by company with the same tests as AC-11; the worker connects to nothing outside the internal network, except to download the model at build time.
- **AC-39** The "Eventos" tab lists events with filters (camera, zone, class, period), paginated; clicking one opens the slice 2 playback at its start.
- **AC-40** The daily summary card shows time with people per zone, vehicle entries and exits, and the count of phone-use events, derived by queries (never stored), labeled "Estimativas da detecção automática".
- **AC-41** The detection settings show, always visible, the notice (provisional, Q-C3): "As detecções automáticas podem errar. Não use estes eventos como única base para decisões disciplinares."
- **AC-42** A rule marked to alert sends its alert through the slice 3 path (`notification`; recipients and channel Q-C9).
- **AC-43** Given `CompanyPurged`, then zones, rules, events, and snapshots are deleted with the cameras (AC-17); whether events go into the data export is Q-C4.

**Non-goals of slice 4 (the user's):** face recognition, person identification, or linking a detection to an employee or member; per-employee productivity scores; custom training pipelines (labeling and training happen offline later, with Label Studio or CVAT and the training tool); skeleton-based action recognition.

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

Plus a reminder (Q-B6): "Avise que o local é monitorado: coloque uma placa visível na área filmada."

## Disk sizing (slice 2)

Per camera: `kbps × 86 400 × days ÷ 8` bytes (kbps × 1000 for bits).

| Extra stream | Per day | 7 days | 30 days |
|---|---|---|---|
| 512 kbps | ~5.5 GB | ~39 GB | ~166 GB |
| 1 Mbps | ~10.8 GB | ~76 GB | ~324 GB |

So 4 cameras at 1 Mbps kept 7 days need ~300 GB on the server, plus free room; the 80% check (AC-25) warns before it fills. The server's disk and its price bound how many cameras and days the platform can keep (Q-B7). Upload on the site is separate and metered: ~160 GB/month per camera at 0.5 Mbps, ~325 GB/month at 1 Mbps, 24/7, whether or not anyone watches.

## Out of scope

PTZ control, face recognition or person identification (in any slice), two-way audio, a mobile app, transcoding, scaling over several servers, playing audio (slice 1), alerts by any channel other than the existing e-mail and WhatsApp, a notification center in the app, sharing a camera with another company (see Q-B3), mirroring recordings in the database, GPS trackers (a future feature; only the module's name should leave room for them, Q-A2). AI detection only as slice 4 defines it.

## Needs for other roles

- **Software Architect (ADR before any code):** media server (MediaMTX pinned v1.x vs xiu; read the pinned version's docs), credential placement (RTMP path vs query string; the user tests the camera), stream events from hooks vs polling, retention per camera (per-path config vs a cleanup job), the internal authorization route and how the proxy/EasyPanel keeps it private, the WHEP/HLS proxy routes and their audit volume (Q-A10), the UDP port through the platform, the deploy (Q-A7), and the contracts of the routes.
- **Database Architect:** the module's schema, append-only rows within this repository's conventions (Q-A5).
- **Software Architect, slice 4:** the detection worker (Q-C1), its internal read credential and event route, the server sizing (Q-C6), the model license (Q-C7).
- **ux-ui-designer:** the zone editor, the rules form, the "Eventos" tab, the daily summary card, the notice (slice 4); `/cameras` grid, camera detail (Ao vivo, Gravações, Configuração), the registration form with the URL shown once and the checklist, the player's states.

## Open questions

### A. Conflicts between the request and this repository (the repository wins until the user decides)

1. **Q-A1 "RLS policies" / "existing tenant mechanism".** This backend has no Postgres RLS: companies are isolated in the application (every usecase filters by `actor.company_id()`, module-owned schemas, composite FKs with `company_id`; [backend, Authorization](../../../backend/CLAUDE.md#authorization) and Boundary rules). Recommendation: no RLS; the isolation test of AC-11 tests the API and the repositories.
2. **Q-A2 Module name `monitoramento` and `kernel`.** Identifiers are English here, and the kernel is `shared_kernel` (IDs, events, shared value objects). The crate's name is open: `cameras` (precise) or `monitoring` (generic, could host GPS trackers later, as the request asks). Recommendation: `monitoring`, schema `monitoring`, with the camera as its first entity; the UI says "Câmeras".
3. **Q-A3 Frontend stack "React + Vite + Wouter".** The frontend is Next.js (App Router) with nuqs, TanStack Query, RHF, Zod, shadcn/ui ([frontend](../../../frontend/CLAUDE.md)). The route `/cameras` is pt-BR already ("câmeras"). A native `RTCPeerConnection` WHEP client fits; `hls.js` is a new dependency and needs its reason (frontend Conventions): the HLS fallback. Also the CSP in `next.config` must allow the media connections. Recommendation: Next.js as it is; `hls.js` accepted only for the fallback.
4. **Q-A4 Agents Bússola/Prancheta/Alicerce/Torno.** They don't exist here. Mapped to: `product-owner` (this spec), the Software Architect (ADR and route contracts), the Database Architect (schema), `backend-dev` + `backend-qa`, `ux-ui-designer`, `frontend-dev` + `frontend-qa`, `security-qa` at the end ([CLAUDE.md](../../../CLAUDE.md), Agents). The user's "stop for approval between stages" stays.
5. **Q-A5 "Append-only facts, `REVOKE UPDATE/DELETE`", "uuid v7".** UUID v7 is already the convention. `REVOKE UPDATE/DELETE` is not: no module uses it, and these rows must be deletable on `CompanyPurged` and `UserPurged` (LGPD), which a revoke would block. Recommendation: append-only by the module's rules and repositories (no update usecase), as `audit` does, without `REVOKE`; the purge deletes them.
6. **Q-A6 `location_id` / "site".** No location entity exists: the company itself is the place (`inventory` keeps stock "per company (the location)"); `party`'s establishments (#28) are a partner's CNPJs, not the company's sites. Recommendation: an optional free-text `location` on the camera ("Silo 2", "Portaria"), no new entity (Q-B4).
7. **Q-A7 Deploy: "Docker Compose + Caddy".** Production runs on EasyPanel, with its proxy (Traefik) in front of the API ([app, Environment variables](../../../backend/app/CLAUDE.md#environment-variables), Middleware: the client IP is right "only while exactly one proxy sits in front of the API"). Adding Caddy in front would be a second proxy and break the IP rule (and the rate limit on `/auth/*`). Options: (a) the media server as one more EasyPanel service, with 1935/tcp and the UDP port published by EasyPanel, TLS by its proxy; (b) Docker Compose + Caddy on the same server outside EasyPanel (two proxies competing for 443); (c) a separate small server for media only. Recommendation: (a), confirmed by the Architect; (c) if EasyPanel can't publish UDP.
8. **Q-A8 "In-app alerts" and "a WhatsApp channel later".** `notification` has no in-app channel, only e-mail and WhatsApp, and WhatsApp already exists (Evolution API) behind the `MessageGateway` trait. Recommendation: alerts by WhatsApp (and e-mail?) through `notification` now; "in-app" = the status badge on the grid (AC-28); a notification center is a separate feature.
9. **Q-A9 Credential in the RTMP path vs query string.** The request prefers the query string if the camera accepts it, and the user will test it on the device. Not a product decision; the ADR records the user's test. Needs: the result of that test.
10. **Q-A10 Routes `/api/cameras/{id}/whep` and the request audit.** This API has no `/api` prefix (it lives on `api.<domain>`), so the routes are `/cameras/{id}/whep` etc. Bigger: `app` writes one `RequestHandled` per request, and for a `GET` before the response ([app, RequestHandled](../../../backend/app/CLAUDE.md#requesthandled)). HLS through the API means a playlist and a segment request every few seconds per viewer, each one an audit row and a database write before it is served. Options: (a) only WHEP through the API, HLS used rarely (fallback); (b) exclude the media sub-routes from the request audit, keeping one record per view start; (c) HLS served by the media server with a short-lived signed token issued by the API. Recommendation: the Architect chooses between (b) and (c); the user approves any route left out of the audit, since today every request is audited.
11. **Q-A11 Internal route `/internal/media/auth`.** No route here is "internal only"; every route goes through the middleware and the audit. The Architect defines how it is reachable only from the media server (a second listener on the internal network, or a shared secret header) and whether its calls are audited (they come every connection).
12. **Q-A12 "Tests first" and "integration test against the proxy endpoints".** This repo asks tests with every usecase and leaves end-to-end tests for the end of the project ([backend, Tests](../../../backend/CLAUDE.md#tests)). Recommendation: the decision-table tests (unit, with fakes) and the isolation test of AC-11 are written with slice 1 as the user asks, as an explicit exception to "end-to-end tests later".
13. **Q-A13 `remote_ip` in stream events.** IPs are personal data here ([backend, Audit](../../../backend/CLAUDE.md#audit)). A camera's IP behind CGNAT is the site's Starlink address, not a person's, but the rule doesn't distinguish. Recommendation: keep it (useful to tell a rotated key in use elsewhere), mark it as personal in the audit, and delete it with the company.

### B. Business questions for the user

1. **Q-B1 Permissions.** Recommendation: `camera:create`, `camera:read` (grid, status, detail), `camera:update` (name, location, retention, alert settings, and generating a new key, which shows a new URL), `camera:delete`, and two of their own: `camera:watch` (live view; reading the grid doesn't mean watching people) and `camera_recording:read` (playback). Owners have all; a `Restricted` member only those granted.
2. **Q-B2 Company kinds.** The user bought cameras for the farm and the grain merchant. Recommendation: `Farm` and `GrainMerchant`.
3. **Q-B3 Watching the farm's camera from the grain merchant.** A camera belongs to one company. Today a person sees another company's data only as its member, switching the active company. Options: (a) the people at the grain merchant's office are members of the farm with `camera:watch` and switch company (nothing new); (b) share a camera with another company (new, crosses companies). Recommendation: (a).
4. **Q-B4 Where the camera is.** Optional free text `location` (Q-A6)? Recommendation: yes, up to 100 characters.
5. **Q-B5 Who watched what.** The request records of `audit` already keep who opened a camera's live route, when, and from where (start only), readable by the owner. The request asks for a view session with start and end. The end is hard to know (the media flows straight to the media server) and the table would be personal data with its own purge. Options: (a) the existing request records only (start); (b) a view session in the module with start and end, shown on the camera's detail. Recommendation: (a) for slice 1; (b) later if the user wants durations.
6. **Q-B6 LGPD: filmed workers, the microphone.** The images are personal data of workers and visitors; the company is the controller. Recommendations: audio never played (the system can't switch the camera's mic, only refuse to play it; AC-14), and the checklist tells to switch it off; the checklist reminds to put up a visible sign "Ambiente monitorado por câmeras"; who may watch is a permission (Q-B1); recordings kept a short time (Q-B7) and deleted with the company. Needs from the user: whether a notice or consent text is shown anywhere in the system (recommended: no consent screen; a sign at the site, and the company's lawyer confirms).
7. **Q-B7 Retention.** Default 7 days. Who changes it, and the range? Recommendation: owner or `camera:update`, from 1 to 30 days per camera (the server's disk is the platform's cost; above 30 is a decision on price and disk). Also: does every camera record from slice 2 on, or is recording a per-camera switch? Recommendation: always records.
8. **Q-B8 Who gets the offline alert, and how.** Options: (a) the company's owners; (b) a responsible member per camera, as the scale's `responsible_user_id` (a member with `camera:read`), falling back to the owners; channel WhatsApp only (as the scale's alert) or WhatsApp and e-mail. Recommendation: (b), WhatsApp only. Texts of AC-26 and AC-27 to approve.
9. **Q-B9 "Expected hours".** Options: (a) always (24/7); (b) one daily window per camera (e.g., 06:00–22:00, Brasília); (c) per weekday. Recommendation: (a) as default, with (b) optional per camera.
10. **Q-B10 Minutes before the alert.** Default 10, per camera. Range? Recommendation: 5 to 120 minutes.
11. **Q-B11 Integration keys and cameras.** Can a program's key read status or watch? Recommendation: no; camera permissions can't be given to a key.
12. **Q-B12 Disk alert at 80%.** The disk is the platform's, not a company's, and there is no platform admin yet ([platform-admin](platform-admin.md), postponed). Recommendation: an operator alert outside the product (a WhatsApp or e-mail to the address in an environment variable, from a job in `app`), not to any company.
13. **Q-B13 H.265 push.** Refuse (the camera stays Offline with the codec message, AC-5) or accept and flag (it records but may not play in the browser)? Recommendation: refuse.
14. **Q-B14 Recordings and the company's purge and export.** On purge, recordings are deleted (AC-17). Do they go into the .zip export ([company-data-export](company-data-export.md))? Recommendation: no (size, and at most `retention_days` old); the export lists the cameras only.
15. **Q-B15 Removing a camera.** A removed camera's recordings: deleted at once, or kept until their retention ends? Recommendation: kept until retention ends, then gone; a purge deletes them at once.

### C. Slice 4, AI event detection (request version 2)

1. **Q-C1 A Python service in a Rust-only repository.** The worker is Python 3.12 (`ultralytics`, `supervision`, `opencv-python-headless`); the repository has Rust and Next.js only, with no Python rules, no Python agent, and dependency audits only for `cargo` and `pnpm` (`security-qa`). Options: (a) Python worker in its own folder (`detection/`) with its own `CLAUDE.md`, pinned dependencies (lock file), `pip-audit`, and an owner agent (`backend-dev` extended, or a new agent); (b) the worker in Rust (ONNX runtime with an exported model, own tracking and zones): one language, more work, fewer ready tools. Recommendation: (a), with its rules written before any code, and slice 4 started only after slices 1–3 are accepted.
2. **Q-C2 LGPD and labor law for automatic detection of workers.** Rules like "phone in hand for N seconds" and "dwell time in the workshop" monitor employees' behavior, even without identifying them: the image and the events are personal data of identifiable people (anyone at the farm knows who was in the workshop), and labor courts look at proportionality and the purpose of monitoring. The system can't choose the legal basis; the company (the controller) does. Needs: the purpose of each rule kind, the legal basis (recommended: the employer's legitimate interest for security and operations, with a balancing test), and the company's lawyer's review **before** slice 4 is built. Recommendation: build the security rules (intrusion at night, vehicle count) first; the phone-use and dwell rules only after the lawyer's review, and never per person (already a non-goal).
3. **Q-C3 Notice texts.** The on-screen notice (AC-41) and the sign at the site (Q-B6) must also tell workers about automatic detection. Recommendation: on screen as AC-41; at the site, "Ambiente monitorado por câmeras com detecção automática de eventos"; the company's lawyer approves both.
4. **Q-C4 Snapshots with people.** A snapshot is a picture of people: personal data. Recommendation: kept with the camera's recording retention (Q-B7, 1–30 days), events kept as long as their snapshot, deleted with the camera's retention, on removal of the camera (as Q-B15), and on `CompanyPurged`; not in the data export (the event list without snapshots, at most). Needs: whether events (without snapshots) may be kept longer than the recordings, for the daily summaries.
5. **Q-C5 Permissions.** Recommendation: two pairs, not one per table: `detection_setting:read` and `detection_setting:update` (zones, rules, turning detection on or off for a camera), and `detection_event:read` (the "Eventos" tab, the snapshots, the daily summary). Owners have all; a `Restricted` member only those granted; integration keys never (as Q-B11).
6. **Q-C6 Server capacity.** "At least 4 cameras on a 4-vCPU server" CPU-only takes most of the server; the API, Postgres, the media server, and the other EasyPanel services share it today. Options: (a) the worker on the same server, with a CPU limit; (b) a separate server for the worker (and maybe the media server), reached over a private network; (c) a GPU server later. Recommendation: (b) when slice 4 starts, sized by a measured test on the real camera; the Architect decides with the cost.
7. **Q-C7 Model license.** Ultralytics YOLO (code and weights) is AGPL-3.0: using it in a network service may oblige publishing the service's source, unless an Ultralytics Enterprise license is bought. Options: (a) buy the license; (b) an Apache/MIT-licensed detector (e.g., RT-DETR from its original repository, YOLOX, or another permissive model exported to ONNX), with `supervision` (MIT) kept; (c) accept AGPL for the worker only, as a separate service, after the lawyer confirms it doesn't reach the rest. Recommendation: (b) or (a); not (c) without the lawyer. The model is swappable by configuration (AC-36), so the license choice doesn't change the design.
8. **Q-C8 "The existing ledger" and `calc_version`.** Neither exists here: events of this feature live in the camera module's own tables (Q-A2), and no grain-discount `calc_version` exists in the docs (the scale's discounts are used as received; weighing Pending 1). Recommendation: detection events in the module; `model_version` required as asked, on its own merit.
9. **Q-C9 Detection alerts.** Do rule alerts go out by WhatsApp, to whom, and with what limit? A busy yard could send dozens a day. Recommendation: per rule, an "alertar" switch, off by default; recipients as Q-B8 (the camera's responsible); at most one alert per rule per 30 minutes; text to approve.
10. **Q-C10 Who sees the daily summary.** Recommendation: the same as Q-C5's `detection_event:read`; never on the home dashboard (#27) in this slice.
11. **Q-C11 Which rule kinds ship.** Recommendation: all four kinds as written, with the phone-use and dwell kinds behind Q-C2.
12. **Q-C12 Detection per camera.** On by default, or off until turned on? Recommendation: off by default; turning it on is audited (`<module>.camera.enable_detection`) and shows the notice (AC-41).
13. **Q-C13 Worker failure.** If the worker is down, cameras still stream and record; is an alert sent? Recommendation: an operator alert, as Q-B12, not to the companies; the "Eventos" tab shows "Detecção parada desde {HH:mm}".
14. **Q-C14 Order.** Slice 4 depends on slices 2 (playback) and 3 (alerts). Recommendation: keep it fourth, specified now, built only after 1–3 are accepted and Q-C2 and Q-C7 are answered.
