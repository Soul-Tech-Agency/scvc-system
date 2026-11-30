# monitoring: stream events and status

What the module knows of each camera's stream, how Online/Offline is derived, and how long it is kept (AC-7, AC-8, AC-19, AC-56; A5, A13, Q5, Q-S1, Q-P1, Q-P12; ADR D6).

## StreamEvent

Append-only by the module's rules (A5): no update usecase, no `REVOKE`; the only changes are the prune job (delete, IP erasure) and the company purge.

| Field | Type | Rules |
|---|---|---|
| `id` | `Uuid` | v7 |
| `company_id`, `camera_id` | `Uuid` | the camera's (composite foreign key) |
| `kind` | `StreamEventKind` | `publish_started`, `publish_stopped`, `publish_rejected` |
| `reason` | `Option<StreamEventReason>` | `publish_rejected`: required, `invalid_credential`, `camera_removed`, or `codec_not_supported`; `publish_stopped`: none or `media_server_unreachable`; `publish_started`: none |
| `codec` | `Option<String>` | as MediaMTX names it (`H264`, `H265`, …), trimmed, at most 32 characters |
| `has_audio` | `Option<bool>` | required on `publish_started` (the pushed stream carries audio), none on the other kinds |
| `remote_ip` | `Option<String>` | the site's address the camera connected from; **personal data** (A13); at most 64 characters, else dropped |
| `occurred_at` | `DateTime<Utc>` | |

| Kind | Written by | When |
|---|---|---|
| `publish_started` | the watcher | `cam/<id>` online with an accepted codec, and the latest state event isn't a start |
| `publish_stopped` | the watcher | the latest state event is a start and the path is gone, or its connection was kicked; `media_server_unreachable` after 3 failed polls |
| `publish_rejected` | the auth route (`invalid_credential`, `camera_removed`) or the watcher (`codec_not_supported`) | `docs/media-access.md` |

## The IP (A13, Q-P1, Q-P12, Q-S1)

- `remote_ip` lives **only on the event row**, for 90 days. It never goes into the event's change record (`monitoring.camera_stream_event.register` holds `id`, `camera_id`, `kind`, `reason`, `codec`, `has_audio`, `occurred_at`), because change records are kept until the company is purged. A test asserts no `ActionPerformed` of the module carries `remote_ip`.
- **No response shows it**, to the owner or anyone (Q-P12, AC-56): the camera list and detail carry no IP.
- Deleted with the company (`CompanyPurged`), and by the prune job below.

## Derived status (AC-7, AC-8)

**Status is never stored**: it is derived from the camera's **latest state event** (the latest `publish_started` or `publish_stopped`). A `publish_rejected` is never a state.

| Latest state event | `status.state` | `status.since` | `status.codec` | `audio_detected` |
|---|---|---|---|---|
| `publish_started` | `online` | its `occurred_at` | its codec | its `has_audio` |
| `publish_stopped` | `offline` | its `occurred_at` | the latest start's codec, `null` if none | `false` |
| none (never connected) | `offline` | `null` | `null` | `false` |

- `last_rejection` = the latest `publish_rejected` after the latest `publish_started` (`reason`, `codec`, `occurred_at`), else `null`.
- A rejection during a live stream leaves the camera online with the same `since`, and the stop that follows is still recorded.
- A status read never calls the media server. Online within 10 s of the publish (one poll after `cam/<id>` is up); Offline within 30 s (MediaMTX's 10 s read timeout plus a poll).

## The stream watcher

`WatchStreamsUseCase`, the job "Stream watch", every 5 s while cameras are on (System). It polls the media server's live paths and RTMP connections (gateway, `docs/integration.md`) and compares them with each camera's latest events. Per camera, every poll runs **all** these steps, in order (a state never hides a kick):

1. **Kicks.** Any RTMP connection on the camera's `in/…` created at or before `secret_rotated_at` + 30 s (the clock margin between the two servers), or of a removed camera, is kicked, whatever else is true of it. Backstop of the best-effort kicks of rotate, remove, and `CompanyRemoved`.
2. **Codec refusal.** A connection not kicked whose video codec isn't accepted (`docs/media-access.md`) is kicked and gets `publish_rejected` `codec_not_supported` with the codec, once per publish (not when the latest `codec_not_supported` is newer than that connection). No `publish_started` for it.
3. **Start or stop.** `cam/<id>` online, codec accepted, not kicked, camera not removed, and the latest state event isn't a start → `publish_started` with codec, `has_audio`, and the remote IP. Or the latest state event is a start and none of that holds → `publish_stopped`.
4. **Audio** has no write of its own: `has_audio` rides on the start; a track added mid-stream shows from the next publish. Nothing is refused for audio.
5. **Media server unreachable:** three polls in a row fail (≥ 15 s) → `publish_stopped` `media_server_unreachable` for every camera online; when it answers again the steps run as usual.

- Gateway calls (the poll and every kick) run **outside** the camera's lock; then the camera's writes take the stream-event lock (`docs/media-access.md`) and are written only if its latest events didn't change meanwhile.
- Every event the watcher writes carries its `ActionPerformed` (actor `System` of the camera's company).
- Polling, not MediaMTX hooks: a lost hook (API restart, a Deploy) would leave a camera Online for good; polling repairs itself (ADR D6).

## Retention (Q5, Q-S1)

`PruneStreamEventsUseCase`, the job "Stream event cleanup", **daily at 04:00 Brasília**, runs **whether or not cameras are on** (`MEDIA_*`), but only while the feature flag `FEATURE_CAMERAS` is on (`backend/app/CLAUDE.md`), in one transaction:

| Step | Rule |
|---|---|
| delete | stream events older than 90 days, **except, per camera, the latest state event** (it derives the status, codec, and audio), **the latest `publish_started`** (an offline camera keeps its codec) **and the latest `publish_rejected` of each reason** (they derive the codec cooldown, the throttle, and `last_rejection`) |
| erase the IP | `remote_ip = NULL` on each retained event older than 90 days; the event is kept (Q-S1) |
| audit | one `ActionPerformed` per company touched, `monitoring.camera_stream_event.prune`, entity `company`, `after: { deleted, ips_erased }` only |

## Table

```sql
monitoring.camera_stream_events (
  id UUID PRIMARY KEY, company_id UUID NOT NULL, camera_id UUID NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('publish_started','publish_stopped','publish_rejected')),
  reason TEXT CHECK (reason IN ('invalid_credential','camera_removed','codec_not_supported','media_server_unreachable')),
  codec TEXT CHECK (char_length(codec) <= 32),
  has_audio BOOLEAN,
  remote_ip TEXT CHECK (char_length(remote_ip) <= 64),
  occurred_at TIMESTAMPTZ NOT NULL,
  FOREIGN KEY (camera_id, company_id) REFERENCES monitoring.cameras (id, company_id),
  CHECK (kind/reason pairs as in the StreamEvent table above),
  CHECK ((kind = 'publish_started') = (has_audio IS NOT NULL))
)
```

| Index | Columns | Purpose |
|---|---|---|
| `camera_stream_events_state_idx` | `(camera_id, occurred_at DESC, id DESC) WHERE kind IN ('publish_started','publish_stopped')` | the latest state event (status, the watcher, the prune) |
| `camera_stream_events_rejection_idx` | `(camera_id, reason, occurred_at DESC, id DESC) WHERE kind = 'publish_rejected'` | the latest rejection per reason (cooldown, throttle, prune) |
| `camera_stream_events_company_idx` | `(company_id, camera_id)` | the company purge |
