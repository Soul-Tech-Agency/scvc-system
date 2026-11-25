# monitoring: recordings (slice 2, decided, not built)

Decided by the user; designed in ADR 0033 D12; **nothing here is built in slice 1** except `retention_days` on the camera. Slice 2 starts only after slice 1 is accepted, with Q-D1 and Q-P13 answered (`CLAUDE.md`, Pending). Spec: AC-23 to AC-25, AC-49 to AC-52, AC-57, AC-58.

## Rules

| Rule | Decision |
|---|---|
| What is recorded | every camera, continuously; no switch (B7, AC-23). Only `cam/<id>`, so never audio (Q6) |
| Where | only the media server's own disk, never RustFS nor Postgres; **no backup**: losing that disk loses the recent recordings, and no screen or doc promises a backup (A7, Q-P4, AC-58) |
| Segments | 10-minute fMP4 segments (Q-P11) |
| Retention | each segment older than the camera's `retention_days` is deleted: default 7, 1 to 30, by an owner or `camera:update` (B7). Lowering it deletes the older segments at the next cleanup, after a confirmation that says so |
| Motion | a segment in which a simple analysis on the media server finds no motion is **kept 24 hours after it was recorded, then deleted** (Q7 option ii, Q-P5); a segment never judged is kept until `retention_days` (fail safe); a segment with motion is left to the retention |
| Encrypted disk | the recordings disk is encrypted at rest, its key kept off that disk (Q-P9, AC-57; LGPD: images of people); how it is unlocked after a reboot is Q-P13 |
| Removed camera | its recordings stay until their retention ends (B15) |
| Company purge | deletes the company's recordings at once (B15, AC-17) |
| Data export | recordings never go into it; the export lists the cameras only (B14) |
| List | derived from the media server's playback list for the camera and period; segments never mirrored in Postgres (AC-24) |
| Playback | permission `camera_recording:read` (B1); a viewer token with `action: playback` and a `start`, as in AC-10 and AC-12; starts at that moment (AC-49); a time without recording answers 422 `no_recording_at_time`, "Não há gravação neste horário." (provisional) |
| Artifact kinds | the retention cleanup and the company purge iterate a list of media artifact kinds, only `Recording` today, so `Snapshot` is one more entry later (AC-50) |
| Disk estimate | Σ over cameras not removed of bitrate × retention (bitrate `MEDIA_ASSUMED_KBPS`, default 512); motion deletion not counted, so it errs high (AC-51). Past ~80% of the media disk the platform's operator is warned (B12); the notice to the person registering is Q-D1 |
| Disk real use | past 80%, the platform's operator is warned outside the product, by a job, to a contact in an environment variable; no company gets it (B12, AC-52) |

## What slice 2 adds to this module

- The permission `camera_recording:read` in `PERMISSIONS`; `"camera_recording:"` in the assistant's `NEVER_GRANTED` (no assistant operation plays a recording); integration keys never hold it (B11).
- The audit action `monitoring.recording.prune_motionless` (counts only, one per company and call).
- The internal routes `/internal/media/motion` and `/internal/media/disk-usage`, each with its own secret (ADR D9, D12).
- The `playback` value of the viewer token's `action`, and rows 13–14 of the decision table (`docs/media-access.md`).
