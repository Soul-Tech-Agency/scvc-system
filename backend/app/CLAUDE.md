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
    ├── middleware/    # one file per layer
    ├── dispatcher.rs  # outbox dispatcher
    ├── openapi.rs     # merges the modules' OpenAPI docs
    ├── adapters/      # one file per port adapter
    ├── gateways/      # builds the gateways shared by the routers, subscribers, and jobs (Gateways), and the development file storage
    └── jobs/          # one file per job
```

## Startup

1. Read the configuration from the environment; a missing or invalid required variable stops the startup with a clear message.
2. Create the `PgPool`, run `app`'s migrations, then each module's `migrate`.
3. Build the permission catalog: every module's `PERMISSIONS`, concatenated. `GET /permissions` serves it to logged-in users, as codes only (`{ "data": ["company:update", ...] }`); the pt-BR labels live in the frontend.
4. Build the adapters and gateways, each module's router and subscribers, and the merged OpenAPI spec. The gateways shared by several parts are built once, before connecting to the database (`gateways::Gateways`): one `data_export::FileStorage` (the S3 storage, or the local folder in development; see Environment variables), used by `data_export`'s router, subscribers, and jobs; and `fiscal::FiscalGateways` (the NF-e engine and the certificate cipher), used by `fiscal`'s router and the notes-in-processing job.
   - The NF-e engine needs the ICP-Brasil root certificates bundled in `crates/fiscal/certs/icp-brasil` at build time. Without them, production stops the startup with a message saying so; development starts with a warning in the log, without `fiscal`'s routes (they answer 404 `not_found`) and without the notes-in-processing job. `fiscal`'s migrations, subscribers, and the certificate expiry job run either way.
5. Start the dispatcher and the jobs, then serve. On `SIGTERM`, stop accepting requests, finish the ones in progress, and stop the dispatcher and the jobs.

Run with a command (`requeue-failed`, see Outbox dispatcher; `export-openapi`, see OpenAPI), the binary runs it and exits instead of serving.

Logs use `tracing`. `GET /health` answers 200 when `SELECT 1` works; it sits outside the middleware, so health checks are never audited.

## Environment variables

| Variable | Use |
|---|---|
| `DATABASE_URL` | Postgres |
| `BIND_ADDRESS` | where the API listens (e.g., `0.0.0.0:8080`) |
| `APP_ENV` | `development` or `production`. In development, messages go to the log instead of being sent (`notification`), and `auth` also logs codes |
| `APP_NAME` | the system's name in messages to users; required in every environment |
| `ALLOWED_ORIGINS` | comma-separated origins of the frontend, for CORS and the CSRF check |
| `CLIENT_IP_HEADER` | where the client's IP comes from: `x-forwarded-for` (the default, for EasyPanel's proxy) or `cf-connecting-ip` (behind Cloudflare) |
| `RUST_LOG` | optional `tracing` filter (e.g., `info`, `app=debug`); `info` when unset. The `.env` is loaded before logging starts, so its value applies |
| `AUTH_CODE_SECRET` | the HMAC secret of access codes: base64 of at least 32 random bytes (e.g., `openssl rand -base64 48`); anything else stops the startup |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM` | sending e-mail (`notification`); required only when `APP_ENV=production` (in development messages go to the log, and these aren't read). `SMTP_PORT` 465 uses implicit TLS; any other port uses STARTTLS |
| `EVOLUTION_API_URL`, `EVOLUTION_INSTANCE`, `EVOLUTION_INSTANCE_TOKEN` | sending WhatsApp through the Evolution API (`notification`); required only when `APP_ENV=production`, where `EVOLUTION_API_URL` must be `https://` or the startup stops. The token is the instance's own, never the global key |
| `CERTIFICATE_KEY` | the AES-256 key that encrypts the companies' A1 certificates in `fiscal`: base64 of exactly 32 random bytes (e.g., `openssl rand -base64 32`); required in every environment, and anything else stops the startup. Losing it means uploading every certificate again |
| `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | the private S3-compatible bucket where `data_export` keeps the companies' export files (`data_export::S3FileStorage`); required in production, where `S3_ENDPOINT` must be `https://` or the startup stops. In development, with none of the five set, the files go to the gitignored folder `backend/.local-storage/` (a warning is logged); with only some set, the startup stops, and `http://` is accepted (e.g., a local MinIO) |
| `S3_SERVER_SIDE_ENCRYPTION` | optional, `true` or `false` (the default): asks the bucket for SSE-S3 (`AES256`) on each upload; turn it on only for a provider that supports it (see Gateways in `crates/data_export/CLAUDE.md`) |

Secrets live only in the environment: EasyPanel in production, a gitignored `.env` in development, with a committed `.env.example` that lists the variables without values. They never go to the database, the repository, a log, or a response.

## Middleware

From the outermost layer in:

1. **Request id:** a new UUID per request, returned in `X-Request-Id`.
2. **Audit:** produces `RequestHandled` (see below).
3. **CORS:** only `ALLOWED_ORIGINS`, with credentials; methods `GET`, `POST`, `PATCH`, and `DELETE`; request headers `Content-Type`, `Authorization`, and `X-Company-Id`; exposes `X-Request-Id` and `Content-Disposition` (the file name of a download). The frontend and the API must be on the same site (e.g., `app.example.com` and `api.example.com`), or the browser won't send the `SameSite=Lax` cookie.
4. **Rate limit:** at most 20 requests per minute per IP on `/auth`, `/auth/*`, the sign-up (`POST /users`), the request for a contact change (`POST /me/contact-changes`), and the requests to purge a company (`POST /company/purge` and `POST /companies/{id}/purge`, not their `/cancel` routes), the last ones because they send a code, all sharing one budget per IP; above that, 429 `too_many_requests` ("Muitas tentativas. Aguarde um minuto.").
5. **Authentication:** the `session` cookie is checked with `auth::authenticate_session`, and `Authorization: Bearer <key>` with `auth::authenticate_key`. A cookie or key that doesn't authenticate gets 401 `unauthenticated`; for a cookie, the 401 also clears it (`Set-Cookie` with `Max-Age=0`), so a browser holding an ended session can log in again. A request with both uses the key. An `Authorization` header of another scheme (e.g., `Basic` from a proxy) is ignored, as if absent, so the cookie still counts. A request with neither is anonymous.
6. **CSRF:** a request that changes data (any method but `GET`, `HEAD`, and `OPTIONS`) and carries the cookie must have an `Origin` in `ALLOWED_ORIGINS`, or it gets 403 `forbidden`.
7. **Caller and Actor:** puts a `Caller` in the request extensions, with the request id and who is calling, and an `Actor` when there is an active company:
   - an integration: the key's company and permissions, and the company's kind from `party::find_companies`; the `X-Company-Id` header is ignored; a key whose company is removed gets 401 `unauthenticated`;
   - a user with `X-Company-Id`: `party::find_membership` gives the role, the permissions, and the company's kind. When the header can't give an `Actor` (the user isn't a member, or it isn't a UUID), the layer puts the kernel's `CompanyRejection` in the extensions instead, and only the routes that take an `Actor` (company-scoped) answer it: 403 `forbidden` or 400 `bad_request`. Routes that take only the `Caller` (`/me`, `/companies`, `/permissions`, `/auth/*`) ignore the header, so a stale id never locks the user out.

Each module's router is mounted behind a check that answers 404 `not_found` when the request has an active company whose kind isn't in the module's `COMPANY_KINDS` (see Company kinds in `backend/CLAUDE.md`). `data_export`'s router is the exception: its routes have no active company, so it is mounted without the check.

`app` sets no request body limit of its own: axum's default (2 MB per extractor) applies, and a module raises it on its own routes (`fiscal`'s uploads take up to 7 MB). A limit added in `app` must never be below a module's.

