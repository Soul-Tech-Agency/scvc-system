# ADR 0033: Live cameras, media architecture and the `monitoring` module (slice 1 contract)

**Status:** **accepted (2026-11-25)**. The user approved this ADR and answered Q-P1..Q-P12 and Q1 (`docs/delivery/decisions.md`, "User decisions (2026-11-25)"); the answers are folded below, marked "(decided 2026-11-25)". Proposed 2026-11-24. Ported from the stale lineage (`55d3531b:docs/architecture/media-architecture-adr.md` and `cameras-slice-1-contract.md`, backlog #55 there) and adapted to the production lineage. The last delta there (`55d3531b`, the fixes CR 1-5, Sec M-a, M-b, L-a, L-b of the review of `dcc7266c`) was **never re-reviewed**, and the adaptation below is new.
- **Reviews done (2026-11-24):** QA [Security] review (changes requested; M1–M4, L1–L6, I1–I8 folded, marked "security review"), its re-review (N1–N4 folded, marked "security re-review"), and its second re-review (approved; info notes I-N1, I-N2 folded, marked "security I-N1/I-N2"). Code Review (changes requested): CR-1..CR-5, CR-10..CR-13, CR-15..CR-19 folded, each marked "code review CR-n"; CR-6..CR-9 were questions for the user (Q-P10, Q-P11, Q-P3, Q-P12; answered 2026-11-25); CR-14 is a note for the PO. What touches a user decision or a spec AC is a question, not a rule here. Code Review re-check (approved): N-1 and N-3 folded, marked "code review re-check".
- **Delta of 2026-11-25 (the user's answers):** Q-P1, Q-P2, Q-P3, Q-P7, Q-P8, Q-P12 and Q1 as recommended; **Q-P5 changed** (motion-less segments kept 24 h before deletion: D12); **Q-P9 changed** (recordings disk encrypted: D12, with one new question, Q-P13, on how the disk is unlocked); Q-P6, Q-P10 (license gate built in slice 1 as S1-G: D14, D16); Q-P11 (10-minute segments). Slice-1 decisions changed by this delta: D6's audit shape, D9's assistant lines and the `camera:read` read scope, D14 and S1-G. The rest of this delta is slice 2. **Re-check:** Code Review on D9 (assistant) and D14; QA [Security] on D12's disk encryption and D14 when S1-G is reviewed.
- **Delta 2026-11-25 (re-checks of the answers' delta):** Code Review M1 (= security I3: SPDX ids, D14) and M3 (`assistant_scope.rs` ownership, D16); QA [Security] L1 (the API enforces the 24 h hold), L2 (mount propagation, unlock and passphrase check), L3 (swap, `motion` hardening), I4 (gate hardening), I5 (Q-P13 notes); the DBA approved D8.3 with conditions DB-5..DB-8 (D8.3). Each is marked where it lands. S1-M, S1-U and S1-G briefs already carry them.
- **Delta (later 2026-11-25, Q-P13 answered (b), automatic unlock):** D12's unlock design (the passphrase file on the EasyPanel host, the `/internal/media/recordings-key` route with its single-use boot window and an alert on every fetch, the media VPS's unlock unit, residual risk), D9's two slice-2 variables. Slice 2 only. **Re-check:** QA [Security] on D12's unlock.
- **Delta (QA [Security] re-check of the automatic unlock, changes requested):** H1 (the window opened by a boot report with `boot_id` and a gap, state in Postgres, two-machines refusal, alert on open, Tailscale state, residual risk rewritten), M1 (the key file's owner and mode), L1 (re-arm), L2 (`text/plain`, curl config, same keyslot), L3 (boot report first, alert rules), I2 (passphrase strength, host snapshots). D12 only; Q-P13 goes back to the user for re-confirmation.
- **Delta 2026-11-26 (S1-A reviews, Code Review L1 and S2, QA [Security] I1 on `agent/c85a` dd842a2e):** D4's internal listener has **no client-IP layer**, and its `RequestHandled` records carry no IP (`ip: null`): the only address it could record is the sidecar's fixed address on `media-link`, never a viewer's or a camera's, so the field would be the same constant on every record and carry no information; leaving it out keeps the records free of addresses that look like personal data (LGPD minimization) and matches the implementation (`app/docs/middleware.md`, `apply_internal`). Code Review L2: a catch-panic layer inside the audit layer, so a panic still writes its `RequestHandled` (status 500). D15: the `media-link` network and `api`'s fixed address are in place before any `MEDIA_*` variable is set. D4 and D15 only; no contract change.
- **Delta 2026-11-26 (S1-I questions, `agent/c85i` 9b66a69f):** media VPS logs go to the host's journald (Docker's `journald` driver), whose daily rotation and vacuum make "under 90 days" a time rule, not a size guess (D2, D15 item 9); SSH stays plain OpenSSH, key-only and rate-limited by `ufw`, and the tailnet policy gets no `ssh` section (D2); 8189/udp is published on IPv4 only, like 1935 (D2); the media network `172.30.10.0/24` as `hlsTrustedProxies`/`webrtcTrustedProxies`, SRT and MoQ off, `NET_BIND_SERVICE` on Caddy, `TS_AUTH_ONCE=true` and the container name `scvc-tailscale` are accepted (D2, D15); the `in/` path regex is D3's exact one, never a wider suffix (D3, D7). The `$MEDIA_REMUX_SECRET` expansion and CR-18 stay go-live checks (D15 items 4 and 6). Deploy only; no contract change.
- **Delta 2026-11-26 (S1-I reviews of `agent/c85i` f7f087bc: QA [Security] M-1, L-3, L-4, I-1, I-2, I-3; Code Review Medium):** a per-source limit on the requests that open a media session on 443, enforced by Caddy with a pinned `rate_limit` module in a Caddy image built on the media VPS, and 80/443 published on IPv4 only with no AAAA record (D2, D4, D15); the API's audit is unchanged (Q4 and A10 stand: every call of the internal route is still a `RequestHandled`); `net.ipv4.ip_nonlocal_bind=1` so publishing 9997 on the Tailscale address never depends on boot order, with a reboot check (D2, D15 item 12); 9996/9997 dropped in `DOCKER-USER` unless they arrive on `tailscale0`, from a versioned unit that also holds the 1935 limit (D2); `rtspAddress` on loopback, `read_only` root filesystems, `pids_limit`/`mem_limit` tightened after the remux measurement, `apiAllowOrigins: []`, Caddy `admin off` (D2, D15); FFmpeg's error lines carrying `MEDIA_REMUX_SECRET` are an accepted leak surface (D3); `MEDIA_API_AUTH_HOST` is the sidecar's Tailscale IPv4 literal (D4). Deploy only; no contract change, no backend change.
- **Gates before code:** the PO's module doc (S0); the DBA review of D8.3 is done (approved with conditions).
- **Nothing runs against production** (VPS, DNS, Tailscale, EasyPanel, migrations) before the user's "pode aplicar" (spec AC-22).

**Spec:** `docs/product/features/live-cameras.md`, backlog **#85** (ported by the PO in its own worktree from `55d3531b:docs/product/features/live-cameras.md`, where it was #55). AC-n and A1..A14, B1..B15 cite that spec; if the PO renumbers, the PO's numbers win.
**User decisions applied:** A1..A14 and B1..B15 (2026-11-23), Q1..Q9 and Q-S1 (2026-11-24), the publish-secret mitigations, G1..G3 (license gate), Q-P1..Q-P12 and the Q1 confirmation (2026-11-25). Recorded in this lineage's `docs/delivery/decisions.md` (ported from `55d3531b:docs/delivery/decisions.md`).
**Base:** `build/first-round` @ ed520ad6 (production lineage).
**Contract fragment:** `docs/adr/0033-live-cameras-media.openapi.yaml` (public routes and the internal auth route).

## Context

- Cameras at the farm and the grain merchant sit behind Starlink CGNAT: they push RTMP out to a server, and nothing pulls from them. The first camera is an Intelbras VIPW 1230 B (RTMP push, H.264/H.265, main and extra stream, microphone); the model is never hard-coded.
- A7: video runs on a **separate media VPS** (Docker Compose with its own Caddy). The API stays on EasyPanel. The two talk only over **Tailscale**. The browser gets video **directly from the media VPS** with a short-lived viewer token from the API, and the media server asks the API to authorize **every** publish, read and playback.
- A10: no API route is exempt from the request audit; HLS segments never reach the API, so they need no record.
- What this lineage already has, and this ADR builds on:
  - EasyPanel runs one Compose service (`deploy/docker-compose.yml`): `postgres`, `api` (8080), `mcp` (8081), `web` (3000), `rustfs` (S3), the backups, and `backup-gate` (a dump on every Deploy before the `api` starts). No port is published on the host; Traefik reaches the services by domain.
  - The middleware stack, `RequestHandled` (GET written before the response, other methods after it), the `Actor`/`Caller` extractors, the session cookie with the `Origin` CSRF check, `X-Company-Id`, integration keys, and the assistant's class gate (`backend/assistant-operations.txt`).
  - The jobs runner (`app/docs/jobs.md`: advisory lock per job name, a dedicated connection per run), the outbox and inbox, the kernel's `FileStorage` (RustFS/S3), and the `CompanyDataSource` port of `data_export`.
  - The events `CompanyRemoved`, `CompanyPurged` and `UserPurged`.
  - No license gate in `.github/` (only `scale-app.yml`), and `backend/deny.toml` without MPL or LGPL in its allow list (S1-G changes both, D14).
  - No Docker on the dev server (`docs/ops/server-setup.md`).

## D1. Media server: MediaMTX

- **MediaMTX v1.21.4** (MIT), image `bluenviron/mediamtx:1.21.4-ffmpeg` (MediaMTX plus Alpine's FFmpeg, for the audio-dropping remux of D7), pinned by digest when S1-I writes the Compose file. Not xiu.

| | MediaMTX v1.21.4 | xiu v0.14.0 |
|---|---|---|
| Maturity | ~20.7k stars, monthly releases | ~2.3k stars, one maintainer, a two-year gap between releases |
| RTMP in, WebRTC (WHEP) out, no transcoding | yes | not documented |
| LL-HLS | yes | HLS (TS) only |
| Recording and playback by time | fMP4 segments, `/list` and `/get` (AC-49) | HLS files only |
| External authorization per action | HTTP auth on `publish`, `read`, `playback`, `api`, with `expireAt` | static keys |
| Control API (paths, kick, delete recordings) | `/v3/...` | limited |

- The deciding points the user named (WebRTC maturity, built-in recording and playback) and the per-request external authorization A7/A10 need all favor MediaMTX.
- **Why 1.21.4 over 1.21.3:** 1.21.4 stops writing HTTP-auth request bodies (passwords, tokens) to the debug log (#6379) and redacts more secrets in Control API answers (#6482–6484).
- An upgrade is a task of its own: read that version's notes and `mediamtx.yml`, check the licenses of the image (MediaMTX, FFmpeg build), rerun the deploy checklist.
- **FFmpeg's license (Q9, decided):** the `-ffmpeg` image is accepted **if its FFmpeg build has no `--enable-nonfree`**. FFmpeg runs as a separate program on our own server; it is not linked into our code and not distributed to anyone. The check (`docker run --rm --entrypoint ffmpeg <image@digest> -hide_banner -buildconf`, no line `--enable-nonfree`) has not run yet (no Docker here): it is step 1 of S1-I and item 10 of the deploy checklist (D15); its output is recorded in `backend/crates/monitoring/docs/media-server.md` with the image digest (written by S1-I, D16; code review CR-17), and each upgrade repeats it and reviews the CVEs of Alpine's FFmpeg package in that image (security review I1). If it fails, the fallback is our own image with an LGPL-only FFmpeg (a copy needs no encoder). **This decision is revisited if the system is ever installed on a customer's server**: then the image is distributed, and the GPL's terms apply.

### MediaMTX option names

| The request says | v1.21.4 has |
|---|---|
| `runOnReady`/`runOnNotReady` | `runOnAvailable`/`runOnUnavailable` (and `runOnOnline`/`runOnOffline`); not used, D6 polls |
| "auth webhook" | `authMethod: http`, `authHTTPAddress`, `authHTTPExclude`; payload `user`, `password`, `token`, `ip`, `action`, `path`, `protocol`, `id`, `query`, `userAgent`; any 2xx allows; the body `{"expireAt": RFC3339}` ends the session then |
| per-path retention | `recordDeleteAfter`; per-path config through the Control API isn't persisted, hence the API's cleanup job (D12) |
| "Control API path list" | `GET /v3/paths/list`, `GET /v3/rtmp/conns/list`, `POST /v3/rtmp/conns/kick/{id}` |

## D2. Topology

```
 Site (Starlink CGNAT)        Media VPS (Docker Compose, deploy/media/)            EasyPanel host (deploy/docker-compose.yml)
 ┌────────┐ RTMP :1935  ┌───────────────────────────────────────────┐ Tailscale ┌───────────────────────────────────────────┐
 │ Camera ├────────────►│ mediamtx ── HTTP auth ────────────────────┼──────────►│ tailscale (profile media, net media-link)  │
 └────────┘             │   rtsp :8554, webrtc :8889, hls :8888      │           │   serve tcp 8082 → 172.31.255.2:8082      │
                        │   (Docker network only)                    │◄──────────┤   http proxy :1055 → tailnet (api only)   │
 Browser ─HTTPS :443───►│ caddy → mediamtx                           │ Control   │ api :8080 (Traefik, api.<domínio>)        │
         ─UDP :8189────►│ mediamtx (WebRTC ICE)                      │ API       │ api 172.31.255.2:8082 (media-link only)   │
         ─HTTPS api.<domínio> (viewer token) ──────────────────────────────────►│ mcp :8081, web :3000, rustfs, backups     │
                        │ 9997 api, 9996 playback: Tailscale IP only │           └───────────────────────────────────────────┘
                        │ (later) detector: reads rtsp internally    │
                        └───────────────────────────────────────────┘
```

The sidecar serves to the API's fixed address on `media-link`, never to `api:8082` (security I-N1, code review CR-13).

- **Media VPS** (A7: Cloud VPS 4, 4 vCPU, 8 GB, 100 GB SSD, Ubuntu 24.04, São Paulo if available): Tailscale on the host (`tag:media`); Docker Compose with `mediamtx` and `caddy`, and a commented slot for a future `detector` (D13).
  - Host firewall (`ufw`) allows only SSH, 80, 443, 1935/tcp and 8189/udp.
  - **80 and 443 are published on IPv4 only too** (`0.0.0.0:80:80`, `0.0.0.0:443:443`; delta 2026-11-26, S1-I reviews), and `media.<domínio>` has an A record only, never an AAAA. Docker's IPv6 published ports go through `docker-proxy`, so Caddy would see every IPv6 client as the bridge's gateway: one shared key for the 443 limit below (one client throttling every IPv6 viewer) and a meaningless `ip` in MediaMTX's auth payload.
  - **Per-source limit on the session-opening requests on 443** (security review M-1; delta 2026-11-26): every WHEP `POST` and every new HLS session makes MediaMTX call `/internal/media/auth`, and every call is a permanent `RequestHandled` (D4), so an unauthenticated flood with random camera ids would grow the audit table without a per-source bound. Caddy limits, per client address (`{remote_host}`; Caddy is the first hop, nothing in front of it), the requests that open a session: `POST /cam/<uuid>/whep` and `GET /cam/<uuid>/index.m3u8`, **120 per minute per address** (sliding window), answering 429 with `Retry-After` beyond that and forwarding nothing to MediaMTX. 120 covers a farm's office behind one address opening a 16-camera grid for 3 users and all of them falling back to HLS at once (16 × 3 × 2 = 96); other requests (WHEP session `PATCH`/`DELETE`, HLS media playlists, parts and segments) are not counted, since they make no auth call (verified by D15 item 6: if MediaMTX calls the auth route on any of them, the limit's scope and size go back to the Architect before go-live). The value and the count it was sized for are recorded in `docs/deploy/media.md`, next to 1935's, and revisited with them. **The limit is Caddy's `rate_limit` handler** (`github.com/mholt/caddy-ratelimit`), so Caddy is a local image built on the media VPS from `deploy/media/caddy/Dockerfile`: builder `caddy:2.11.9-builder` and base `caddy:2.11.9`, both by digest; `xcaddy build v2.11.9 --with github.com/mholt/caddy-ratelimit@<version>`, the module pinned to an exact version (a tag, or the pseudo-version of a commit at least two weeks old), whose checksum the Go toolchain checks against `sum.golang.org` (`GOSUMDB` and `GOFLAGS` left at their defaults); the final stage copies the binary over the base image's and re-applies `setcap cap_net_bind_service=+ep /usr/bin/caddy` (a copy drops the file capability). Rejected: a `DOCKER-USER` hashlimit on new 443 connections (one HTTP/2 or keep-alive connection carries any number of requests, so it bounds nothing that matters); not keeping a record for denials without a credential (a backend change against Q4 and A10, and beaten by sending any garbage token). **Residual, accepted with the rest of D4's volume:** a flood spread over many addresses is bounded per address only, as on the public API; the internal route's call-rate alert (D4) tells the operator.
  - **SSH (delta 2026-11-26, S1-I):** plain OpenSSH on the public address, `ufw limit OpenSSH` (not `allow`), `PasswordAuthentication no`, `KbdInteractiveAuthentication no`, `PermitRootLogin no`; the administrator logs in with a key and uses `sudo`. **Not Tailscale SSH:** it needs an `ssh` section and an `acls` rule from the administrator's device to `tag:media:22`, a rule reaching `tag:media` that M2's invariant forbids, and it would make getting into the VPS to repair Tailscale depend on Tailscale. The provider's web console is the fallback when SSH is lost.
  - **1935 is published on IPv4 only** (`0.0.0.0:1935:1935`; code review CR-11): Docker's IPv6 published ports bypass both `ufw` and the IPv4 `DOCKER-USER` limit below unless Docker's `ip6tables` is enabled and the same limit is set and checked there. IPv6 on 1935 is opened only that way, as a change of its own.
  - **Per-source limit on 1935/tcp** (security review M4): in the `DOCKER-USER` chain (Docker bypasses `ufw`'s own rules for published ports), nftables/iptables limit each source's concurrent connections to 1935 (`ct count over C`, connlimit) and its new connections (`limit rate over R/minute burst R`, hashlimit per source). **Sized per site, not per camera** (security re-review N2): every camera of a site leaves through the same Starlink CGNAT address, so `C = 2 × cameras of the largest site` and `R = 6 × cameras of the largest site` a minute (security I-N2: a fixed value, not a floor; any other value is recorded with its reason in `docs/deploy/media.md`), so that every camera reconnecting at once after a drop or a Deploy still gets in. IPv4 only, since 1935 isn't published on IPv6 (above); if IPv6 is ever enabled on 1935, its sources are counted per /64 (`--connlimit-mask 64`, `--hashlimit-srcmask 64`, or the nftables equivalent), the block one site gets (code review CR-11). The current values and the camera count they were sized for are recorded in `docs/deploy/media.md`, and revisited whenever a camera is added. Checked in the deploy checklist.
  - **8189/udp is published on IPv4 only too** (`0.0.0.0:8189:8189/udp`; delta 2026-11-26, S1-I): ICE advertises only the IPv4 in `webrtcAdditionalHosts`, so an IPv6 listener serves no browser and would be one more port outside `ufw`.
  - Docker publishes only those. `9996`/`9997` are published bound to the host's Tailscale address (`100.x.y.z:9997:9997`), never `0.0.0.0`: Docker bypasses `ufw` for published ports, so the binding is the control.
    - **Boot order (code review Medium, security review I-3; delta 2026-11-26):** the host sets `net.ipv4.ip_nonlocal_bind=1` (`deploy/media/host/sysctl.d/60-scvc-nonlocal-bind.conf`), so Docker can publish on `100.x.y.z` even when it starts before `tailscaled` has the address; without it the bind fails, `mediamtx` doesn't start and Docker doesn't retry. Rejected: ordering `docker.service` after `tailscaled` with a wait for the address (a Tailscale outage at boot would then keep the whole stack down, or need a timeout that brings the failure back). The setting is IPv4 only and host-wide; on this single-purpose VPS (no other service binds anything) it only lets a typo in `MEDIA_TAILSCALE_IP` bind silently, which D15 item 3 (the API reaches 9997) catches.
    - **Interface rule (security review L-3; delta 2026-11-26):** the DNAT Docker writes for 9996/9997 matches the destination address only, so `DOCKER-USER` also drops them unless they arrive on Tailscale's interface: `iptables -I DOCKER-USER -p tcp -m conntrack --ctorigdstport 9996:9997 ! -i tailscale0 -j DROP`. That rule is the control; `rp_filter` stays at Ubuntu's default and isn't part of the design (strict mode can drop Tailscale's own traffic).
    - **The `DOCKER-USER` unit:** this rule and 1935's (above) live in versioned files under `deploy/media/host/`: `scvc-docker-user.sh` (idempotent: flushes `DOCKER-USER`, adds the rules, ends with `-A DOCKER-USER -j RETURN`; `C` and `R` read from `/etc/scvc/docker-user.env`, root-only) and `scvc-docker-user.service` (`Type=oneshot`, `RemainAfterExit=yes`, `After=docker.service`, `PartOf=docker.service`, `WantedBy=docker.service`, so it runs again whenever Docker restarts), installed by `docs/deploy/media.md`. `iptables-persistent` isn't used.
  - The host's `/proc` is mounted with `hidepid=2`, and the VPS is single-purpose: no login user besides the administrator, no third-party agents (D3).
- **EasyPanel side (Q8, decided: a Tailscale sidecar next to the API).** In this lineage the API is a service of the EasyPanel Compose stack, so the sidecar is one more service of `deploy/docker-compose.yml`:
  - `tailscale` (image `tailscale/tailscale`, version and digest pinned by S1-I), under the Compose profile **`media`** (`COMPOSE_PROFILES=rustfs,media`), so nothing changes in production until the operator turns it on. Userspace networking (`TS_USERSPACE=true`, no `NET_ADMIN`, no `/dev/net/tun`), the usual hardening anchor, its state in a volume `tsstate`, hostname `scvc-api`, tag `tag:scvc-api`, auth key `TS_AUTHKEY` (one-off, pre-approved, tagged) only in EasyPanel's Environment.
  - It serves the API's internal listener to the tailnet (`TS_SERVE_CONFIG`: TCP 8082 → `172.31.255.2:8082`, the API's fixed address on `media-link`) and offers the API an outbound HTTP proxy to the tailnet (`TS_OUTBOUND_HTTP_PROXY_LISTEN=0.0.0.0:1055`), used by the API's media gateway (`MEDIA_PROXY_URL=http://tailscale:1055`).
  - **A network of its own, `media-link`**, with only `api` and `tailscale`. `api` keeps `default` too. So `web`, `mcp`, `rustfs` and the backups can't use the proxy to reach the media server's Control API, which has no authentication of its own (D4: `api` is excluded from HTTP auth) and can rewrite MediaMTX's config. Checked in the deploy checklist.
  - The **internal listener** binds only to the API's address on `media-link` (security re-review N1): `media-link` has a fixed IPAM subnet (`172.31.255.0/29`, chosen not to overlap EasyPanel's networks; S1-I checks) with `ip_range: 172.31.255.4/30` for dynamic addresses, so Docker never hands `.2` to `tailscale` when it starts first (code review CR-2), `api` has the fixed `ipv4_address` `172.31.255.2` on it, and `MEDIA_INTERNAL_BIND_ADDRESS=172.31.255.2:8082`. Port 8081 is `mcp`'s in this lineage. So the listener isn't on `default` at all: `web`, `mcp`, `rustfs` and the backups have no route to it, and `api:8082` (the `default` address) refuses the connection. It gets **no domain** in EasyPanel, so Traefik never routes it. The shared secret (D4) stays as the second control.
  - No change to the EasyPanel host itself. If EasyPanel can't run the sidecar (or a second network), the fallback is Tailscale on the host plus a port bound to its Tailscale address: a host change, which goes back to the user first.
  - **The `backup-gate`:** `tailscale` doesn't depend on the `api` nor on the gate. During a Deploy, while the `api` is down (backup plus migrations), MediaMTX's auth calls fail: new viewers and camera reconnections are refused for that time (fail closed); live streams already authorized go on. The watcher resumes when the `api` is up (D6).
- **Tailscale ACL:** `tag:media` → `tag:scvc-api:8082` only; `tag:scvc-api` → `tag:media:9996,9997` only. **Invariant (security review M2):** the tailnet policy has no `*:*` rule nor any other rule reaching `tag:media` (Tailscale's default policy allows everything, so it is replaced, not extended); an untagged device of the tailnet (the administrator's laptop) never reaches 9996/9997. Any change to the policy goes back through this ADR. Checked in the deploy checklist.
- **The sidecar's serve config** is TCP 8082 only; Funnel is off (nothing of the sidecar is on the public internet).
- **Caddy** on the media VPS, `media.<domínio>` (DNS to the media VPS, not to the EasyPanel server): automatic TLS; routes `/cam/{id}/whep` and the WHEP session URLs to `mediamtx:8889`, `/cam/{id}/index.m3u8` and the HLS files to `mediamtx:8888`, and (slice 2) `/playback/get` to `mediamtx:9996`; everything else 404. Image pinned by digest (S1-I). Access logs pass through Caddy's `log` filter, which deletes the whole query string from `request>uri` (it carries `vt`, the viewer token, and MediaMTX's HLS session parameter); headers `Authorization` and `Cookie` are deleted too. It is not in front of the API, so `TRUSTED_PROXY_HOPS` is unaffected.
- **WebRTC:** `webrtcLocalUDPAddress: :8189`, `webrtcIPsFromInterfaces: false`, `webrtcAdditionalHosts: [<media public IP>]`, no TCP ICE, no TURN; a browser whose network blocks UDP falls back to HLS (AC-9). **Fallback timeout (code review CR-15):** the player switches to HLS when the WHEP request fails or ICE isn't `connected` 5 s after the WHEP answer; the frontend owns the constant, UX the message shown meanwhile. `webrtcTrustedProxies`/`hlsTrustedProxies`: Caddy's Docker subnet, so `ip` in the auth payload is the browser's. **Accepted as the whole media network** (`172.30.10.0/24`, fixed IPAM subnet in `deploy/media/docker-compose.yml`; delta 2026-11-26, S1-I): that network holds only `caddy` and `mediamtx` (D4), 8888/8889 aren't published, and no decision row reads a viewer's `ip`; it is re-checked with the rest of D4 before any other service joins. **Off:** SRT, MoQ, RTSP over UDP, the playback server (slice 1), metrics, pprof; only RTMP in, RTSP on loopback for the remux, WebRTC and HLS out. **`rtspAddress: 127.0.0.1:8554`** (security review L-4; delta 2026-11-26): the RTSP listener is bound to the container's loopback, so nothing on the media network can even connect to it; rows 6 and 12's loopback check stays. A future `detector` that reads RTSP from the media network (D13) changes this with the rest of D13's preconditions.
- **Control API and Caddy admin (security review L-4; delta 2026-11-26):** `apiAllowOrigins: []` (no browser ever calls the Control API; if 1.21.4 refuses an empty list, the option is left at its default and the reason recorded in `media-server.md`, the network controls of D4 being the control); Caddy's global `admin off` (no admin endpoint inside the container; a Caddyfile change is applied with `docker compose up -d --force-recreate caddy`, never `caddy reload`).
- **HLS:** `hlsVariant: lowLatency`; `hlsAllowOrigins`/`webrtcAllowOrigins`: `WEB_PUBLIC_URL` only; `hlsCDNSecret: ""` pinned (a set CDN secret lets sessions skip the HTTP auth; security review L4).
- **Media VPS logs** (security review L5; delta 2026-11-26, S1-I): the oldest line is under 90 days old (the stream events' retention). Docker's `local` driver rotates by size only, so it can't promise an age; instead every service uses Docker's **`journald` driver** (`tag: "{{.Name}}"`; `docker compose logs` still works), and the host's journald is the one retention for containers and host alike, in versioned files under `deploy/media/host/` installed by `docs/deploy/media.md`:
  - `journald.conf.d/scvc-retention.conf`: `Storage=persistent`, `MaxRetentionSec=88d`, `MaxFileSec=1day`, `SystemMaxUse=5G` (the disk bound; it may delete earlier, never later);
  - `scvc-journal-vacuum.service` + `.timer` (daily, `Persistent=true`): `journalctl --rotate --vacuum-time=88d`. Each archived file spans at most a day, and vacuum deletes a file once its newest line is 88 days old, so the oldest line left is under 90 days, whether or not anything was written that day.
  - They stay on the VPS, are never shipped, and are treated as secret (D3): read only by root and the administrator (`adm`/`systemd-journal`).
- **Paths:** a camera publishes to its ingest path `in/<camera_id>` (query form) or `in/<camera_id>/<secret>` (path form); only MediaMTX's own remux reads it (D7). The browser reads, and slice 2 records, `cam/<camera_id>`: video only, no secret. `overridePublisher: false` on both, so a second publisher with a leaked key can't take over a live stream; a camera reconnecting after a drop waits at most `readTimeout` (10 s).
- **AC-6 (Q1, decided; confirmed 2026-11-25; Q-P8):** no browser-visible response, URL or log outside the media server carries a publish credential or a path that carries one. The one exception is the register and rotate response, shown once (AC-1, AC-3). No internal path of the media server reaches the browser. The media server's own logs may hold the path form's secret (D3, accepted).

## D3. Publish credential (A9)

- Generated on `register` and `rotate_key`: 32 bytes from `OsRng`, base64url without padding (43 characters), stored as SHA-256 hex (`publish_secret_hash`), compared in constant time, as `auth`'s integration keys. Never logged, never in an event, an audit record or a request record.
- **Both URL forms work from slice 1;** the response of `register`/`rotate_key` returns both, once:
  1. **Query (the default, decided):** `rtmp://media.<domínio>:1935/in/<camera_id>?user=scvc&pass=<secret>`. MediaMTX passes `password` to the auth route. Used whenever the camera accepts it: its secret never goes into `$MTX_PATH`, the remux's command line or MediaMTX's path log lines. It is not only in the auth route, though: the Control API's `GET /v3/rtmp/conns/list` returns each connection's raw `query`, `pass=<secret>` included, and the watcher polls it every 5 s (security review L1). The gateway's serde type for that answer has **no `query` field** (it is never deserialized), raw bodies are never logged, not even on a parse error (the error is logged with the operation and status only), and a unit test feeds an answer whose `query` holds `pass=` and asserts it appears in no `LivePath`, error or log line.
  2. **Path (fallback):** `rtmp://media.<domínio>:1935/in/<camera_id>/<secret>`, shown as "se a câmera não aceitar o endereço acima".
- One MediaMTX path entry `~^in/([0-9a-f-]{36})(/[A-Za-z0-9_-]{43})?$` takes both. The optional suffix is exactly the secret's format, so nothing else reaches the remux's arguments through `$MTX_PATH`. The UUID part may be written in the canonical 8-4-4-4-12 form; the suffix may never be widened (no `[^/]+`; delta 2026-11-26, S1-I): it is what keeps `$MTX_PATH` inert if the remux ever runs through `sh -c` (D7).
- **Loopback invariant.** The `remuxer` principal (D4) is recognized by RTSP from loopback plus its own secret (`MEDIA_REMUX_SECRET`). Loopback means something only while no other process shares the `mediamtx` container's network namespace: `mediamtx` runs on the Compose bridge network; `network_mode: host` on it and `network_mode: service:mediamtx` on any other service (a future `detector` included) are forbidden; `8554` is never published. The remux secret is defense in depth.
- **Leak surfaces, accepted (decided):** of both forms, Control API answers to the API (above); of the path form: MediaMTX's log lines (`logLevel: info` logs the path; FFmpeg's error lines print its input URL), the remux's command line (`$MTX_PATH`, and `MEDIA_REMUX_SECRET`, visible in the host's process list), and Control API answers to the API. **Also the remux secret** (security review I-1; delta 2026-11-26, accepted): on an input or output failure FFmpeg's error lines print its URL, `rtsp://remux:<MEDIA_REMUX_SECRET>@127.0.0.1:...`, into the journal; the secret alone is useless off the box (rows 6 and 12 also need a loopback `ip`, and 8554 listens on loopback only), and if the journal ever leaves the VPS, `MEDIA_REMUX_SECRET` is rotated (both `.env`s, then both stacks). Mitigations, all kept: `hidepid=2` on the host's `/proc`; the single-purpose VPS; media VPS logs treated as secret (local, rotated, never shipped); the API's watcher discards `in/` path names after use and never logs them; the query form by default.
- The A9 field test picks which form the user pastes; it is a check before go-live, not a blocker (D15). If the camera splits the URL into "server" and "stream key", the screen text says where each part goes (UX).
- **Rotation (AC-3):** the old secret stops working at once for new connections (the hash changes in one write). After the commit, the usecase asks the gateway to kick the camera's **RTMP connection on `in/<id>` or `in/<id>/…`** (`GET /v3/rtmp/conns/list`, the one whose `path` is the camera's, then `POST /v3/rtmp/conns/kick/{id}`), best effort. Never the remux on `cam/<id>`: kicking it wouldn't cut the camera. When the camera's connection closes, the remux stops and `cam/<id>` goes offline. If the gateway call fails, the watcher kicks within 5 s any RTMP connection on `in/…` whose `created` (the media VPS's clock) is earlier than the camera's `secret_rotated_at` (the API's clock) **+ 30 s**, or whose camera is removed. The margin covers the clock skew between the two servers, both kept in sync by NTP (D15 item 1); a camera that reconnects with the new key within those 30 s is kicked once more and reconnects (code review CR-10). The `onlineTime` of `cam/<id>` is never used for this (it resets on every remux restart).
- **Rejected attempts:** a publish with a wrong credential for an identifiable camera records `publish_rejected` with the reason and the remote IP, at most one per camera per reason per minute, derived from **the camera's latest `publish_rejected` with the same reason** (not from its latest event, which a state event or a rejection of another reason would hide). The check and the insert are serialized per camera: they run in one transaction that first takes the camera's stream-event lock, as does every stream-event write of the watcher, so two concurrent auth calls write one event (code review CR-1).
  - **The lock key** (code review re-check N-1): the two-int4 form `pg_advisory_xact_lock(class, objid)`, with `class` a constant of the module, `MONITORING_STREAM_EVENT_LOCK_CLASS = 0x4D4F_0001`, and `objid = hashtext(camera_id::text)`. Postgres keeps two-int4 keys apart from single-bigint ones, so it never meets the jobs runner's per-job-name keys (`app/docs/jobs.md`) nor the other modules' `hashtextextended(...)` keys. Two cameras whose ids hash alike only wait for each other; nothing breaks.
  - The lock is held only for the reads and inserts of the stream events: **no gateway HTTP call ever runs inside that transaction**. MediaMTX already delays failed authentications.

## D4. The internal auth route and the decision table

MediaMTX: `authMethod: http`, `authHTTPAddress: http://mediamtx:<MEDIA_AUTH_SECRET>@<sidecar's Tailscale IPv4>:8082/internal/media/auth` (**the IP literal is the default** (security review I-2, code review; delta 2026-11-26): Docker's embedded DNS forwards to the host's upstream resolvers, which with systemd-resolved don't include Tailscale's split DNS, so a MagicDNS name may not resolve inside `mediamtx`; the address is stable while the sidecar's `tsstate` volume lives, and a new node (lost volume) means updating `MEDIA_API_AUTH_HOST` in the media `.env`. The fully qualified MagicDNS name with its trailing dot stays allowed only where D15 item 3 shows it resolving; never a short name, which Docker's DNS may forward to the host's resolvers and search domains over plain HTTP; security review M3) (Go's client sends the user info as HTTP Basic; verified on the media VPS before go-live, D15), `authHTTPExclude: [{action: api}]`.

- **Why `api` is excluded:** the watcher calls the Control API every 5 s; through HTTP auth each poll would call back and write two request records every 5 s (~35k a day) for nothing. The Control API is protected by the network instead: bound to the media VPS's Tailscale address, reached only by `tag:scvc-api` (ACL), and on the EasyPanel side only by `api` through `media-link` (D2). `metrics` and `pprof` are disabled.
- **What the exclusion risks (security review M2).** MediaMTX 1.21.4's Control API can patch the config (`/v3/config/...`), and a patched `runOnAvailable`/`runOnRead` runs a command inside the `mediamtx` container. So whoever reaches 9997 can run code there. The controls are all network ones, and each is an invariant checked in the deploy checklist: the tailnet policy (D2), `media-link` holding only `api` and `tailscale` (D2), and, inside the media VPS, no service but `caddy` on `mediamtx`'s Docker network, with Caddy never routing to 9996/9997. **Before any other service** (a `detector`, a `motion` service, D12, D13) joins that network, one of these is done first: `apiAddress` is bound to a Docker network shared with nothing but the host's published port, or the exclusion is dropped and `api` calls go through HTTP auth as the `api_service` principal (at the cost of the request records above).
- **The exclusion is accepted by the user (Q-P7, decided 2026-11-25)**, with the deploy checklist's network checks (D15 item 3). The PO rewords AC-4 so.
- **The internal listener** (`app`, `MEDIA_INTERNAL_BIND_ADDRESS`): its own Axum router, not the public stack. Layers, outermost first:
  1. request id;
  2. audit: every call is a `RequestHandled` (A10), actor `Anonymous`, no company, **no IP** (delta 2026-11-26: there is no client-IP layer on this stack; the only address would be the sidecar's on `media-link`, never a viewer's or a camera's) (**Q4, decided**: no change to `audit`; the route template `/internal/media/auth` tells these records apart). As for every non-GET route, it is written after the response;
  3. catch panic: a panic in any layer or handler inside it answers 500 with no body detail, so it is still recorded as a `RequestHandled` with status 500 (delta 2026-11-26, code review L2);
  4. timeout 5 s, body limit 16 KiB;
  5. service auth: HTTP Basic, user `mediamtx`, password compared in constant time with `MEDIA_AUTH_SECRET`; anything else 401 with no body;
  6. the routes.
- No CORS, no cookie, no CSRF, no `Caller`/`Actor` from sessions, no class gate, no company-kind check. The public router never mounts `/internal/*` (404), and `/internal/*` isn't in `openapi.json` nor in `assistant-operations.txt`.
- The handler and its request type never log or `Debug` `password`, `token`, `query` or `path` (in the path form, `path` holds the secret).
- **Volume (security review M4):** one request record per WHEP or HLS session, per publish attempt, and per remux start, and request records are kept for good. A flood of wrong publishes on the public 1935 makes one record per attempt. MediaMTX's delay on a failed authentication slows each connection, but it is per connection, not a rate limit: it does **not** bound the volume, and neither does the `publish_rejected` throttle (it bounds stream events only). The public per-IP rate limit doesn't apply here (every call comes from the sidecar). The bounds are: the per-source connection limit on 1935 (D2), the per-source limit on the session-opening requests on 443 (D2; delta 2026-11-26, security review M-1), and an operator alert: `app` counts the internal route's calls per minute in memory, and above `MEDIA_AUTH_ALERT_PER_MINUTE` (default 600) logs a `warn` and pings `MEDIA_ALERT_URL` with `/fail` (the monitor pattern of `BACKUP_HEARTBEAT_URL`), at most once an hour.
- **Answers:** 200 `{"expireAt": ...}` (read), 200 `{}` (publish); 401 empty when the request carried no credential at all (RTSP clients send credentials only after a 401); 403 empty for every other denial. Deny by default. How MediaMTX 1.21.4 treats 401 and 403 per protocol, and that it asks once per WHEP or HLS session, are verified before go-live (D15 item 6; code review CR-18).

**Principals**

| Principal | Presents | From |
|---|---|---|
| `camera` | `password` (query form) or the secret in the path | slice 1 |
| `remuxer` | `user: remux`, `password: MEDIA_REMUX_SECRET`, `protocol: rtsp`, `ip` loopback | slice 1 |
| `viewer` | viewer token in `token` (`Authorization: Bearer` from the WHEP client and hls.js) or `vt` in `query` (Safari's native HLS, slice-2 playback URLs) | slice 1 (`read`), slice 2 (`playback`) |
| `api_service` | `user: scvc-api`, `password: MEDIA_API_SECRET`, `ip` in `MEDIA_API_NETWORKS` | slice 2 (playback `/list`) |
| `internal_service` | `user: detector`, `password: MEDIA_INTERNAL_READER_TOKEN`, `ip` in `MEDIA_INTERNAL_NETWORKS` | slice 1, **disabled** (`MEDIA_INTERNAL_READER_ENABLED=false`) |

**Decision table** (rows checked in order; "camera ok" = exists and isn't removed; "codec cooldown" = the camera's latest `publish_rejected` `codec_not_supported` is less than 60 s old, whatever events came after it; code review CR-1)

| # | action | protocol | path | conditions | Result | Stream event |
|---|---|---|---|---|---|---|
| 1 | publish | rtmp | `in/<id>` | camera ok, `password` matches its hash, no codec cooldown | allow | none (the watcher writes `publish_started`) |
| 2 | publish | rtmp | `in/<id>/<secret>` | camera ok, the whole 43-character suffix matches its hash in constant time (no prefix or partial match), no codec cooldown | allow | none |
| 3 | publish | rtmp | `in/<id>` or `in/<id>/…` | camera exists (even removed), credential missing or wrong | 403 (401 with no credential) | `publish_rejected` `invalid_credential` (≤ 1/min per reason, D3) |
| 4 | publish | rtmp | as 1–2 | the credential matches a removed camera | 403 | `publish_rejected` `camera_removed` (≤ 1/min per reason, D3) |
| 5 | publish | rtmp | as 1–2 | codec cooldown | 403 | none |
| 6 | publish | rtsp | `cam/<id>` | `remuxer`: user and password match, `ip` is `127.0.0.1` or `::1`, camera ok | allow (401 with no credential) | none |
| 7 | publish | anything else, any other path (`cam/<id>` over RTMP included), or unknown camera | | | 403 | none |
| 8 | read | webrtc, hls | `cam/<id>` | `viewer`: token valid (signature, `exp`, `act = read`, `cam = <id>`), camera ok, camera's company = token's company | allow, `expireAt` = now + 15 min | none |
| 9 | read | webrtc, hls | `cam/<id>` | token missing, expired, forged, other camera, other action, other company, camera removed | 403 | none |
| 10 | read | rtsp, rtmp | `cam/<id>` | `internal_service` enabled, password matches, `ip` in `MEDIA_INTERNAL_NETWORKS` | allow | none |
| 11 | read | rtsp, rtmp | `cam/<id>` | `internal_service` disabled, wrong token, `ip` outside, or any other principal | 403 (401 with no credential) | none |
| 12 | read | rtsp | `in/<id>` or `in/<id>/…` | `remuxer`: user and password match, loopback, camera ok | allow (401 with no credential) | none |
| 12a | read | any | `in/…` | anyone else | 403 | none |
| 13 | playback | | `cam/<id>` | slice 1: the playback server is disabled | 403 | none |
| 14 | playback | | `cam/<id>` | slice 2: `viewer` with `act = playback` as row 8, or `api_service` | allow (`expireAt` = token `exp` + 1 h for `/get`) | none |
| 15 | api | | | excluded in MediaMTX; if it ever arrives | 403 | none |
| 16 | metrics, pprof, anything else | | | | 403 | none |

Tests first (A12): every row is a unit test of the decision usecase with fakes (row 2: a suffix that is a prefix of, or longer than, the secret is refused; rows 6 and 12: the `remuxer` without its secret, or from a non-loopback IP, is refused), plus `internal_service` disabled, enabled from the internal network, and enabled from outside with the right token.

## D5. Viewer token and the live session

- `POST /cameras/{id}/viewer-tokens` (`camera:watch`, a user: an integration key gets 403 `forbidden`; the assistant can't reach it, D9) returns a token, the WHEP and HLS URLs and the camera's status. A token is issued for an offline camera too; the player shows the offline message from `status` (AC-8).
- **Format:** `v1.<base64url(payload JSON)>.<base64url(HMAC-SHA256(MEDIA_VIEWER_TOKEN_SECRET, "v1." + payload part))>`; payload `{ "cam", "co", "sub", "act": "read", "iat", "exp" }`, `exp = iat + 60 s`. Checked in constant time, with at most 5 s of clock skew. Not single-use: MediaMTX asks once per WHEP or HLS session, and 60 s over HTTPS is accepted. A `jti` with a single-use store was considered (security review I3) and left as an optional hardening: a token is useless outside its camera, company and minute, and a replay inside that minute still needs `camera:watch` to have been granted.
- **Live session (Q2, decided):** the session the token opens ends at `expireAt` = check time + 15 min. MediaMTX reads `expireAt` as Go's RFC 3339 and a value it can't parse means **no expiry**, so the API writes it with `to_rfc3339_opts(SecondsFormat::Secs, true)` (`2026-11-24T10:15:00Z`), under a test (security review L3). The player asks a new token and reconnects before then (the response says `session_seconds: 900`). A removed member or a revoked permission stops watching within 15 minutes.
- **The view start is recorded before the answer (Q3, decided).** The request record of `POST /cameras/{id}/viewer-tokens` (user, camera id in the route parameters, time, IP; B5) is the view start (AC-11). In this lineage the audit layer writes non-GET records after the response, with a failure only logged; for this one route `app`'s audit layer writes it **before** the response, as for GET: if the write fails, the answer is 500 and the token is discarded, so no view goes unrecorded. A change in `app/src/middleware/` and `app/docs/middleware.md` (RequestHandled).
- The token is never logged and never recorded: it travels in a response body (never recorded) and in `?vt=` only toward the media VPS, whose Caddy deletes the query string from its logs (D2).

## D6. Stream events: polling the Control API

**Polling, not hooks.** `WatchStreamsUseCase` (the job "Stream watch", every 5 s) calls `GET /v3/paths/list` and `GET /v3/rtmp/conns/list` through the gateway and compares with each camera's **latest state event** (the latest `publish_started` or `publish_stopped`; a `publish_rejected` is never a state; code review CR-1). Each camera's writes run under its stream-event lock (D3). The gateway calls (`live_paths` and every kick) run **outside** that lock's transaction: the poll fetches first, then per camera the kicks run, and only then the camera's transaction takes the lock, rereads its latest events, writes and commits (code review re-check N-1). On every poll, per camera, these steps run **in this order, every one of them** (security review M1: a state condition never hides a kick):

1. **Kicks first.** Every RTMP connection on the camera's `in/…` created before its `secret_rotated_at` + 30 s (D3, code review CR-10), or of a removed camera, is kicked (D3), whatever else is true of that connection (codec, audio, a live `cam/<id>`). This is the backstop of the best-effort kick of `rotate_key` and `remove`.
2. **Codec refusal.** `in/<id>…` online, after step 1, with a video codec not allowed (D7) → kick the camera's RTMP connection, `publish_rejected` `codec_not_supported` with the codec (once per publish: not when the latest `codec_not_supported` is newer than that connection's `created`), starting row 5's cooldown. No `publish_started` for it, even if the remux already republished it.
3. **Start or stop** (the only mutually exclusive pair):
   - `cam/<id>` online, the codec of `in/<id>…` allowed, its connection not kicked in this poll, and the latest state event isn't `publish_started` → `publish_started` with the codec, `has_audio` (whether `in/<id>…` carries an audio track) and the camera's remote IP, from its `in/…` path and RTMP connection;
   - or the latest state event is `publish_started` and the path is gone (or its connection was kicked in this poll) → `publish_stopped`.
   - A `publish_rejected` between them changes neither: a rejection during a live stream leaves the camera online, and the stop that follows it is still recorded (code review CR-1).
4. **Audio flag** (code review CR-3): no write of its own. `has_audio` is stored on the `publish_started` event (step 3), and `audio_detected` is derived like the codec: the latest state event is `publish_started` with `has_audio`; `false` otherwise. So every write of the watcher is a stream event with its `ActionPerformed`. Nothing is refused for audio; a track added mid-stream shows from the next publish.
5. **Media server unreachable:** three polls in a row fail (≥ 15 s) → `publish_stopped` `media_server_unreachable` for every camera whose latest state event is `publish_started`; when the media server answers again, the steps above run as usual.

- **Why not `runOnOnline`/`runOnOffline`:** hooks are fire-and-forget (one lost while the API restarts, or during a Deploy's `backup-gate`, leaves a camera Online for good), run a shell inside the container, and give no remote IP or codec. Polling repairs itself and meets AC-7 (Online ≤ 10 s) and AC-8 (Offline ≤ 30 s: `readTimeout` 10 s + one poll).
- **Cost:** two small HTTP calls every 5 s over Tailscale (the API's own outgoing calls: not request records), and one dedicated connection per run for the advisory lock (`DATABASE_MAX_CONNECTIONS` ≥ 10 still holds).
- **Status is derived, never stored** (code review CR-1, CR-13), only from the latest state event: `online`, `since` that `publish_started`'s `occurred_at`, when it is a `publish_started`; `offline`, `since` that `publish_stopped`'s `occurred_at`, when it is a `publish_stopped`; `offline` with `since: null` when the camera has none (never connected). Online, `codec` and `audio_detected` come from that `publish_started`; offline, `codec` is the latest `publish_started`'s (`null` if none) and `audio_detected` is `false`. Rejections never touch the status. A status read never calls the media server.

**Retention (Q5 and Q-S1, decided).** `PruneStreamEventsUseCase` (the job "Stream event cleanup", daily at 04:00 Brasília) in one transaction:
- deletes stream events older than 90 days, except, per camera, the latest state event (it derives the status, codec and audio), the latest `publish_started` (an offline camera's codec derives from it) and the latest `publish_rejected` of each reason (it derives the codec cooldown, the throttle and `last_rejection`) (code review CR-1);
- sets `remote_ip` to `NULL` on each retained event older than 90 days;
- records one `ActionPerformed` per company it touched, `monitoring.camera_stream_event.prune`, with only the counts (`deleted`, `ips_erased`) in `after`.

It runs **whether or not the media settings are set** (D9), so the retention holds even after the feature is turned off.

**The IP stays out of the audit (Q-P1, decided 2026-11-25).** Each stream event is a write, so it carries an `ActionPerformed` (`monitoring.camera_stream_event.register`). `audit.change_records` are kept until the company is purged, so an IP there would outlive Q-S1's 90 days. The `after` holds `kind`, `reason`, `codec` and `has_audio`, **never** `remote_ip`; the module's row is the only place the IP lives, for 90 days. A test asserts no `ActionPerformed` of the module carries `remote_ip`.

## D7. Codecs, bitrate and audio

**Codec and bitrate (Q7, decided): field test first.**
- If the camera pushes H.265 over RTMP and the target browsers decode it (WebRTC and the HLS fallback, on Chrome, Edge and Safari): **H.265**, with **H.264 as the per-camera fallback**.
- Otherwise: **H.264 at 512 kbps**.
- Either way the extra stream is pushed at 512 kbps; the disk numbers of D12 use it.
- In code: the allowed codecs are H.264 always, plus H.265 when `MEDIA_H265_ENABLED=true` (default `false`, set after the field test). Any other codec is refused (D6 step 2 and D4 rows 1 and 5; code review CR-13). **The per-camera fallback is the camera's own setting (Q-P2, decided 2026-11-25):** the operator switches that camera's extra stream to H.264 in the camera's panel; the system accepts both and shows the codec in the camera's status. No codec field on the camera; the PO adjusts B1 and AC-5.
- Refusal messages (provisional, UX): "A câmera está enviando {codec}. Configure o fluxo extra em H.264." (H.265 off) or "… em H.264 ou H.265." (H.265 on).
- MediaMTX doesn't transcode. WebRTC also fails on H.264 with B-frames: the checklist sets Baseline/Main without B-frames where the camera allows (checked in the field test).

**Audio, discarded on ingest (Q6, decided):** never relayed, played or recorded; a camera with audio is not refused; the microphone is switched off at installation. MediaMTX 1.21.4 can't drop a track from a path, so the drop is a remux in front of the readable path:
- The `in/` entry runs `runOnAvailable: ffmpeg -nostdin -hide_banner -loglevel error -rtsp_transport tcp -i rtsp://remux:$MEDIA_REMUX_SECRET@127.0.0.1:$RTSP_PORT/$MTX_PATH -map 0:v:0 -c copy -f rtsp -rtsp_transport tcp rtsp://remux:$MEDIA_REMUX_SECRET@127.0.0.1:$RTSP_PORT/cam/$G1`, with `runOnAvailableRestart: yes`. `-map 0:v:0 -c copy` keeps the video track bit for bit (H.264 or H.265): no decoding, no quality change. If MediaMTX doesn't expand the variable in the command, it runs through `sh -c` (checked on the media VPS, D15 item 4). Until then the failure is closed: an unexpanded `$MEDIA_REMUX_SECRET` is a wrong password, rows 6 and 12 refuse it and `cam/<id>` never plays, so the check can't pass by mistake. With `sh -c` the whole command goes in single quotes, the shell expands `$MEDIA_REMUX_SECRET` (hex, D9) from the container's environment, and `$MTX_PATH`/`$G1` are safe only because of D3's exact path regex; the change is recorded in `backend/crates/monitoring/docs/media-server.md` and needs no new ADR delta (delta 2026-11-26, S1-I).
- The audio never leaves `in/`, which has no reader but the remux, isn't recorded, and is denied to everyone else (rows 12, 12a). `cam/<id>` has no audio track.
- Cost: one FFmpeg per online camera, a few percent of a vCPU, ~30 MB of RAM, tens of milliseconds; measured before go-live.
- The camera's detail warns "Microfone ligado: o áudio é descartado; desligue o microfone na câmera." while `audio_detected`. The player stays muted, with no unmute control (AC-15).

## D8. Module `monitoring` (contract for S1-M)

### D8.1 Identity

| | |
|---|---|
| Crate | `backend/crates/monitoring` (A2), added to the workspace `members` and `[workspace.dependencies]` by S1-M's first commit (D16, code review CR-5) |
| Schema | `monitoring` (`sqlx.toml`: `create-schemas = ["monitoring"]`, `table-name = "monitoring._sqlx_migrations"`) |
| `COMPANY_KINDS` | `Farm`, `GrainMerchant` (B2); a row in the Company kinds table of `backend/docs/authorization.md` |
| `PERMISSIONS` (slice 1) | `camera:create`, `camera:read`, `camera:update`, `camera:delete`, `camera:watch` (B1). `camera_recording:read` comes in slice 2 |
| UI name, OpenAPI tag | "Câmeras", `monitoring` |

- `camera:update` covers name, location, retention and `rotate_key`. `camera:watch` is the second non-CRUD action after `shared_account:use`: `backend/docs/authorization.md` names it.
- **Permissions a key never holds (B11, AC-14; code review CR-17):** a kernel constant `KEY_FORBIDDEN_PERMISSION_PREFIXES: &[&str] = &["camera:", "camera_recording:"]` in `crates/shared_kernel/src/value_objects/permission.rs`, next to `OWNER_GRANTED_PERMISSIONS`; `auth` refuses any permission with one of those prefixes on an integration key's `register` and `update`. Documented in `backend/docs/authorization.md` beside `OWNER_GRANTED_PERMISSIONS`.
- No camera `purge` usecase.

### D8.2 Entities

**Camera** (`monitoring.cameras`)

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | v7; also the media path `cam/<id>` |
| company_id | `Uuid` | |
| name | `String` | required, trimmed, 1–100 characters, no control characters; unique in the company among cameras not removed |
| location | `Option<String>` | trimmed, blank → `None`, at most 100 characters (B4); personal in the audit (free text a user types) |
| retention_days | `i16` | 1–30, default 7 (B7); stored now, used from slice 2 |
| publish_secret_hash | `String` | SHA-256 hex; never leaves `infra/database` except to the credential check |
| secret_rotated_at | `DateTime<Utc>` | `created_at` on `register`; set by `rotate_key` |
| created_at | `DateTime<Utc>` | |
| deleted_at | `Option<DateTime<Utc>>` | `remove` and the `CompanyRemoved` subscriber |

**StreamEvent** (`monitoring.camera_stream_events`), append-only by the module's rules (A5: no update usecase, no `REVOKE`); the only changes are the prune job and the company purge.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | v7 |
| company_id, camera_id | `Uuid` | the camera's |
| kind | `StreamEventKind` | `publish_started`, `publish_stopped`, `publish_rejected` |
| reason | `Option<StreamEventReason>` | required on `publish_rejected` (`invalid_credential`, `camera_removed`, `codec_not_supported`); optional on `publish_stopped` (`media_server_unreachable`); none on `publish_started` |
| codec | `Option<String>` | as MediaMTX names it (`H264`, `H265`, …) |
| has_audio | `Option<bool>` | required on `publish_started` (the pushed stream carries audio), none on the other kinds (code review CR-3) |
| remote_ip | `Option<String>` | personal data (A13); `NULL` after 90 days on the retained latest (Q-S1) |
| occurred_at | `DateTime<Utc>` | |

- **Value objects:** `PublishSecret` (generate, hash, constant-time verify; `Debug` prints `[redacted]`); `ViewerToken` (D5); `MediaPath` (parses `cam/<uuid>`, `in/<uuid>` and `in/<uuid>/<43 base64url characters>`, anything else invalid; `Debug` redacts the secret).
- **Derived** (D6; code review CR-1, CR-3): `CameraStatus { state, since, codec }` and `audio_detected` from the latest state event (`publish_started`/`publish_stopped`), never from a `publish_rejected`; `last_rejection` = the latest `publish_rejected` after the latest `publish_started`. The camera has no stored `audio_detected`.

### D8.3 Tables (for the DBA review)

New schema only; nothing existing changes, so no user approval is needed (`backend/docs/production-data.md`). Every migration starts with `SET LOCAL lock_timeout = '5s'` and has its down file.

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
CREATE UNIQUE INDEX cameras_company_name_key ON monitoring.cameras (company_id, name) WHERE deleted_at IS NULL;
CREATE INDEX cameras_company_list_idx ON monitoring.cameras (company_id, created_at DESC, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE monitoring.camera_stream_events (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  camera_id   UUID NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('publish_started', 'publish_stopped', 'publish_rejected')),
  reason      TEXT CHECK (reason IN ('invalid_credential', 'camera_removed', 'codec_not_supported', 'media_server_unreachable')),
  codec       TEXT,
  has_audio   BOOLEAN,
  remote_ip   TEXT,
  occurred_at TIMESTAMPTZ NOT NULL,
  FOREIGN KEY (camera_id, company_id) REFERENCES monitoring.cameras (id, company_id),
  CHECK (
    (kind = 'publish_started' AND reason IS NULL)
    OR (kind = 'publish_stopped' AND (reason IS NULL OR reason = 'media_server_unreachable'))
    OR (kind = 'publish_rejected' AND reason IS NOT NULL AND reason IN ('invalid_credential', 'camera_removed', 'codec_not_supported'))
  ),
  CHECK ((kind = 'publish_started') = (has_audio IS NOT NULL))
);
CREATE INDEX camera_stream_events_state_idx ON monitoring.camera_stream_events (camera_id, occurred_at DESC, id DESC)
  WHERE kind IN ('publish_started', 'publish_stopped');
CREATE INDEX camera_stream_events_rejection_idx ON monitoring.camera_stream_events (camera_id, reason, occurred_at DESC, id DESC)
  WHERE kind = 'publish_rejected';
CREATE INDEX camera_stream_events_company_idx ON monitoring.camera_stream_events (company_id);
```

Plus `monitoring.inbox`, the kernel's inbox table, as in every module that consumes events.

The DBA reviews: the `kind`/`reason` and `has_audio` `CHECK`s; the two partial indexes (code review CR-1: the latest state event per camera, and the latest rejection per camera and reason, each read by the watcher, the auth route and the prune; whether a plain `(camera_id, occurred_at)` index is also needed for the event list); `remote_ip` as `TEXT` (as `audit` and `auth`); exact-name uniqueness (as `inventory`, `finance`); the "latest state event per camera" query every 5 s (`DISTINCT ON` vs `LATERAL`); the auth route's "latest rejection of one camera and reason" query under the per-camera advisory lock (D3); the prune's delete (keeping the latest state event and the latest rejection per reason) and `UPDATE` and their index use; whether `camera_stream_events_company_idx` is needed only for the purge (events deleted before cameras, in one transaction). The new schema is in the daily dump and the `backup-gate` automatically (`pg_dump` of the whole database; `backup-db.sh counts` lists every schema).

**DBA review (2026-11-25): approved with conditions**, each binding on S1-M:
- **DB-5** The `publish_rejected` branch carries `reason IS NOT NULL` (above): `NULL IN (…)` is `NULL`, which a `CHECK` lets pass. Test: inserting a `publish_rejected` with `reason` `NULL` fails.
- **DB-6** Every query that should use a partial index repeats its predicate **literally** (`kind IN ('publish_started', 'publish_stopped')`, `kind = 'publish_rejected'`), never as a bound parameter, or the planner can't match the index. The latest state event per camera (watcher, list, get) is `FROM monitoring.cameras c LEFT JOIN LATERAL (SELECT … FROM monitoring.camera_stream_events e WHERE e.camera_id = c.id AND e.kind IN ('publish_started', 'publish_stopped') ORDER BY e.occurred_at DESC, e.id DESC LIMIT 1) s ON true`, not `DISTINCT ON`.
- **DB-7** `last_rejection` (and the cooldown and throttle reads) are three `LIMIT 1` probes, one per literal reason (`WHERE camera_id = $1 AND kind = 'publish_rejected' AND reason = 'invalid_credential' ORDER BY occurred_at DESC, id DESC LIMIT 1`, and so on), each served by `camera_stream_events_rejection_idx`; `last_rejection` is the latest of the three that is after the latest `publish_started`.
- **DB-8** `camera_stream_events_company_idx` stays (the purge and the export filter by company); S1-M may make it `(company_id, camera_id)`. Optional `CHECK`s S1-M may add: `publish_secret_hash ~ '^[0-9a-f]{64}$'`, `char_length(name) BETWEEN 1 AND 100`, `char_length(location) <= 100`, `char_length(codec) <= 32`.

### D8.4 Public routes

All take the `Actor`, check the permission first, filter by `actor.company_id()`, and answer 404 `not_found` for a camera of another company or removed (AC-12). Mounted behind `app`'s company-kind check (AC-13). Bodies with `ApiJson` (an unknown field is 400). No response ever carries `publish_secret_hash`, nor `remote_ip`; only `register` and `rotate-key` carry the secret. Fragment: `0033-live-cameras-media.openapi.yaml`.

| Route | operationId | Permission | Success | Errors besides 400, 401, 403, 404 |
|---|---|---|---|---|
| `POST /cameras` | `monitoring_camera_register` | `camera:create` | 201 `{ data: Camera, publish: PublishUrls }` | 422 `invalid` on `name`, `location`, `retention_days`; 409 `camera_name_in_use` |
| `GET /cameras` | `monitoring_camera_list` | `camera:read` | 200 `{ data: [Camera], meta }`, `created_at DESC, id DESC` | 422 `invalid` pagination |
| `GET /cameras/{id}` | `monitoring_camera_get` | `camera:read` | 200 `{ data: Camera }` | |
| `PATCH /cameras/{id}` | `monitoring_camera_update` | `camera:update` | 200 `{ data: Camera }`; nothing changed: no write, no `ActionPerformed` | as `POST` |
| `POST /cameras/{id}/rotate-key` | `monitoring_camera_rotate_key` | `camera:update` | 200 `{ data: Camera, publish: PublishUrls }` | |
| `DELETE /cameras/{id}` | `monitoring_camera_remove` | `camera:delete` | 200 `{ data: Camera }` with `deleted_at` | |
| `POST /cameras/{id}/viewer-tokens` | `monitoring_camera_issue_viewer_token` | `camera:watch`, a user | 200 `{ data: ViewerToken }` | 422 `invalid` on `action` |

- `camera_name_in_use` 409: "Já existe uma câmera com este nome nesta companhia.", no `field` (as `integration_key_name_in_use`); a race still gets the generic 409 `conflict` from the index.
- `publish` is beside `data` (as `key` on `POST /integration-keys`), so `data` stays the entity.
- **`action` on `viewer-tokens`** (code review CR-13): the body type holds it as a `String`, not a Rust enum, so an unknown value isn't a deserialization error (which `ApiJson` answers 400 `bad_request`); the usecase checks it and answers 422 `invalid` with `field: action`, "Ação inválida." (provisional, UX). A missing `action` or a non-string one is still 400. Slice 2 adds `playback` to the accepted values without changing the body type.
- Messages: "Informe o nome da câmera.", "O nome pode ter até 100 caracteres.", "O local pode ter até 100 caracteres.", "A retenção deve ser de 1 a 30 dias." (provisional, UX).
- `whep_url` = `<MEDIA_PUBLIC_URL>/cam/<id>/whep`, `hls_url` = `<MEDIA_PUBLIC_URL>/cam/<id>/index.m3u8`. The client sends the token as `Authorization: Bearer`; Safari's native HLS appends `?vt=<token>`.

### D8.5 Usecases

| Usecase | Caller | Notes |
|---|---|---|
| `RegisterCameraUseCase` | Actor, `camera:create` | generates the secret; `monitoring.camera.register` (after: id, name, location, retention_days; `personal_fields: ["/location"]`) |
| `GetCameraUseCase`, `ListCamerasUseCase` | Actor, `camera:read` | status and `last_rejection` derived in the repository query |
| `UpdateCameraUseCase` | Actor, `camera:update` | `monitoring.camera.update` (before/after) |
| `RotateCameraKeyUseCase` | Actor, `camera:update` | new hash and `secret_rotated_at` in one write; `monitoring.camera.rotate_key` (after: `secret_rotated_at` only); then `MediaServer::kick_publisher`, a failure logged without the secret and left to the watcher |
| `RemoveCameraUseCase` | Actor, `camera:delete` | `monitoring.camera.remove`; then the kick, as above |
| `IssueViewerTokenUseCase` | Actor, `camera:watch`, `caller.require_user()` | no write, no `ActionPerformed` (the request record is the view start, D5) |
| `AuthorizeMediaRequestUseCase` | `Caller::system(request_id)` | **the one System-only usecase with a route** (security review I8): the internal route, `Anonymous` for the audit (Q4), calls it as `System` after the service-auth layer checked MediaMTX's secret; no other route may call a System-only usecase. The decision table; finds the camera by the path's id across companies (the module's one cross-company lookup, as `auth::authenticate_key`); a `publish_rejected` it writes uses `Actor::system(request_id, camera.company_id)` and its `ActionPerformed` |
| `WatchStreamsUseCase` | System (job) | D6; each event an `ActionPerformed` `monitoring.camera_stream_event.register`, without `remote_ip` (Q-P1, D6) |
| `PruneStreamEventsUseCase` | System (job) | D6 (Q5, Q-S1) |
| `RemoveCompanyCamerasUseCase` | System (`CompanyRemoved`, inbox) | removes all; one `monitoring.company_removed` with counts. Kicks (code review CR-12): none while cameras are off (no gateway; the subscriber runs anyway, D9); when on, after the commit, each camera best effort, a failure logged and left to the watcher (a removed camera's connection, D6 step 1); a kick never fails the inbox message |
| `PurgeCompanyUseCase` | System (`CompanyPurged`, inbox) | deletes events, then cameras; one `monitoring.company_purged` with counts; from slice 2 also the media artifacts (D12) |

**Gateway** `MediaServer` (`application/gateways/media_server.rs`, a fake, `infra/gateways/mediamtx.rs`): `reqwest` through `MEDIA_PROXY_URL` when set, no redirects, connect 3 s, total 5 s; a failure is `UseCaseError::Gateway`, logged with the operation and status only.

```rust
#[async_trait]
pub trait MediaServer: Send + Sync {
    async fn live_paths(&self) -> Result<Vec<LivePath>, UseCaseError>;
    async fn kick_publisher(&self, camera_id: Uuid) -> Result<(), UseCaseError>;
}
pub struct LivePath { pub camera_id: Uuid, pub online_since: DateTime<Utc>, pub publisher_since: Option<DateTime<Utc>>, pub video_codec: Option<String>, pub has_audio: bool, pub remote_ip: Option<String>, pub publisher_conn_id: Option<String> }
```

The implementation maps `cam/<id>`, `in/<id>` and `in/<id>/<secret>` to `camera_id` and never returns or logs the secret. A camera is live when `cam/<id>` is online; codec, audio, remote IP and connection id come from its `in/…` path and its RTMP connection (matched by `path`); `publisher_since` is that connection's `created`. `kick_publisher` kicks that RTMP connection, never the remux on `cam/<id>`.

**Events:** consumes `CompanyRemoved`, `CompanyPurged`; publishes none in slice 1 (slice 3 adds the offline alert events). `crates/shared_kernel/docs/events.md` adds `monitoring` to the consumers of both. No kernel type changes.

**Public query:** `export_company(pool, company_id)` → `cameras/cameras.csv` (id, nome, local, retenção em dias, criada em, removida em), never the hash, never stream events or recordings (B14). `app` wires it as a `CompanyDataSource` (folder `cameras`, `ExportBatch::last`); `crates/data_export/docs/contents-and-format.md` gains the folder.

### D8.6 Tests that must exist

- The decision table, one test per row (D4), the codec cooldown, the `publish_rejected` throttle.
- Latest-event derivation (code review CR-1): the codec cooldown holds when an `invalid_credential` rejection or a state event came after the `codec_not_supported`; the throttle is per reason (an `invalid_credential` within the minute doesn't suppress a `camera_removed`, and a state event in between doesn't reset it); two concurrent auth calls for one camera write one `publish_rejected` (the advisory lock); a rejection during a live stream doesn't change the status (still `online`, same `since`); a stop after a rejection is still recorded (`publish_stopped`, status `offline`).
- Audio (code review CR-3): `publish_started` stores `has_audio`; `audio_detected` follows the latest state event; the watcher makes no write without a stream event and its `ActionPerformed`.
- Watcher, the order of D6 (security review M1): a rotation whose gateway kick failed, with the leaked-key publisher still on `in/<id>` **with an audio track** (and `cam/<id>` online), is kicked by the next poll (within 5 s), the audio track changing nothing; a removed camera's connection likewise. A connection whose `created` is up to 30 s after `secret_rotated_at` is kicked, one later than that isn't (code review CR-10).
- Watcher: a refused codec on `in/<id>` with `cam/<id>` already online gives `publish_rejected` and a kick, and no `publish_started`; with `MEDIA_H265_ENABLED` on, H.265 gives `publish_started`; rotation and removal kick the `in/…` connection created before `secret_rotated_at`, not `cam/<id>`'s publisher, even when its `onlineTime` is later.
- Prune: keeps each camera's latest state event and latest rejection per reason, deletes the rest older than 90 days, erases the IP of those kept after 90 days, one `ActionPerformed` per company (code review CR-1).
- `viewer-tokens` (code review CR-13): `action: "playback"` in slice 1, or any unknown string, is 422 `invalid` on `action`; a missing or non-string `action` is 400.
- `CompanyRemoved` (code review CR-12): with cameras off, the cameras are removed and no gateway call is made; with them on, the kicks run after the commit and a failing gateway still acknowledges the message.
- Isolation (AC-12, A12: an exception to "end-to-end later"): two companies over list, get, `PATCH`, `rotate-key`, `DELETE`, `viewer-tokens`, and the auth route refusing company A's token for company B's camera.
- AC-6: every response type serialized has no `publish_secret_hash`; `Debug` of `PublishSecret`, `MediaPath`, the auth request type and `ViewerToken` has no secret.
- AC-14: `auth` refuses `camera:*` on integration keys; `viewer-tokens` refuses an integration actor.
- `app`: the viewer-token record is written before the response, and a failed write answers 500 without a token (D5).
- The auth route's 200 for a read: `expireAt` is Go RFC 3339 (`to_rfc3339_opts(SecondsFormat::Secs, true)`, `Z`, no fraction), 15 minutes after the check (security review L3).
- The gateway: a `/v3/rtmp/conns/list` answer whose `query` holds `pass=<secret>` leaves no trace of it in any `LivePath`, error or log line; a body that fails to parse is logged without its content (security review L1).
- Configuration: `MEDIA_AUTH_SECRET`/`MEDIA_REMUX_SECRET` not hex or too short, `MEDIA_API_URL` outside `100.64.0.0/10` and `.ts.net`, `MEDIA_PROXY_URL` missing in production, a `MEDIA_RTMP_URL` that isn't `rtmp://` with a host and a port only, and a `MEDIA_INTERNAL_NETWORKS` (or, slice 2, `MEDIA_API_NETWORKS`) entry wider than one host each stop the startup (L2, M3, I5, code review CR-13); so does any two media secrets set to the same value, for every pair of the set in D9 (code review CR-4).

## D9. `app` wiring, configuration, and the assistant

**Environment variables** (rows in `app/CLAUDE.md`, names in `backend/.env.example` and `deploy/env.example`, values only in EasyPanel). Following the assistant's pattern, **cameras are off when none of the required ones is set**; with only some set, the startup stops.

| Variable | Use |
|---|---|
| `MEDIA_INTERNAL_BIND_ADDRESS` | required: the internal listener, the API's fixed address on `media-link`, `172.31.255.2:8082` (D2); in production an unspecified address (`0.0.0.0`, `::`) stops the startup |
| `MEDIA_AUTH_SECRET` | required: the Basic password MediaMTX sends; it goes into a URL's userinfo, so **hex**, at least 64 characters (`openssl rand -hex 32`); anything else stops the startup (security review L2) |
| `MEDIA_REMUX_SECRET` | required: the `remuxer`'s password; the same value in the media `.env`; inside an RTSP URL, so hex, at least 64 characters; anything else stops the startup |
| `MEDIA_VIEWER_TOKEN_SECRET` | required: the viewer tokens' HMAC key; hex, at least 64 characters, like the other media secrets; anything else stops the startup (N3) |
| `MEDIA_PUBLIC_URL` | required: `https://media.<domínio>`; anything but `https://` stops the startup in production |
| `MEDIA_RTMP_URL` | required: `rtmp://media.<domínio>:1935`; anything but `rtmp://` with a host and a port, and nothing else (no user info, path, query or fragment), stops the startup (code review CR-13) |
| `MEDIA_API_URL` | required: the Control API over the tailnet (WireGuard-encrypted): `http://` with a host that is an IP in `100.64.0.0/10` or a name ending in `.ts.net`, else the startup stops (security review M3) |
| `MEDIA_PROXY_URL` | `http://tailscale:1055`; **required in production** (the API reaches the tailnet only through the sidecar), optional in development |
| `MEDIA_ALERT_URL` | optional: `https://` in production, anything else stops the startup; called with connect 3 s, total 5 s, no redirects; the URL is never logged (a failure is logged with the operation and status only) (N3). A monitor URL pinged with `/fail` on the internal route's call-rate alert (D4) and, from slice 2, the disk alert (D12) |
| `MEDIA_AUTH_ALERT_PER_MINUTE` | optional, 600 by default (D4); not a positive integer (0 included) stops the startup (N3) |
| `MEDIA_DISK_REPORT_SECRET` | slice 2, required then: the disk timer's Basic password on `/internal/media/disk-usage` (D12); hex, at least 64 characters; equal to `MEDIA_AUTH_SECRET` (or to any other media secret) stops the startup; the host timer's copy lives in a root-only file with mode `0600` (N4) |
| `MEDIA_MOTION_SECRET` | slice 2, required then: the motion service's Basic password on its route (D12); hex, at least 64 characters; distinct from every other media secret, or the startup stops (N4) |
| `MEDIA_UNLOCK_SECRET` | slice 2, required then: the unlock unit's Basic password on `/internal/media/recordings-key` (D12, Q-P13); hex, at least 64 characters; distinct from every other media secret, or the startup stops. **Not the passphrase**: the passphrase is never an environment variable |
| `MEDIA_RECORDINGS_KEY_FILE` | slice 2, required then: the path of the passphrase file inside `api` (`/run/secrets/media_recordings_key`, D12); a missing, empty, unreadable, group- or world-readable file stops the startup |
| `MEDIA_API_SECRET` | slice 2, required then: the `api_service` principal's password on playback `/list` (D4); the same value in the media `.env`; hex, at least 64 characters; anything else stops the startup (code review CR-13) |
| `MEDIA_API_NETWORKS` | slice 2, required then: where `api_service` calls come from, as seen by MediaMTX (the API's Tailscale address); host addresses only (`/32`, `/128`), as `MEDIA_INTERNAL_NETWORKS`; anything wider stops the startup (code review CR-13) |
| `MEDIA_ASSUMED_KBPS` | slice 2, optional, 512 by default: the bitrate of the disk estimate (D12); not a positive integer stops the startup (code review CR-13) |
| `MEDIA_H265_ENABLED` | optional, `false` by default (D7, after the field test) |
| `MEDIA_INTERNAL_READER_ENABLED`, `MEDIA_INTERNAL_READER_TOKEN`, `MEDIA_INTERNAL_NETWORKS` | optional; disabled by default; the token (hex, ≥ 64 characters) required only when enabled. `MEDIA_INTERNAL_NETWORKS` lists host addresses only (`/32`, `/128`: the fixed `ipv4_address` the Compose file gives each internal reader), never a subnet, so the bridge's gateway, which is where connections through a published port come from, is never inside it; anything wider stops the startup (security review L2, I5) |

- **Every media secret is distinct** (code review CR-4): `MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET`, `MEDIA_VIEWER_TOKEN_SECRET`, `MEDIA_INTERNAL_READER_TOKEN`, and from slice 2 `MEDIA_API_SECRET`, `MEDIA_DISK_REPORT_SECRET`, `MEDIA_MOTION_SECRET` and `MEDIA_UNLOCK_SECRET`: any two of those that are set and equal stop the startup.
- **Off:** the migrations, the `CompanyRemoved`/`CompanyPurged` subscribers, the export source and the prune job run; the camera routes aren't mounted (404, as the assistant's routes when it is off); no internal listener, no watcher.
- **On:** also the `monitoring` router behind the company-kind check, the internal listener (second server in `server.rs`, same graceful shutdown), and the job "Stream watch" (every 5 s, first run one minute after startup).
- **Jobs** (`app/docs/jobs.md`): "Stream watch" and "Stream event cleanup" (daily, 04:00 Brasília); lock keys come from the job names, as every job.
- **Middleware:** D5's exception in the audit layer.
- **OpenAPI:** the module's `ApiDoc` merged; the camera routes reference `XCompanyId`; `/internal/*` isn't in the spec; `openapi.json` regenerated.
- **Permission catalog:** `monitoring::PERMISSIONS` added; the frontend adds the pt-BR labels.
- **The assistant (MCP; Q-P3, decided 2026-11-25).** Every new operation needs a line in `backend/assistant-operations.txt` and its copy in `mcp`. List and get are `read`, the rest **`closed`**:

  ```
  monitoring_camera_get                      read       -        Consultar câmera
  monitoring_camera_issue_viewer_token       closed     -        -
  monitoring_camera_list                     read       -        Listar câmeras
  monitoring_camera_register                 closed     -        Cadastrar câmera
  monitoring_camera_remove                   closed     soft     Remover câmera
  monitoring_camera_rotate_key               closed     -        Gerar nova chave da câmera
  monitoring_camera_update                   closed     -        Atualizar câmera
  ```

  Register and rotate return the publish secret, which must never reach the assistant, and a viewer token opens the video. List and get carry no secret and no IP (D8.4), and the assistant still needs the member's `camera:read`.
- **Assistant scope** (S1-U): `"camera:read"` is added to `READ_PERMISSIONS` in `backend/crates/auth/src/enterprise/value_objects/assistant_scope.rs`, so a `read` connection reaches list and get with the member's permission, and `app`'s test `every_read_permission_is_in_an_assistant_scope_or_never_granted` passes. `camera:watch` and the writes are in no scope's list; their operations are `closed` anyway. Slice 2: `"camera_recording:"` goes into `NEVER_GRANTED` (no assistant operation plays a recording).

## D10. Lifecycle and LGPD

- **Camera removed (soft):** its hash stops matching rows 1–2 at once (row 4); its `in/…` connection is kicked (gateway, then the watcher); the remux stops and readers end. Its recordings stay until their retention ends (B15).
- **`CompanyRemoved`:** the module removes every camera of the company (as `auth` revokes keys); while cameras are on, it then kicks each, after the commit and best effort, the watcher as backstop; while they are off, no kick (code review CR-12, D8.5).
- **`CompanyPurged`** (after the export is ready, `party`'s flow): deletes the company's stream events and cameras; from slice 2, also each camera's media artifacts on the media server (D12). The export lists the cameras only (B14).
- **`UserPurged`:** nothing: the module keeps no user id. Who registered or rotated is the actor of the change records, which `audit` anonymizes.
- **LGPD controls:** watching is a permission; every view start is a request record, written before the token (Q3); live sessions end every 15 minutes (Q2); no sharing between companies; recordings kept `retention_days` (1–30) and deleted with the company; stream events hold the site's IP, 90 days (Q5, Q-S1); no audio anywhere (Q6); the media VPS's logs (which hold browsers' and cameras' IPs) kept under 90 days and never shipped, Caddy's without query strings (D2, security review L5). Signage and the employees' written notice (B6) are the company's, prompted by the checklist.

## D11. RTMP in clear: accepted risk

RTMP between the site and the media VPS is clear text: anyone on the path can read the publish secret and the video. Accepted by the user for farm-yard cameras. The secret only publishes to its own camera's path, can't hijack a live stream (`overridePublisher: false`), shows as `publish_rejected`, rotates in one click, and never grants reading. No screen shows the camera's connection IP (Q-P12, decided 2026-11-25). **Upgrade path:** a small device at each site running Tailscale as a subnet router, the camera pushing to the media VPS's tailnet address, public 1935 closed; or RTMPS (`rtmpEncryption: optional`, port 1936) if the firmware supports it (field test).

## D12. Slice 2: recording, motion, playback, disk (designed now, built later)

- **Recordings stay on the media VPS disk (A7), not in RustFS.** The kernel's `FileStorage` bucket is copied daily to R2 by `backup-files`; 24/7 video would multiply that copy and its cost, and MediaMTX's playback server reads its own disk. Recordings are therefore **not backed up** (Q-P4 confirms). Future snapshots of detection, small and few, may use `FileStorage` under `monitoring/<company_id>/`.
- **Record continuously, delete what has no motion (Q7, decided):** `record: yes` on `cam/` only, `recordFormat: fmp4`, **`recordSegmentDuration: 10m` (Q-P11, decided 2026-11-25)**, `recordPath: /recordings/%path/%Y-%m-%d_%H-%M-%S-%f`, `recordDeleteAfter: 30d` as a safety net.
- **Motion-less segments are kept 24 h before deletion (Q-P5, decided 2026-11-25).** The motion signal is a small `motion` service on the media VPS (the D13 slot), and a segment is judged only once its end is at least 24 h old:
  - **It reads segment files, not streams:** the recordings volume is mounted **read-only** into the service; it never joins `mediamtx`'s Docker network and never reaches the Control API (D4, security review M2: no precondition to meet). It decodes each due segment at 1–2 fps with FFmpeg's scene score.
  - **Due segment:** its start + 10 min + 24 h ≤ now. The service keeps a small state file on its own volume (segment path → verdict, written after the API accepts the report), pruned of segments no longer on disk, so a segment is judged once and a service that was down catches up when it starts.
  - **Report:** `POST /internal/media/motion` on the API's internal listener (over Tailscale, `tag:media` → `tag:scvc-api:8082`, already allowed), Basic auth with `MEDIA_MOTION_SECRET` (D9), body `{ camera_id, segment_start, motion: bool }`, at most 100 per call. The API checks the camera exists (removed ones included: their recordings live out their retention) and, for `motion: false`, deletes that segment through the Control API (`DELETE /v3/recordings/segments/delete`). A segment with motion is left to the retention job.
    - **The API enforces the 24 h hold itself** (security L1), not only the service: a `motion: false` whose `segment_start + 10 min + 24 h > now` is refused (422 `invalid` on that item, nothing deleted in that call). `segment_start` is parsed strictly as RFC 3339 and `camera_id` as a UUID; anything else is 422. The Control API `DELETE` query (`path=cam/<id>&start=<RFC 3339>`) is built with a URL encoder (`reqwest`'s `query`/`url::form_urlencoded`), never by string concatenation.
    - No row is stored: the verdict is acted on at once, so recordings are still never mirrored in Postgres (AC-24). Each call is a request record (A10); one `ActionPerformed` `monitoring.recording.prune_motionless` per company and call, with the counts only.
  - **Fail safe:** a segment never judged is kept until `retention_days`; the service never deletes files itself.
  - **Container hardening** (security L3): `motion` runs as a non-root user, `read_only: true` with a `tmpfs` `/tmp`, `cap_drop: [ALL]`, `security_opt: [no-new-privileges:true]`, and CPU and memory limits (`cpus`, `mem_limit`) sized so it can't starve `mediamtx`.
  - **Tests:** a segment whose end is less than 24 h old is not judged by the service, **and the API refuses its `motion: false` with 422, deleting nothing** (security L1); a malformed `segment_start` or `camera_id` is 422; a `motion: false` report deletes exactly that segment; `motion: true` deletes nothing; an unknown camera, a malformed body or the wrong secret deletes nothing (422 or 401).
- **Per-camera retention:** a daily API job lists each camera's segments (`GET /v3/recordings/get/cam/<id>`) and deletes those older than `retention_days` (`DELETE /v3/recordings/segments/delete`). Never mirrored in Postgres (AC-24).
- **Playback by time (AC-49):** `POST /cameras/{id}/viewer-tokens` with `action: playback` and `start`; the API checks `/list` (as `api_service`) covers `start` (else 422 `no_recording_at_time`, "Não há gravação neste horário.") and returns `https://media.<domínio>/playback/get?path=cam/<id>&start=…&duration=3600&format=mp4&vt=<token>`. Permission `camera_recording:read`.
- **Media artifact kinds (AC-50):** the retention job and the company purge iterate a list of kinds (`Recording` only), so `Snapshot` is one more entry.
- **Disk:** `estimated_bytes = Σ cameras not removed (kbps × 125 × 86 400 × retention_days)`, `kbps = MEDIA_ASSUMED_KBPS` (default **512**, Q7). At 512 kbps: ~5.5 GB a day, ~39 GB for 7 days, ~166 GB for 30 days per camera, before motion deletion. That is the ceiling (no segment deleted). **The floor with Q-P5's 24 h:** every camera always holds its last ~25 h in full (24 h plus the segments not yet due), ~5.7 GB per camera at 512 kbps; with a motion share `m`, a camera holds about `5.7 GB + m × 5.5 GB × (retention_days − 1)`. The encrypted recordings volume (below) is ~80 GB of the 100 GB disk, ~64 GB usable at 80%: the 24 h buffer alone fits ~11 cameras; at 7 days and `m = 20 %`, ~12 GB per camera, ~5 cameras. The estimate shown stays the ceiling (it can't know `m`). The real use: a host timer posts `df` of the recordings volume every 10 minutes to `POST /internal/media/disk-usage`.
- **One secret per internal caller** (security review I2): `mediamtx` (`MEDIA_AUTH_SECRET`) is accepted only on `/internal/media/auth`, the disk timer (its own user and `MEDIA_DISK_REPORT_SECRET`) only on `disk-usage`, the motion service (`MEDIA_MOTION_SECRET`) only on its own route, the unlock unit (`MEDIA_UNLOCK_SECRET`) only on `/internal/media/recordings-key`; a secret on another route gets 401; each secret is distinct (D9, N4).
- **Disk encryption (Q-P9, decided 2026-11-25; security review I7; LGPD Art. 46):** recordings are images of people, so the recordings volume is encrypted at rest. Approach (slice 2, S2-I):
  - **LUKS2 on the media VPS**, not provider encryption: the VPS plan (A7) has one local SSD and no encrypted block storage to rely on, and provider encryption would leave the key with the provider. A LUKS2 container (`aes-xts-plain64`, 512-bit key, `argon2id`) of ~80 GB, as a file on the root disk attached through a loop device (or a dedicated partition or volume if the provider offers one), ext4 inside, mounted at `/srv/recordings` and bind-mounted into `mediamtx` (read-write) and `motion` (read-only). **Mount propagation** (security L2): the bind mounts use `bind.propagation: rslave`, so a mount made on the host after the containers started is seen inside them; and the unlock procedure restarts `mediamtx` and `motion` after mounting anyway, so neither keeps writing to or reading the bare mount point. OS, images, logs and Docker stay outside it; they hold no video.
  - **The key never rests on the media VPS's disk**: no keyfile, no `crypttab` entry with a key, so a copy of the disk (a provider snapshot, a reused or discarded disk, a backup of the VPS image) holds no readable video by itself. The passphrase lives on the EasyPanel host (below) and in the operator's password manager, with a second copy where the user keeps the other production secrets. Losing all of them loses the recordings (they have no backup, Q-P4), nothing else.
  - **A reboot locks it; the media VPS unlocks itself (Q-P13 (b), decided 2026-11-25).** The user's reason: restarts usually happen at night, when recording matters most, and a manual unlock would leave hours without recording; the encryption still covers a leaked disk or snapshot. Until it is unlocked, nothing is recorded; the mount point is `chattr +i` while unmounted, so MediaMTX can't write video unencrypted onto the root disk; live view keeps working (checklist).
  - **The passphrase** (security I2): random, at least 128 bits (32 hex characters, or 10 diceware words), generated once on the operator's machine.
  - **Where it lives (security I5: never in the API's environment).** A file on the EasyPanel host, `/etc/scvc/media-recordings.key`, owned **`10001:10001` (the `api` container's uid and gid), mode `0400`**, in `/etc/scvc` owned by root with mode `0700` (security M1: outside Swarm, a Compose `secrets:` entry with `file:` is a bind mount that keeps the host's owner and mode, so the file must belong to the uid that reads it, and the directory keeps every other host user out). Created by hand; outside EasyPanel's Environment, the repository, `docs/delivery/` and the system's backups (they dump Postgres and RustFS only). `deploy/docker-compose.yml` mounts it into `api` **only**, as a Compose `secrets:` entry with the absolute host path (`/run/secrets/media_recordings_key`, `MEDIA_RECORDINGS_KEY_FILE`); S2-I first confirms EasyPanel's Compose accepts `secrets:` with an absolute `file:` (else the fallback is a read-only bind mount of the same file, same owner and mode). The API reads it **only** in the fetch handler, per request; it is never logged, `Debug`ged, audited, or put in an environment variable. **S2-I records** whether the EasyPanel host has provider snapshots or backups, which would then contain the key file (security I2); if it has, they are as sensitive as the media VPS's disk.
  - **The fetch route:** `POST /internal/media/recordings-key` on the internal listener (reached from the media VPS over Tailscale, `tag:media` → `tag:scvc-api:8082`), Basic auth with user `unlock` and `MEDIA_UNLOCK_SECRET` (accepted on no other route). Answer 200 `text/plain` with the raw passphrase and `Cache-Control: no-store` (security L2); the API strips exactly one trailing `\n` from the file. Outside an open window: 403 with no body. The request record (A10) has no body, as every record.
  - **The disk report carries the boot** (security H1): the disk timer's `POST /internal/media/disk-usage` sends `boot_id` (`/proc/sys/kernel/random/boot_id`), `uptime_seconds`, `locked` and the `df` figures, every 10 minutes and once at boot (`OnBootSec=0`). The API keeps the **last report per media server in Postgres** (`monitoring.media_server_state`: `boot_id`, `locked`, `reported_at`, `auto_unlock_disabled`, `window_opened_at`, `last_fetch_at`; one row, written in each report's transaction), so an API restart never gives a free window.
  - **When the window opens** (security H1, single-use, opened at boot): only on a report with `locked: true` whose `boot_id` is **new** (differs from the stored one) **and** that comes after a **gap ≥ 10 minutes + 5 minutes** of margin since the previous report (a reboot leaves a gap; a second machine reporting next to the real one doesn't), and only while `auto_unlock_disabled` is false. It then allows **one** successful fetch within 15 minutes; the fetch closes it.
  - **Two machines** (security H1): two different `boot_id`s reported within one interval (15 minutes), or a report from a `boot_id` other than the one that opened the window while it is open, means two machines hold the media server's identity: the window is refused or closed, `auto_unlock_disabled` is set, and the operator is alerted. Auto-unlock stays off until the operator clears it (a documented SQL `UPDATE` through the database console, audited by hand in `docs/deploy/media.md`, or a later admin action); manual unlock still works.
  - **Re-arm** (security L1): while the media server keeps reporting `locked: true` with the same `boot_id` and no successful fetch since its last unlocked report, the window re-opens every 15 minutes, each time with an alert (an unlock unit that failed, for example during an EasyPanel Deploy, retries).
  - **Alerts** (security I5, H1, L3), each a `MEDIA_ALERT_URL` `/fail` ping and a `warn` log line: when the window **opens**; on every successful fetch; on every refused fetch that passed the Basic auth (wrong window, disabled); on the "two machines" refusal. These are not rate-limited. A 401 (wrong or missing secret) is alerted at most once an hour.
  - **On the media VPS:** a systemd unit `recordings-unlock.service`, `After=` the boot disk report (`disk-report.service` run by its `OnBootSec=0` timer; security L3), `network-online.target` and `tailscaled`, and before `mediamtx` and `motion` start (or followed by their restart). It runs `curl --config /etc/scvc/unlock.curl --fail --silent --max-time 10` (the URL and the Basic credentials in that root-only `0600` file, never on the command line; security L2) and pipes the body straight into `cryptsetup open --key-file=- …` (stdin; never an argument, an environment variable or a file), mounts, and restarts `mediamtx` and `motion`. It retries with backoff for up to 2 hours and logs only "unlocked" or the HTTP status. **Manual unlock** stays as the fallback: `cryptsetup open` prompting on the terminal (security L2). The fetched and the typed passphrase open **the same keyslot** (checked, below).
  - **Tailscale state** (security H1): `tailscaled` runs with `--encrypt-state` when the VPS offers a vTPM; the VPS plan of A7 offers none today, so **the node key is on the root disk**, readable from any snapshot of it. S2-I records which applies.
  - **Alert while locked:** a report with `locked: true` also pings `MEDIA_ALERT_URL` and logs "gravações paradas: disco das gravações trancado", at most once an hour while it lasts.
  - **Residual risk (security H1; for the user's re-confirmation, Q-P13 below).** A snapshot of the media VPS's **root disk is a full copy of its identity**: the Tailscale node key (no vTPM), `MEDIA_DISK_REPORT_SECRET` and `MEDIA_UNLOCK_SECRET` are all on it. Whoever holds it can start the copy, join the tailnet as the media server and ask for the passphrase. The only barriers are the opening rule (a new `boot_id` after a gap, refused when two machines report) and the alerts: the copy gets the passphrase only while the real media server is silent for more than 15 minutes (down, or cut off by the attacker), and every window and fetch alerts the operator. With the passphrase, the copy reads the LUKS container **as it was when the snapshot was taken**. **Response** to an unexpected window or fetch: `cryptsetup reencrypt` of the volume (a new master key) with a new passphrase, and rotation of `MEDIA_UNLOCK_SECRET`, `MEDIA_DISK_REPORT_SECRET` and the media node's Tailscale key; recordings already copied stay exposed. Root on the EasyPanel host can read the passphrase; that host already holds every other production secret.
  - **Tests (S2):** the window opens only on `locked: true` with a new `boot_id` after a gap ≥ 15 minutes; not on the same `boot_id`, not on a new one without the gap; two `boot_id`s within one interval refuse, disable auto-unlock and alert; an API restart (state reloaded from Postgres) opens nothing; one successful fetch closes the window, a second is 403; it expires after 15 minutes and re-arms every 15 minutes while the same boot stays locked with no fetch; alerts on open, every fetch, the two-machines refusal, and at most one per hour for 401s; the answer is `text/plain` without the file's trailing `\n`; the passphrase appears in no log line, request record or error; the wrong or another internal secret is 401.
  - **Checklist (slice 2):** `cryptsetup luksDump` shows LUKS2 and argon2id; no keyfile on the VPS (`/etc/crypttab` has no key); the passphrase is on no file of the VPS, checked without putting it on a command line: shell history off (`set +o history`), then `sudo grep -rFl -f /dev/stdin / --exclude-dir={proc,sys,dev,run}`, the passphrase typed on stdin, finds nothing; **swap is off, or encrypted with a random key per boot** (`swapon --show`; `crypttab` `swap,cipher=…,size=…` from `/dev/urandom`) (security L3), so no decrypted page reaches the disk; after a reboot the mount point refuses writes, live view works, the boot report reaches the API with a new `boot_id`, the window-open and the fetch alerts fire and the unit unlocks the disk by itself; a second fetch right after is refused; a second machine reporting with another `boot_id` disables auto-unlock (tested once with a throwaway VM, then cleared); a passphrase typed by hand opens the same keyslot as the fetched one (`cryptsetup open --test-passphrase`) (security L2); after unlocking (and the restart of `mediamtx` and `motion`), recording resumes within one segment; on the EasyPanel host, `/etc/scvc` is `0700` root and `/etc/scvc/media-recordings.key` is `0400` `10001:10001`, readable inside `api` (`docker exec api cat` succeeds as uid 10001), mounted into `api` only (`docker inspect` of the other services shows no such mount), and `docker inspect api` shows no passphrase in its environment.
  - `docs/deploy/media.md` (pt-BR) gets the create, unlock and key-rotation steps (`cryptsetup luksAddKey`/`luksRemoveKey`).
- **Operator warning (B12, AC-51, AC-52):** the existing operator channel in this lineage is a monitor URL pinged with `/fail` (as `BACKUP_HEARTBEAT_URL`); `MEDIA_ALERT_URL` (D9), pinged once per crossing of 80%, plus, later, the platform admin area (ADR 0014). The notice to the person registering (Q-D1 of the spec) is still the PO's open question.

## D13. Future: detection (AC-44..AC-48)

Not built in this project. Decided direction: a `detector` service **on the media VPS** (never on the EasyPanel host) reads `cam/<id>` over RTSP from the internal Docker network, runs an object-detection model at 1–2 fps on CPU (~1 vCPU per 1–2 cameras), applies per-camera zones and rules, and posts append-only events to the API; an event opens the recording at its moment (AC-49).
- **License:** no Ultralytics/YOLO (AGPL-3.0); no AGPL, GPL or SSPL code or weights without the user's approval; candidates RF-DETR or YOLOX (Apache-2.0) on ONNX Runtime (MIT), `supervision` (MIT); the code's and the weights' licenses are both checked. If Python, it lives in `workers/detector` with its own CI and pinned dependencies.
- **Rules:** off-hours intrusion, vehicle count, person in a danger zone; behind a flag until the lawyer's opinion: phone use, dwell time; never face recognition, identification, links to employee records, per-employee scores. Snapshots with people are personal data; every event carries `model_version`.
- **Before the `detector` joins `mediamtx`'s Docker network** (the slice-2 `motion` service never does: it reads files, D12), the Control API is closed to it first (D4, security review M2): `apiAddress` on a network shared with nothing but the host's published port, or the `api` exclusion dropped for the `api_service` principal. A new service never gets `network_mode: service:mediamtx` (D3).
- **Groundwork now:** the VPS sizing and the Compose slot; the disabled `internal_service` principal (rows 10–11), tested; playback by time; the logic inside `monitoring` behind `MediaServer` and its usecases; the artifact-kind list; this section.

## D14. License gate (A14, G1..G3)

The user decided G1 (work reaches the production branch by direct push, so the gate is an **alert** after the push, not a required check), G2 (the frontend checked against an allow-list read from `backend/deny.toml`'s `[licenses] allow`) and G3 (`0BSD` allowed in the frontend). Design, as in the old lineage: a workflow `.github/workflows/license-gate.yml` with `cargo-deny check licenses` (pinned) and `pnpm licenses list` through a classifier script with its own tests; actions pinned to SHAs; container images (MediaMTX, Caddy, Tailscale, FFmpeg build) checked by hand per version.

**Built in slice 1, in parallel (Q-P10, decided 2026-11-25), as slice S1-G (D16).** Q-P6 and Q-P10 decide what the gate does and when; the gate files (`.github/` and the `backend/deny.toml` widening) still need the user's approval stated in the S1-G task, and a QA [Security] review, as any gate change. It ports the old lineage's files (`55d3531b:.github/workflows/license-gate.yml`, `.github/scripts/license-classify.mjs`, `license-gate.mjs`, `license-gate.test.mjs`) with these changes (Q-P6, decided 2026-11-25):
- **Triggers: `push` only** (security I4), to `build/first-round`. `main` is added to the branch list in the same change that makes `main` the default branch (G3, DevOps). No `pull_request`, `pull_request_target` or `workflow_dispatch` trigger (G1: an alert after the push).
- **MPL and LGPL warn only** (code review M1, security I3: current SPDX ids): `backend/deny.toml`'s `[licenses] allow` gains exactly `MPL-2.0`, `LGPL-2.1-only`, `LGPL-2.1-or-later`, `LGPL-3.0-only`, `LGPL-3.0-or-later` (a widening: `cargo deny check licenses` passes on them; cargo-deny normalizes the deprecated bare `LGPL-2.1`/`LGPL-3.0` and `LGPL-2.1+`/`LGPL-3.0+` to these). The classifier keeps a fixed **warn list** that matches each of those ids **and** the deprecated forms `LGPL-2.1`, `LGPL-2.1+`, `LGPL-3.0`, `LGPL-3.0+` (npm packages still declare them): a crate or package under one of them gives a `::warning::` annotation and a line in the job summary, never a failed run. Anything outside the allow list fails the run (the alert). The frontend reads the same allow list (G2), so MPL and LGPL warn there too. `0BSD` is already in `backend/deny.toml`'s allow list, so the frontend accepts it through G2 (G3 needs no extra rule).
- **Hardening** (security I4), kept from the old file: `permissions: contents: read` at the workflow level; `actions/checkout` with `persist-credentials: false`; every action pinned by commit SHA, `cargo-deny` by exact version; Node 22; the frontend's install is `pnpm install --frozen-lockfile --ignore-scripts` (no package script runs in the gate).
- **Tests:** the classifier's tests cover allowed and refused licenses; warned, **one test per form**: `MPL-2.0`, `LGPL-2.1-only`, `LGPL-2.1-or-later`, `LGPL-3.0-only`, `LGPL-3.0-or-later`, and the deprecated `LGPL-2.1`, `LGPL-2.1+`, `LGPL-3.0`, `LGPL-3.0+`; an `OR`/`AND` expression containing one; and an unknown or missing license (refused).
- **Proposed, for the user's approval in the S1-G task (AC-47, "each new one approved by the user"):** a committed list `.github/license-approved-copyleft.txt` of the MPL/LGPL packages already approved (ecosystem, name, license; no version, so updates don't fire it). A warned package **not** on the list fails the run, so a new MPL/LGPL dependency raises the alert until the user approves it and the line is added in the same change. If the user prefers warnings only, the list is left out.
- Container images (MediaMTX, Caddy, Tailscale, the FFmpeg build) stay checked by hand per version (D1, D15 item 10); AC-54's record of the MediaMTX image is that manual check, written in `backend/crates/monitoring/docs/media-server.md`.

## D15. Deploy

**EasyPanel stack (`deploy/docker-compose.yml`, `deploy/env.example`, `docs/deploy/easypanel.md`):**
- `api`: the `MEDIA_*` variables as `${VAR:-}` (optional; D9), networks `default` and `media-link` (fixed `ipv4_address: 172.31.255.2` there).
- **Order (delta 2026-11-26, code review S2):** the `media-link` network and `api`'s fixed address on it are deployed first, and the `MEDIA_*` variables are set only after that. With `MEDIA_*` set and `api` not on `media-link` at `172.31.255.2`, binding the internal listener fails and the whole API refuses to start (fail-fast by design, D9), public routes included.
- `networks: media-link`: a bridge with `ipam.config: [{ subnet: 172.31.255.0/29, ip_range: 172.31.255.4/30 }]` (D2, code review CR-2).
- `tailscale`: profile `media`, network `media-link` only, volume `tsstate`, `TS_AUTHKEY`, no ports, no domain (D2). `TS_AUTH_ONCE=true` (the one-off key is used only while `tsstate` is empty; losing the volume means a new key, never a reusable one) and `container_name: scvc-tailscale` (as the stack's other `scvc-*` names) are accepted (delta 2026-11-26, S1-I).
- `web`: build argument `NEXT_PUBLIC_MEDIA_URL: ${MEDIA_PUBLIC_URL:-}`; the frontend's CSP adds that origin to `connect-src` (WHEP, hls.js) and `media-src` (Safari's native HLS) in `next.config.ts`, the frontend slice's change.
- `docs/deploy/easypanel.md` gains a "Câmeras" section (pt-BR, like the rest of it); `docs/deploy/media.md` (pt-BR) is the media VPS guide.

**Media VPS (`deploy/media/`, new):** `docker-compose.yml` (`mediamtx` `1.21.4-ffmpeg` and `caddy`, both by digest, ports as D2 with 1935 as `0.0.0.0:1935:1935`, the commented `detector` slot, `mediamtx` on the bridge network), `mediamtx.yml` (D2–D7), `Caddyfile`, `env.example`, and `host/` (journald retention and its vacuum timer, D2). Both services keep the hardening anchor (`no-new-privileges`, `cap_drop: ALL`); `caddy` alone adds back `NET_BIND_SERVICE`, accepted (delta 2026-11-26, S1-I): the image's binary carries that file capability, which an exec under `no-new-privileges` refuses unless it is in the bounding set, and Caddy binds 80/443. **Delta 2026-11-26 (S1-I reviews):** `caddy` is built from `deploy/media/caddy/Dockerfile` (D2's per-source limit; `build:` plus `image: scvc-media-caddy:2.11.9-ratelimit`, `pull_policy: build`) and its ports are `0.0.0.0:80:80`, `0.0.0.0:443:443`; both services get `read_only: true` and a `tmpfs` `/tmp` (`noexec,nosuid,nodev`, small size; Caddy keeps writing only to its `caddydata`/`caddyconfig` volumes, MediaMTX writes nothing in slice 1); `pids_limit` and `mem_limit` on both, from `.env` with generous defaults (`mediamtx`: `${MEDIA_MTX_PIDS_LIMIT:-1024}`, `${MEDIA_MTX_MEM_LIMIT:-6g}`; `caddy`: 256, `512m`) that D15 item 4 tightens; `host/` also holds `sysctl.d/60-scvc-nonlocal-bind.conf`, `scvc-docker-user.sh` and `scvc-docker-user.service` (D2). No Docker on the dev server: the stack is first brought up on the media VPS itself with test cameras, before go-live, with the user's "pode aplicar".

**Checklist before go-live (with the user's "pode aplicar"):**
1. Media VPS up; Tailscale on it (`tag:media`); the sidecar in EasyPanel (`tag:scvc-api`, `COMPOSE_PROFILES=rustfs,media`); ACL as D2.
   - **Clocks (code review CR-10):** NTP on both the media VPS and the EasyPanel host (`timedatectl` shows `System clock synchronized: yes` on each), so the rotation kick's 30 s margin (D3) holds.
   - **1935 (code review CR-11):** `docker port` shows 1935 on `0.0.0.0` only; from an IPv6 address, 1935 doesn't answer.
   - **Order (delta 2026-11-26, code review S2):** before any `MEDIA_*` variable is set in EasyPanel, a Deploy with the `media-link` network is done and `docker network inspect media-link` shows `api` on `172.31.255.2`; only then are the variables set.
2. From the internet only 22 (rate-limited, key only: a password login is refused), 80, 443/tcp, 1935/tcp, 8189/udp answer on the media VPS (`nmap`), and 8189 doesn't answer on IPv6 (`docker port` shows `0.0.0.0` only); 8888, 8889, 8554, 9996, 9997 don't; the EasyPanel host still publishes nothing, and no domain points to the internal listener (8082) (AC-21).
3. From the tailnet: the API reaches 9997; MediaMTX reaches `/internal/media/auth`; a call without the Basic credential gets 401.
   - **Tailnet policy (M2):** it has no `*:*` rule; from an untagged tailnet device, 9996 and 9997 of the media VPS don't answer.
   - **EasyPanel networks (M2):** `docker network inspect` of `media-link` shows only `api` and `tailscale`; `docker inspect` of `tailscale` shows only `media-link`; from `web`, `mcp`, `rustfs` and `backup`, neither `http://tailscale:1055`, nor `172.31.255.2:8082`, nor `api:8082` answers (no route to `media-link`; the listener isn't bound on `default`); inside `api`, the listener shows bound only to `172.31.255.2:8082` (N1).
   - **Sidecar (L6):** `tailscale serve status` shows only TCP 8082, and Funnel is off.
   - **Name resolution (M3):** from inside `mediamtx`, the name in `authHTTPAddress` resolves into `100.64.0.0/10` (or it is the IP literal).
   - **Media VPS network (M2):** no service but `caddy` on `mediamtx`'s Docker network, and Caddy has no route to 9996/9997.
4. On the media VPS, with test cameras: both forms → remux → `cam/<id>` play; a publish with an AAC track gives `cam/<id>` no audio track (`/v3/paths/get`); the remux's CPU, RAM and latency measured, and from that measurement (with the largest planned camera count publishing) `MEDIA_MTX_MEM_LIMIT` = 2 × peak RSS and `MEDIA_MTX_PIDS_LIMIT` = 2 × peak task count of the container are set in the media `.env` and recorded in `docs/deploy/media.md` (security review L-4; delta 2026-11-26); the remux without `MEDIA_REMUX_SECRET` refused on `in/` and `cam/`; MediaMTX expands the secret in the command.
5. **A9 and Q7 field test:** paste the query-form URL in the camera (path form if it fails); can the camera push H.265 over RTMP, and do Chrome, Edge and Safari play it (WebRTC and HLS)? Set `MEDIA_H265_ENABLED` by the result; 512 kbps, no B-frames, microphone off, RTMPS support. Record the result in `backend/crates/monitoring/docs/media-server.md` (S1-I).
6. AC-1..AC-22 on the real stack: Online ≤ 10 s, latency < 2 s, Offline ≤ 30 s, rotation cuts the live publish, a refused codec, isolation between companies, the 15-minute renewal; a player that doesn't renew is cut at 15 minutes, over WHEP and over HLS (L3).
   - **MediaMTX's auth behaviour (code review CR-18):** on 1.21.4, for each protocol (RTMP publish, RTSP remux, WHEP, HLS), what MediaMTX does on a 401 vs a 403 from the auth route (a retry with credentials, a closed connection, a loop); and the number of auth calls per WHEP session and per HLS session, with hls.js and with Safari's native player: **once per session**, as D4's volume, D5's token lifetime and the view-start record assume; and that WHEP session `PATCH`/`DELETE`, HLS media playlists, parts and segments make no auth call (the scope of D2's 443 limit; delta 2026-11-26). If any of it differs, it goes back to the Architect before go-live.
   - **443 limit (M-1; delta 2026-11-26):** from one address, the 121st session-opening request within a minute gets 429 and makes no `/internal/media/auth` call (the API's request records for the route don't grow); a 16-camera grid opened by 3 browsers behind one address plays; `media.<domínio>` has no AAAA record and `docker port scvc-media-caddy` shows 80 and 443 on `0.0.0.0` only.
   - **WebRTC fallback (code review CR-15):** with UDP 8189 blocked, the player is on HLS within 5 s of the WHEP answer.
7. No secret in the repository; `docker compose up` on a clean VPS with only the `.env` (AC-20).
8. Loopback invariant: `docker compose config` shows `mediamtx` on the bridge network, no `network_mode: host`, no `network_mode: service:mediamtx`, 8554 not published.
9. Process list: `hidepid=2` on `/proc` (a non-root `ps aux` shows no `ffmpeg` line); only this Compose, Tailscale and the OS on the VPS; no login user besides the administrator.
   - **1935 limit (M4, N2):** N test cameras (the largest site's count) behind one outside address all connect, and all reconnect after a simulated drop (the uplink cut, then restored) and after a Deploy of the media stack; from that address, connections beyond `C` and new connections beyond `R` a minute are dropped; the values are recorded in `docs/deploy/media.md`.
   - **MediaMTX config (L4):** `hlsCDNSecret` is empty in the running config (`/v3/config/global/get` from the API).
   - **Logs (L5; delta 2026-11-26):** every service on the `journald` driver (`docker inspect -f '{{.HostConfig.LogConfig.Type}}'`); `systemd-analyze cat-config systemd/journald.conf` shows D2's values; `systemctl list-timers scvc-journal-vacuum.timer` shows it active; after the timer runs, `journalctl -o short-iso --no-pager | head -1` shows no entry older than 90 days; a Caddy access line of an HLS request has no `vt` nor any query string.
   - **Images (L6):** `mediamtx` and `caddy` pinned by digest in `deploy/media/docker-compose.yml`; for the built Caddy, the builder and base images by digest and the `caddy-ratelimit` version exact in `deploy/media/caddy/Dockerfile`, and `docker compose exec caddy caddy list-modules` shows `http.handlers.rate_limit`.
   - **Hardening (L-4; delta 2026-11-26):** `docker inspect` shows `ReadonlyRootfs: true`, the `/tmp` tmpfs and the `PidsLimit`/`Memory` values on both services; `ss -ltn` inside `mediamtx` (or `/v3/config/global/get`) shows RTSP on `127.0.0.1:8554` only; `apiAllowOrigins` is `[]` (or the recorded reason); `wget -qO- http://127.0.0.1:2019/config/` inside `caddy` fails (admin off).
   - **9996/9997 interface (L-3; delta 2026-11-26):** `sudo iptables -S DOCKER-USER` shows the `! -i tailscale0` drop for 9996:9997 and 1935's two rules, once each, before the final `RETURN`.
10. **Q9:** `ffmpeg -buildconf` of the pinned image shows no `--enable-nonfree`; the output is recorded, with the image digest, in `backend/crates/monitoring/docs/media-server.md` (I1; written by S1-I, D16).
11. A Deploy of the EasyPanel stack with the `media` profile: `backup-gate` ok, `api` healthy, `tailscale` up, cameras back Online after the `api`'s restart.
   - **Addresses (code review CR-2):** with `tailscale` started before `api`, `docker network inspect media-link` shows `api` on `172.31.255.2` and `tailscale` inside `172.31.255.4/30`.
   - **Public API (code review CR-19):** after the `media-link` network is enabled, `curl https://api.<domínio>/health` from outside still answers 200 (Traefik still reaches `api` on `default`).
12. **Reboot of the media VPS (code review Medium, security review I-3; delta 2026-11-26):** `sudo reboot`, then, with no manual step: `sysctl net.ipv4.ip_nonlocal_bind` is 1; `docker ps` shows `scvc-mediamtx` and `scvc-media-caddy` up; `docker port scvc-mediamtx` shows 9997 on the Tailscale address; `journalctl -b -u docker` has no `cannot assign requested address`; `sudo iptables -S DOCKER-USER` shows D2's rules once each; from the API, the Control API answers over the tailnet; a test camera publishes again and `cam/<id>` plays.

## D16. Slices and file ownership

One writer per file; `backend-qa` after each backend slice; `security-qa` on the whole of slice 1.

| Slice | Owner | Depends on | Files |
|---|---|---|---|
| S0 | product-owner | this ADR, the user's answers | `backend/crates/monitoring/CLAUDE.md` and `docs/`, the rule B11 in `crates/auth/docs/integration-keys.md`, the spec |
| S1-M | backend-dev A (`Owns: monitoring`) | S0, DBA review of D8.3 | `backend/crates/monitoring/**` except its docs; starts with the skeleton (`lib.rs` exports, gateway trait) so S1-A compiles. Its **first commit** also adds the crate's lines to `backend/Cargo.toml` (`members`, `[workspace.dependencies]`) and updates `Cargo.lock`; it owns those two files until that commit is merged (code review CR-5) |
| S1-U | backend-dev B (`Owns: auth`) | S0 | `backend/crates/auth/src/**` (B11: no `camera:*` or `camera_recording:*` on keys, in `register` and `update`; message by the PO; and `"camera:read"`, `"service_contract:read"`, `"service_statement:read"` in `READ_PERMISSIONS` of `assistant_scope.rs`, D9, Q-P3, ADR 0034 D7; this wave's one owner of that file, code review M3) and, the wave's one owner of `crates/shared_kernel/src/**`, `value_objects/permission.rs` (`KEY_FORBIDDEN_PERMISSION_PREFIXES`, D8.1; code review CR-17) |
| S1-A | backend-dev C (Integration) | S1-M skeleton (its first commit merged) | `backend/app/**`, `backend/Cargo.toml` and `Cargo.lock` (after S1-M's first commit), `openapi.json`, `assistant-operations.txt` (and `mcp`'s copy), `backend/.env.example`, `backend/docs/authorization.md`, `crates/shared_kernel/docs/events.md`, `crates/data_export/docs/contents-and-format.md` |
| S1-I | backend-dev C, after S1-A | S1-A | `deploy/docker-compose.yml`, `deploy/env.example`, `deploy/media/**`, `docs/deploy/easypanel.md`, `docs/deploy/media.md`, and `backend/crates/monitoring/docs/media-server.md` (after S0: the FFmpeg `-buildconf` output with the image digest, and the field-test results, D1, D15 items 5 and 10; code review CR-17) |
| UX | ux-ui-designer | S0 | `frontend/docs/design/**` (camera screens, the player's states, the WebRTC→HLS fallback message, D2) |
| S1-F | frontend-dev | the screens (UX), S1-A merged | `frontend/**` (camera screens, WHEP client, hls.js, CSP, `NEXT_PUBLIC_MEDIA_URL` in the Dockerfile) |
| S1-G | DevOps (CI/CD), its own slice | this ADR; the user's approval of the gate files (and of the approved-copyleft list, if taken) stated in the task | `.github/workflows/license-gate.yml`, `.github/scripts/license-*` (D14), and `backend/deny.toml` (`[licenses] allow` only: the MPL and LGPL identifiers of D14); QA [Security] and Code Review |
| S2 (later) | backend-dev A, then C | slice 1 deployed | D12: recordings, the `motion` service and `/internal/media/motion`, playback, disk report and alert, the recordings-key route and its window, LUKS volume and the unlock unit (S2-I: `deploy/media/**`, the key's Compose secret in `deploy/docker-compose.yml`, `docs/deploy/media.md`) |

Order: S0 → then in parallel: UX (code review CR-16), DBA, and **S1-G** (independent of the camera code) → S1-M and S1-U in parallel → S1-A → S1-I → backend-qa; S1-F after UX and S1-A → frontend-qa → security-qa → the checklist with the user.

**Shared file with ADR 0034 (code review M3, the Maestro's decision 2026-11-25):** this wave, **S1-U is the one owner of `assistant_scope.rs`** and adds all three read permissions to `READ_PERMISSIONS`: `"camera:read"` (D9) and ADR 0034's `"service_contract:read"` and `"service_statement:read"` (its D7). ADR 0034's S1-A doesn't touch the file. #84's S1-A adds the service permissions to `app`'s catalog, and `app`'s test `every_read_permission_is_in_an_assistant_scope_or_never_granted` needs them in the scope, so #84's S1-A is integrated after (or with) S1-U.

**Ready for backend-dev (self-contained scopes):**
- **S1-M** (`monitoring` crate): D3, D4 (decision table and its tests), D5 (token), D6 (watcher, prune; audit without `remote_ip`), D8 (entities, migrations after the DBA review of D8.3, routes, usecases, gateway, export query), D8.6 tests. First commit: the skeleton and the workspace lines.
- **S1-U** (`auth` + kernel): `KEY_FORBIDDEN_PERMISSION_PREFIXES` and its refusal on key `register`/`update`; `camera:read`, `service_contract:read` and `service_statement:read` in the `read` assistant scope (code review M3).
- **S1-A** (`app`): the internal listener and its layers (D4), the viewer-token record before the response (D5), configuration and its startup checks (D9), the mount behind the company-kind gate, jobs, the `CompanyDataSource`, `openapi.json`, `assistant-operations.txt` lines of D9 (list and get `read`).
- **S1-I** (deploy): D2, D15, the FFmpeg check, `docs/deploy/*`.

## Port notes: what changed from the old lineage

| Old ADR / contract | This lineage | Resolution |
|---|---|---|
| Internal listener on `api:8081` | 8081 is `mcp`'s | port 8082, bound to `172.31.255.2` on `media-link` (D2) |
| "API on EasyPanel untouched", sidecar "in the same EasyPanel project" | the API is a service of the Compose stack `deploy/docker-compose.yml` | `tailscale` is a Compose service under profile `media`, on a network `media-link` with `api` only (new: keeps `web`, `mcp`, `rustfs` away from the unauthenticated Control API) |
| All `MEDIA_*` required | production compose must keep deploying before go-live | all-or-none, off by default, like the assistant |
| `infra/media/` and its `README.md` | no `infra/`; deploy files in `deploy/`, operator guides in `docs/deploy/` (pt-BR) | `deploy/media/` and `docs/deploy/media.md` |
| A dev Compose run for checklist step 4 | no Docker on the dev server | run on the media VPS with test cameras, before go-live |
| Request records "as for GET" assumed | non-GET records are written after the response, failures only logged | an explicit exception in the audit layer for the viewer-token route (Q3) |
| No assistant | every operation must be classified for the MCP | list and get `read`, the rest `closed` (Q-P3, decided) |
| Generic 409 `conflict` on a taken name, left open | the convention is `<entity>_name_in_use` | `camera_name_in_use` |
| Company kinds row in `backend/CLAUDE.md` | the table lives in `backend/docs/authorization.md` | there |
| Job lock keys `0x5343_5643_0017/18` | keys come from the job name | job names only |
| `monitoring.camera_stream_events_pruned`, one record | `ActionPerformed` needs an `Actor` with a company; action `<module>.<entity>.<usecase>` | `monitoring.camera_stream_event.prune`, one per company |
| Export through "a `MonitoringCompanyData` adapter" | `data_export`'s `CompanyDataSource` port | an adapter with folder `cameras` |
| H.264 only, Q7 open | Q7 decided | `MEDIA_H265_ENABLED` after the field test; 512 kbps; motion-based deletion in slice 2 |
| Q9 open | decided | accepted on the `--enable-nonfree` check; revisited for a customer's server |
| (new, security review of this port) | | M1 watcher steps all run, kicks first; M2 tailnet policy and network invariants for the unauthenticated Control API; M3 MagicDNS FQDN or IP; M4 per-source limit on 1935 and a call-rate alert; L1 query form's secret in `/v3/rtmp/conns/list`; L2 hex secrets, host-only internal networks; L3 RFC 3339 `expireAt`; L4 `hlsCDNSecret`; L5 log retention and Caddy filter; L6 digests, serve status; I1..I8 |
| Stream events with the IP in the audit | Q-S1 erases the IP after 90 days | IP kept out of the audit (Q-P1, decided) |
| Recordings "on the media disk" | this lineage has RustFS and a daily R2 copy of it | still the media disk; not backed up (Q-P4) |
| The license gate on `main`, MPL/LGPL "reported" | no gate here; `deny.toml` lacks MPL/LGPL; production branch `build/first-round` | ported in slice 1 as S1-G, on pushes to `build/first-round` (then `main`), MPL/LGPL warn only (Q-P6, Q-P10) |
| Spec AC numbers off by one in the old contract (isolation "AC-11", keys "AC-13", infra "AC-19..21") | | cited as the spec has them: AC-12, AC-14, AC-20..AC-22 |
| (new, code review of this port) | | CR-1 status, cooldown and throttle each from their own latest event, serialized per camera; CR-2 `ip_range`; CR-3 `has_audio` on `publish_started`; CR-4 distinct secrets; CR-5 workspace lines in S1-M's first commit; CR-10 NTP and the 30 s margin; CR-11 1935 on IPv4 only; CR-12 `CompanyRemoved` kicks; CR-13 cross-references, `since`, UTC times, D9 rows, `action` 422; CR-15 fallback timeout; CR-16 UX after S0; CR-17 key permission prefixes, kernel owner, results file; CR-18 MediaMTX auth behaviour; CR-19 `/health` |
| `remote_ip` as personal data on a location field not marked | audit rule: every free text a user types is personal | `/location` marked personal |

## Consequences

- (+) Video never crosses the API or EasyPanel; the API keeps every decision (who publishes, who watches, for how long) and records every view start.
- (+) Cameras ship dark: the production stack changes nothing until the `media` profile and the variables are set.
- (+) One integration with the media server (the Control API), self-repairing; status derived, never stale for long.
- (−) A second server to run (the media VPS), a Tailscale tailnet, and one FFmpeg per online camera.
- (−) RTMP in clear (accepted, D11); the path form's leak surfaces (accepted, D3).
- (−) During a Deploy's downtime new views and camera reconnections are refused.
- (−) Recordings are not backed up (Q-P4).
- (−) The recordings disk is encrypted with a key kept off the media server (Q-P9) and fetched automatically at boot (Q-P13 (b)): a snapshot of the media VPS's root disk can fetch it while the real server is silent for more than 15 minutes (alerted, D12); losing the passphrase loses the recordings.
- (−) Every camera holds its last ~25 h in full (Q-P5), ~5.7 GB per camera at 512 kbps.
- **Reversibility:** a new schema and new code; turning the variables off stops the feature without touching data; dropping the schema later is a destructive change that needs the user's approval.

## Answered 2026-11-25

The user answered every question of the proposed version (record: `docs/delivery/decisions.md`, "User decisions (2026-11-25), ADR 0033 and ADR 0034 approved"). Folded above:

- **Q-P1** the camera's IP stays out of the audit of stream events (D6). **Q-P2** no codec field; the H.264 fallback is set in the camera's panel (D7). **Q-P3** the assistant lists and reads cameras with `camera:read`; the rest closed (D9). **Q-P4** recordings only on the media disk, no backup (D12).
- **Q-P5 (changed from the proposal)** motion-less segments kept 24 h before deletion (D12). **Q-P9 (changed)** the recordings disk is encrypted (D12; unlock by Q-P13 below). **Q-P11** 10-minute segments (D12).
- **Q-P6, Q-P10** the license gate is built in slice 1, on pushes to `build/first-round` (and `main` once it is the default), MPL and LGPL warn only (D14, S1-G). **Q-P7** the Control API exception is accepted (D4). **Q-P8** AC-6 reads "no log outside the media server" (D2). **Q-P12** the phrase on an unexpected IP is removed; owners don't see the camera's IP (D11). **Q1** confirmed (D2).

## Answered later on 2026-11-25

- **Q-P13 (changed from the recommendation): automatic unlock**, (b): the media server fetches the disk passphrase from the system server over the private network at boot, because restarts usually happen at night, when recording matters most; the encryption still covers a leaked disk or snapshot. With QA [Security] I5's conditions: single-use window, an alert on every fetch, the passphrase never in the API's environment (D12). The security re-check (H1) showed a root-disk snapshot is a full copy of the media server's identity, so the user is asked to re-confirm (Q-P13 below); D12 is built as (b) with H1's barriers unless the answer is manual. Record: `docs/delivery/decisions.md`, "User decisions (2026-11-25), Funrural withholding competence …, #85 Q-P13".

## Questions for the user

- **Q-P13 (reconfirmação)** Destravar sozinho o disco das gravações. Você escolheu que o servidor de vídeo busque sozinho a senha do disco ao ligar, porque os reinícios costumam ser à noite. A revisão de segurança mostrou um ponto que muda a conta: uma cópia (snapshot) do disco do sistema do servidor de vídeo, feita no provedor, leva junto a identidade dele na rede privada. Quem tiver essa cópia consegue ligá-la, se passar pelo servidor e pedir a senha. Com as proteções que coloquei, isso só funciona se o servidor verdadeiro estiver desligado ou fora da rede por mais de 15 minutos; dois servidores ao mesmo tempo desligam o destravamento automático; e cada abertura e cada entrega da senha avisa o operador na hora. Mesmo assim, a criptografia deixa de proteger sozinha contra um snapshot: a proteção passa a ser essa regra mais os avisos. Opções:
  - (a) **manter o destravamento automático** com essas proteções; se chegar um aviso que ninguém esperava, troca-se a senha e as chaves, e o que foi copiado até ali fica exposto;
  - (b) **voltar ao destravamento manual**: um snapshot nunca abre as gravações, mas depois de cada reinício não se grava até alguém digitar a senha.

  Recomendo (a): o provedor fazer ou vazar um snapshot e alguém ainda derrubar o servidor verdadeiro é bem menos provável do que perder horas de gravação toda vez que o servidor reinicia à noite, e qualquer tentativa aparece no aviso.

## Notes for the PO (not questions for the user)

- **AC-18** (code review CR-14): the rotation's change record carries the rotating user as its **actor**, not in `subject_ids` (D10: the module keeps no user id; `audit` anonymizes the actor on `UserPurged`). AC-18 should be reworded so.
- **The user's answers of 2026-11-25** change these spec items: **AC-4** (the Control API exception, Q-P7), **AC-5 and B1** (no codec field, Q-P2), **AC-6** ("no log outside the media server", Q-P8), **AC-23** (10-minute segments, Q-P11; motion-less segments deleted 24 h after they end, Q-P5), **AC-54** (gate in slice 1, S1-G; the image recorded by hand in `media-server.md`), **Q-A1** dropped (Q-P3), and the slice-2 items of Q-P9 (encrypted recordings disk, its alert) and Q-P13.
- Slice 2 adds the audit action `monitoring.recording.prune_motionless` (counts only) and `"camera_recording:"` to the assistant's `NEVER_GRANTED` (D9, D12).
