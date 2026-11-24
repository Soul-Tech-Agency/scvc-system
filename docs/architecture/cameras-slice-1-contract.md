# Cameras slice 1 contract: module `monitoring` (#55)

What the `monitoring` crate, `app`, `auth`, `data_export`, and the media infrastructure promise each other for slice 1 (live view). The design and its reasons are in the [media architecture ADR](media-architecture-adr.md); the acceptance criteria in the [spec](../product/features/live-cameras.md); the user's decisions in [decisions, 2026-11-23 and 2026-11-24](../delivery/decisions.md). Every convention of [backend](../../backend/CLAUDE.md), [app](../../backend/app/CLAUDE.md), and the earlier contracts ([slice 0](slice-0-contract.md), [wave 1](wave-1-contract.md), [wave 2](wave-2-contract.md)) holds: SQL from constants, runtime `FromRow` queries with `#[sqlx::test]` tests, composite FKs with `company_id` inside the module, schema-qualified names, `SET LOCAL lock_timeout = '5s'`, a down file per migration.

Before any code: the PO writes `backend/crates/monitoring/CLAUDE.md` from the spec, this contract, and the ADR (the module's rules live there, not here), and the Database Architect reviews section 4.

## 1. Scope

| In slice 1 | Out (slice that brings it) |
|---|---|
| Camera `register`, `get`, `list`, `update`, `rotate_key`, `remove`; viewer token (`read`); the internal auth route (rows 1–13 with 12a, 15–16 of the ADR's table); the stream watcher job; the 90-day stream-event cleanup job (ADR Q5); the audio-dropping remux (ADR Q6); `CompanyRemoved`, `CompanyPurged` subscribers; `export_company` (cameras); `auth` refusing camera permissions on integration keys; the media Compose, MediaMTX and Caddy config for development and the deploy | recording, playback, `camera_recording:read`, viewer token `playback`, `api_service` principal, retention job, disk estimate and `/internal/media/disk-usage`, media artifact kinds (slice 2); offline alerts, `CameraOfflineDetected`, alert settings (slice 3); detection (never in this project) |

No item of a "Pending" list is touched.

## 2. Module identity

| | |
|---|---|
| Crate | `backend/crates/monitoring` (Q-A2) |
| Schema | `monitoring` (`sqlx.toml`: `create-schemas = ["monitoring"]`, `table-name = "monitoring._sqlx_migrations"`) |
| `COMPANY_KINDS` | `Farm`, `GrainMerchant` (B2); add the row to the Company kinds table of `backend/CLAUDE.md` |
| `PERMISSIONS` (slice 1) | `camera:create`, `camera:read`, `camera:update`, `camera:delete`, `camera:watch` (B1). `camera_recording:read` is added in slice 2, with the feature it guards |
| UI name | "Câmeras" |
| OpenAPI tag | `monitoring` |

`camera:update` covers name, location, retention, and `rotate_key` (B1). There is no camera `purge` usecase.

## 3. Entities

**Camera** (`monitoring.cameras`)

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | v7, generated in `new`; also the media path `cam/<id>` |
| company_id | `Uuid` | |
| name | `String` | required, trimmed, 1–100 characters; unique in the company among cameras not removed |
| location | `Option<String>` | trimmed, empty → `None`, at most 100 characters (B4) |
| retention_days | `i16` | 1–30, default 7 (B7); stored now, used from slice 2 |
| publish_secret_hash | `String` | SHA-256 (hex) of the secret; never leaves `infra/database` except to the credential check |
| secret_rotated_at | `DateTime<Utc>` | `created_at` on `register`; set by `rotate_key` |
| created_at | `DateTime<Utc>` | |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` and by the `CompanyRemoved` subscriber |

**StreamEvent** (`monitoring.camera_stream_events`), append-only by the module's rules (no update usecase, no `REVOKE`, Q-A5)

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | v7 |
| company_id, camera_id | `Uuid` | the camera's |
| kind | `StreamEventKind` | `publish_started`, `publish_stopped`, `publish_rejected` |
| reason | `Option<StreamEventReason>` | required on `publish_rejected`: `invalid_credential`, `camera_removed`, `codec_not_supported`; optional on `publish_stopped`: `media_server_unreachable`; `None` on `publish_started` |
| codec | `Option<String>` | the video codec as MediaMTX names it (`H264`, `H265`, ...), when known |
| remote_ip | `Option<String>` | personal data (Q-A13) |
| occurred_at | `DateTime<Utc>` | |

**Value objects:** `PublishSecret` (generate, hash, constant-time verify; `Debug` prints `[redacted]`), `ViewerToken` (section 6), `MediaPath` (parses `cam/<uuid>`, `in/<uuid>`, and `in/<uuid>/<secret>` with the secret exactly 43 base64url characters, anything else is invalid; `Debug` redacts the secret).

**Derived, never stored:** `CameraStatus { state: online | offline, since: Option<DateTime<Utc>> }` from the latest event (ADR section 7); `last_rejection` = the latest `publish_rejected` after the latest `publish_started`, if any.

## 4. Tables (for the Database Architect)

```sql
CREATE TABLE monitoring.cameras (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  name                TEXT NOT NULL,
  location            TEXT,
  retention_days      SMALLINT NOT NULL DEFAULT 7 CHECK (retention_days BETWEEN 1 AND 30),
  publish_secret_hash TEXT NOT NULL,
  secret_rotated_at   TIMESTAMPTZ NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  deleted_at          TIMESTAMPTZ,
  UNIQUE (id, company_id)
);
CREATE UNIQUE INDEX cameras_company_name_uq ON monitoring.cameras (company_id, name) WHERE deleted_at IS NULL;
CREATE INDEX cameras_company_list_idx ON monitoring.cameras (company_id, created_at DESC, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE monitoring.camera_stream_events (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  camera_id   UUID NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('publish_started', 'publish_stopped', 'publish_rejected')),
  reason      TEXT CHECK (reason IN ('invalid_credential', 'camera_removed', 'codec_not_supported', 'media_server_unreachable')),
  codec       TEXT,
  remote_ip   TEXT,
  occurred_at TIMESTAMPTZ NOT NULL,
  FOREIGN KEY (camera_id, company_id) REFERENCES monitoring.cameras (id, company_id),
  CHECK (
    (kind = 'publish_started' AND reason IS NULL)
    OR (kind = 'publish_stopped' AND (reason IS NULL OR reason = 'media_server_unreachable'))
    OR (kind = 'publish_rejected' AND reason IN ('invalid_credential', 'camera_removed', 'codec_not_supported'))
  )
);
CREATE INDEX camera_stream_events_latest_idx ON monitoring.camera_stream_events (camera_id, occurred_at DESC, id DESC);
CREATE INDEX camera_stream_events_company_idx ON monitoring.camera_stream_events (company_id);
```

The Database Architect reviews and may change: the `CHECK` tying `kind` and `reason`; `remote_ip` as `TEXT` vs `INET` (other modules keep IPs as text); case-insensitive name uniqueness (`lower(name)`, as other modules do or don't); the "latest event per camera" query the watcher runs every 5 s over all cameras (`DISTINCT ON (camera_id)` vs `LATERAL` with the index above); the "latest event of one camera" query of the auth route (throttle and cooldown); whether `camera_stream_events_company_idx` is needed for the purge only; the 90-day cleanup (ADR Q5, approved: delete events older than 90 days, keeping each camera's latest), its query and its index use; `ON DELETE` behavior (the purge deletes events before cameras, in one transaction). New tables only: nothing existing changes.

## 5. HTTP routes (public listener)

All take the `Actor` (active company), check the permission first, filter by `actor.company_id()`, and answer 404 `not_found` for a camera of another company or removed (AC-11). Mounted behind `app`'s company-kind check (AC-12). Bodies and errors follow backend HTTP. No response ever contains `publish_secret_hash`, and only `register` and `rotate_key` contain the secret (AC-6).

**Camera (response type)**

```json
{
  "id": "uuid", "name": "Portaria", "location": "Silo 2", "retention_days": 7,
  "status": { "state": "online", "since": "2026-11-23T10:00:00-03:00" },
  "last_rejection": { "reason": "codec_not_supported", "codec": "H265", "occurred_at": "..." },
  "created_at": "...", "deleted_at": null
}
```

`last_rejection` is `null` unless section 3 says otherwise; `remote_ip` is never returned (only the audit and the export hold it). `status.since` is `null` for a camera that never connected.

| Route | Permission | Request | Success | Errors (besides 401, 403 `forbidden`, 404 `not_found`) |
|---|---|---|---|---|
| `POST /cameras` | `camera:create` | `{ "name", "location"?, "retention_days"? }` | 201 `{ data: Camera & { "publish": PublishUrls } }` | 422 `invalid` on `name` ("Informe o nome da câmera.", "O nome pode ter até 100 caracteres."), `location` ("O local pode ter até 100 caracteres."), `retention_days` ("A retenção deve ser de 1 a 30 dias."); 409 `conflict` (name taken) |
| `GET /cameras?page&per_page` | `camera:read` | | 200 `{ data: [Camera], meta }`, order `created_at DESC, id DESC` | 422 `invalid` pagination |
| `GET /cameras/{id}` | `camera:read` | | 200 `{ data: Camera }` | |
| `PATCH /cameras/{id}` | `camera:update` | any of `name`, `location` (`null` clears), `retention_days` | 200 `{ data: Camera }` | as `POST` |
| `POST /cameras/{id}/rotate-key` | `camera:update` | empty | 200 `{ data: Camera & { "publish": PublishUrls } }` | |
| `DELETE /cameras/{id}` | `camera:delete` | | 200 `{ data: Camera }` (with `deleted_at`) | |
| `POST /cameras/{id}/viewer-tokens` | `camera:watch`, and a user (an integration gets 403 `forbidden`, `Forbidden("user")`) | `{ "action": "read" }` (`playback` from slice 2) | 200 `{ data: { "token", "expires_at", "whep_url", "hls_url", "status": CameraStatus } }` | 422 `invalid` on `action` |

```json
"publish": {
  "url": "rtmp://media.<domain>:1935/in/<id>?user=scvc&pass=<secret>",
  "path_form_url": "rtmp://media.<domain>:1935/in/<id>/<secret>"
}
```

- Both forms, once (ADR section 5); the field test (A9) only picks which one the user pastes. The frontend never stores them.
- `whep_url` = `<MEDIA_PUBLIC_URL>/cam/<id>/whep`; `hls_url` = `<MEDIA_PUBLIC_URL>/cam/<id>/index.m3u8`. The client sends the token as `Authorization: Bearer` (WHEP, hls.js); Safari's native HLS appends `?vt=<token>`.
- A token is issued for an offline camera too; the player shows the offline message from `status` (AC-8).
- The request record of `viewer-tokens` is the view start (AC-15, B5 a). `app` writes it before the response, as for GET (ADR Q3, decided): if it can't be written, the token isn't issued.

## 6. Viewer token

- Format: `v1.<base64url(payload JSON)>.<base64url(HMAC-SHA256(MEDIA_VIEWER_TOKEN_SECRET, "v1." + payload part))>`.
- Payload: `{ "cam": camera_id, "co": company_id, "sub": user_id, "act": "read", "iat", "exp" }`, `exp = iat + 60 s`.
- Verified in constant time; `exp` checked with no leeway beyond 5 s of clock skew. Not single-use: MediaMTX asks once per WHEP or HLS session, and a 60 s window over HTTPS is accepted (ADR section 6).
- The session it opens ends at `expireAt` = check time + 15 min (ADR Q2, decided); the player asks a new token and reconnects before then.
- Never logged; never in an audit record (it travels in a body, which isn't recorded, or in `?vt=`, which only the media VPS sees: Caddy drops query strings from its logs).

## 7. Internal listener and route

`app` serves a second router on `MEDIA_INTERNAL_BIND_ADDRESS`: request id → audit (`RequestHandled`, actor `Anonymous`) → service auth (HTTP Basic `mediamtx` / `MEDIA_AUTH_SECRET`, constant time, else 401 empty) → routes. The public router never mounts `/internal/*`. No company-kind check (no company).

`POST /internal/media/auth`, body as MediaMTX sends it:

```json
{ "user": "", "password": "", "token": "", "ip": "", "action": "", "path": "", "protocol": "", "id": "", "query": "", "userAgent": "" }
```

Unknown fields are ignored and missing ones are empty (MediaMTX's payload may grow). It calls `monitoring`'s `AuthorizeMediaRequestUseCase` with a `Caller::system(request_id)`; the usecase finds the camera by the path's id across companies (ids are global; the one cross-company lookup of the module, as `auth::authenticate_key`) and applies the ADR's decision table, rows 1–13 with 12a, and 15–16 (cameras publish only to `in/…`; `cam/<id>` is published and `in/…` read only by the loopback `remuxer`). Answers: 200 `{"expireAt": "..."}` (read) or 200 `{}` (publish); 401 empty when the request had no `user`, `password`, `token`, or `vt`; 403 empty otherwise. A `publish_rejected` it writes goes through the repository with its `ActionPerformed` like every write. The request type's `Debug` redacts `password`, `token`, `query`, and `path`.

## 8. Usecases (names for the module doc)

| Usecase | Caller | Notes |
|---|---|---|
| `RegisterCameraUseCase` | Actor, `camera:create` | generates the secret; audit `monitoring.camera.register` (after: id, name, location, retention_days) |
| `GetCameraUseCase`, `ListCamerasUseCase` | Actor, `camera:read` | status and `last_rejection` derived in the repository query |
| `UpdateCameraUseCase` | Actor, `camera:update` | audit `monitoring.camera.update` (before/after) |
| `RotateCameraKeyUseCase` | Actor, `camera:update` | new hash and `secret_rotated_at` in one write; audit `monitoring.camera.rotate_key` (after: `secret_rotated_at` only); then `MediaServer::kick_publisher(camera_id)` (the camera's RTMP connection on `in/…`, never the remux on `cam/<id>`), a failure logged (no secret) and left to the watcher |
| `RemoveCameraUseCase` | Actor, `camera:delete` | audit `monitoring.camera.remove`; then kick, as above |
| `IssueViewerTokenUseCase` | Actor, `camera:watch`, `require_user` | no write, no `ActionPerformed` |
| `AuthorizeMediaRequestUseCase` | Caller system | the decision table; writes throttled `publish_rejected` |
| `WatchStreamsUseCase` | System (job) | ADR section 7; each event an `ActionPerformed` `monitoring.camera_stream_event.register`, `personal_fields: ["/remote_ip"]` |
| `PruneStreamEventsUseCase` | System (job) | ADR section 7 (Q5): deletes events older than 90 days except each camera's latest; one `ActionPerformed` `monitoring.camera_stream_events_pruned` with the count |
| `RemoveCompanyCamerasUseCase` | System (`CompanyRemoved`, inbox) | removes all, kicks each; one `monitoring.company_removed` with counts |
| `PurgeCompanyUseCase` | System (`CompanyPurged`, inbox) | deletes events then cameras; one `monitoring.company_purged` with counts |

**Gateway** `MediaServer` (`application/gateways/media_server.rs`, fake, `infra/gateways/mediamtx.rs` with `reqwest` through `MEDIA_PROXY_URL` when set):

```rust
#[async_trait]
pub trait MediaServer: Send + Sync {
    async fn live_paths(&self) -> Result<Vec<LivePath>, UseCaseError>;
    async fn kick_publisher(&self, camera_id: Uuid) -> Result<(), UseCaseError>;
}
pub struct LivePath { pub camera_id: Uuid, pub online_since: DateTime<Utc>, pub publisher_since: Option<DateTime<Utc>>, pub video_codec: Option<String>, pub has_audio: bool, pub remote_ip: Option<String>, pub publisher_conn_id: Option<String> }
```

The implementation maps `cam/<id>`, `in/<id>`, and `in/<id>/<secret>` to `camera_id` and never returns or logs the secret. A camera is live when `cam/<id>` is online; `video_codec`, `has_audio`, `remote_ip`, and `publisher_conn_id` come from its `in/…` path and its RTMP connection (`/v3/rtmp/conns/list`, matched by `path`), and `publisher_since` is that connection's `created` time. `kick_publisher` kicks that RTMP connection (`/v3/rtmp/conns/kick/{id}`), never the remux's RTSP session on `cam/<id>`. The watcher compares `publisher_since` with `secret_rotated_at`, never the `onlineTime` of `cam/<id>` (it resets on every remux restart). Per camera, the codec rule runs first: a non-H.264 `in/…` gives `publish_rejected` and a kick, and `publish_started` is written only when `cam/<id>` is online and the `in/…` codec is H.264 (ADR section 7). `has_audio` feeds the microphone warning (ADR section 9, the audio itself is discarded): exposed in `Camera` as `"audio_detected": bool` while online.

**Events:** consumes `CompanyRemoved`, `CompanyPurged` (both exist); publishes none in slice 1. No `shared_kernel` change.

**Public query:** `export_company(pool, company_id)` → `cameras/cameras.csv` (id, nome, local, retenção em dias, criada em, removida em), never the hash. `data_export`'s Contents table gains `cameras/`.

## 9. Isolation, audit, and secrets: tests that must exist

- Watcher: an H.265 `in/<id>` with `cam/<id>` already online gives `publish_rejected` and a kick, and no `publish_started`; rotation and removal kick the `in/…` RTMP connection created before `secret_rotated_at`, not the `cam/<id>` publisher, even when `cam/<id>`'s `onlineTime` is later.
- Decision table: one unit test per row (row 2: a suffix that is a prefix of, or longer than, the secret is refused; rows 6 and 12: the `remuxer` without `MEDIA_REMUX_SECRET`, or from a non-loopback IP, is refused), plus `internal_service` disabled/enabled/wrong network (AC-4, AC-45), H.265 cooldown, throttle of `publish_rejected` (one per camera, reason, minute).
- AC-11 (Q-A12, an exception to "end-to-end later"): an integration test with two companies covering `GET /cameras`, `GET /cameras/{id}`, `PATCH`, `rotate-key`, `DELETE`, `viewer-tokens` (404 for the other company), and the auth route refusing company A's token for company B's camera.
- Q6: in the dev Compose (ADR section 14, step 4), a publish with an AAC track gives `cam/<id>` no audio track.
- AC-6: a test that serializes every response type and asserts no `publish_secret_hash`; `Debug` of `PublishSecret`, `MediaPath`, the auth request type, and `ViewerToken` contains no secret.
- AC-13: `auth` refuses `camera:*` on integration keys (section 10), and `viewer-tokens` refuses an integration actor.

## 10. Changes outside the module

| Where | Change |
|---|---|
| `auth` | B11: an integration key can never carry `camera:*` or `camera_recording:*` (as `integration_key:*`), in `register` and `update`; a rule test. The PO adds the rule to `auth/CLAUDE.md` |
| `app` | config (below); the internal listener and its layers; mounting the `monitoring` router with its `COMPANY_KINDS`; the `CompanyRemoved`/`CompanyPurged` subscribers; the `MediaServer` gateway; the job "Stream watch" (every 5 s, lock key `0x5343_5643_0017`); the job "Stream event cleanup" (daily, lock key `0x5343_5643_0018`); the request record of `POST /cameras/{id}/viewer-tokens` written before the response (Q3); `MonitoringCompanyData` adapter for `data_export`; the permission catalog; OpenAPI merge (the `viewer-tokens` route gets `X-Company-Id`; `/internal/*` is not in the public spec); `app/CLAUDE.md` tables (variables, jobs, adapters) |
| `data_export` | Contents table row `cameras/` (doc, by the PO); no code beyond the new source |
| `infra/media/` (new) | `docker-compose.yml` (mediamtx `1.21.4-ffmpeg`, caddy, Tailscale-bound ports, commented `detector` slot), `mediamtx.yml` (ADR sections 4–7 and 9: the `in/` path entry `~^in/([0-9a-f-]{36})(/[A-Za-z0-9_-]{43})?$` with the `runOnAvailable` remux and `MEDIA_REMUX_SECRET`, `cam/` paths without `runOnAvailable`; `mediamtx` on the bridge network, never `network_mode: host`, `8554` never published), `Caddyfile`, `.env.example`, `README.md` with the deploy checklist (ADR section 14); a `docker-compose.dev.yml` that runs the same stack locally without Tailscale for development and the checklist's step 4 |

**API environment variables** (all required; values only in EasyPanel or `.env`):

| Variable | Use |
|---|---|
| `MEDIA_INTERNAL_BIND_ADDRESS` | the internal listener (e.g., `0.0.0.0:8081`) |
| `MEDIA_AUTH_SECRET` | Basic password MediaMTX sends to `/internal/media/auth`; ≥ 32 random bytes |
| `MEDIA_REMUX_SECRET` | the `remuxer` principal's password (ADR sections 4, 6, 9); the same value in the media `.env`; ≥ 32 random bytes |
| `MEDIA_VIEWER_TOKEN_SECRET` | HMAC key of viewer tokens; ≥ 32 random bytes |
| `MEDIA_PUBLIC_URL` | `https://media.<domain>` (WHEP/HLS URLs) |
| `MEDIA_RTMP_URL` | `rtmp://media.<domain>:1935` (publish URLs) |
| `MEDIA_API_URL` | the Control API over the tailnet (e.g., `http://media:9997`) |
| `MEDIA_PROXY_URL` | optional: the Tailscale sidecar's outbound proxy |
| `MEDIA_INTERNAL_READER_ENABLED` | `false` by default |
| `MEDIA_INTERNAL_READER_TOKEN` | required only when enabled; ≥ 32 random bytes |
| `MEDIA_INTERNAL_NETWORKS` | CIDRs of the media Compose network, for `internal_service` |

The frontend's CSP (`connect-src`, `media-src`) must allow `MEDIA_PUBLIC_URL`; that is the frontend slice's.

## 11. Slices and file ownership

One writer per file; `backend-qa` after each slice; `security-qa` on the whole of slice 1.

| Slice | Owner | Depends on | Files |
|---|---|---|---|
| S1-M | backend-dev A | the module doc (PO) and the DBA review | `backend/crates/monitoring/**` (except `CLAUDE.md`, the PO's), `backend/Cargo.toml` (`members`), `backend/Cargo.lock`. Starts with the skeleton (`lib.rs` exports, gateway trait, `todo!()` bodies) so S1-A compiles |
| S1-U | backend-dev B | — | `backend/crates/auth/src/**` (B11 rule) |
| S1-A | backend-dev C | S1-M skeleton | `backend/app/**`, `backend/openapi.json`, `backend/.env.example` |
| S1-I | backend-dev C, after S1-A | S1-A | `infra/media/**` |
| S1-F | frontend-dev | the screens (ux-ui-designer), S1-A merged | `frontend/**` |

`backend/deny.toml` doesn't change. The order: PO module doc → DBA review of section 4 → S1-M and S1-U in parallel → S1-A → S1-I → backend-qa → UX → S1-F → frontend-qa → security-qa → the deploy checklist with the user.

## 12. What the Database Architect must review

Section 4 as listed there, and that nothing outside the new `monitoring` schema changes (no migration of other modules in slice 1).

## 13. Questions this contract leaves open

The ADR's open Q7 (codec and bitrate; it doesn't change slice 1's code, only the codec rule if the user moves to H.265) and Q9 (FFmpeg's license in the media image), and: the 409 on a taken name is the generic `conflict`; if the UX wants "Já existe uma câmera com este nome.", the module returns `Conflict { code: "camera_name_taken" }` instead (decide with the UX spec).
