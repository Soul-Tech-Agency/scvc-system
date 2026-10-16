# Crate: app

The binary. It builds everything, wires the modules together, and runs what crosses them: the middleware, the outbox dispatcher, the port adapters, and the jobs. It has no business rules: those belong to the modules.

## Structure

```
app/
├── Cargo.toml
├── build.rs           # cargo:rerun-if-changed=migrations
├── sqlx.toml          # create-schemas = ["outbox"], table-name = "outbox._sqlx_migrations"
├── migrations/        # creates outbox.events
└── src/
    ├── main.rs        # startup
    ├── config.rs      # environment variables
    ├── router.rs      # GET /health, GET /permissions, the docs routes, the 404 and 405 fallbacks, and the middleware around the module routers
    ├── server.rs      # the HTTP server: accepts connections, the header-read timeout, and the graceful shutdown
    ├── middleware/    # one file per layer
    ├── dispatcher.rs  # outbox dispatcher
    ├── openapi.rs     # merges the modules' OpenAPI docs
    ├── adapters/      # one file per port adapter
    ├── gateways/      # builds the gateways shared by the routers, subscribers, and jobs (Gateways), and the development file storage
    └── jobs/          # one file per job
```

## Startup

1. Read the configuration from the environment; a missing or invalid required variable stops the startup with a clear message.
2. Create the `PgPool` (at most `DATABASE_MAX_CONNECTIONS` connections, 20 by default and never below 10: the dispatcher's `LISTEN` and every job run's advisory lock each hold one, and the requests need the rest), run `app`'s migrations, then each module's `migrate`.
3. Build the permission catalog: every module's `PERMISSIONS`, concatenated. `GET /permissions` serves it to logged-in users, as codes only (`{ "data": ["company:update", ...] }`); the pt-BR labels live in the frontend.
4. Build the adapters and gateways, each module's router and subscribers, and the merged OpenAPI spec. The gateways shared by several parts are built once, before connecting to the database (`gateways::Gateways`): one `data_export::FileStorage` (the S3 storage, or the local folder in development; see Environment variables), used by `data_export`'s router, subscribers, and jobs; and `fiscal::FiscalGateways` (the NF-e engine and the certificate cipher), used by `fiscal`'s router and the notes-in-processing job.
   - The NF-e engine needs the ICP-Brasil root certificates bundled in `crates/fiscal/certs/icp-brasil` at build time. Without them, production stops the startup with a message saying so; development starts with a warning in the log, without `fiscal`'s routes (they answer 404 `not_found`) and without the notes-in-processing job. `fiscal`'s migrations, subscribers, and the certificate expiry job run either way.
5. Start the dispatcher and the jobs, then serve. On `SIGTERM`, stop accepting requests, finish the ones in progress for at most 30 seconds, then close the connections still open (an upload still arriving or a slow .zip download is cut there), and stop the dispatcher and the jobs.

