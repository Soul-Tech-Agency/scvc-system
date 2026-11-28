# monitoring: cameras

The camera, its publish secret, and its routes (AC-1 to AC-3, AC-6, AC-12 to AC-14, AC-16, AC-56; ADR D3, D8).

## Camera

| Field | Type | Rules |
|---|---|---|
| `id` | `Uuid` | v7; also the media paths `in/<id>` (ingest) and `cam/<id>` (live) |
| `company_id` | `Uuid` | |
| `name` | `String` | required, trimmed, 1 to 100 characters, no control characters; unique in the company among cameras not removed (exact text) |
| `location` | `Option<String>` | free text, trimmed, blank → `None`, at most 100 characters (A6, B4); personal in the audit |
| `retention_days` | `i16` | 1 to 30, default 7 (B7); stored now, used from slice 2 (`docs/recordings.md`) |
| `publish_secret_hash` | `String` | SHA-256 hex of the secret; never leaves `infra/database` except to the credential check; never in a response, event, audit record, or log |
| `secret_rotated_at` | `DateTime<Utc>` | `created_at` on register; set by `rotate_key`; the watcher kicks connections older than it (`docs/stream-events.md`) |
| `created_at` | `DateTime<Utc>` | |
| `deleted_at` | `Option<DateTime<Utc>>` | set by remove and by `CompanyRemoved`; the first removal time is kept |

