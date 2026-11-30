# Module: monitoring

The company's security cameras (backlog #85): registering a camera and its publish key, the media server's authorization of every publish and view, the viewer token for live view, the camera's Online/Offline status from stream events, and (slice 2) its recordings. The cameras push RTMP out to a separate media server (MediaMTX on its own VPS, behind Starlink CGNAT at the sites); video never passes through the API. The camera is the first entity; the module leaves room for other monitoring devices (GPS trackers) later.

Spec: `docs/product/features/live-cameras.md` (AC-n, decisions A1–A14, B1–B15, Q1–Q9, Q-S1, Q-P1–Q-P12, Q163, Q163-b, Q164, Q164-a, Q-R1–Q-R3). Architecture and contracts: `docs/adr/0033-live-cameras-media.md` (D1–D16; cited below as "ADR D<n>"); recordings (slice 2): `docs/adr/0036-camera-recordings-storage.md` (R1–R13, replaces D12). The ADR owns the infrastructure (topology, Tailscale, Caddy, MediaMTX config, deploy checklist); this file and `docs/` own the module's rules.

**Not this module's responsibility:**
- Members, permissions catalog, the active company, company removal and purge: `party` module (`CompanyRemoved`, `CompanyPurged`)
- Integration keys, and refusing camera permissions on them (B11): `auth` module (`KEY_FORBIDDEN_PERMISSION_PREFIXES` in `shared_kernel`)
- The request records (who started watching, B5) and the change records: `audit` module, written by `app`'s middleware
- The internal listener, its service auth and call-rate alert, the configuration and its startup checks, the jobs runner, the company-kind gate, the assistant's operation classes: `app` (ADR D4, D9)
- Sending offline alerts (slice 3): `notification` module; `monitoring` only detects and publishes
- The media server itself, its Compose, Caddy, and the field-test record: `deploy/media/`, `docs/deploy/media.md`, and `docs/media-server.md` here (written by DevOps, S1-I)

## Topics

This file holds the rules every task in `monitoring` needs. The rest lives in `docs/`, one subject per file: read only the ones the task touches.

| File | What it covers | Read it when |
|---|---|---|
| `docs/cameras.md` | `Camera`, the publish secret and its two URL forms, key rotation, removal, the camera routes, request and response fields, errors and messages, `monitoring.cameras` | working on registering, listing, changing, rotating, or removing cameras |
| `docs/media-access.md` | the internal authorization route, its principals and decision table, the viewer token and the 15-minute live session, the view-start record, the codec policy, audio | working on who may publish or watch, the viewer token, or codecs |
| `docs/stream-events.md` | `StreamEvent`, the derived status (`online`/`offline`, `since`, `codec`, `audio_detected`, `last_rejection`), the stream watcher, the 90-day retention and the IP erasure, `monitoring.camera_stream_events` | working on status, stream events, the watcher, or the prune job |
| `docs/recordings.md` | slice 2, decided and not built: continuous recording uploaded to separate S3-compatible storage, client-side encryption, retention per camera, motion-less segments, playback by time through the media server, the storage estimate and alerts | planning or building slice 2 |
| `docs/integration.md` | the `MediaServer` gateway, events consumed, the data export, audit actions, jobs, the assistant, the lifecycle and LGPD controls, `monitoring.inbox` | touching a gateway, event, job, export, audit record, or the assistant |
| `docs/media-server.md` | the pinned MediaMTX image, its FFmpeg `-buildconf` check (Q9), and the field-test results (A9, Q7) | DevOps writes it (S1-I); read it to know which URL form and codecs the field test confirmed |

## Company kinds

`COMPANY_KINDS = [Farm, GrainMerchant]` (B2): both serve the module; any other kind gets 404 on the camera routes (Company kinds in `backend/docs/authorization.md`). People of one company watch another's camera only by being its members with `camera:watch`, switching the active company (B3); a camera is never shared between companies.

## Glossary

| Business term (pt-BR) | Code name |
|---|---|
| Câmera | `Camera` |
| Local (texto livre, onde a câmera está) | `location` |
| Dias de gravação guardados (retenção) | `retention_days` |
| URL para colar na câmera (RTMP) | `PublishUrls.url` (query form, the default); `PublishUrls.path_form_url` (path form, "se a câmera não aceitar o endereço acima") |
| Chave da câmera | the publish secret (`PublishSecret`), stored only as `publish_secret_hash` |
| Gerar nova chave | `rotate_key` |
| Online / Offline, "Offline há {X} min" | `status.state` (`online`/`offline`), `status.since` |
| Ao vivo | live view: a viewer token with `action: read` |
| Fluxo extra | the camera's sub stream, pushed at 512 kbps (Q7) |
| Codec que chega | `status.codec` (`H264`, `H265`) |
| Microfone ligado | `audio_detected` |
| Envio recusado | a `publish_rejected` stream event; `last_rejection` |
| Servidor de vídeo | the media server (MediaMTX on the media VPS) |
| Gravações | recordings (slice 2) |
| Responsável pela câmera | slice 3 (B8) |

## This module's permissions

Exported in `pub const PERMISSIONS` (B1):

```
camera:create  camera:read  camera:update  camera:delete  camera:watch
```

