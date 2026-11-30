# ADR 0036: Camera recordings on separate, provider-independent storage (slice 2)

**Status:** proposed (2026-11-30). Supersedes **ADR 0033 D12** as a whole and the slice-2 parts of D2, D4 (rows 13–14 and the `api_service` principal), D9 (the slice-2 variables), D10 (the purge line), D15 and D16 (the S2 row) named below. Slice 1 is unchanged. Docs only; nothing of slice 2 is built.
**Spec:** `docs/product/features/live-cameras.md` (#85): AC-23..AC-25, AC-49..AC-52, AC-57, AC-58; Q-P4, Q-P5, Q-P9, Q-P11, Q-P13. The spec still says "the media server's disk"; the PO's changes are listed at the end.
**User decision (2026-11-30):** the user wants freedom over where recordings live (thought of a Contabo server). Live video keeps going through the media server (MediaMTX on its own VPS, ADR 0033 D1–D7); recordings go to separate storage. Maestro framing: provider-independent, the S3-compatible API, so Contabo Object Storage, MinIO on a Contabo VPS, or another provider is a configuration change.
**Kept from ADR 0033 (decided, unchanged):** continuous recording of `cam/<id>` only, no audio; 10-minute fMP4 segments (Q-P11); retention 1–30 days per camera, default 7 (B7); motion-less segments deleted 24 h after they were recorded, never-judged segments kept to the retention (Q-P5); encryption at rest (Q-P9, LGPD); no backup (Q-P4); recordings never in Postgres (AC-24) nor in the export (B14); removed camera keeps its recordings to their retention (B15); company purge deletes at once (B15); playback by time with `camera_recording:read` and a viewer token (AC-25, AC-49); the artifact-kind list (AC-50); the disk estimate and the operator alert (AC-51, AC-52); video never passes through the API (A7).

## Context

ADR 0033 D12 kept recordings on the media VPS's own 100 GB disk, in a LUKS2 volume whose passphrase the media VPS fetched from the API at boot. That ties capacity to the media VPS (~64 GB usable, about 5 cameras at 7 days), makes MediaMTX's playback server read its own disk, and stops recording after every reboot until the disk is unlocked. Moving the recordings to object storage changes four things: where the bytes rest (a third party, possibly), who can read them (the provider), how playback reaches them (MediaMTX's playback server reads only local files), and who deletes them.

## R1. Topology

```
 Camera ─RTMP─► Media VPS ───────────────────────────────────────────────┐
                │ mediamtx: records cam/<id> into the local buffer        │
                │   /srv/buffer (dm-crypt, random key per boot)           │
                │ uploader: closed segment → motion verdict → age-encrypt │── PUT (write-only key) ──► Recordings bucket
                │   → PUT → delete local                                  │                             (S3-compatible:
 Browser ─HTTPS─► caddy /playback/get ─► player: authorize (API) → GET +  │◄─ GET/LIST (read key) ─────  Contabo OS, MinIO,
                │   decrypt + remux into /srv/buffer/cache → serve MP4    │                              any provider)
                └──────── Tailscale ───────────────────────────────────────┘                               ▲
 EasyPanel api: auth route, motion and disk reports, list for the timeline, retention / motion / purge DELETE (list+delete key)
```

- **The bucket is the only durable place of recordings.** The media VPS keeps only a short local buffer (segments being written or waiting for upload) and a short playback cache, both on a volume whose key exists only in RAM.
- **One bucket, dedicated:** `MEDIA_STORAGE_BUCKET`, used for nothing else. It is never the kernel's `FileStorage` bucket (RustFS, copied daily to R2 by `backup-files`): the API stops at startup if the recordings endpoint and bucket equal the `FileStorage` ones.
- **Object key:** `cam/<camera_id>/<start>_<duration_ms>.mp4.age`, `<start>` being MediaMTX's `%Y-%m-%d_%H-%M-%S-%f` in UTC. The key sorts by time, carries the segment's span (so a listing alone builds the timeline, AC-24) and holds no company id, no name, nothing personal. No object metadata is relied on (S3-compatible providers differ there).
- **Provider independence:** the code uses only `PutObject`, `GetObject`, `ListObjectsV2` (prefix, `start-after`), `DeleteObject`/`DeleteObjects` and `HeadBucket`, with path-style addressing by default. No lifecycle rule, server-side encryption, object lock, tagging or event notification is required. Changing provider = new endpoint, bucket and keys, then copying the objects (ciphertext as is, e.g. `rclone copy`) or letting the old bucket age out.

## R2. Upload path

- **MediaMTX** records `cam/<id>` with `record: yes`, `recordFormat: fmp4`, `recordSegmentDuration: 10m`, `recordPath: /buffer/rec/%path/%Y-%m-%d_%H-%M-%S-%f`, `recordDeleteAfter: 48h` (a safety net: a segment still local after 48 h is lost anyway, and alerted long before, below). `playback: no`: MediaMTX's playback server is never enabled (port 9996 is not published, not even on Tailscale).
- **A new service `uploader`** on the media VPS (it replaces ADR 0033 D12's `motion` service and keeps its hardening: non-root, `read_only: true`, `tmpfs` `/tmp`, `cap_drop: [ALL]`, `no-new-privileges`, CPU and memory limits). It mounts the buffer read-write (it deletes what it uploaded) and never joins `mediamtx`'s Docker network nor reaches the Control API. Per segment, oldest first, at most 2 at a time:
  1. **Closed** when its file has not been modified for 60 s (MediaMTX writes a fragment every second while recording; a stalled publisher is dropped after `readTimeout`, 10 s, which closes the segment).
  2. **Duration** read with `ffprobe` (copy, no decode).
  3. **Motion verdict** now, on the local plaintext, as D12 specified (FFmpeg scene score at 1–2 fps). Judging at upload, not 24 h later, avoids downloading and decrypting every segment back; the 24 h hold is unchanged because the **report** still waits (below).
  4. **Encrypt** as a stream with `age` to the recipient `MEDIA_RECORDINGS_RECIPIENT` (R3), straight into the upload (no ciphertext file).
  5. **PUT** with the write-only key (R6) and a checksum of the body (`Content-MD5` or `x-amz-checksum-sha256`, whichever the provider honors; S2 checks). Single PUT: a segment is ~38 MB at 512 kbps.
  6. Only on 200: **delete the local file**, then write `segment → verdict, uploaded` to its own state file (on its own small volume; it holds camera ids and times only).
- **Failure and retry:** any error leaves the local file in place; retry with exponential backoff from 5 s up to 5 min, forever, oldest first. A PUT is idempotent (same key, same bytes), so a crash between PUT and delete only re-uploads. A segment that fails `ffprobe` or encryption is moved to `/buffer/quarantine/`, alerted, and kept to the 48 h safety net.
- **Motion report:** unchanged contract (D12): when `start + 10 min + 24 h ≤ now`, the uploader posts `POST /internal/media/motion` with `MEDIA_MOTION_SECRET`, `{ camera_id, segment_start, motion }`, at most 100 per call; the API enforces the 24 h hold and, for `motion: false`, deletes the object (R5). A segment whose verdict failed is reported never: it lives to the retention (fail safe). The state file is pruned of reported entries.
- **Local buffer size:** the per-boot-key volume is **50 GB** of the media VPS's 100 GB disk: **40 GB for segments** and up to 10 GB of playback cache (R4); the rest of the disk holds the OS, images and logs. At 512 kbps a camera writes ~5.5 GB a day, so the buffer rides out a bucket outage of `40 GB × 0.9 ÷ (5.5 GB × cameras)`: ~6.5 days for 1 camera, ~1.3 days for 5, ~16 h for 10. In normal running it holds one open segment per camera plus seconds of queue.
- **Buffer pressure:** past 90 % of the 40 GB for segments, the uploader deletes the **oldest** pending segment, one at a time, and alerts each deletion (newest video is worth more and recording never stops). Counted in the disk report (R8).
- **Reboot:** the buffer's key is random per boot (R3), so whatever was not uploaded at a reboot is gone: normally only the open segment of each camera (≤ 10 min). The planned-reboot procedure (`docs/deploy/media.md`) stops `mediamtx` first and waits until the disk report shows `pending_segments: 0`. An unplanned reboot (provider maintenance, crash) loses up to 10 minutes per camera plus any backlog. Accepted in exchange for no key to manage and recording resuming at boot by itself.

## R3. Encryption

| | ADR 0033 D12 (replaced) | This ADR |
|---|---|---|
| Durable recordings | LUKS2 volume on the media VPS, passphrase fetched from the API at boot | **client-side encrypted objects** (`age`, X25519 + ChaCha20-Poly1305), encrypted on the media VPS before upload |
| What the provider holds | n/a (own disk) | ciphertext only; never the key |
| Local plaintext | inside the LUKS volume | the buffer and the playback cache, on a **dm-crypt volume with a random key per boot** (as encrypted swap), formatted at each boot |
| What a reboot stops | recording, until unlocked | **only playback**, until the playback identity is loaded (R4); recording starts at boot by itself |
| A root-disk snapshot of the media VPS | holds the Tailscale identity that could fetch the passphrase while the real server is silent (H1) | holds the uploader's public recipient and the read key: ciphertext only; no identity on disk (R4) |

- **Why client-side, not the provider's server-side encryption.** SSE-S3/SSE-KMS leaves the key with the provider and is not offered everywhere (Contabo's documentation does not show it); SSE-C sends the key with every request, so the provider sees it in memory and a presigned URL would put it in the browser; MinIO's own SSE keeps its key on the same storage VPS. Client-side encryption is the only form that is the same on every provider and keeps the provider out of the LGPD reading of the images (Art. 46). `age` is a small, audited, standard format with a CLI and libraries (Go, Rust); it authenticates each 64 KiB chunk, so a tampered object fails to decrypt.
- **Asymmetric on purpose:** the uploader holds only the **recipient** (public key, `MEDIA_RECORDINGS_RECIPIENT`): the write path can't read what it wrote. Only the `player` needs the **identity** (private key).
- **The identity:** generated once on the operator's machine (`age-keygen`); stored in the operator's password manager plus the second copy where the user keeps the other production secrets. **Never** on the media VPS's disk, in an environment variable, in the repository, in the API or its host, or in the bucket. Losing every copy loses the recordings (no backup, Q-P4), nothing else.
- **Rotation:** a new key pair; the uploader gets the new recipient; the player holds the old and new identities (age tries each) until the oldest object under the old key is past 30 days; then the old identity is destroyed. Done after any suspected leak of the identity; objects already copied by an attacker stay exposed.
- **Buffer volume:** `/etc/crypttab` `buffer /dev/<partition-or-loop> /dev/urandom plain,cipher=aes-xts-plain64,size=512,tmp=ext4` (or the LUKS2 equivalent), mounted at `/srv/buffer`, the mount point `chattr +i` while unmounted so MediaMTX can't write onto the bare root disk. Swap off or encrypted the same way (D12's L3 check kept). Bind mounts with `rslave` propagation and `mediamtx`, `uploader`, `player` started `After=` the mount (systemd unit or a Compose `depends_on` on a mount check).
- **Integrity of the set (accepted):** the recipient is public by nature, so whoever holds the write key can plant a forged segment, or overwrite one (PUT replaces). The write key lives only in the uploader (R6). Recordings are a security aid, not chain-of-custody evidence; object lock/versioning is a later hardening where the provider offers it.

## R4. Playback

MediaMTX's playback server reads local files only, so it can't serve objects. A small service **`player`** on the media VPS replaces it; the URL shape seen by the browser stays the same.

- **Token:** unchanged in form (ADR 0033 D5): `POST /cameras/{id}/viewer-tokens` with `action: playback` and `start`, permission `camera_recording:read`, the request record before the answer. The API lists the bucket (its list key, R6) for `cam/<id>/` around `start`; no object covering `start` → 422 `no_recording_at_time`, "Não há gravação neste horário." (provisional). It returns `https://media.<domínio>/playback/get?path=cam/<id>&start=<RFC 3339>&duration=3600&vt=<token>` (no `format`: always MP4).
- **Caddy** routes `/playback/get` to `player:8080` (instead of `mediamtx:9996`); its log filter already drops the query string (D2).
- **Authorization (the API decides, as for live):** the `player` calls `POST /internal/media/auth` with HTTP Basic user `player` and `MEDIA_PLAYER_SECRET`, body as MediaMTX's (`action: playback`, `path`, `token` = `vt`, `ip` = the browser's from Caddy's `X-Forwarded-For`, the only hop). Decision table:
  - row 13 (replaced): `playback` from the `mediamtx` user → 403, always (its playback server is off).
  - row 14 (replaced): `playback` from the `player` user, `viewer` token with `act = playback` as row 8 → allow, `expireAt` = token `exp` + 1 h. Any other action from `player` → 403.
  - The `api_service` principal and its `/list` (D4) are dropped: the API lists the bucket itself.
  The player caches "this `vt` allowed until `expireAt`" in memory, so the browser's Range requests within the hour don't call the API again (as MediaMTX does for a session).
- **Serving:** once allowed, the player lists the camera's objects covering `[start, start + duration]` (read key), downloads each, decrypts with the identity, and remuxes them with FFmpeg **stream copy** (no transcoding) into one regular MP4 with `-movflags +faststart`, cut at the keyframe at or before `start` (AC-49), in `/srv/buffer/cache/`. It serves it with `Range` support and `Cache-Control: private, no-store`. The first bytes come after the first segment is ready (~38 MB from the bucket: seconds in the same region; see R7); the remux of the rest goes on while the browser plays. A regular MP4 seeks in every browser, which fragmented MP4 served as a file doesn't reliably do.
- **Cache:** entries keyed by camera and window, deleted 2 h after their last use, the whole cache capped at 10 GB (LRU). The cache is on the per-boot-key volume. A request for a camera the API refuses never reads the cache.
- **No bucket credential, URL or key ever reaches the browser:** no presigned URLs (they would hand out ciphertext the browser can't open, or, with SSE-C, the key). The browser talks only to `media.<domínio>`.
- **The identity in the player:** read per request from `/run/scvc/recordings.key` (tmpfs, owner the player's uid, `0400`, bind-mounted read-only into `player` only). Not loaded → the player answers 503 and the API's token route keeps working; the frontend shows "Gravações temporariamente indisponíveis." (UX). **How it gets there after a reboot is Q-R2:** this ADR designs the recommended manual load: the operator runs `sudo scvc-recordings-unlock` over SSH, pastes the identity on stdin (never an argument, history off), the script checks that it matches `MEDIA_RECORDINGS_RECIPIENT` (`age-keygen -y`) and writes the tmpfs file. If the user keeps the automatic fetch (Q-P13 (b)), ADR 0033 D12's window design (boot report with `boot_id`, `monitoring.media_server_state`, `/internal/media/recordings-key`, `MEDIA_UNLOCK_SECRET`, `MEDIA_RECORDINGS_KEY_FILE`, alerts, re-arm) applies unchanged with the identity in place of the LUKS passphrase, writing to the same tmpfs file.
- **Alert:** the disk report carries `playback_locked`; while true, `MEDIA_ALERT_URL` `/fail` and a `warn` "reprodução de gravações parada: chave não carregada", at most once an hour.

## R5. Deletes: retention, motion, purge

All deletes are done by the **API** with its list+delete key; nothing else deletes from the bucket. Bucket lifecycle rules are not used for the rules (per-camera retention and motion can't be expressed in them, and Contabo's support is not documented); where the provider has them, one rule "expire `cam/` objects after 31 days" is set as a safety net (checklist).

- **Retention:** the daily job (D12's, now against the bucket) lists `cam/<id>/` per camera (removed ones included) and deletes, with `DeleteObjects` in batches of up to 1000, the objects whose `start + duration` is older than `retention_days`. Lowering the retention deletes at the next run (the confirmation of AC-23 stays).
- **Orphans:** the same job lists the top-level `cam/` prefixes and deletes every object whose camera id is not in `monitoring.cameras` (a purged company's camera whose segment was uploaded after the purge, or a stray). This is the backstop of the purge race below.
- **Motion:** `POST /internal/media/motion` with `motion: false` (24 h hold enforced by the API, D12) → the API lists `cam/<id>/<segment_start>` and deletes that one object. Same tests as D12, against a fake `RecordingStore`.
- **Company purge (`CompanyPurged`, at once):** for each of the company's cameras, before their rows go: (1) the Control API deletes the camera's local segments in the buffer (`DELETE /v3/recordings/segments/delete`, as D12 had); (2) the API deletes every object under `cam/<id>/`. A segment uploaded in the seconds between (1) and (2) is caught by (2); one uploaded after (2) is caught by the next daily orphan pass (≤ 24 h, a ciphertext without a camera). The player's cache entries can't be served (the camera is gone, the auth route refuses) and expire within 2 h on the per-boot-key volume.
- **Artifact kinds (AC-50):** the retention job, the orphan pass and the purge iterate the kind list (`Recording` → prefix `cam/`), so `Snapshot` is one more entry with its own prefix.
- **Gateway:** a new port `RecordingStore` in `monitoring` (`list(camera, from, to)`, `delete(keys)`, `list_camera_ids()`, `usage_bytes()`), adapter on an S3 client crate already used by the kernel's `FileStorage` if it fits, behind `MediaServer`'s style of timeouts and error logging (never a body, never a key). Audit: one `ActionPerformed` per company and run, counts only (`monitoring.recording.prune_motionless`, and the retention's and purge's counts as D12).

## R6. Credentials and least privilege

| Key | Holder | May | May not |
|---|---|---|---|
| **writer** | `uploader` (media VPS `.env`) | `PutObject` on `cam/*` | list, get, delete |
| **reader** | `player` (media VPS `.env`) | `GetObject`, `ListBucket` on `cam/*` | put, delete |
| **pruner** | `api` (EasyPanel Environment) | `ListBucket`, `DeleteObject` on `cam/*` | get, put |
| **admin** | nobody running | create the bucket, keys, policies | — kept only in the password manager |

- Even with every key, only the identity decrypts; the API, which holds the pruner key, never can read video (A7 holds by construction).
- **Contabo Object Storage:** its documentation does not show per-key policies scoped to actions. S2-I's first step checks it. If it can't scope keys, the fallback is decided now: MinIO (or another S3 provider with IAM policies), not one full-access key on three machines.
- **MinIO:** one user per row with a policy each; the root user's credentials stay in the password manager.
- Keys rotate independently: a new key, deploy, revoke the old one; no data changes.

## R7. Network and bandwidth

- **Per camera at 512 kbps:** 64 KB/s ≈ **5.5 GB a day, ~166 GB a month** from the media VPS to the bucket, continuous, whether anyone watches or not (motion deletion happens after upload, so it doesn't lower the upload). 10 cameras: ~1.7 TB a month. Contabo lists no traffic charge on its VPS and object storage (fair use); other providers may bill ingress or requests: check before switching.
- **Playback:** an hour ≈ 230 MB bucket → media VPS, and 230 MB media VPS → browser (as before). Requests: ~150 PUT a day per camera, a few LIST and DELETE per camera a day.
- **API ↔ bucket:** listings and deletes only (kilobytes).
- **Transport:** always TLS. Contabo Object Storage: its public HTTPS endpoint (the uploader, player and API reach it from the internet; the bucket is private, no anonymous access). MinIO on a storage VPS: **only on the tailnet** (`tag:storage`, port 9000, no public port; its own TLS optional since WireGuard encrypts), with the ACL `tag:media → tag:storage:9000` and `tag:scvc-api → tag:storage:9000`; the API reaches it through the sidecar's proxy (`MEDIA_PROXY_URL`), like the Control API.
- **Region and latency:** the bucket in the same region as the media VPS keeps the first byte of playback in seconds. Where the region is (and whether it is outside Brazil) is Q-R3.

## R8. Usage alerts

- **Bucket:** the daily retention job sums the listed sizes (`usage_bytes`) against `MEDIA_STORAGE_QUOTA_GB` (what the user bought or the storage VPS's data volume); past 80 %, `MEDIA_ALERT_URL` `/fail` once per crossing (B12, AC-52). The **estimate** (AC-51, Q-D1 still open) is `Σ cameras not removed (MEDIA_ASSUMED_KBPS × 125 × 86 400 × retention_days)` against the same quota, instead of the media disk.
- **Local buffer:** the disk timer's report (`POST /internal/media/disk-usage`, `MEDIA_DISK_REPORT_SECRET`, every 10 min and at boot) carries the buffer volume's `df`, `pending_segments`, `oldest_pending_seconds`, `dropped_segments` since the last report, and `playback_locked`. Alerts (each `/fail` + `warn`, at most once an hour per kind): buffer past 50 %; oldest pending older than 30 min (uploads stuck); any dropped segment; quarantine non-empty; `playback_locked`. The boot fields of D12 (`boot_id`, `locked`, `uptime_seconds`) and `monitoring.media_server_state` go away with the manual load (Q-R2); they stay if (b) is kept.
- A MinIO storage VPS also gets the host's own disk check (its `df` in the same alert channel, by a timer through the API or the provider's monitoring), since nothing else watches its disk.

## R9. Configuration

**API (EasyPanel Environment; rows in `app/CLAUDE.md`, names in `backend/.env.example` and `deploy/env.example`).** Slice 2's variables, all required once slice 2 is on (cameras on and `MEDIA_RECORDINGS_ENABLED=true`; any missing then stops the startup):

| Variable | Change | Use |
|---|---|---|
| `MEDIA_RECORDINGS_ENABLED` | new | slice 2's switch, `false` by default; off: no recording routes, jobs or playback tokens |
| `MEDIA_STORAGE_ENDPOINT` | new | `https://` (or `http://` with a tailnet host, under `MEDIA_API_URL`'s rule); anything else stops the startup in production |
| `MEDIA_STORAGE_REGION` | new | the provider's region string (`default` for MinIO) |
| `MEDIA_STORAGE_BUCKET` | new | the recordings bucket; equal to the `FileStorage` endpoint and bucket stops the startup |
| `MEDIA_STORAGE_ACCESS_KEY_ID`, `MEDIA_STORAGE_SECRET_ACCESS_KEY` | new | the **pruner** key (R6); never logged; the secret distinct from every media secret |
| `MEDIA_STORAGE_PATH_STYLE` | new | `true` by default |
| `MEDIA_STORAGE_QUOTA_GB` | new | the bucket's capacity for the 80 % alert and the estimate; not a positive integer stops the startup |
| `MEDIA_PLAYER_SECRET` | new | the `player`'s Basic password on `/internal/media/auth` (playback only); hex, ≥ 64 characters, distinct from every media secret |
| `MEDIA_MOTION_SECRET` | kept | now presented by the `uploader` |
| `MEDIA_DISK_REPORT_SECRET`, `MEDIA_ASSUMED_KBPS`, `MEDIA_ALERT_URL` | kept | as D9; the disk report's fields change (R8) |
| `MEDIA_API_SECRET`, `MEDIA_API_NETWORKS` | **dropped** | no `api_service` principal: the API lists the bucket, not MediaMTX's `/list` |
| `MEDIA_UNLOCK_SECRET`, `MEDIA_RECORDINGS_KEY_FILE` | **dropped** with the manual load (Q-R2); kept, as D9, if (b) | |

The "every media secret is distinct" check (D9, CR-4) covers `MEDIA_PLAYER_SECRET` and `MEDIA_STORAGE_SECRET_ACCESS_KEY` too. None of these was ever set in production (slice 2 not built), so nothing is lost.

**Media VPS (`deploy/media/.env`, root-only `0600`):** `MEDIA_MOTION_SECRET`, `MEDIA_PLAYER_SECRET`, `MEDIA_DISK_REPORT_SECRET` (host timer file, as D9); `STORAGE_ENDPOINT`, `STORAGE_REGION`, `STORAGE_BUCKET`, `STORAGE_PATH_STYLE`; `UPLOADER_ACCESS_KEY_ID`/`UPLOADER_SECRET_ACCESS_KEY` (writer, passed to `uploader` only); `PLAYER_ACCESS_KEY_ID`/`PLAYER_SECRET_ACCESS_KEY` (reader, to `player` only); `MEDIA_RECORDINGS_RECIPIENT` (public, `age1…`). Never the identity.

## R10. Deploy (replaces the slice-2 parts of D15 and D16's S2 row)

**Media VPS Compose:** `mediamtx` (record on, playback off), `caddy` (`/playback/get` → `player`), new `uploader` and `player` (both built from one small image of ours with FFmpeg and `age`, pinned by digest, license-checked like the MediaMTX image), no `motion`. Neither new service joins `mediamtx`'s Docker network (D4's M2 invariant holds: only `caddy` there); `player` shares a network with `caddy` only.

**Checklist before slice 2 goes live (with the user's "pode aplicar"):**
1. The bucket exists, private (an anonymous `GET` and `LIST` are refused); the three keys exist and each does only its row of R6: from the media VPS, the writer can't list, get or delete; the reader can't put or delete; the pruner can't get or put (each checked with `aws s3api` or `mc`). If the provider can't scope keys, stop: R6's fallback.
2. The provider's safety-net lifecycle rule (31 days) is set where offered; recorded in `docs/deploy/media.md`.
3. `crypttab` shows the buffer with `/dev/urandom` and `tmp=`; after a reboot the buffer is empty and freshly formatted; the mount point refuses writes while unmounted; swap off or random-keyed.
4. A segment closes, appears in the bucket as `cam/<id>/<start>_<ms>.mp4.age` within 2 minutes, and is gone from the buffer; the object's first bytes are `age-encryption.org/v1`; downloading it with the reader key and decrypting with the identity gives a playable fMP4.
5. Cut the bucket (firewall the endpoint) for 30 minutes: recording goes on, the "uploads stuck" alert fires, and after restoring, the backlog uploads oldest first and the buffer empties.
6. The identity is on no file of the media VPS (D12's `grep -rFl -f /dev/stdin` check, history off) nor in any container's environment; after a reboot the player answers 503 and `playback_locked` alerts; after `scvc-recordings-unlock`, playback works.
7. Playback: a token for a time with recording plays from that moment in Chrome, Edge, Safari, seeks back and forth within the hour; a time without recording is 422; a token of another company, an expired one, or a `read` token is 403 from the player; the Caddy access line has no query string; the browser's network tab shows only `media.<domínio>` (no storage host).
8. Retention, motion and purge on test cameras: a `motion: false` report after 24 h deletes the one object; lowering retention deletes at the next run; purging a test company empties its prefixes and the buffer at once; an orphan prefix is deleted by the next daily run.
9. Measure upload throughput and the time to first byte of playback from the chosen region; record them in `docs/deploy/media.md`.
10. Self-hosted only: the storage VPS answers 9000 only on the tailnet (`nmap` from outside shows nothing but SSH), the ACL as R7, the server image pinned by digest and its license recorded by hand like the other images. MinIO's community edition is AGPL-3.0: run unmodified as a separate server, never linked nor distributed, but ADR 0033 D13's rule (no AGPL without the user's approval) applies, so choosing it is the user's (Q-R1); since 2025 its community edition is published as source only, so S2-I checks how it is obtained and kept up to date, or picks another S3 server with IAM policies (Garage, SeaweedFS) under the same checks.

**Slice ownership (replaces D16's S2 row):** S2-M backend-dev A (`Owns: monitoring`: `RecordingStore`, retention/orphan/motion/purge, playback token, the decision-table rows); S2-A backend-dev C (Integration: `app` variables and checks, the `player` user on the internal route, jobs, `openapi.json`); S2-I backend-dev C after S2-A (`deploy/media/**`, the `uploader`/`player` image and its own tests, `crypttab`, the unlock script, `docs/deploy/media.md`); then backend-qa, security-qa.

## R11. Cost and space (Contabo list prices seen 2026-11-30, EUR, VAT excluded; verify on order)

| | Old: media VPS disk (D12) | Contabo Object Storage | Contabo Storage VPS + MinIO |
|---|---|---|---|
| Monthly cost | €0 extra (inside the media VPS) | ~€2.50–3 per 250 GB; ~€10 per TB | Storage VPS 10 (300 GB) ~€4.50; Storage VPS 30 (1 TB) ~€14 |
| Usable for recordings at 80 % | ~64 GB | 80 % of what is bought | ~200 GB (VPS 10), ~750 GB (VPS 30) after the OS |
| Cameras, 7 days, ceiling (39 GB each) | 1 | ~20 per TB | ~5 (VPS 10), ~19 (VPS 30) |
| Cameras, 7 days, motion share 20 % (~12 GB each) | ~5 | ~65 per TB | ~16 (VPS 10), ~60 (VPS 30) |
| Cameras, 30 days, ceiling (166 GB each) | 0 | ~5 per TB | ~1 (VPS 10), ~4 (VPS 30) |
| Egress / traffic | none | listed free (fair use) | listed free (fair use) |
| Who runs it | us | the provider (redundancy inside one region; **not a backup**) | us: OS updates, MinIO upgrades, its disk alert; one disk, no redundancy |
| Per-key policies (R6) | n/a | **not documented: to verify** | yes (MinIO IAM) |
| License | n/a | a service, nothing to check | MinIO AGPL-3.0: the user's approval (D13's rule) |
| Reachable only on the tailnet | n/a | no (public HTTPS endpoint, private bucket) | yes |
| Grows by | a bigger VPS (downtime) | buying more, no downtime | a bigger plan or a second VPS |

Every column keeps the media VPS (live video, buffer, playback cache) as is. The binding constraint moves from the media VPS's disk to what the user buys.

## Consequences

- (+) Capacity is bought separately and grows without touching the media VPS; the provider is a configuration change.
- (+) A reboot no longer stops recording; the per-boot buffer key needs no management.
- (+) The provider and the API never see plaintext nor the key; the write path can't read.
- (+) MediaMTX's playback server and the `api_service` principal go away (fewer open surfaces on the media VPS).
- (−) A component of ours (`uploader` + `player`, one image) to build, test and patch, with FFmpeg and `age`.
- (−) Up to 10 minutes per camera (plus any backlog) lost on an unplanned reboot of the media VPS.
- (−) Continuous upload traffic (~166 GB/month per camera) between servers.
- (−) Playback starts after the first segment is fetched and decrypted (seconds), not instantly.
- (−) Losing the identity loses every recording; still no backup (Q-P4).
- **Reversibility:** nothing is built; slice 2's code doesn't exist yet. Moving back to a local store later means a `RecordingStore` adapter on the filesystem.

## Questions for the user

- **Q-R1:** Onde ficam as gravações? | Recomendado: Contabo Object Storage (mais barato por TB, sem servidor para manter, cresce sem parar nada), **se** a checagem antes de ligar mostrar que dá para criar chaves limitadas (uma só grava, outra só lê, outra só apaga); se não der, MinIO num Storage VPS da Contabo | Opções: Contabo Object Storage / MinIO num Storage VPS da Contabo (mais controle, fica só na rede privada, mas é mais um servidor para cuidar, e a licença do MinIO é AGPL, que pela regra do projeto precisa do seu ok) / outro provedor compatível com S3
- **Q-R2:** Depois de um reinício do servidor de vídeo, a chave que abre as gravações para assistir é carregada à mão ou sozinha? A gravação agora continua mesmo sem a chave; só o "assistir gravação" fica parado até carregar. | Recomendado: à mão (o operador cola a chave; um snapshot do servidor nunca abre as gravações e sai toda a parte de destravamento automático; reinícios são raros e geram aviso) | Opções: à mão / sozinha, como decidido em Q-P13 (b), com as mesmas proteções e avisos
- **Q-R3:** As gravações podem ficar guardadas fora do Brasil (ex.: Alemanha ou EUA), já que ficam criptografadas e a chave fica só com vocês? | Recomendado: preferir região no Brasil se o provedor tiver; se não, a mesma região do servidor de vídeo, com o ok do advogado da empresa sobre transferência internacional (LGPD art. 33) | Opções: só no Brasil / qualquer região com o ok do advogado

## Notes for the PO (changes to other docs; not questions for the user)

- **Spec `live-cameras.md`:** AC-23 ("on its own disk" → "uploaded, encrypted, to the recordings storage"); AC-57 (the encrypted disk and the automatic unlock → client-side encryption of the stored recordings with a key kept off the media server and the provider, the local buffer with a per-boot key; the unlock per Q-R2); AC-58 ("only on the media server's disk" → "only in the recordings storage, not backed up; losing the bucket or the key loses them"); AC-51/AC-52 ("media disk" → the recordings storage's bought capacity, plus the local buffer's alerts); AC-25/AC-49 add the "Gravações temporariamente indisponíveis" state (playback key not loaded); the Q-P4/Q-P9/Q-P13 rows and the space section (lines on the 100 GB media disk) per R11; a note that an unplanned media-server reboot can lose up to 10 minutes per camera; a new decision row for the user's 2026-11-30 choice and Q-R1..Q-R3.
- **`backend/crates/monitoring/CLAUDE.md`:** intro line "(slice 2) its recordings" may name the storage; Pending item 2 (Q-P13) is replaced by Q-R2; Q-R1 and Q-R3 added as Pending before slice 2.
- **`backend/crates/monitoring/docs/media-access.md`:** rows 13–14 and the `api_service` principal per R4; the `player` principal.
- **`backend/crates/monitoring/docs/integration.md`:** the `RecordingStore` gateway, the orphan pass, the purge's two steps (R5).
- **`backend/app/CLAUDE.md` / its config doc:** R9's variables (added and dropped), the `player` user on the internal listener.
- **`docs/deploy/media.md`** (S2-I): buffer `crypttab`, unlock script, planned-reboot procedure, the key checks of R10.
- **AC-17 (purge):** "at once" covers the bucket and the buffer; a segment uploaded right after the purge is removed by the next daily run, and the playback cache (unservable) expires within 2 h. The PO decides whether AC-17 says so.