- A camera is created **active**; there is no inactive state besides removed.
- No location entity (A6), no codec field (Q-P2: the H.264 fallback is set in the camera's own panel), no stored status (`docs/stream-events.md`), no stored `audio_detected`, no IP (Q-P12).
- No camera `purge` usecase: a camera's rows leave only with the company's purge.

## Publish secret (A9, AC-1, AC-6)

- Generated on register and rotate: 32 random bytes (OS RNG), base64url without padding (43 characters). Stored only as SHA-256 hex; compared in constant time, the whole 43 characters (no prefix or partial match). Same pattern as `auth`'s integration keys.
- The response of `register` and `rotate-key` carries it **this once only**, inside both URL forms (`publish`):
  - `url`, the **query form, the default whenever the camera accepts it** (decided): `<MEDIA_RTMP_URL>/in/<id>?user=scvc&pass=<secret>`;
  - `path_form_url`, the fallback: `<MEDIA_RTMP_URL>/in/<id>/<secret>`, shown as "se a câmera não aceitar o endereço acima".
  - Which form the operator pastes is the A9 field test (Pending 3 in `CLAUDE.md`).
- `Debug` of the secret, the URLs, and every type holding them prints `[redacted]`.
- **Where the secret may appear (Q1, Q-P8, AC-6):** in that one response, and in the media server's own logs with the path form (an accepted leak surface, mitigated by the single-purpose media VPS, `hidepid=2`, local logs never shipped; ADR D3). Never in another browser-visible response, URL, or log outside the media server, nor in an audit record, request record, or event. `cam/<id>`, the path the browser reads, holds no secret.

## Key rotation (AC-3)

- `rotate-key` (`camera:update`) generates a new secret and sets the new hash and `secret_rotated_at` in one write: the old secret stops working at once for new connections.
- **A live publish is cut** (decided in the ADR): after the commit the usecase asks the media server to kick the camera's RTMP connection on `in/<id>…` (never the remux on `cam/<id>`), best effort; a failure is logged without the secret and the watcher kicks within 5 s any connection created before `secret_rotated_at` + 30 s (`docs/stream-events.md`).
- Audited as `monitoring.camera.rotate_key`, `after: { secret_rotated_at }` only; the rotating user is the record's actor, never in `subject_ids` (AC-18).
- The screen confirms with an `AlertDialog` and shows the new URL once (UX).

## Removal (AC-16)

- `DELETE` (`camera:delete`) sets `deleted_at`: the camera leaves the grid and every route (404), its credential stops matching at once (a publish with it is refused with `camera_removed`), and its live publish is kicked as on rotation (best effort, the watcher as backstop). Its recordings stay until their retention ends (B15, slice 2).
- Removing a removed camera answers 404. The name is free again for a new camera.
- `CompanyRemoved` removes all of the company's cameras (`docs/integration.md`).

## Usecases

| Usecase | Caller | Notes |
|---|---|---|
| `RegisterCameraUseCase` | member, `camera:create` | generates the secret; refuses a name in use; `monitoring.camera.register` |
| `ListCamerasUseCase` | member, `camera:read` | cameras not removed, `created_at DESC, id DESC`, paged; status and `last_rejection` derived in the query |
| `GetCameraUseCase` | member, `camera:read` | as list, one camera |
| `UpdateCameraUseCase` | member, `camera:update` | only the fields sent; nothing changed → no write, no `ActionPerformed`; `monitoring.camera.update` (before/after) |
| `RotateCameraKeyUseCase` | member, `camera:update` | above |
| `RemoveCameraUseCase` | member, `camera:delete` | above; `monitoring.camera.remove` (before/after) |
| `IssueViewerTokenUseCase` | a user, `camera:watch` | `docs/media-access.md` |

"Member" = a user of the active company with the permission; an integration key is refused even if it held the permission (403 `forbidden`).

## Routes

| Route | operationId | Permission | Success | Errors besides 400, 401, 403, 404 |
|---|---|---|---|---|
| `POST /cameras` | `monitoring_camera_register` | `camera:create` | 201 `{ data: Camera, publish: { url, path_form_url } }`, `no-store` | 422 `invalid` on `name`, `location`, `retention_days`; 409 `camera_name_in_use` |
| `GET /cameras` | `monitoring_camera_list` | `camera:read` | 200 `{ data: [Camera], meta }` (`page`, `per_page` ≤ 100) | 422 `invalid` pagination |
| `GET /cameras/{id}` | `monitoring_camera_get` | `camera:read` | 200 `{ data: Camera }` | |
| `PATCH /cameras/{id}` | `monitoring_camera_update` | `camera:update` | 200 `{ data: Camera }` | as `POST` |
| `POST /cameras/{id}/rotate-key` | `monitoring_camera_rotate_key` | `camera:update` | 200 `{ data: Camera, publish }`, `no-store` | 409 `conflict` |
| `DELETE /cameras/{id}` | `monitoring_camera_remove` | `camera:delete` | 200 `{ data: Camera }` with `deleted_at` | 409 `conflict` |
| `POST /cameras/{id}/viewer-tokens` | `monitoring_camera_issue_viewer_token` | `camera:watch`, a user | 200 `{ data: ViewerToken }`, `no-store` | 422 `invalid` on `action`; 500 when the view start can't be recorded |

- Bodies through `ApiJson`: an unknown field is 400 `bad_request`. `POST` takes `name`, `location?`, `retention_days?`; `PATCH` only the fields that change, `location: null` clears it.
- `publish` sits beside `data` (as `key` on `POST /integration-keys`), so `data` stays the entity.
- **`Camera` in a response:** `id`, `name`, `location`, `retention_days`, `status { state, since, codec }`, `last_rejection { reason, codec, occurred_at }` or `null`, `audio_detected`, `created_at`, `deleted_at`. Never `publish_secret_hash`, never `remote_ip` (AC-56). Times in UTC.

## Errors

| Status | Code | Field | Message (pt-BR, provisional) | When |
|---|---|---|---|---|
| 422 | `invalid` | `name` | "Informe o nome da câmera." | blank name |
| 422 | `invalid` | `name` | "O nome tem caracteres inválidos." | a control character (text from the code; not in the ADR's list) |
| 422 | `invalid` | `name` | "O nome pode ter até 100 caracteres." | over 100 characters |
| 422 | `invalid` | `location` | "O local pode ter até 100 caracteres." | over 100 characters |
| 422 | `invalid` | `retention_days` | "A retenção deve ser de 1 a 30 dias." | outside 1 to 30 |
| 409 | `camera_name_in_use` | none | "Já existe uma câmera com este nome nesta companhia." | another camera of the company, not removed, has the name (as `integration_key_name_in_use`) |
| 404 | `not_found` | | the kernel's | the camera is of another company, removed, or doesn't exist |
| 403 | `forbidden` | | the kernel's | missing permission; an integration key; the assistant on a closed operation |

## Texts on the screens (provisional, owned by UX)

| Where | Text |
|---|---|
| after register or rotate (AC-2) | "Esta URL aparece só agora. Guarde-a ou gere uma nova chave depois." |
| the path form | "se a câmera não aceitar o endereço acima" |
| field checklist and LGPD reminders | spec, Field setup checklist |

## Table

```sql
monitoring.cameras (
  id UUID PRIMARY KEY, company_id UUID NOT NULL,
  name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
  location TEXT CHECK (char_length(location) BETWEEN 1 AND 100),
  retention_days SMALLINT NOT NULL DEFAULT 7 CHECK (retention_days BETWEEN 1 AND 30),
  publish_secret_hash TEXT NOT NULL CHECK (publish_secret_hash ~ '^[0-9a-f]{64}$'),
  secret_rotated_at TIMESTAMPTZ NOT NULL, created_at TIMESTAMPTZ NOT NULL, deleted_at TIMESTAMPTZ,
  UNIQUE (id, company_id)
)
```

| Index | Columns | Purpose |
|---|---|---|
| `cameras_company_name_key` (unique) | `(company_id, name) WHERE deleted_at IS NULL` | the name rule; a race gets 409 `conflict` |
| `cameras_company_list_idx` | `(company_id, created_at DESC, id DESC) WHERE deleted_at IS NULL` | the list |

`UNIQUE (id, company_id)` is the target of the stream events' composite foreign key (A1).
