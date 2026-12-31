# Crate: app

The binary. It builds everything, wires the modules together, and runs what crosses them: the middleware, the outbox dispatcher, the port adapters, and the jobs. It has no business rules: those belong to the modules.

This file is the index of `app`'s docs: the structure and the environment variables are below, and the rest live in the topic files in `app/docs/`, read only when the task touches their subject.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `app/docs/startup.md` | The startup steps, the HTTP server and its timeouts, the shutdown, the deploy settings (Traefik, grace period), the binary's commands, logs, and `GET /health` | changing `main.rs`, `server.rs`, the wiring of a module, or the deploy |
| `app/docs/middleware.md` | Every layer in order (headers, request id, client IP, audit, CORS, catch panic, timeout, rate limits, authentication, CSRF, Caller and Actor, requests and uploads at once), the company kind check, body limits, the IP of a request, and `RequestHandled` | changing a layer, a route's limits, or what the request records hold |
| `app/docs/outbox-dispatcher.md` | The `outbox.events` table, delivery, retries, failed events, and `requeue-failed` | changing the dispatcher, or registering subscribers |
| `app/docs/openapi.md` | Merging the modules' specs, the shared parameters and responses, `export-openapi`, and the development docs routes | changing `openapi.rs` or the docs routes |
| `app/docs/port-adapters.md` | Every port adapter and the query it calls | adding or changing a port adapter |
| `app/docs/jobs.md` | How jobs run (advisory lock, schedule, panics) and every job | adding or changing a job |

## Structure

```
app/
├── Cargo.toml
├── build.rs           # cargo:rerun-if-changed=migrations
├── sqlx.toml          # create-schemas = ["outbox", "upload"], table-name = "outbox._sqlx_migrations"
├── migrations/        # creates outbox.events and the tables of the files sent in parts (upload.*)
└── src/
    ├── main.rs        # startup
    ├── config.rs      # environment variables
    ├── router.rs      # GET /health, GET /permissions, the docs routes, the 404 and 405 fallbacks, and the middleware around the module routers
    ├── server.rs      # the HTTP server: accepts connections, the header-read timeout, and the graceful shutdown
    ├── middleware/    # one file per layer
    ├── dispatcher.rs  # outbox dispatcher
    ├── outbox_events.rs # what the outbox does on CompanyPurged
    ├── upload_events.rs # what the uploads in parts do on MemberRemoved, UserPurged and CompanyPurged
    ├── openapi.rs     # merges the modules' OpenAPI docs
    ├── adapters/      # one file per port adapter
    ├── gateways/      # builds the gateways shared by the routers, subscribers, and jobs (Gateways): the S3 file storage, the development file storage, and the others
    └── jobs/          # one file per job
```

## Environment variables

