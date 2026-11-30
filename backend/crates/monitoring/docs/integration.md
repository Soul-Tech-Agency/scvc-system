# monitoring: integration with other modules

## Gateway: `MediaServer`

The module's one integration with the media server (`application/gateways/media_server.rs`, a fake for tests, `infra/gateways/mediamtx.rs`): MediaMTX's Control API over Tailscale, through `MEDIA_PROXY_URL` when set; no redirects, connect 3 s, total 5 s.

| Method | Does |
|---|---|
| `live_paths()` | one `LivePath` per camera seen: `camera_id`, `online_since` (of `cam/<id>`), `publisher_since` (the RTMP connection's `created`), `video_codec`, `has_audio`, `remote_ip`, `publisher_conn_id`, from `cam/<id>`, its `in/…` path, and its RTMP connection |
| `kick_publisher(camera_id)` | kicks the camera's RTMP connection on `in/<id>…`, never the remux on `cam/<id>` |

- Maps `cam/<id>`, `in/<id>`, and `in/<id>/<secret>` to the camera id and **never returns nor logs the secret**. The connection list's `query` (it holds `pass=` in the query form) is never deserialized; raw bodies are never logged, not even on a parse error.
- A failure is `UseCaseError::Gateway`, logged with the operation and status only. Rotate, remove, and `CompanyRemoved` kick best effort: a failure is logged and left to the watcher; it never fails the request or the inbox message.

## Gateway: `RecordingStore` (slice 2, ADR 0036 R5, R6)

The recordings bucket (Contabo Object Storage, EU, a dedicated account), through the S3-compatible API only, path-style by default; timeouts and error logging as `MediaServer` (never a body, never a key).

| Method | Does |
|---|---|
| `list(camera_id, from, to)` | the camera's objects (`cam/<id>/<start>_<duration_ms>.mp4.age`) covering the period, for the timeline, the playback token, retention and motion |
| `delete(keys)` | `DeleteObjects` in batches of up to 1000 |
| `list_camera_ids()` | the top-level `cam/` prefixes, for the orphan pass |
| `usage_bytes()` | the sum of the listed sizes, against `MEDIA_STORAGE_QUOTA_GB` (AC-52) |

- **Only list and delete**, plus the bucket-settings check: no get, no put in the API's code, whatever the key allows (R6).
- **The daily job** (with the retention): deletes objects past their camera's `retention_days` (removed cameras included); the **orphan pass** deletes every object whose camera id is no longer in `monitoring.cameras` (the backstop of the purge race); the **bucket-settings check** alerts to `MEDIA_ALERT_URL` when versioning is enabled, an object-lock configuration exists, a listing shows versions, or a bucket policy differs from the one recorded at deploy (R3, R6).
- Only while `MEDIA_RECORDINGS_ENABLED=true` (AC-61).

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company(pool, company_id)` | `cameras/cameras.csv` with `Id`, `Nome`, `Local`, `Retenção em dias`, `Criada em`, `Removida em` (times with seconds), removed cameras included, in the format of `crates/data_export/docs/contents-and-format.md`; nothing for a company without cameras. **Never** the hash, stream events, nor recordings (B14) | `data_export`, through its `CompanyDataSource` (folder `cameras`) |

## Events

**Publishes:** none besides `ActionPerformed` in slice 1. Slice 3 adds the offline and recovery events that `notification` sends by WhatsApp (A8, B8–B10; not designed yet).

**Consumes** (through `monitoring.inbox`)

| Event | Source module | What it does |
|---|---|---|
| `CompanyRemoved` | `party` | `RemoveCompanyCamerasUseCase`: removes every active camera of the company (their credentials stop at once, AC-16), one `monitoring.company_removed` with the count; then, only while cameras are on, kicks each after the commit, best effort |
| `CompanyPurged` | `party` | `PurgeCompanyUseCase`: deletes the company's stream events, then its cameras, in one transaction; one `monitoring.company_purged` with the counts; from slice 2 also its recordings: for each camera, first its segments in the media server's buffer (Control API), then every object under its prefix in the recordings bucket (AC-17, ADR 0036 R5) |

Both subscribers run whether or not cameras are on. `UserPurged`: nothing to do, the module keeps no user id (AC-18).

## Audit

Every change records an `ActionPerformed` (`<module>.<entity>.<usecase>`, see Audit in `backend/docs/gateways-and-audit.md`).

| Action | Entity | Holds |
|---|---|---|
| `monitoring.camera.register` | `camera` | `after`: id, name, location, retention_days, deleted_at |
| `monitoring.camera.update` | `camera` | `before`/`after` as above; none when nothing changed |
| `monitoring.camera.rotate_key` | `camera` | `after`: `secret_rotated_at` only |
| `monitoring.camera.remove` | `camera` | `before`/`after` as above |
| `monitoring.camera_stream_event.register` | `camera_stream_event` | `after`: id, camera_id, kind, reason, codec, has_audio, occurred_at; **never `remote_ip`** (Q-P1) |
| `monitoring.camera_stream_event.prune` | `company` | `after`: `deleted`, `ips_erased` |
| `monitoring.company_removed` | `company` | `after`: `cameras` (count) |
| `monitoring.company_purged` | `company` | `after`: `cameras`, `stream_events` (counts) |

- `personal_fields`: `/location` (free text a user types). Names are labels, not marked.
- `subject_ids`: none. The user who registers, changes, or rotates is the record's actor, which `audit` anonymizes on `UserPurged` (AC-18).
- **Never in any record:** the publish secret, its hash, a viewer token, a camera's IP.
- System writes (stream events, prune, company events) use `Actor::system` with the camera's company.
- Who watched is not an `ActionPerformed`: it is the viewer-token route's request record, written before the answer (`docs/media-access.md`, B5).

## Jobs

Registered by `app` (`app/docs/jobs.md`; lock keys from the job names).

| Job | When | Runs |
|---|---|---|
| "Stream watch" | every 5 s, first run one minute after startup | only while cameras are on (`docs/stream-events.md`) |
| "Stream event cleanup" | daily, 04:00 Brasília | always, even with cameras off, so the retention holds after the feature is turned off |

## On and off

Cameras are on when every required `MEDIA_*` variable is set, off when none is; some set stops the startup (the list and its checks: `app/CLAUDE.md`, ADR D9). Off: migrations, both subscribers, the export, and the prune job run; the camera routes answer 404; no internal listener, no watcher. On: also the camera router behind the company-kind check, the internal listener, and the watcher. The module receives `MediaSettings` (public and RTMP URLs, viewer-token key, remux secret, H.265 switch, the optional internal reader); every media secret is distinct.

## The assistant (Q-P3, AC-55)

| Operation | Class |
|---|---|
| `monitoring_camera_list`, `monitoring_camera_get` | `read` ("Listar câmeras", "Consultar câmera"), with the member's `camera:read`, held or implied by `camera:watch` (Q163-b); `camera:read` is in the `read` assistant scope |
| `monitoring_camera_register`, `_update`, `_remove`, `_rotate_key`, `_issue_viewer_token` | `closed` |

List and get carry no secret and no IP. `camera:watch` and the writes are in no assistant scope.

## Lifecycle and LGPD

- Watching is a permission (`camera:watch`); every view start is a request record written before the token (Q3); live sessions end every 15 minutes (Q2); no sharing between companies (B3).
- Stream events hold the site's IP for 90 days, never in the audit, never shown (Q5, Q-S1, Q-P1, Q-P12).
- No audio anywhere (Q6). Recordings (slice 2): `retention_days`, encrypted on the media server before upload to the recordings bucket in the EU (an international transfer: upload off until the user's OK, AC-61), deleted with the company, not exported, not backed up.
- Signage and the employees' written notice are the company's, prompted by the field checklist (B6); no consent screen, pending the lawyer (`CLAUDE.md`, Pending).

## Concurrency

- Stream-event writes of one camera are serialized by `pg_advisory_xact_lock(0x4D4F_0001, hashtext(camera_id::text))` (the two-int4 form, apart from the jobs runner's and other modules' keys). No gateway call runs inside that transaction.
- The watcher writes a camera's events only if its latest state and codec rejection are still those it read.
- A camera name race past the check gets the unique index's 409 `conflict`.

## Tables

| Table | Description |
|---|---|
| `monitoring.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
