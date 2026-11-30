# monitoring: media access

Who may publish to and read from the media server, the viewer token, codecs, and audio; recordings' playback per ADR 0036 R4 (AC-4 to AC-6, AC-9 to AC-15, AC-45, AC-53; A7, A10, A11, Q1 to Q4, Q6, Q7, Q-P2, Q-P7; ADR D3 to D5, D7).

## The rule

- **The API decides every `publish`, `read`, and `playback`** (A7, AC-4): MediaMTX asks `POST /internal/media/auth` over Tailscale for each one; **deny by default**. Video then flows from the media server to the browser, never through the API (AC-10).
- The media server's own Control API (`api` action: list and kick connections) stays outside this authorization, protected by the private network only, each control a deploy-checklist item (Q-P7, ADR D4); an `api` request that reaches the route anyway is denied.
- **`camera:watch` implies `camera:read`** (Q163, AC-59): a member granted watch also lists and opens the cameras, through every path (screens, API, assistant), with no `camera:read` stored. The implication is the kernel's (Implied permissions in `backend/docs/authorization.md`); no camera usecase checks both. It is applied before the assistant's scope cut, so a member with only `camera:watch` reaches the list and get through a `read` connection (Q163-b). With the feature on and `MEDIA_*` missing, the camera permissions stay in the catalog, badged "Ainda não ligadas"; with `FEATURE_CAMERAS` off they are hidden (Q164, Q164-a, AC-60).
- **No audio anywhere** (Q6, B6, AC-15, AC-53): a camera that sends audio is accepted; the media server drops the audio on ingest (a video-only remux from `in/<id>` to `cam/<id>`), so audio is never relayed, played, nor recorded. The microphone is switched off at installation (field checklist). The camera's detail warns while `audio_detected`; the player is muted with no unmute control.

## The internal route