| Variable | Use |
|---|---|
| `DATABASE_URL` | Postgres |
| `DATABASE_MAX_CONNECTIONS` | optional, the most connections the API opens to Postgres; 20 when unset. At least 10, or the startup stops (see `app/docs/startup.md`) |
| `BIND_ADDRESS` | where the API listens (e.g., `0.0.0.0:8080`) |
| `APP_ENV` | `development` or `production`. In development, messages go to the log instead of being sent (`notification`), and `auth` also logs codes |
| `APP_NAME` | the system's name in messages to users; required in every environment |
| `ALLOWED_ORIGINS` | comma-separated origins of the frontend, for CORS and the CSRF check |
| `CLIENT_IP_HEADER` | where the client's IP comes from: `x-forwarded-for` (the default) or `cf-connecting-ip` (behind Cloudflare); see the IP of a request in `app/docs/middleware.md` |
| `TRUSTED_PROXY_HOPS` | how many proxies in front of the API append to `X-Forwarded-For` (1 behind Traefik, 0 when clients connect straight to the API); it picks the address the API trusts, in both `CLIENT_IP_HEADER` modes (see the IP of a request in `app/docs/middleware.md`). Required in production, where it is set explicitly and the startup stops without it; in development, 0 when unset. A whole number, or the startup stops |
| `CLOUDFLARE_IP_RANGES` | Cloudflare's published ranges (https://www.cloudflare.com/ips/), comma-separated CIDRs; `CF-Connecting-IP` is honored only when the trusted address is in one of them. Required in production with `CLIENT_IP_HEADER=cf-connecting-ip`, with at least one range; `.env.example` holds the current list, to check when Cloudflare changes it. A value that isn't a CIDR, or a range wider than /8 for IPv4 or /16 for IPv6 (`0.0.0.0/0`, `::/1`; Cloudflare's widest are /13 and /29), which would trust the header from far beyond Cloudflare, stops the startup |
| `RUST_LOG` | optional `tracing` filter (e.g., `info`, `app=debug`); `info` when unset. The `.env` is loaded before logging starts, so its value applies |
| `AUTH_CODE_SECRET` | the HMAC secret of access codes: base64 of at least 32 random bytes (e.g., `openssl rand -base64 48`); anything else stops the startup |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM` | sending e-mail (`notification`); required only when `APP_ENV=production` (in development messages go to the log, and these aren't read). `SMTP_PORT` 465 uses implicit TLS; any other port uses STARTTLS |
| `EVOLUTION_API_URL`, `EVOLUTION_INSTANCE`, `EVOLUTION_INSTANCE_TOKEN` | sending WhatsApp through the Evolution API (`notification`); required only when `APP_ENV=production`, where `EVOLUTION_API_URL` must be `https://` or the startup stops. The token is the instance's own, never the global key |
| `CERTIFICATE_KEY` | the AES-256 key that encrypts the companies' A1 certificates in `fiscal`: base64 of exactly 32 random bytes (e.g., `openssl rand -base64 32`); required in every environment, and anything else stops the startup. Losing it means uploading every certificate again |
| `NFE_SUPPLIER_CNPJ`, `NFE_SUPPLIER_CONTACT`, `NFE_SUPPLIER_EMAIL`, `NFE_SUPPLIER_PHONE`, `NFE_CSRT_PR_HOMOLOGATION_ID`, `NFE_CSRT_PR_HOMOLOGATION_CODE`, `NFE_CSRT_PR_PRODUCTION_ID`, `NFE_CSRT_PR_PRODUCTION_CODE` | optional, the system's supplier on the NF-e of issuers in Paraná, and the secret code (CSRT) the state gave him (`config/technical_supplier.rs`, ADR 0056; formats in The technical supplier in `crates/fiscal/docs/issuing.md`). They never stop the startup: with some of them filled in, each one missing or invalid is logged by name, never by value, and only the notes of Paraná that need it are refused |
| `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | the platform's private S3-compatible bucket, where `data_export` keeps the companies' export files and `tasks` the photos and videos (the kernel's `FileStorage`, built here as `S3FileStorage`; see `crates/shared_kernel/docs/file-storage.md`); required in production, where `S3_ENDPOINT` must be `https://` or the startup stops. In development, with none of the five set, the files go to the gitignored folder `backend/.local-storage/` (a warning is logged); with only some set, the startup stops, and `http://` is accepted (e.g., a local MinIO) |
| `S3_SERVER_SIDE_ENCRYPTION` | optional, `true` or `false` (the default): asks the bucket for SSE-S3 (`AES256`) on each upload; turn it on only for a provider that supports it (see Implementations in `crates/shared_kernel/docs/file-storage.md`) |
| `AWAITING_ALERT_MODE` | how `weighing` alerts tickets awaiting a link (ADR 0009): `hourly` (the default: the old hourly job `ticket_alerts`, and `register` writes no alert rows) or `immediate` (the job `awaiting_alerts` every minute instead, and `register` decides each ticket's alert); any other value stops the startup. `immediate` requires `APP_URL` |
| `FISCAL_RETENTION_PURGE_ENABLED` | optional, `true` or `false` (the default): whether the daily `fiscal` retention job purges expired import data (ADR 0018); any other value stops the startup |
| `SCALE_APP_DOWNLOAD_BASE_URL` | optional, the scale app's folder on the downloads host, the release's `SCALE_UPDATE_BASE_URL` (ADR 0010 Amendment 2: `https://github.com/Soul-Tech-Agency/scvc-system/releases`); `GET /scale-program` reads `<it>/latest/download/download.json` (gateway `HttpScaleProgramHost`: follows at most 3 redirects, each to `https` on the default port of `github.com`, `release-assets.githubusercontent.com`, or `objects.githubusercontent.com` (a constant, not configuration), anything else is 502 with the refused host logged; no credentials, cookies, or company headers; connect 3 s, total 5 s for the whole chain, body up to 16 KiB). Unset or empty: `not_configured`, the host is never called. Set: a plain URL without user, query, fragment, or trailing slash, lowercase host, path of letters, digits, `.`, `_`, `-`, `/`; `https://` (also `http://` in development); anything else stops the startup |
| `ASSISTANT_ISSUER_URL`, `APP_URL`, `MCP_PUBLIC_URL`, `MCP_INTROSPECTION_SECRET` | the AI assistant (#57; `auth::AssistantSettings`, see `crates/auth/docs/assistant.md`): the API's public URL (the OAuth issuer), the frontend's (the consent page), the MCP server's exactly as Claude connects to it (the tokens' audience), and the secret shared with the MCP server (at least 32 characters, e.g. `openssl rand -base64 48`). `APP_URL` is also handed to `notification` (`notification::Settings::app_url`, the link in the awaiting-link messages) whenever it is set, and is required with `AWAITING_ALERT_MODE=immediate`, then `https://` in production. With none of the other three set, the assistant is off, whatever `APP_URL` holds: the OAuth and assistant routes aren't mounted and `sca_` tokens get 401. With only some set, the startup stops; in production the URLs must be `https://` |
| `ASSISTANT_MULTI_COMPANY` | optional, `true` or `false` (the default): `auth::AssistantSettings::multi_company`; with `true` a consent may name several companies, each with its scope (ADR 0005); with `false` more than one gets 422 `invalid` on `companies`. It gates only the creation: turning it off leaves existing multi-company connections working. Anything else stops the startup |
| `ASSISTANT_REDIRECT_URIS` | optional, comma-separated redirect URIs a client may use; Claude's by default (`https://claude.ai/api/mcp/auth_callback`, `http://localhost/callback`, `http://127.0.0.1/callback`) |
| `INVENTORY_BATCH_LOCK_TIMEOUT_MS`, `INVENTORY_BATCH_DEADLINE_MS` | optional, the stock batch routes' bound on each lock wait (3000 when unset) and on the repository's work before the commit, also its `statement_timeout` (10000 when unset; the commit itself is never bounded), in milliseconds (`inventory::BatchLimits`, ADR 0031 D4); 1 to 600000, the lock timeout at most the deadline, or the startup stops |
| `TYPESET_CONCURRENCY` | optional, how many document renders (Typst, `printable_forms`) run at the same time across the API, and the size of their thread pool (`shared_kernel::typeset`, ADR 0035 D8); `typeset::DEFAULT_CONCURRENCY` (2) when unset. A whole number from 1 to 64, or the startup stops. One `Typesetter` is built with it at startup (see `app/docs/startup.md`) |
| `FEATURE_CAMERAS` | optional, `true` or `false` (the default): the live cameras' feature flag (#85, user condition U-3). Off by default, and the user turns it on only after approving the feature. Off: no camera route is mounted (404, as if absent), the internal media listener doesn't start, the jobs Stream watch and Stream event cleanup aren't registered, `GET /permissions` lists no `monitoring` permission (so no member can be given one: 422), the assistant reaches no camera operation, and no `MEDIA_*` is read or checked (the startup needs none of them). `monitoring`'s migrations still run (its tables exist, empty), and its `CompanyRemoved`/`CompanyPurged` subscribers and export source stay registered (they find nothing). On: the cameras follow the `MEDIA_*` rows below. The MCP server reads the same variable (see `backend/mcp/CLAUDE.md`). Anything else stops the startup |
| `MEDIA_INTERNAL_BIND_ADDRESS`, `MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET`, `MEDIA_VIEWER_TOKEN_SECRET`, `MEDIA_PUBLIC_URL`, `MEDIA_RTMP_URL`, `MEDIA_API_URL` | the live cameras (#85, ADR 0033 D9; `config/media.rs`), read only with `FEATURE_CAMERAS=true`. With the flag on and none of these seven set, the cameras are off: no camera routes (404), no internal listener, no stream watch (the migrations, subscribers, export source, camera permissions, and stream event cleanup run anyway); with only some set, the startup stops. `MEDIA_INTERNAL_BIND_ADDRESS`: the internal listener of MediaMTX's authorization (`172.31.255.2:8082`, the API's fixed address on `media-link`), an unspecified address (`0.0.0.0`, `::`) stops the startup in production. The three secrets (MediaMTX's Basic password, the remuxer's password, the viewer tokens' HMAC key): hex of at least 64 characters (`openssl rand -hex 32`), with at least 8 distinct characters and no repeated pattern (`ab` repeated, the same block twice); a value that breaks this stops the startup, and the error names the variable, never the value. `MEDIA_PUBLIC_URL`: the origin only, `https://media.<domínio>`, with no path (a lone trailing `/` is accepted), query, fragment, or user (`https://` in production, also `http://` in development). `MEDIA_RTMP_URL`: `rtmp://<host>:<port>` and nothing else (no user, path, query, or fragment). `MEDIA_API_URL`: the Control API, `http://` with a host in `100.64.0.0/10` or ending in `.ts.net`. Anything else stops the startup |
| `MEDIA_PROXY_URL` | the Tailscale sidecar's HTTP proxy the media gateway uses (`http://tailscale:1055`); with the cameras on, required in production, optional in development |
| `MEDIA_ALERT_URL`, `MEDIA_AUTH_ALERT_PER_MINUTE` | optional: the monitor pinged at `<url>/fail` when the internal route passes `MEDIA_AUTH_ALERT_PER_MINUTE` calls in a minute (600 by default; a positive whole number, or the startup stops), at most once an hour; `https://` in production, or the startup stops |
| `MEDIA_H265_ENABLED` | optional, `true` or `false` (the default): whether H.265 is accepted besides H.264 (ADR 0033 D7); anything else stops the startup |
| `MEDIA_INTERNAL_READER_ENABLED`, `MEDIA_INTERNAL_READER_TOKEN`, `MEDIA_INTERNAL_NETWORKS` | optional, the internal reader principal, off by default (`true` or `false`). When on, its token is required (hex, at least 64 characters, with the same distinct-character and no-repeated-pattern rule as the secrets above), and so is `MEDIA_INTERNAL_NETWORKS`: unset or empty stops the startup. The networks are comma-separated host addresses only (`/32`, `/128`, or a bare address), and they are checked whenever set, even with the reader off: anything wider stops the startup. A token set with the reader off is checked too. Every media secret set (`MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET`, `MEDIA_VIEWER_TOKEN_SECRET`, `MEDIA_INTERNAL_READER_TOKEN`) must differ from the others, or the startup stops |

Secrets live only in the environment: EasyPanel in production, a gitignored `.env` in development, with a committed `.env.example` that lists the variables without values. They never go to the database, the repository, a log, or a response.