The server (`server.rs`, hyper's HTTP/1.1 server; the proxy in front speaks HTTP/1.1 to the API, and nothing uses HTTP/2) closes a connection whose request headers don't arrive whole within 10 seconds, so a slow client can't hold connections open. The same 10 seconds also close a connection left idle between two requests, so the proxy's idle timeout for its connections to the API must be shorter; otherwise the proxy may send a request on a connection the API is closing and answer 502.

Hyper answers some malformed requests itself, before the router: a request whose headers pass its size limit (431) and one it can't parse (400). Those answers carry no error body, no `X-Request-Id` and none of the response headers below, and aren't recorded in `RequestHandled`; this is accepted.

How long a request may take once its headers arrived is the Timeout layer's (see Middleware).

**Deploy:**
- Traefik's `serversTransport.forwardingTimeouts.idleConnTimeout` (90 seconds by default) must be below the API's 10-second header-read timeout, e.g., 5 seconds.
- The API's port is never published: only Traefik reaches it, on the internal network. A client that reached the API directly could write its own `X-Forwarded-For` and `CF-Connecting-IP`.
- The orchestrator's stop grace period (the time between `SIGTERM` and `SIGKILL`) must be at least 40 seconds: it covers the 30-second deadline for the connections, plus stopping the dispatcher and the jobs. A job run or a dispatcher batch still in progress is awaited without a bound, so a long one may still meet the `SIGKILL`. That is safe: a job's work and a batch are transactional, so a killed one rolls back and runs again later (an event goes back to the queue, and its subscribers' inboxes make the second delivery harmless).

Run with a command (`requeue-failed`, see Outbox dispatcher; `export-openapi`, see OpenAPI), the binary runs it and exits instead of serving.

Logs use `tracing`. `GET /health` answers 200 when `SELECT 1` works; it sits outside the middleware, so health checks are never audited.

## Environment variables

| Variable | Use |
|---|---|
| `DATABASE_URL` | Postgres |
| `DATABASE_MAX_CONNECTIONS` | optional, the most connections the API opens to Postgres; 20 when unset. At least 10, or the startup stops (see Startup) |
| `BIND_ADDRESS` | where the API listens (e.g., `0.0.0.0:8080`) |
| `APP_ENV` | `development` or `production`. In development, messages go to the log instead of being sent (`notification`), and `auth` also logs codes |
| `APP_NAME` | the system's name in messages to users; required in every environment |
| `ALLOWED_ORIGINS` | comma-separated origins of the frontend, for CORS and the CSRF check |
| `CLIENT_IP_HEADER` | where the client's IP comes from: `x-forwarded-for` (the default) or `cf-connecting-ip` (behind Cloudflare); see the IP of a request under Middleware |
| `TRUSTED_PROXY_HOPS` | how many proxies in front of the API append to `X-Forwarded-For` (1 behind Traefik, 0 when clients connect straight to the API); it picks the address the API trusts, in both `CLIENT_IP_HEADER` modes (see the IP of a request under Middleware). Required in production, where it is set explicitly and the startup stops without it; in development, 0 when unset. A whole number, or the startup stops |
| `CLOUDFLARE_IP_RANGES` | Cloudflare's published ranges (https://www.cloudflare.com/ips/), comma-separated CIDRs; `CF-Connecting-IP` is honored only when the trusted address is in one of them. Required in production with `CLIENT_IP_HEADER=cf-connecting-ip`, with at least one range; `.env.example` holds the current list, to check when Cloudflare changes it. A value that isn't a CIDR, or a range wider than /8 for IPv4 or /16 for IPv6 (`0.0.0.0/0`, `::/1`; Cloudflare's widest are /13 and /29), which would trust the header from far beyond Cloudflare, stops the startup |
| `RUST_LOG` | optional `tracing` filter (e.g., `info`, `app=debug`); `info` when unset. The `.env` is loaded before logging starts, so its value applies |
| `AUTH_CODE_SECRET` | the HMAC secret of access codes: base64 of at least 32 random bytes (e.g., `openssl rand -base64 48`); anything else stops the startup |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM` | sending e-mail (`notification`); required only when `APP_ENV=production` (in development messages go to the log, and these aren't read). `SMTP_PORT` 465 uses implicit TLS; any other port uses STARTTLS |
| `EVOLUTION_API_URL`, `EVOLUTION_INSTANCE`, `EVOLUTION_INSTANCE_TOKEN` | sending WhatsApp through the Evolution API (`notification`); required only when `APP_ENV=production`, where `EVOLUTION_API_URL` must be `https://` or the startup stops. The token is the instance's own, never the global key |
| `CERTIFICATE_KEY` | the AES-256 key that encrypts the companies' A1 certificates in `fiscal`: base64 of exactly 32 random bytes (e.g., `openssl rand -base64 32`); required in every environment, and anything else stops the startup. Losing it means uploading every certificate again |
| `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | the private S3-compatible bucket where `data_export` keeps the companies' export files (`data_export::S3FileStorage`); required in production, where `S3_ENDPOINT` must be `https://` or the startup stops. In development, with none of the five set, the files go to the gitignored folder `backend/.local-storage/` (a warning is logged); with only some set, the startup stops, and `http://` is accepted (e.g., a local MinIO) |
| `S3_SERVER_SIDE_ENCRYPTION` | optional, `true` or `false` (the default): asks the bucket for SSE-S3 (`AES256`) on each upload; turn it on only for a provider that supports it (see Gateways in `crates/data_export/CLAUDE.md`) |

Secrets live only in the environment: EasyPanel in production, a gitignored `.env` in development, with a committed `.env.example` that lists the variables without values. They never go to the database, the repository, a log, or a response.

## Middleware

Around the whole router, `GET /health` and the docs routes included, the response headers layer adds to every response `X-Content-Type-Options: nosniff`, `Cache-Control: no-store` (unless the route set its own `Cache-Control`; a route's `Pragma: no-cache` and a download's `Content-Type` and `Content-Disposition` stay as they are), and, only with `APP_ENV=production`, `Strict-Transport-Security: max-age=63072000; includeSubDomains`. Every response except the development docs (`GET /docs` and `GET /openapi.json`, whose page loads scripts) also gets `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'` and `Cross-Origin-Resource-Policy: same-site`. The downloads keep working: they are attachments the frontend fetches from its own site, which neither header blocks.

From the outermost layer in:

1. **Request id:** a new UUID per request, returned in `X-Request-Id`.
2. **Client IP:** works out the IP of the request once (see the IP of a request below) and puts it in the extensions, where the audit, the rate limit, and `auth` (through `auth::ClientIp`) read it.
3. **Audit:** produces `RequestHandled` (see below).
4. **CORS:** only `ALLOWED_ORIGINS`, with credentials; methods `GET`, `POST`, `PATCH`, and `DELETE`; request headers `Content-Type`, `Authorization`, and `X-Company-Id`; exposes `X-Request-Id` and `Content-Disposition` (the file name of a download). The frontend and the API must be on the same site (e.g., `app.example.com` and `api.example.com`), or the browser won't send the `SameSite=Lax` cookie.
5. **Timeout:** a request that hasn't produced its response in time is canceled and answers 503 `timeout` ("A requisição demorou demais. Tente novamente em instantes."). The time covers everything up to the response's headers; a body streamed after them (the .zip of `GET /company-exports/{id}/download`) is never cut. The limits:
   - 5 minutes for the uploads, whose body may come slowly: `POST /invoices` (up to 7 MB) and `POST /fiscal-profile/certificate`;
   - 3 minutes for the routes that wait for SEFAZ: `POST /invoices/issue`, `POST /invoices/{id}/retry`, and `POST /invoices/{id}/cancel`. The worst case is about 150 seconds: two waits of 30 seconds for a turn to open the certificate, plus 90 seconds at SEFAZ;
   - 30 seconds for every other route.
6. **Rate limit:** at most 20 requests per minute per IP on `/auth`, `/auth/*`, the sign-up (`POST /users`), the request for a contact change (`POST /me/contact-changes`), adding a member (`POST /members`, which tells the person by e-mail and WhatsApp), and the requests to purge a company (`POST /company/purge` and `POST /companies/{id}/purge`, not their `/cancel` routes), the last ones because they send a code, all sharing one budget per IP; above that, 429 `too_many_requests` ("Muitas tentativas. Aguarde um minuto."). An IPv4 client is counted by its address, and an IPv6 client by its /64 network, the block a single home or phone usually gets; an IPv4-mapped IPv6 address (`::ffff:203.0.113.7`) counts as its IPv4 address.
7. **Authentication:** the `session` cookie is checked with `auth::authenticate_session`, and `Authorization: Bearer <key>` with `auth::authenticate_key`. A cookie or key that doesn't authenticate gets 401 `unauthenticated`; for a cookie, the 401 also clears it (`Set-Cookie` with `Max-Age=0`), so a browser holding an ended session can log in again. A request with both uses the key. An `Authorization` header of another scheme (e.g., `Basic` from a proxy) is ignored, as if absent, so the cookie still counts. A request with neither is anonymous.
8. **CSRF:** a request that changes data (any method but `GET`, `HEAD`, and `OPTIONS`) and carries the cookie must have an `Origin` in `ALLOWED_ORIGINS`, or it gets 403 `forbidden`.
9. **Caller and Actor:** puts a `Caller` in the request extensions, with the request id and who is calling, and an `Actor` when there is an active company:
   - an integration: the key's company and permissions, and the company's kind from `party::find_companies`; the `X-Company-Id` header is ignored; a key whose company is removed gets 401 `unauthenticated`;
   - a user with `X-Company-Id`: `party::find_membership` gives the role, the permissions, and the company's kind. When the header can't give an `Actor` (the user isn't a member, or it isn't a UUID), the layer puts the kernel's `CompanyRejection` in the extensions instead, and only the routes that take an `Actor` (company-scoped) answer it: 403 `forbidden` or 400 `bad_request`. Routes that take only the `Caller` (`/me`, `/companies`, `/permissions`, `/auth/*`) ignore the header, so a stale id never locks the user out.
   - Next to an `Actor`, it puts the kernel's `ActorUse`, which the `Actor` extractor sets; the layer copies the `Actor` to the response extensions only when the handler took it.
   - Before running the route, it fills the audit's record slot with who is calling and the company to record (see RequestHandled).
10. **Uploads at once:** each upload (`POST /invoices` and `POST /fiscal-profile/certificate`) holds its body in memory (up to 7 MB), and opening a certificate costs CPU, so at most 8 run at the same time across the server, at most 2 per caller (a user, or an integration key), and at most 4 per company (the `Actor`'s active company, or the key's), so one company's members or keys can't take every slot. A request without a company counts only toward the 8 and, when it has a caller, the 2; an anonymous one only toward the 8. Beyond any of them, 503 `busy` ("Muitos arquivos sendo enviados agora. Tente novamente em instantes.") without reading the body. It runs before the rate limit per user, so a `busy` answer never spends the caller's budget.
11. **Rate limit per user:** after the Caller is known, a budget per user (an integration key counts as one) on two routes: adding a member (`POST /members`), 20 per hour, against adding people in bulk to send them messages; and uploading the A1 certificate (`POST /fiscal-profile/certificate`), 5 per 10 minutes, since opening each file costs CPU. Above that, 429 `too_many_requests` ("Muitas tentativas. Tente novamente mais tarde."). Anonymous requests aren't counted (they get 401). `POST /members` is also under the limit per IP.

The rate limits count in memory, per instance, in sliding windows: a restart forgets them, and with more than one instance each one counts on its own. Running more than one instance needs a shared store for the counters (Postgres or Redis) first. Each limiter keeps at most 100,000 keys (IPs or users): a background task forgets the quiet ones once per window, off the requests' path; when the map is full, a new key first prunes it, and if it is still full, gets the 429 until room frees up, while the keys already known keep their budgets. After a prune that frees nothing, the next second skips pruning, and new keys get the 429 at once, so a flood of new keys doesn't scan the whole map on every request.

Each module's router is mounted behind a check that answers 404 `not_found` when the request has an active company whose kind isn't in the module's `COMPANY_KINDS` (see Company kinds in `backend/CLAUDE.md`). `data_export`'s router is the exception: its routes have no active company, so it is mounted without the check.

`app` sets no request body limit of its own: axum's default (2 MB per extractor) applies, and a module raises it on its own routes (`fiscal`'s uploads take up to 7 MB). A limit added in `app` must never be below a module's.

The handlers take the `Actor` or the `Caller` with the kernel's extractors (see `crates/shared_kernel/CLAUDE.md`). Routes without a company (sign-up, `/auth/*`, the user's own profile, creating a company, listing the user's companies, and the exports of purged companies at `/company-exports`) take the `Caller`. An unknown route answers 404 `not_found` with the error body, and a known route called with a method it doesn't serve answers 405 `method_not_allowed` ("Método não permitido.") with the error body and the `Allow` header.

The IP of a request (for the rate limit, the audit, and `auth`'s sessions) is worked out once, by the Client IP layer, in two steps:

1. **The trusted address**, the one that reached the first proxy in front of the API. With `TRUSTED_PROXY_HOPS` at 0 it is the connection's address, and `X-Forwarded-For` is ignored. With N above 0 it is the Nth address from the right of `X-Forwarded-For`: each proxy appends the address it received the request from, so what the client wrote itself sits to the left and is never taken (every `X-Forwarded-For` header, in order, counts as one list, read from the right without collecting it). With fewer addresses than N, or one that isn't an IP there, the connection's address is used. Set N to the number of proxies that really append (1 behind Traefik): a number too high lets a client choose its own IP, and too low counts every client as the proxy.
2. **The header**, by `CLIENT_IP_HEADER`:
   - `x-forwarded-for`: the trusted address is the client's IP.
   - `cf-connecting-ip`: when the trusted address is in `CLOUDFLARE_IP_RANGES` (the request came through Cloudflare), the client's IP is the value of `CF-Connecting-IP`, which Cloudflare sets; when it isn't, or the header isn't an IP, the trusted address is used. So a client that skips Cloudflare and reaches Traefik directly can't choose its IP with the header. `TRUSTED_PROXY_HOPS` must then make the trusted address Cloudflare's edge address: 1 behind Traefik (Traefik appends the Cloudflare server it received the request from); 0 would take Traefik's own address and count every client as Traefik. With a Cloudflare Tunnel, where the connection comes from the local tunnel daemon and not from a Cloudflare address, use `x-forwarded-for` with 1 hop instead.

An IPv4-mapped IPv6 address is read as its IPv4 address.

### RequestHandled

- The audit layer turns every request into a `RequestHandled`: `request_id`, actor, company, method, route template (`/partners/{id}`, or the raw path when no route matched), route parameters and query string, status, duration, IP, and user agent. It is the outermost layer after the request id and the client IP, so it also sees requests rejected with 401, 403, 404, 429, and 503.
- For `GET`, the event is written before the response goes out, and if the write fails, the request fails with 500. For the other methods, it is written after the response is built, and a failure is only logged, because the change is already recorded by its `ActionPerformed`.
- The actor and company come from a record slot the audit layer puts in the request extensions and reads after the response, which the Caller and Actor layer fills before running the route. So a request cut by the Timeout layer keeps them too. A request rejected before that layer is recorded as anonymous.
- A request whose response never finishes produces no record: one aborted at the shutdown deadline, or one whose client disconnected before the answer (the server drops the request, the audit layer with it).
- For a user, the company is recorded only when the handler took the `Actor` (the kernel's `ActorUse`): a route that takes only the `Caller` (`/me`, `/auth/sessions`, `/auth/contact-changes`, `/company-exports/{id}/download`, `/companies/{id}/purge`, ...) is recorded with no company even when `X-Company-Id` is sent, and so is a request stopped before its handler (e.g., the 404 of a module the company's kind doesn't have).
- The exception is an integration key: its requests are always recorded with the key's company, on routes that take only the `Caller` too, and also when the key's company was removed (401). A leaked key someone probes with then shows in that company's records.
- Request bodies, cookies, codes, tokens, and keys are never recorded.
- `params` is `{ "path": { ... }, "query": { ... } }`, with the values as text (a repeated query parameter becomes a list). Axum runs the router's layers after routing, so the audit layer reads the route template and its parameters itself, also for requests the middleware rejects.
- In `params`, the values of `search` and `document` are recorded as `"[anonymized]"`, keeping the keys. A free-text search or a document can hold personal data of someone the record can never be linked to, so it couldn't be anonymized later. Ids, pagination, and the other filters stay as they came.
- It is written with the kernel's `outbox::enqueue_events`, on its own connection.

## Outbox dispatcher

```sql
CREATE TABLE outbox.events (
  id              UUID PRIMARY KEY,
  event_type      TEXT NOT NULL,
  payload         JSONB NOT NULL,
  sensitive       BOOLEAN NOT NULL DEFAULT false,
  created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
  attempts        INT NOT NULL DEFAULT 0,
  next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  last_error      TEXT,
  failed_at       TIMESTAMPTZ
);

CREATE INDEX events_pending_idx ON outbox.events (created_at, id) WHERE failed_at IS NULL;
```

- Every module's subscribers are registered at startup. The dispatcher only takes event types that have at least one subscriber, so an event published before its subscriber exists waits until it does.
- It wakes up on `LISTEN outbox`, and every 5 seconds as a fallback. Then, while there are events: it opens a transaction, takes up to 20 with `outbox::claim`, hands each one to every subscriber of its type, one after the other, and commits.
- Each subscriber call has 30 seconds. A call that takes longer is canceled and counts as a failure, as does a panic, so a stuck subscriber never holds the batch's row locks for good.
- When all of an event's subscribers succeed, the event is deleted (`outbox::delete`). When one fails, `outbox::retry` records the error and schedules a new attempt with exponential backoff; after the 10th attempt, the event gets `failed_at` and stays in the table to be investigated, with its payload cleared if it is sensitive. A failed event is never deleted automatically.
- An event that fails for good is logged at `error` level, with its id and type. The operator puts failed events back in the queue with the binary's `requeue-failed` command, in the server's console (EasyPanel): `requeue-failed --id <uuid>` for one event, or `requeue-failed --type <EventType>` for every failed event of a type. It calls the kernel's `outbox::requeue`, prints how many events went back, and exits. Sensitive events, whose payload was cleared, never go back: a login code has expired by then anyway.
- A retried event goes to all of its subscribers again; their inboxes make that harmless.
- Logs never include payloads, only the event's id and type.

## OpenAPI

- `openapi.rs` merges every module's `ApiDoc` into one spec, with the API's title and version, its security schemes (`session`: the `session` cookie; `integration_key`: `Authorization: Bearer`), and the `X-Company-Id` header, defined once as the component parameter `XCompanyId`. A module's operations that need an active company reference it (`#/components/parameters/XCompanyId`, added by a `Modify` in the module's `ApiDoc`) instead of declaring the header.
- After the merge, `openapi.rs` adds to every operation but `GET /health` (outside the middleware) a 503 that references the one shared response `#/components/responses/Timeout` (the Timeout layer's 503 `timeout`, with `ErrorBody`), so no module declares it. The two uploads (`POST /invoices` and `POST /fiscal-profile/certificate`) reference `#/components/responses/TimeoutOrBusy` instead, which also covers the 503 `busy` of the uploads at once.
- `export-openapi` writes the spec, pretty-printed, to `backend/openapi.json` and exits. It needs no database or environment variables.
- With `APP_ENV=development`, the API also serves the spec at `GET /openapi.json` and a reference UI (`utoipa-scalar`) at `GET /docs`, outside the middleware. In production neither exists.

## Port adapters

Each adapter implements a module's port by calling another module's public query, in `src/adapters/`.

| Port | Adapter | Calls |
|---|---|---|
| `weighing::PartnerDirectory`, `inventory::PartnerDirectory`, and `finance::PartnerDirectory` | `PartyPartnerDirectory` | `party::find_partners` |
| `inventory::MembershipDirectory` and `weighing::MembershipDirectory` | `PartyMembershipDirectory` | `party::find_membership`, and for `weighing`'s `names`, `party::find_member_contacts` |
| `notification::RecipientDirectory` | `PartyRecipientDirectory` | `party::find_member_contacts`, `party::find_owner_contacts`, and `party::find_user_contacts` |
| `auth::UserDirectory` | `PartyUserDirectory` | `party::find_user_by_contact` |
| `audit::ActorDirectory` | `PartyAuthActorDirectory` | `party::find_user_contacts` and `auth::find_integration_keys` |
| `weighing::ProductCatalog`, `finance::ProductCatalog`, and `fiscal::ProductCatalog` | `InventoryProductCatalog` | `inventory::find_products`; for `weighing`, `measured_in_kilograms` is `unit == "kilogram"` |
| `weighing::HarvestCatalog` and `finance::HarvestCatalog` | `InventoryHarvestCatalog` | `inventory::find_harvests` |
| `finance::StockDirectory` | `InventoryStockDirectory` | `inventory::find_balances` |
| `inventory::CompanyDirectory` and `fiscal::CompanyDirectory` | `PartyCompanyDirectory` | `party::find_companies` (companies not removed) |
| `finance::TicketDirectory` and `fiscal::TicketDirectory` | `WeighingTicketDirectory` | `weighing::find_tickets`; for `finance`, the direction becomes its own `TicketDirection`; for `fiscal`, the plates are the tractor's, then the trailers' |
| `fiscal::FinanceDirectory` | `FinanceOperationDirectory` | `finance::find_sales` (the freight terms `cif`/`fob` become `fiscal`'s `FreightTerms`) and `finance::find_operation_ids` |
| `fiscal::PartnerDirectory` | `PartyPartnerDetails` | `party::find_partner_details` |
| `data_export::CompanyDirectory` | `PartyCompanyDocument` | `party::find_company_document` (also a removed company) |
| `data_export::CompanyDataSource` | one per module, in the order of the .zip: `PartyCompanyData` (`companhia`), `InventoryCompanyData` (`estoque`), `WeighingCompanyData` (`balanca`), `FinanceCompanyData` (`financeiro`), `FiscalCompanyData` (`fiscal`), and `AuditCompanyData` (`auditoria`) | `party::export_company`, `inventory::export_company`, `weighing::export_company`, and `finance::export_company` (everything on page 1); `fiscal::export_company_page` and `audit::export_company_page` (paged) |

`adapters::fiscal_ports(pool)` builds `fiscal::FiscalPorts` and `adapters::company_data_sources(pool)` the sources in that order, so the router and the jobs build them the same way.

```rust
pub struct PartyPartnerDirectory {
    pool: PgPool,
}

#[async_trait]
impl weighing::PartnerDirectory for PartyPartnerDirectory {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(!party::find_partners(&self.pool, company_id, &[partner_id]).await?.is_empty())
    }

    async fn names(&self, company_id: Uuid, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let partners = party::find_partners(&self.pool, company_id, ids).await?;
        Ok(partners.into_iter().map(|p| (p.id, p.name)).collect())
    }
}
```

## Jobs

Each job calls a usecase of its module as `System`. A run takes `pg_try_advisory_lock` with the job's own key on a dedicated connection and skips the run if another instance holds it, so only one instance runs each job at a time. A job first runs one minute after startup, then at its interval (the next run waits the interval after the previous one ends); the audit partitions run at startup, and the certificate expiry first runs at the next 08:00 in Brasília, then every 24 hours. Each run executes in its own task: a panic is caught and logged at `error` level like a failure, the lock is released, and the next run stays scheduled.

| Job | Runs | Calls |
|---|---|---|
| Audit partitions | at startup and daily | `audit`'s `EnsurePartitionsUseCase`: the partitions of the current month and the next two |
| Unconfirmed users | daily | `party`'s `PurgeUnconfirmedUsersUseCase`: users not confirmed within 24 hours |
| Auth cleanup | daily | `auth`'s `CleanUpUseCase`: old codes and sessions |
| Ticket stock | every minute | `weighing`'s `RequestTicketStockUseCase`: tickets whose links are now complete |
| Ticket alerts | every hour | `weighing`'s `AlertAwaitingTicketsUseCase`: tickets more than 24 hours without reaching the stock |
| Notes in processing | every 5 minutes, only when the NF-e gateway started (see Startup) | `fiscal`'s `CheckProcessingInvoicesUseCase`: notes SEFAZ hasn't answered yet |
| Certificate expiry | daily, at 08:00 Brasília time | `fiscal`'s `AlertExpiringCertificatesUseCase`: warns the owners before the A1 certificate expires |
| Scheduled company purges | every minute | `party`'s `StartScheduledCompanyPurgesUseCase`: purge requests whose 24 hours have passed |
| Company exports | every minute | `data_export`'s `BuildCompanyExportsUseCase`: builds the .zip of the exports waiting |
| Expired exports | daily | `data_export`'s `ExpireCompanyExportsUseCase`: deletes the files whose 30 days have passed |