| Permission | Grants |
|---|---|
| `camera:create` | register a camera (sees its publish URL once) |
| `camera:read` | the grid, status, and detail; also the assistant's list and get (Q-P3) |
| `camera:update` | name, location, retention, a new key (`rotate-key`); from slice 3 the alert settings. No codec field (Q-P2) |
| `camera:delete` | remove a camera (soft) |
| `camera:watch` | ask a viewer token and watch live; a non-CRUD action, like `shared_account:use`. Implies `camera:read`, derived at the check, never stored (Q163, AC-59; `docs/media-access.md`) |
| `camera_recording:read` | slice 2: playback. Not exported yet |

- Owners have all; `Restricted` members have those granted.
- **Integration keys never hold `camera:*` nor `camera_recording:*`** (B11, AC-14): `auth` refuses them on a key's register and update, and every camera usecase also refuses an integration caller (403 `forbidden`).
- **The assistant** reaches only list and get, with the member's `camera:read`, held or implied by `camera:watch` (Q-P3, Q163-b, AC-55): register, update, remove, rotate, and viewer token are `closed` (they show the publish secret or open the video); the viewer-token usecase refuses an assistant connection too. Lines in `backend/assistant-operations.txt` (ADR D9).

## Routes

`POST`, `GET /cameras`, `GET`, `PATCH`, `DELETE /cameras/{id}`, `POST /cameras/{id}/rotate-key`, `POST /cameras/{id}/viewer-tokens` (OpenAPI tag `monitoring`, UI name "Câmeras"); details in `docs/cameras.md` and `docs/media-access.md`. Plus the internal `POST /internal/media/auth`, served only on the internal listener, never on the public router nor in `openapi.json` (`docs/media-access.md`).

- Every public route takes the `Actor`, checks the permission first, filters by `actor.company_id()`, and answers 404 `not_found` for a camera of another company or removed (AC-12).
- Mounted only while cameras are on (the feature flag `FEATURE_CAMERAS=true` and all required `MEDIA_*` variables set, ADR D9; see `backend/app/CLAUDE.md`); off, the routes answer 404. With the flag off (the default), the module's permissions are also left out of the catalog and the assistant reaches none of its operations; its migrations still run, so its tables exist, empty.
- **No response carries the publish secret** except `register` and `rotate-key`, once (AC-1, AC-3, AC-6), with `Cache-Control: no-store`. **No response carries `publish_secret_hash` nor a camera's IP** (AC-6, AC-56, Q-P12).

## Errors

Each topic file lists its codes and messages. pt-BR messages are **provisional**: the `ux-ui-designer` writes the screens' texts and the user approves them (spec, Acceptance criteria). A camera of another company or removed answers 404 `not_found`; a missing permission, an integration key, or the assistant on a closed operation answers 403 `forbidden`. A name race past the check gets the kernel's 409 `conflict`.

## Tables

All tables live in the `monitoring` schema (`sqlx.toml`: `create-schemas = ["monitoring"]`, history in `monitoring._sqlx_migrations`) and follow Table design in `backend/docs/database.md`: `monitoring.cameras` (`docs/cameras.md`), `monitoring.camera_stream_events` (`docs/stream-events.md`), `monitoring.inbox` (`docs/integration.md`). Recordings are never mirrored in Postgres (AC-24).

## Pending (do not implement until defined)

1. **Q-D1, the storage estimate's notice (slice 2, AC-51).** The operator is warned when a new camera or a longer retention would take the estimate past ~80% of the recordings storage's bought capacity (B12, ADR 0036 R8), the change still saved. Open: whether the person registering or changing it also sees a notice ("O espaço de gravações está quase cheio; avise o suporte."). PO recommendation: yes, never blocking. Needed before slice 2.
2. **The lawyer's OK on the international transfer (slice 2, AC-61, Q-R3).** Recordings stored in the EU are an international transfer under LGPD (Art. 33): `RECORDINGS_UPLOAD_ENABLED` and `MEDIA_RECORDINGS_ENABLED` stay off in production until the user's explicit OK, recorded in `docs/delivery/decisions.md` (ADR 0036 R9). The code is built and tested with them off; no agent turns them on.
3. **A9 field test: which publish URL form the camera accepts.** Both forms work from slice 1; the query form is the default whenever the camera accepts it. A check before go-live, not a blocker; its result goes into `docs/media-server.md` (ADR D3, D15 item 5). If the camera splits the URL into "servidor" and "chave de transmissão", the screen says where each part goes (UX).
4. **Q7 field test: H.265 or H.264.** Whether the camera pushes H.265 over RTMP and Chrome, Edge, and Safari decode it (WebRTC and HLS); `MEDIA_H265_ENABLED` is set by the result (off until then), plus 512 kbps, no B-frames, microphone off, RTMPS support. Recorded in `docs/media-server.md`; the field checklist's codec line follows it.
5. **Q7, the first answer.** The spec reads the user's first answer (2026-11-24: 512 kbps H.265, motion recording if the camera allows; if the image isn't good enough to identify, revisit retention or disk, never the bitrate) as still holding where the second doesn't replace it. To confirm with the user.
6. **No consent screen (B6)** stands pending the company lawyer's confirmation. Until then the system has none; the field checklist prompts the sign and the employees' written notice.

Later, not pending: slice 3's offline alerts (B8–B10 decided; the event contract with `notification` is not designed yet), GPS trackers, and AI detection (spec, Future: AI detection; ADR D13). No detection tables, enums, routes, or placeholders are created (AC-46).
