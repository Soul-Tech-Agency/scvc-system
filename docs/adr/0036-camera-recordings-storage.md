# ADR 0036: Camera recordings on separate, provider-independent storage (slice 2)

**Status:** proposed (2026-11-30); **Q-R1..Q-R3 answered by the user the same night** (`docs/delivery/decisions.md`, 2026-11-30), folded below, marked "(decided 2026-11-30)". Supersedes **ADR 0033 D12** as a whole and the slice-2 parts of D2, D4 (rows 13–14 and the `api_service` principal), D9 (the slice-2 variables), D10 (the purge line), D15 and D16 (the S2 row) named below. Slice 1 is unchanged. Docs only; nothing of slice 2 is built.
**Spec:** `docs/product/features/live-cameras.md` (#85): AC-23..AC-25, AC-49..AC-52, AC-57, AC-58; Q-P4, Q-P5, Q-P9, Q-P11, Q-P13. The spec still says "the media server's disk"; the PO's changes are listed at the end.
**User decision (2026-11-30):** the user wants freedom over where recordings live (thought of a Contabo server). Live video keeps going through the media server (MediaMTX on its own VPS, ADR 0033 D1–D7); recordings go to separate storage. Maestro framing: provider-independent, the S3-compatible API, so Contabo Object Storage, MinIO on a Contabo VPS, or another provider is a configuration change.
**User decisions (2026-11-30, night):** Q-R1 **Contabo Object Storage, EU region**, in a **dedicated Contabo account** used only for recordings; Q-R2 **manual load** of the playback key after a media-server restart; Q-R3 recordings **may be stored outside Brazil** (the application stays in Brazil): an international transfer under LGPD (Art. 33), so **upload stays off in production until the user confirms the lawyer's OK** (R9, the hard rule); every recording encrypted on the media server before upload, Contabo only ever holds ciphertext (R3).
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
- **Provider (decided 2026-11-30, Q-R1):** Contabo Object Storage, region **EU**, endpoint `https://eu2.contabostorage.com`, one bucket in a **Contabo account of its own** (not the account of the VPSs or of anything else), holding nothing but recordings. No technical reason was found for another region: there is no South American region (R12), and EU is the region whose policy features Contabo's own examples use. The plan's facts about Contabo are in R12, with links.
- **Provider independence:** the code uses only `PutObject`, `GetObject`, `ListObjectsV2` (prefix, `start-after`), `DeleteObject`/`DeleteObjects` and `HeadBucket`, with path-style addressing by default. No lifecycle rule, server-side encryption, object lock, tagging or event notification is required. Changing provider = new endpoint, bucket and keys, then copying the objects (ciphertext as is, e.g. `rclone copy`) or letting the old bucket age out.

## R2. Upload path

- **MediaMTX** records `cam/<id>` with `record: yes`, `recordFormat: fmp4`, `recordSegmentDuration: 10m`, `recordPath: /buffer/rec/%path/%Y-%m-%d_%H-%M-%S-%f`, `recordDeleteAfter: 48h` (a safety net: a segment still local after 48 h is lost anyway, and alerted long before, below). `playback: no`: MediaMTX's playback server is never enabled (port 9996 is not published, not even on Tailscale).
- **A new service `uploader`** on the media VPS (it replaces ADR 0033 D12's `motion` service and keeps its hardening: non-root, `read_only: true`, `tmpfs` `/tmp`, `cap_drop: [ALL]`, `no-new-privileges`, CPU and memory limits). It mounts the buffer read-write (it deletes what it uploaded) and never joins `mediamtx`'s Docker network nor reaches the Control API. Per segment, oldest first, at most 2 at a time:
  1. **Closed** when its file has not been modified for 60 s (MediaMTX writes a fragment every second while recording; a stalled publisher is dropped after `readTimeout`, 10 s, which closes the segment).
  2. **Duration** read with `ffprobe` (copy, no decode).
  3. **Motion verdict** now, on the local plaintext, as D12 specified (FFmpeg scene score at 1–2 fps). Judging at upload, not 24 h later, avoids downloading and decrypting every segment back; the 24 h hold is unchanged because the **report** still waits (below).
  4. **Encrypt** as a stream with `age` to the recipient `MEDIA_RECORDINGS_RECIPIENT` (R3), straight into the upload (no ciphertext file).
  5. **PUT** (the only S3 call the uploader's code has, R6) with `Content-MD5` of the ciphertext, computed while streaming; the answer's `ETag` (the MD5 of a single-part PUT on Ceph RGW, Contabo's backend) is compared with it, so no read call is needed to verify. If Contabo refuses `Content-MD5`, the ETag comparison alone stays (S2-I checks). Single PUT: a segment is ~38 MB at 512 kbps.
  6. Only on 200: **delete the local file**, then write `segment → verdict, uploaded` to its own state file (on its own small volume; it holds camera ids and times only).
- **Off until allowed (R9):** with `RECORDINGS_UPLOAD_ENABLED` false the uploader uploads nothing and MediaMTX records nothing; it never uploads without `MEDIA_RECORDINGS_RECIPIENT` set (it stops at startup), so no plaintext can leave the media server.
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
| A root-disk snapshot of the media VPS | holds the Tailscale identity that could fetch the passphrase while the real server is silent (H1) | holds the public recipient and the S3 key (R6): ciphertext only; no identity on disk (R4) |

- **Why client-side, not the provider's server-side encryption.** SSE-S3/SSE-KMS leaves the key with the provider and is not offered everywhere (Contabo's documentation does not show it); SSE-C sends the key with every request, so the provider sees it in memory and a presigned URL would put it in the browser; MinIO's own SSE keeps its key on the same storage VPS. Client-side encryption is the only form that is the same on every provider and keeps the provider out of the LGPD reading of the images (Art. 46). `age` is a small, audited, standard format with a CLI and libraries (Go, Rust); it authenticates each 64 KiB chunk, so a tampered object fails to decrypt.
- **Asymmetric on purpose:** the uploader holds only the **recipient** (public key, `MEDIA_RECORDINGS_RECIPIENT`): the write path can't read what it wrote. Only the `player` needs the **identity** (private key).
- **The identity:** generated once on the operator's machine (`age-keygen`); stored in the operator's password manager plus the second copy where the user keeps the other production secrets. **Never** on the media VPS's disk, in an environment variable, in the repository, in the API or its host, or in the bucket. Losing every copy loses the recordings (no backup, Q-P4), nothing else.
- **Rotation:** a new key pair; the uploader gets the new recipient; the player holds the old and new identities (age tries each) until the oldest object under the old key is past 30 days; then the old identity is destroyed. Done after any suspected leak of the identity; objects already copied by an attacker stay exposed.
- **Buffer volume:** `/etc/crypttab` `buffer /dev/<partition-or-loop> /dev/urandom plain,cipher=aes-xts-plain64,size=512,tmp=ext4` (or the LUKS2 equivalent), mounted at `/srv/buffer`, the mount point `chattr +i` while unmounted so MediaMTX can't write onto the bare root disk. Swap off or encrypted the same way (D12's L3 check kept). Bind mounts with `rslave` propagation and `mediamtx`, `uploader`, `player` started `After=` the mount (systemd unit or a Compose `depends_on` on a mount check).
- **Integrity of the set (accepted):** the recipient is public by nature, so whoever holds a key that can write can plant a forged segment, or overwrite one (PUT replaces). Recordings are a security aid, not chain-of-custody evidence.
- **Versioning and Object Lock stay off (hard rule).** Contabo offers both (R12), and both would defeat the deletes: with versioning on, a `DeleteObject` only adds a delete marker and the old version keeps the video, so retention, the 24 h motion deletion and the purge (B15, LGPD) would delete nothing; Object Lock (GOVERNANCE or COMPLIANCE) refuses the deletes outright, and it can only be set when a bucket is created. The bucket is created **without** `--object-lock-enabled-for-bucket` and versioning is never enabled; the checklist checks both (`get-bucket-versioning` empty, `get-object-lock-configuration` absent), and the retention job logs an error and alerts if a listing ever shows versions.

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
- **The identity in the player:** read per request from `/run/scvc/recordings.key` (tmpfs, owner the player's uid, `0400`, bind-mounted read-only into `player` only). Not loaded → the player answers 503 and the API's token route keeps working; the frontend shows "Gravações temporariamente indisponíveis." (UX). **After a reboot it is loaded by hand (decided 2026-11-30, Q-R2):** the operator runs `sudo scvc-recordings-unlock` over SSH, pastes the identity on stdin (never an argument, history off), the script checks that it matches `MEDIA_RECORDINGS_RECIPIENT` (`age-keygen -y`) and writes the tmpfs file (runbook: R13). Recording and the encrypted upload need only the public recipient, so they go on meanwhile. ADR 0033 D12's automatic fetch (Q-P13 (b)) is **dropped**: no `/internal/media/recordings-key`, no boot window, no `monitoring.media_server_state`, no `MEDIA_UNLOCK_SECRET` or `MEDIA_RECORDINGS_KEY_FILE`; none was ever built.
- **Alert:** the disk report carries `playback_locked`; while true, `MEDIA_ALERT_URL` `/fail` and a `warn` "reprodução de gravações parada: chave não carregada", at most once an hour.

## R5. Deletes: retention, motion, purge

All deletes are done by the **API** with its list+delete key; nothing else deletes from the bucket. Bucket lifecycle rules are not used for the rules (per-camera retention and motion can't be expressed in them); Contabo supports expiration by days and prefix (R12), so one rule "expire `cam/` after 31 days" is set as a safety net (checklist).

- **Retention:** the daily job (D12's, now against the bucket) lists `cam/<id>/` per camera (removed ones included) and deletes, with `DeleteObjects` in batches of up to 1000, the objects whose `start + duration` is older than `retention_days`. Lowering the retention deletes at the next run (the confirmation of AC-23 stays).
- **Orphans:** the same job lists the top-level `cam/` prefixes and deletes every object whose camera id is not in `monitoring.cameras` (a purged company's camera whose segment was uploaded after the purge, or a stray). This is the backstop of the purge race below.
- **Motion:** `POST /internal/media/motion` with `motion: false` (24 h hold enforced by the API, D12) → the API lists `cam/<id>/<segment_start>` and deletes that one object. Same tests as D12, against a fake `RecordingStore`.
- **Company purge (`CompanyPurged`, at once):** for each of the company's cameras, before their rows go: (1) the Control API deletes the camera's local segments in the buffer (`DELETE /v3/recordings/segments/delete`, as D12 had); (2) the API deletes every object under `cam/<id>/`. A segment uploaded in the seconds between (1) and (2) is caught by (2); one uploaded after (2) is caught by the next daily orphan pass (≤ 24 h, a ciphertext without a camera). The player's cache entries can't be served (the camera is gone, the auth route refuses) and expire within 2 h on the per-boot-key volume.
- **Artifact kinds (AC-50):** the retention job, the orphan pass and the purge iterate the kind list (`Recording` → prefix `cam/`), so `Snapshot` is one more entry with its own prefix.
- **Gateway:** a new port `RecordingStore` in `monitoring` (`list(camera, from, to)`, `delete(keys)`, `list_camera_ids()`, `usage_bytes()`), adapter on an S3 client crate already used by the kernel's `FileStorage` if it fits, behind `MediaServer`'s style of timeouts and error logging (never a body, never a key). Audit: one `ActionPerformed` per company and run, counts only (`monitoring.recording.prune_motionless`, and the retention's and purge's counts as D12).

## R6. Credentials and least privilege

**What Contabo offers (R12):** the S3 Access Key and Secret Key are shown under Account → Security & Access and are shared by every location of the account; Object Storage users with the roles "Object Storage" / "Object Storage r/w" exist, and bucket policies (format 2012-10-17) can name a user as principal. Whether each user gets **its own** S3 key pair, and which actions a policy may allow or deny, is not documented (the help article stops at a deny-all example). So:

- **Dedicated Contabo account (decided 2026-11-30):** the recordings bucket lives in a Contabo account that holds nothing else (no VPS, no other bucket), its panel login with 2FA, its password in the password manager. Whatever key it has reaches only the recordings.
- **Preferred, if S2-I confirms Contabo gives per-user keys with action-scoped policies:** one user and key per role, each with a bucket policy allowing only its row and denying the rest:

| Key | Holder | May | May not |
|---|---|---|---|
| writer | `uploader` (media VPS `.env`) | `s3:PutObject` on `cam/*` | list, get, delete, bucket settings |
| reader | `player` (media VPS `.env`) | `s3:GetObject`, `s3:ListBucket` on `cam/*` | put, delete, bucket settings |
| pruner | `api` (EasyPanel Environment) | `s3:ListBucket`, `s3:DeleteObject` on `cam/*` | get, put, bucket settings |
| admin | nobody running | everything | kept only in the password manager |

- **Fallback, expected today (accepted by the user 2026-11-30):** the account's one full-access key is set in the three places (the variables stay separate per role, so per-user keys drop in later without code changes). The least privilege then lives **in our code**, not in Contabo:
  - the `uploader`'s S3 client is a wrapper with **only `put`**: no list, get, delete or bucket call exists in its code; a test asserts the only request it can build is a `PUT` of an object under `cam/`;
  - the `player`'s wrapper has only `get` and `list`;
  - the API's `RecordingStore` has only `list`, `delete` and the bucket-settings check below; no `get`, no `put`.
- **Residual risk of the fallback (stated honestly):** anyone who gets the key (root on the media VPS, a copy of its disk, the EasyPanel environment) can list and download every object, overwrite or delete any of them, change the bucket's settings (turn versioning on, which silently stops deletes; set a public policy), and create buckets that cost money. What limits it:
  - **ciphertext only:** what they download is useless without the playback identity, which is never on the media VPS's disk, in the API, nor in Contabo (R3);
  - **dedicated account:** nothing else is reachable with that key;
  - **detection:** the API's daily job checks the bucket's settings (versioning not enabled, no object-lock configuration, no bucket policy other than the one S2-I recorded) and alerts on any change; the usage alert (R8) shows a bucket growing beyond the cameras' estimate; auto-scaling is off or capped in the account, so cost can't run away;
  - **what is not covered:** deletion or overwriting of recordings by a key holder (availability, not confidentiality). Recordings have no backup anyway (Q-P4).
  - **Response:** regenerate the Secret Key in that account's panel (the old one stops at once), set the new one in the media `.env` and in EasyPanel, review the bucket's settings; if the identity may also have leaked, R3's rotation.

## R7. Network and bandwidth

- **Per camera at 512 kbps:** 64 KB/s ≈ **5.5 GB a day, ~166 GB a month** from the media VPS to the bucket, continuous, whether anyone watches or not (motion deletion happens after upload). Requests: ~150 PUT a day per camera, a few LIST and DELETE per camera a day.
- **Contabo's limits (R12):** 10 MB/s (80 Mbit/s) of bandwidth per account by default, 250 requests per second, 3 million objects per account by default. Upload uses 0.064 MB/s per camera: 50 cameras take a third of the cap and leave room for playback; past ~100 cameras the cap is raised with Contabo first. Objects: 144 a day per camera, ≤ 4 320 per camera at 30 days: the default fits ~690 cameras. No traffic charge is stated for Object Storage; the media VPS's own traffic terms apply to the upload (check before go-live).
- **Playback:** an hour ≈ 230 MB bucket → media VPS (≈ 23 s at 10 MB/s; the first 10-minute segment, ~38 MB, in ≈ 4 s), and 230 MB media VPS → browser (as before).
- **Distance:** the media VPS is in Brazil, the bucket in the EU (Q-R1, Q-R3): ~200 ms round trip. It doesn't matter for 38 MB PUTs at 64 KB/s of input, and adds well under a second to the start of playback; S2-I measures it (R10).
- **API ↔ bucket:** listings and deletes only (kilobytes).
- **Transport:** HTTPS only (Contabo refuses plain HTTP). The bucket is private, no anonymous access. The uploader, player and API reach the public endpoint `eu2.contabostorage.com`; nothing goes through Tailscale.

## R8. Usage alerts

- **Bucket:** the daily retention job sums the listed sizes (`usage_bytes`) against `MEDIA_STORAGE_QUOTA_GB` (the capacity bought in the dedicated account, in 250 GB steps); past 80 %, `MEDIA_ALERT_URL` `/fail` once per crossing (B12, AC-52). The **estimate** (AC-51, Q-D1 still open) is `Σ cameras not removed (MEDIA_ASSUMED_KBPS × 125 × 86 400 × retention_days)` against the same quota, instead of the media disk. The same job runs R6's bucket-settings check.
- **Local buffer:** the disk timer's report (`POST /internal/media/disk-usage`, `MEDIA_DISK_REPORT_SECRET`, every 10 min and at boot) carries the buffer volume's `df`, `pending_segments`, `oldest_pending_seconds`, `dropped_segments` since the last report, and `playback_locked`. Alerts (each `/fail` + `warn`, at most once an hour per kind): buffer past 50 %; oldest pending older than 30 min (uploads stuck); any dropped segment; quarantine non-empty; `playback_locked` ("reprodução de gravações parada: chave não carregada"). D12's boot fields (`boot_id`, `locked`, `uptime_seconds`) and `monitoring.media_server_state` are gone (Q-R2).

## R9. Configuration and the upload switch

**Hard rule (Q-R3, decided 2026-11-30): no recording leaves Brazil until the user confirms the lawyer's OK.** Storing recordings in the EU is an international transfer under LGPD (Art. 33). Two switches, both **off by default**:

- **`RECORDINGS_UPLOAD_ENABLED`** in the media VPS's `deploy/media/.env` (and `false` in `deploy/media/env.example`): while not `true`, MediaMTX records nothing (the Compose passes it to `MTX_PATHDEFAULTS_RECORD`; the `cam/` path entry inherits it, the `in/` entry sets `record: no` explicitly; S2-I verifies MediaMTX 1.21.4 honors that override) and the `uploader` uploads nothing. This is the switch that controls the transfer.
- **`MEDIA_RECORDINGS_ENABLED`** in the API's EasyPanel Environment: while not `true`, no recordings routes, playback tokens, retention or purge-of-recordings jobs.
- **Turning either on in production needs the user's explicit OK**, given after the lawyer's opinion, recorded in `docs/delivery/decisions.md` and stated in the task of whoever flips it. No agent turns them on from a general "pode aplicar"; the deploy checklist's upload steps (R10) wait for it. Turning the media switch off stops the transfer at once (the buffer keeps nothing new; what is already in the bucket stays until its retention, or is purged on request).

**API (EasyPanel Environment; rows in `app/CLAUDE.md`, names in `backend/.env.example` and `deploy/env.example`).** Required once `MEDIA_RECORDINGS_ENABLED=true` (any missing then stops the startup):

| Variable | Change | Use |
|---|---|---|
| `MEDIA_RECORDINGS_ENABLED` | new | slice 2's switch, `false` by default (above) |
| `MEDIA_STORAGE_ENDPOINT` | new | `https://eu2.contabostorage.com`; anything but `https://` stops the startup |
| `MEDIA_STORAGE_REGION` | new | the region string the S3 client signs with (S2-I records the value Contabo accepts) |
| `MEDIA_STORAGE_BUCKET` | new | the recordings bucket; equal to the `FileStorage` endpoint and bucket stops the startup |
| `MEDIA_STORAGE_ACCESS_KEY_ID`, `MEDIA_STORAGE_SECRET_ACCESS_KEY` | new | the pruner key, or the account key in the fallback (R6); never logged; the secret distinct from every media secret |
| `MEDIA_STORAGE_PATH_STYLE` | new | `true` by default |
| `MEDIA_STORAGE_QUOTA_GB` | new | the bought capacity for the 80 % alert and the estimate; not a positive integer stops the startup |
| `MEDIA_PLAYER_SECRET` | new | the `player`'s Basic password on `/internal/media/auth` (playback only); hex, ≥ 64 characters, distinct from every media secret |
| `MEDIA_MOTION_SECRET` | kept | now presented by the `uploader` |
| `MEDIA_DISK_REPORT_SECRET`, `MEDIA_ASSUMED_KBPS`, `MEDIA_ALERT_URL` | kept | as D9; the disk report's fields change (R8) |
| `MEDIA_API_SECRET`, `MEDIA_API_NETWORKS` | **dropped** | no `api_service` principal: the API lists the bucket |
| `MEDIA_UNLOCK_SECRET`, `MEDIA_RECORDINGS_KEY_FILE` | **dropped** | manual load of the identity (Q-R2) |

The "every media secret is distinct" check (D9, CR-4) covers `MEDIA_PLAYER_SECRET` and `MEDIA_STORAGE_SECRET_ACCESS_KEY` too. None of the dropped variables was ever set in production (slice 2 not built), so nothing is lost.

**Media VPS (`deploy/media/.env`, root-only `0600`):** `RECORDINGS_UPLOAD_ENABLED` (`false`); `MEDIA_MOTION_SECRET`, `MEDIA_PLAYER_SECRET`, `MEDIA_DISK_REPORT_SECRET` (host timer file, as D9); `STORAGE_ENDPOINT`, `STORAGE_REGION`, `STORAGE_BUCKET`, `STORAGE_PATH_STYLE`; `UPLOADER_ACCESS_KEY_ID`/`UPLOADER_SECRET_ACCESS_KEY` (to `uploader` only), `PLAYER_ACCESS_KEY_ID`/`PLAYER_SECRET_ACCESS_KEY` (to `player` only); `MEDIA_RECORDINGS_RECIPIENT` (public, `age1…`). Never the identity.

## R10. Deploy (replaces the slice-2 parts of D15 and D16's S2 row)

**Media VPS Compose:** `mediamtx` (recording behind `RECORDINGS_UPLOAD_ENABLED`, playback off), `caddy` (`/playback/get` → `player`), new `uploader` and `player` (both built from one small image of ours with FFmpeg and `age`, pinned by digest, license-checked like the MediaMTX image), no `motion`. Neither new service joins `mediamtx`'s Docker network (D4's M2 invariant holds: only `caddy` there); `player` shares a network with `caddy` only.

**Checklist before slice 2 goes live (with the user's "pode aplicar"; items 6–10 only after the user's explicit OK of R9):**
1. The dedicated Contabo account exists (2FA, nothing else in it), auto-scaling off or capped; the bucket in EU, private (an anonymous `GET` and `LIST` are refused), created **without** Object Lock (`get-object-lock-configuration` answers none) and with versioning never enabled (`get-bucket-versioning` empty); the 31-day expiration rule on `cam/` set (`get-bucket-lifecycle-configuration`). Recorded in `docs/deploy/media.md`.
2. Keys: S2-I tries R6's preferred setup (an Object Storage user with its own key and an allow-only-`PutObject` policy: a `ListObjects` with it must fail). If it works, the three keys each do only their row; if not, the fallback is recorded in `docs/deploy/media.md` with the date, and the code restrictions' tests are the control.
3. `crypttab` shows the buffer with `/dev/urandom` and `tmp=`; after a reboot the buffer is empty and freshly formatted; the mount point refuses writes while unmounted; swap off or random-keyed.
4. With `RECORDINGS_UPLOAD_ENABLED=false`: MediaMTX's running config (`/v3/config/pathdefaults/get`) shows `record: false`, the buffer stays empty with cameras online, and the uploader logs that upload is off.
5. The identity is on no file of the media VPS (D12's `grep -rFl -f /dev/stdin` check, history off) nor in any container's environment; after a reboot `playback_locked` alerts and the player answers 503; after the manual load (R13), the player answers again.
6. *(after the OK)* A segment closes, appears in the bucket as `cam/<id>/<start>_<ms>.mp4.age` within 2 minutes, and is gone from the buffer; its first bytes are `age-encryption.org/v1`; downloading it and decrypting it with the identity gives a playable fMP4; the PUT's ETag matched.
7. *(after the OK)* Cut the bucket (firewall the endpoint) for 30 minutes: recording goes on, the "uploads stuck" alert fires, and after restoring, the backlog uploads oldest first and the buffer empties.
8. *(after the OK)* Playback: a token for a time with recording plays from that moment in Chrome, Edge, Safari, seeks within the hour; a time without recording is 422; a token of another company, an expired one, or a `read` token is 403 from the player; the Caddy access line has no query string; the browser's network tab shows only `media.<domínio>`.
9. *(after the OK)* Retention, motion and purge on test cameras: a `motion: false` report after 24 h deletes the one object; lowering retention deletes at the next run; purging a test company empties its prefixes and the buffer at once; an orphan prefix is deleted by the next daily run; the bucket-settings check alerts when versioning is turned on on a scratch bucket of the same account (then deleted).
10. *(after the OK)* Upload throughput and time to first byte of playback from Brazil to EU measured; recorded in `docs/deploy/media.md`.

**Slice ownership (replaces D16's S2 row):** S2-M backend-dev A (`Owns: monitoring`: `RecordingStore`, retention/orphan/motion/purge, the bucket-settings check, playback token, the decision-table rows); S2-A backend-dev C (Integration: `app` variables and checks, the `player` user on the internal route, jobs, `openapi.json`); S2-I backend-dev C after S2-A (`deploy/media/**`, the `uploader`/`player` image and its tests, including the write-only wrapper's, `crypttab`, the unlock script, `docs/deploy/media.md` with R13); then backend-qa, security-qa.

## R11. Cost and space (Contabo list prices seen 2026-11-30, EUR, VAT excluded; verify on order)

| | Old: media VPS disk (D12) | **Contabo Object Storage (chosen)** | Contabo Storage VPS + MinIO |
|---|---|---|---|
| Monthly cost | €0 extra (inside the media VPS) | ~€2.50–3 per 250 GB; ~€10 per TB | Storage VPS 10 (300 GB) ~€4.50; Storage VPS 30 (1 TB) ~€14 |
| Usable for recordings at 80 % | ~64 GB | 80 % of what is bought | ~200 GB (VPS 10), ~750 GB (VPS 30) after the OS |
| Cameras, 7 days, ceiling (39 GB each) | 1 | ~20 per TB | ~5 (VPS 10), ~19 (VPS 30) |
| Cameras, 7 days, motion share 20 % (~12 GB each) | ~5 | ~65 per TB | ~16 (VPS 10), ~60 (VPS 30) |
| Cameras, 30 days, ceiling (166 GB each) | 0 | ~5 per TB | ~1 (VPS 10), ~4 (VPS 30) |
| Limits | the disk | 10 MB/s, 250 req/s, 3 M objects per account by default | the VPS's disk and port |
| Who runs it | us | Contabo (Ceph, three replicas in one region; **not a backup**) | us: OS updates, MinIO upgrades, its disk alert; one disk |
| Per-key policies (R6) | n/a | bucket policies with user principals documented; per-user keys not documented (fallback: account key + code restrictions) | yes (MinIO IAM) |
| Region | Brazil (media VPS) | EU, US Central, Singapore; no South America | wherever Contabo has a Storage VPS |
| License | n/a | a service | MinIO AGPL-3.0: the user's approval (D13's rule) |
| Grows by | a bigger VPS (downtime) | buying 250 GB steps, no downtime | a bigger plan or a second VPS |

Every column keeps the media VPS (live video, buffer, playback cache) as is.

## R12. Contabo Object Storage: what the current docs say (checked 2026-11-30)

| Fact | Source |
|---|---|
| Regions: EU (`https://eu2.contabostorage.com`), US Central (`usc1`), Singapore (`sin1`); none in South America; the EU city is not stated; "data is never moved to another region without the customer's written consent" | [Object Storage overview](https://docs.contabo.com/docs/storage/object-storage/) |
| Versioning supported (bucket-wide; suspending keeps old versions) | [overview](https://docs.contabo.com/docs/storage/object-storage/), [versioning article](https://help.contabo.com/en/support/solutions/articles/103000282907-does-object-storage-support-versioning-) |
| Object Lock supported (GOVERNANCE, COMPLIANCE), **only at bucket creation** | [overview](https://docs.contabo.com/docs/storage/object-storage/) |
| Lifecycle: expiration only, in days, optionally by prefix | [overview](https://docs.contabo.com/docs/storage/object-storage/), [lifecycle article](https://help.contabo.com/en/support/solutions/articles/103000282913-does-contabo-object-storage-support-lifecycle-policies-) |
| S3 keys under Account → Security & Access, regenerable; shared by the account's locations | [keys article](https://help.contabo.com/en/support/solutions/articles/103000282843-how-do-i-generate-access-and-secret-keys-for-object-storage-) |
| Object Storage users (roles "Object Storage", "Object Storage r/w"); bucket policies (2012-10-17) with principal `arn:aws:iam::<s3TenantId>:user/<customerId>:<userId>`; the example is deny-all, finer actions "not covered here"; whether each user has its own keys: not stated | [user management](https://docs.contabo.com/docs/account-management/user-management/), [restrict users to buckets](https://help.contabo.com/en/support/solutions/articles/103000282920-can-i-restrict-users-to-specific-buckets-in-contabo-s-object-storage-) |
| Bucket and object operations, multipart, metadata supported; no full parity with AWS; no server access logging; HTTPS only | [overview](https://docs.contabo.com/docs/storage/object-storage/) |
| Limits: object ≤ 5 TB, 100 buckets, 3 M objects per account (raisable), 250 requests/s, 10 MB/s default bandwidth, capacity in 250 GB steps with optional auto-scaling | [overview](https://docs.contabo.com/docs/storage/object-storage/) |
| Triple replication on Ceph; encryption in transit and at rest (the provider's; not relied on, R3) | [overview](https://docs.contabo.com/docs/storage/object-storage/) |
| Not stated anywhere read: SSE-C/SSE-S3, `Content-MD5`/`x-amz-checksum-*`, the EU city, egress fees. Two pages answered 404 (connection settings, the Object Lock how-to) | — |

**What this changes in the plan:** (1) versioning and Object Lock must stay off, or retention, motion deletion and purge delete nothing (R3, checked R10.1 and daily); (2) S3 keys are account-wide, so the dedicated account and the code restrictions are the control, per-user keys preferred if S2-I finds them working (R6); (3) the 10 MB/s per-account cap bounds the system at ~100 cameras before asking Contabo (R7); (4) checksum headers are undocumented, so the uploader verifies by ETag (R2). Nothing blocks the design: the S3 calls it needs (PUT, GET, LIST, DELETE, multi-delete) are basic object operations, which Contabo supports; S2-I's first step confirms `DeleteObjects` and `ListObjectsV2` with `start-after` against the real endpoint, the fallback being single `DeleteObject` calls and `ListObjects` v1 markers.

## R13. Runbook (for `docs/deploy/media.md`, written in pt-BR by S2-I)

- **Load the playback key after a media-server restart (Q-R2, manual):** the `playback_locked` alert arrives; recording and upload are already running. The operator opens an SSH session to the media VPS, runs `set +o history`, then `sudo scvc-recordings-unlock`, and pastes the identity (`AGE-SECRET-KEY-1…`) from the password manager when asked (stdin, nothing echoed). The script checks it against `MEDIA_RECORDINGS_RECIPIENT` (`age-keygen -y`), writes `/run/scvc/recordings.key` (tmpfs, `0400`, the player's uid) and prints only "carregada" or "não confere". Check: the next disk report clears `playback_locked`; a playback of an old hour works. Never paste the key in a command line, a file, a chat or a ticket.
- **Planned reboot:** `docker compose stop mediamtx`; wait until `pending_segments` is 0 (the uploader's log or the next disk report); reboot; after boot, check the buffer was reformatted and recording resumed; load the playback key (above).
- **Turn recording upload on (only with the user's explicit OK recorded in `docs/delivery/decisions.md`, R9):** set `RECORDINGS_UPLOAD_ENABLED=true` in `deploy/media/.env`, `docker compose up -d`; set `MEDIA_RECORDINGS_ENABLED=true` in EasyPanel and redeploy; run R10 items 6–10. Turning it off is the same with `false`.
- **Rotate the S3 key:** regenerate the Secret Key in the dedicated account's panel; update `deploy/media/.env` (`UPLOADER_…`, `PLAYER_…`) and EasyPanel (`MEDIA_STORAGE_SECRET_ACCESS_KEY`); restart `uploader`, `player` and redeploy `api`; check an upload and a playback.
- **Rotate the age key pair:** R3's rotation; the player keeps both identities until the oldest object under the old one is past 30 days.

## Consequences

- (+) Capacity is bought separately and grows without touching the media VPS; the provider is a configuration change.
- (+) A reboot no longer stops recording; the per-boot buffer key needs no management.
- (+) Contabo and the API never see plaintext nor the playback key; the upload path can't read.
- (+) MediaMTX's playback server, the `api_service` principal and D12's automatic-unlock machinery go away.
- (−) A component of ours (`uploader` + `player`, one image) to build, test and patch, with FFmpeg and `age`.
- (−) Until Contabo offers per-user keys, a full-access key to the recordings account sits on the media VPS and in EasyPanel; it can delete recordings, not read them (R6).
- (−) Up to 10 minutes per camera (plus any backlog) lost on an unplanned reboot of the media VPS.
- (−) Continuous upload traffic (~166 GB/month per camera) from Brazil to the EU; playback waits for the manual key load after a restart.
- (−) Losing the identity loses every recording; still no backup (Q-P4).
- **Reversibility:** nothing is built; slice 2's code doesn't exist yet. Moving back to a local store later means a `RecordingStore` adapter on the filesystem.

## Answered 2026-11-30 (night)

- **Q-R1:** Contabo Object Storage, EU region, a dedicated account and bucket (R1, R6).
- **Q-R2:** manual load of the playback key (R4, R13).
- **Q-R3:** recordings may be stored outside Brazil; upload off until the user confirms the lawyer's OK on the international transfer (R9).

No open question for the user in this ADR. Still open elsewhere: Q-D1 (the estimate's notice, the spec), and the lawyer's OK (R9).

## Notes for the PO and DevOps (changes to other docs; not questions for the user)

- **Spec `live-cameras.md`:** AC-23 ("on its own disk" → "encrypted on the media server and uploaded to the recordings storage"); AC-57 (the encrypted disk and the automatic unlock → client-side encryption with a key kept off the media server's disk, the API and the provider; the local buffer with a per-boot key; the playback key loaded by hand after a restart, recording going on meanwhile); AC-58 ("only on the media server's disk" → "only in the recordings bucket (Contabo, EU), not backed up; losing the bucket or the key loses them"); AC-51/AC-52 ("media disk" → the bought capacity, plus the buffer's alerts); AC-25/AC-49 add the "Gravações temporariamente indisponíveis" state; a new AC for the hard rule of R9 (no upload in production before the user's OK on the international transfer); the Q-P4/Q-P9/Q-P13 rows and the space section per R11; an unplanned media-server reboot can lose up to 10 minutes per camera; the decision rows Q-R1..Q-R3.
- **`backend/crates/monitoring/CLAUDE.md`:** Pending item 2 (Q-P13) is resolved by Q-R2 (manual); add a Pending item "the lawyer's OK on the international transfer before turning recording upload on (R9)"; Q-D1's wording "media disk" → "recordings storage".
- **`backend/crates/monitoring/docs/media-access.md`:** rows 13–14 and the `api_service` principal per R4; the `player` principal.
- **`backend/crates/monitoring/docs/integration.md`:** the `RecordingStore` gateway, the orphan pass, the bucket-settings check, the purge's two steps (R5, R6).
- **`backend/app/CLAUDE.md` / its config doc:** R9's variables (added and dropped), the `player` user on the internal listener.
- **`docs/deploy/media.md`** (DevOps, S2-I; not this ADR's file): R13's runbook in pt-BR, the buffer `crypttab`, R10's checks and the recorded results.
- **AC-17 (purge):** "at once" covers the bucket and the buffer; a segment uploaded right after the purge is removed by the next daily run, and the playback cache (unservable) expires within 2 h. The PO decides whether AC-17 says so.