`POST /internal/media/auth` (`MEDIA_AUTH_PATH`), served by `app` on the internal listener only (bound to the API's address on the `media-link` network, reached through the Tailscale sidecar; ADR D2, D4). Never on the public router (404 there), never in `openapi.json` nor `assistant-operations.txt`.

- Layers (`app`): request id; client IP from the connection; the request audit (A10: every call is a `RequestHandled`, actor `Anonymous`, no company; Q4); timeout 5 s, body 16 KiB; HTTP Basic `mediamtx` / `MEDIA_AUTH_SECRET` in constant time, else 401 with no body.
- No CORS, cookie, CSRF, session `Actor`, class gate, nor company-kind check. The handler calls `AuthorizeMediaRequestUseCase` as `System`: **the one System-only usecase with a route**; no other route may call a System-only usecase.
- The body is MediaMTX's (`user`, `password`, `token`, `ip`, `action`, `path`, `protocol`, `id`, `query`, `userAgent`); `password`, `token`, `query`, and `path` are never logged nor `Debug`-printed (in the path form, `path` holds the secret).
- **Answers:** 200 `{"expireAt": "<RFC 3339, seconds, Z>"}` for a viewer's read; 200 `{}` for other allows; 401 empty when the request carried no credential at all; 403 empty for every other denial.
- The usecase finds the camera by the path's id **across companies**: the module's one cross-company lookup (as `auth`'s key authentication).

## Principals

| Principal | Presents | State |
|---|---|---|
| `camera` | the secret in `pass` of the query (query form) or as the path suffix (path form) | slice 1 |
| `remuxer` | `user: remux`, `password: MEDIA_REMUX_SECRET`, `protocol: rtsp`, `ip` loopback (`127.0.0.1`, `::1`) | slice 1 |
| `viewer` | the viewer token in `token` (Bearer from the WHEP client and hls.js) or `vt` in `query` (Safari's native HLS) | slice 1 `read`; slice 2 `playback` |
| `player` | `user: player`, `password: MEDIA_PLAYER_SECRET`; the browser's `ip` from Caddy's `X-Forwarded-For`; `token` = the `vt` of `/playback/get` | slice 2, `playback` only (ADR 0036 R4) |
| `internal_service` | `user: detector`, `password: MEDIA_INTERNAL_READER_TOKEN`, `ip` in `MEDIA_INTERNAL_NETWORKS` (host addresses only) | slice 1, **disabled by default** (AC-45; groundwork for future detection) |

## Decision table

Rows checked in order. "Camera ok" = exists and isn't removed. "Codec cooldown" = the camera's latest `publish_rejected` `codec_not_supported` is less than 60 s old, whatever came after it.

| # | action | protocol | path | conditions | Result | Stream event |
|---|---|---|---|---|---|---|
| 1 | publish | rtmp | `in/<id>` | camera ok, `pass` matches, no codec cooldown | allow | none (the watcher writes `publish_started`) |
| 2 | publish | rtmp | `in/<id>/<secret>` | camera ok, the 43-character suffix matches, no codec cooldown | allow | none |
| 3 | publish | rtmp | `in/<id>` or `in/<id>/…` | camera exists (even removed), credential missing or wrong | 403 (401 with no credential, query form) | `publish_rejected` `invalid_credential` |
| 4 | publish | rtmp | as 1–2 | the credential matches a removed camera | 403 | `publish_rejected` `camera_removed` |
| 5 | publish | rtmp | as 1–2 | codec cooldown | 403 | none |
| 6 | publish | rtsp | `cam/<id>` | `remuxer`, camera ok | allow (401 with no credential) | none |
| 7 | publish | anything else, other paths (`cam/<id>` over RTMP included), unknown camera | | | 403 | none |
| 8 | read | webrtc, hls | `cam/<id>` | `viewer`: token valid, `act = read`, `cam = <id>`, camera ok, camera's company = token's | allow, `expireAt` = now + 15 min | none |
| 9 | read | webrtc, hls | `cam/<id>` | token missing, expired, forged, other camera, action, or company; camera removed | 403 | none |
| 10 | read | rtsp, rtmp | `cam/<id>` | `internal_service` enabled, password matches, `ip` listed | allow | none |
| 11 | read | rtsp, rtmp | `cam/<id>` | `internal_service` disabled, wrong token, `ip` outside, anyone else | 403 (401 with no credential) | none |
| 12 | read | rtsp | `in/<id>…` | `remuxer`, camera ok | allow (401 with no credential) | none |
| 12a | read | any | `in/…` | anyone else | 403 | none |
| 13 | playback | | `cam/<id>` | from MediaMTX's own user (its playback server stays off, ADR 0036 R2), and every playback in slice 1 | 403 | none |
| 14 | playback | | `cam/<id>` | slice 2: from the `player` user, its password matches, with a `viewer` token `act = playback` checked as row 8 and `du` ≤ 3600; any other action from `player` is 403 | allow, answering `{ expireAt: token exp + 1 h, camera_id, start, duration }` from the token's claims; the player serves only that window | none |
| 15 | api | | | excluded in MediaMTX (Q-P7); if it arrives | 403 | none |
| 16 | metrics, pprof, anything else | | | | 403 | none |

- **Rejection throttle:** at most one `publish_rejected` per camera **per reason** per minute, from the camera's latest rejection of that reason. The check and insert run in one transaction under the camera's stream-event lock (`pg_advisory_xact_lock(0x4D4F_0001, hashtext(camera_id::text))`), so two concurrent calls write one event; no gateway call ever runs inside it.
- A rejection records the camera's remote IP on the event (personal data, `docs/stream-events.md`) and an `ActionPerformed` without it, actor `System` of the camera's company.
- Tests first (A12): one unit test per row, the cooldown, the throttle, and `internal_service` disabled, enabled from its network, enabled from outside.

## Viewer token and the live session (AC-9 to AC-12)

`POST /cameras/{id}/viewer-tokens`, body `{ "action": "read" }`.

- Needs `camera:watch` and **a user**: an integration key and the assistant get 403 `forbidden` (B11, Q-P3). A camera of another company or removed is 404 (AC-12).
- Issued for an offline camera too: the response's `status` lets the player show the offline message (AC-8).
- **Response** `data`: `token`, `expires_at`, `session_seconds: 900`, `whep_url` (`<MEDIA_PUBLIC_URL>/cam/<id>/whep`), `hls_url` (`<MEDIA_PUBLIC_URL>/cam/<id>/index.m3u8`), `status`. `no-store`.
- **Token:** `v1.<base64url(payload)>.<base64url(HMAC-SHA256)>` with `MEDIA_VIEWER_TOKEN_SECRET`; payload `{ cam, co, sub, act: "read", iat, exp }`, **valid 60 s**, checked in constant time with 5 s of clock skew. Not single-use: the media server asks once per WHEP or HLS session. Never logged nor recorded.
- **Live session: 15 minutes** (Q2). The media server ends it at `expireAt`; the player asks a new token and reconnects before then. A removed member or a revoked permission stops watching within 15 minutes.
- **The view start is recorded before the answer** (Q3, B5, AC-11): `app` writes this route's request record (user, camera id, time, IP) **before** responding; if the write fails the answer is 500 `internal` and no token is issued. No view-session table (B5); readable by the owner and `request_record:read`.
- No write and no `ActionPerformed` of its own.
- **`action`** is a string: `read` in slice 1; any other string is 422 `invalid`, `field: action`, "Ação inválida." (provisional); missing or not a string is 400. Slice 2 adds `playback` (with `camera_recording:read`, `docs/recordings.md`; ADR 0036 R4): the body also takes `start` and an optional `duration` in seconds (default and maximum 3600; above 3600 or below 1 is 422 `invalid`); the playback token's payload adds `st` (start, Unix seconds) and `du` (duration) under the same HMAC; the answer's URL is `https://media.<domínio>/playback/get?vt=<token>`, carrying nothing but the token (any other query parameter is ignored); the view-start record carries the camera id, `start` and `duration`.
- The player: WebRTC (WHEP) first, < 2 s latency; HLS fallback when WHEP fails or ICE isn't connected 5 s after the answer (AC-9; ADR D2); full screen.

## Codecs (Q7, Q-P2, B13, AC-5)

| Setting | Accepted video codecs |
|---|---|
| `MEDIA_H265_ENABLED=false` (default, until the field test) | `H264` |
| `MEDIA_H265_ENABLED=true` (set after the field test, for the whole system) | `H264`, `H265` |

- Anything else is refused: the watcher kicks the publish and records `publish_rejected` `codec_not_supported` with the codec, once per publish, which starts the 60 s cooldown of row 5 (`docs/stream-events.md`).
- **No codec field on the camera** (Q-P2): a camera's fallback to H.264 is set in the camera's own panel (its extra stream); the detail shows which codec arrives (`status.codec`).
- The extra stream is pushed at 512 kbps (Q7). MediaMTX never transcodes; the field checklist sets no B-frames where the camera allows.
- Refusal text on the camera's detail (provisional, UX): "A câmera está enviando {codec}. Configure o fluxo extra em H.264." (H.265 off) or "A câmera está enviando {codec}. Configure o fluxo extra em H.264 ou H.265." (H.265 on).

## Texts on the screens (provisional, owned by UX)

| Where | Text |
|---|---|
| player, camera offline (AC-8) | "Câmera offline. A imagem volta sozinha quando a câmera reconectar." |
| grid and detail, offline | "Offline há {X} min" |
| detail, `audio_detected` | "Microfone ligado: o áudio é descartado; desligue o microfone na câmera." |
| detail, codec refused | above |