The handlers take the `Actor` or the `Caller` with the kernel's extractors (see `crates/shared_kernel/CLAUDE.md`). Routes without a company (sign-up, `/auth/*`, the user's own profile, creating a company, listing the user's companies, and the exports of purged companies at `/company-exports`) take the `Caller`. An unknown route answers 404 `not_found` with the error body, and a known route called with a method it doesn't serve answers 405 `method_not_allowed` ("Método não permitido.") with the error body and the `Allow` header.

The IP of a request comes from the header named in `CLIENT_IP_HEADER`, or from the connection's address when the header is missing (no proxy, in development):

- `x-forwarded-for`: its first address. This is safe only while the proxy in front of the API replaces any `X-Forwarded-For` the client sends; check it on every deploy change.
- `cf-connecting-ip`: its value, set by Cloudflare. The server must then accept connections only from Cloudflare (a firewall with Cloudflare's IP ranges, or a Cloudflare Tunnel); otherwise anyone can forge the header and dodge the rate limit.

### RequestHandled

- The audit layer turns every request into a `RequestHandled`: `request_id`, actor, company, method, route template (`/partners/{id}`, or the raw path when no route matched), route parameters and query string, status, duration, IP, and user agent. It is the outermost layer after the request id, so it also sees requests rejected with 401, 403, 404, and 429.
- For `GET`, the event is written before the response goes out, and if the write fails, the request fails with 500. For the other methods, it is written after the response is built, and a failure is only logged, because the change is already recorded by its `ActionPerformed`.
- The actor and company come from the response extensions, where the Caller and Actor layer copies them; a request rejected before that layer is recorded as anonymous.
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
