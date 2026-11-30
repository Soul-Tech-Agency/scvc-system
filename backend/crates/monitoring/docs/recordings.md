# monitoring: recordings (slice 2, decided, not built)

Designed in **ADR 0036** (proposed 2026-11-30; it supersedes ADR 0033 D12): recordings live in **separate S3-compatible storage**, not on the media server. **Nothing here is built in slice 1** except `retention_days` on the camera. Slice 2 starts only after slice 1 is accepted, with Q-D1, Q-R1, Q-R2 and Q-R3 answered (`CLAUDE.md`, Pending; ADR 0036, Questions). Spec: AC-23 to AC-25, AC-49 to AC-52, AC-57, AC-58 (the PO is updating their wording to the new storage).

## Rules

| Rule | Decision |
|---|---|
| What is recorded | every camera, continuously; no switch (B7, AC-23). Only `cam/<id>`, so never audio (Q6) |
| Where | **one dedicated bucket** of an S3-compatible storage the user picks (Contabo Object Storage, MinIO on a VPS, or another provider: a configuration change, Q-R1). Never the `FileStorage` bucket (RustFS, copied to R2), never Postgres. The media server keeps only a short local buffer and a playback cache. **No backup**: losing the bucket or the key loses the recordings, and no screen or doc promises a backup (Q-P4, AC-58) |
| Object key | `cam/<camera_id>/<start>_<duration_ms>.mp4.age`, start in UTC; no company id, nothing personal (ADR 0036 R1) |
| Segments | 10-minute fMP4 segments (Q-P11), uploaded once closed, deleted from the media server after a successful upload; failures retried with backoff, oldest first (R2) |
| Local buffer | 40 GB for segments on the media server, on a volume whose key is random per boot: a reboot never stops recording, and loses only what was not uploaded yet (normally the open segment, ≤ 10 min per camera). Past 90 % the oldest pending segment is dropped, alerted (R2) |
| Retention | each object older than the camera's `retention_days` is deleted by the API's daily job: default 7, 1 to 30, by an owner or `camera:update` (B7). Lowering it deletes the older ones at the next run, after a confirmation that says so |
| Motion | judged on the media server when the segment closes; a segment with no motion is **kept 24 hours after it was recorded, then deleted** (Q-P5): the verdict is reported to `POST /internal/media/motion` only when it is due, and the API enforces the hold. A segment never judged is kept until `retention_days` (fail safe); a segment with motion is left to the retention |
| Encryption | **client-side**: the media server encrypts each segment with `age` to a public recipient before upload, so the provider and the API only ever hold ciphertext; only the playback identity (private key) decrypts, kept in RAM on the media server, never on a disk, in the API, nor with the provider (Q-P9, AC-57; LGPD). How it is loaded after a reboot is Q-R2 (recommended: by hand); until then recording goes on and playback is unavailable (R3, R4) |
| Who deletes | only the API, with a list+delete key; no lifecycle rule carries a rule (one 31-day expiry as a safety net where the provider has it) (R5) |
| Keys | writer (media server's `uploader`, put only), reader (media server's `player`, get and list), pruner (API, list and delete), admin (nobody running) (R6) |
| Removed camera | its recordings stay until their retention ends (B15) |
| Company purge | deletes the company's recordings at once: the camera's segments in the media server's buffer, then every object under its prefix; a segment uploaded right after is removed by the next daily orphan pass (R5) |
| Orphans | the daily job deletes objects whose camera id is no longer in `monitoring.cameras` |
| Data export | recordings never go into it; the export lists the cameras only (B14) |
| List | derived from the bucket's listing for the camera and period; never mirrored in Postgres (AC-24) |
| Playback | permission `camera_recording:read` (B1); a viewer token with `action: playback` and a `start`, as in AC-10 and AC-12; starts at that moment (AC-49); a time without recording answers 422 `no_recording_at_time`, "Não há gravação neste horário." (provisional). The browser gets `https://media.<domínio>/playback/get?...&vt=`: the media server's `player` asks the API to authorize, fetches, decrypts and serves an MP4. No storage URL or credential ever reaches the browser. Key not loaded: "Gravações temporariamente indisponíveis." (provisional, UX) (R4) |
| Artifact kinds | the retention job, the orphan pass and the company purge iterate a list of media artifact kinds, only `Recording` (prefix `cam/`) today, so `Snapshot` is one more entry later (AC-50) |
| Storage estimate | Σ over cameras not removed of bitrate × retention (bitrate `MEDIA_ASSUMED_KBPS`, default 512) against `MEDIA_STORAGE_QUOTA_GB`; motion deletion not counted, so it errs high (AC-51). Past ~80 % the platform's operator is warned (B12); the notice to the person registering is Q-D1 |
| Real use | the daily job's sum of object sizes past 80 % of `MEDIA_STORAGE_QUOTA_GB`, and the media server's buffer report (past 50 %, uploads stuck over 30 min, dropped segments, playback key not loaded): the platform's operator is warned outside the product, to `MEDIA_ALERT_URL`; no company gets it (B12, AC-52) (R8) |

## What slice 2 adds to this module

- The permission `camera_recording:read` in `PERMISSIONS`; `"camera_recording:"` in the assistant's `NEVER_GRANTED` (no assistant operation plays a recording); integration keys never hold it (B11).
- The port `RecordingStore` (list, delete, camera ids, usage) with an S3-compatible adapter (ADR 0036 R5).
- The audit action `monitoring.recording.prune_motionless` (counts only, one per company and call).
- The internal routes `/internal/media/motion` and `/internal/media/disk-usage`, each with its own secret, and the `player` user on `/internal/media/auth` for `playback` only (ADR 0036 R4, R8).
- The `playback` value of the viewer token's `action`, and rows 13–14 of the decision table as ADR 0036 R4 rewrites them (`docs/media-access.md`).
