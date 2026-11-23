# Crate: app

The binary. It builds everything, wires the modules together, and runs what crosses them: the middleware, the outbox dispatcher, the port adapters, and the jobs. It has no business rules: those belong to the modules.

## Structure

```
app/
├── Cargo.toml
├── sqlx.toml          # create-schemas = ["outbox"], table-name = "outbox._sqlx_migrations"
├── migrations/        # creates outbox.events
└── src/
    ├── main.rs        # startup
    ├── config.rs      # environment variables
    ├── middleware/    # one file per layer
    ├── dispatcher.rs  # outbox dispatcher
    ├── openapi.rs     # merges the modules' OpenAPI docs
    ├── adapters/      # one file per port adapter
    └── jobs/          # one file per job
```

## Startup

1. Read the configuration from the environment; a missing or invalid required variable stops the startup with a clear message.
2. Create the `PgPool`, run `app`'s migrations, then each module's `migrate`.
3. Build the permission catalog: every module's `PERMISSIONS`, concatenated, each with its module's `COMPANY_KINDS`, so `party` and `auth` refuse a permission that doesn't apply to the company's kind (board question 36).
4. Build the adapters and gateways, each module's router and subscribers, and the merged OpenAPI spec.
5. Start the dispatcher and the jobs, then serve. On `SIGTERM`, stop accepting requests, finish the ones in progress, and stop the dispatcher and the jobs.

Run with a command (`requeue-failed`, see Outbox dispatcher; `export-openapi`, see OpenAPI), the binary runs it and exits instead of serving.

Logs use `tracing`. `GET /health` answers 200 when `SELECT 1` works; it sits outside the middleware, so health checks are never audited.

## Environment variables

| Variable | Use |
|---|---|
| `DATABASE_URL` | Postgres |
| `DATABASE_MAX_CONNECTIONS` | the pool's maximum connections; optional, 20 by default. The dispatcher, the jobs, and the audit layer each take their own connections, so keep it above the expected concurrent requests plus about 5 |
| `BIND_ADDRESS` | where the API listens (e.g., `0.0.0.0:8080`) |
| `APP_ENV` | `development` or `production`. In development, messages go to the log instead of being sent (`notification`), and `auth` also logs codes |
| `APP_NAME` | the system's name in messages to users |
| `ALLOWED_ORIGINS` | comma-separated origins of the frontend, for CORS and the CSRF check |
| `CLIENT_IP_HEADER` | where the client's IP comes from: `x-forwarded-for` (the default, for EasyPanel's proxy) or `cf-connecting-ip` (behind Cloudflare) |
| `AUTH_CODE_SECRET` | the HMAC secret of access codes; at least 32 random bytes |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM` | sending e-mail (`notification`) |
| `EVOLUTION_API_URL`, `EVOLUTION_INSTANCE`, `EVOLUTION_INSTANCE_TOKEN` | sending WhatsApp through the Evolution API (`notification`); the token is the instance's own, never the global key; the URL is `https`, or `http` only for an internal network host (see Gateways in `crates/notification/CLAUDE.md`) |
| `CERTIFICATE_KEY` | the AES-256 key (32 random bytes, base64) that encrypts the companies' A1 certificates in `fiscal`; losing it means uploading every certificate again |
| `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | the private S3-compatible bucket where `data_export` keeps the companies' export files |

Secrets live only in the environment: EasyPanel in production, a gitignored `.env` in development, with a committed `.env.example` that lists the variables without values. They never go to the database, the repository, a log, or a response.

## Middleware

From the outermost layer in:

1. **Request id:** a new UUID per request, returned in `X-Request-Id`.
2. **Audit:** produces `RequestHandled` (see below).
3. **CORS:** only `ALLOWED_ORIGINS`, with credentials. The frontend and the API must be on the same site (e.g., `app.example.com` and `api.example.com`), or the browser won't send the `SameSite=Lax` cookie.
4. **Rate limit:** at most 20 requests per minute per IP on `/auth/*` and on `POST /users` (sign-up), counting an IPv4 by its full address and an IPv6 by its /64 prefix (an IPv4-mapped IPv6 counts as the IPv4); above that, 429 `too_many_requests` ("Muitas tentativas. Aguarde um minuto.").
5. **Authentication:** the `session` cookie is checked with `auth::authenticate_session`, and `Authorization: Bearer <key>` with `auth::authenticate_key`. A cookie or key that doesn't authenticate gets 401 `unauthenticated`. A request with neither is anonymous.
6. **CSRF:** a request that changes data (any method but `GET`, `HEAD`, and `OPTIONS`) and carries the cookie must have an `Origin` in `ALLOWED_ORIGINS`, or it gets 403 `forbidden`.
7. **Caller and Actor:** puts a `Caller` in the request extensions, with the request id and who is calling, and an `Actor` when there is an active company:
   - an integration: the key's company and permissions, and the company's kind from `party::find_companies`; the `X-Company-Id` header is ignored;
   - a user with `X-Company-Id`: `party::find_membership` gives the role, the permissions, and the company's kind; a user who isn't a member gets 403 `forbidden`, and a header that isn't a UUID gets 400 `bad_request`.

Each module's router is mounted behind a check that answers 404 `not_found` when the request has an active company whose kind isn't in the module's `COMPANY_KINDS` (see Company kinds in `backend/CLAUDE.md`).

The handlers take the `Actor` or the `Caller` with the kernel's extractors (see `crates/shared_kernel/CLAUDE.md`). Routes without a company (sign-up, `/auth/*`, the user's own profile, creating a company, listing the user's companies, and the exports of purged companies at `/company-exports`) take the `Caller`. An unknown route answers 404 `not_found` with the error body, and a known route called with another method answers 405 `method_not_allowed` ("Requisição inválida."), also with the error body.

The IP of a request comes from the header named in `CLIENT_IP_HEADER`, or from the connection's address when the header is missing (no proxy, in development):

- `x-forwarded-for`: its last address, the one the proxy in front of the API appended; the addresses before it came from the client and may be forged. This holds only while exactly one proxy sits in front of the API; check it on every deploy change.
- `cf-connecting-ip`: its value, set by Cloudflare. The server must then accept connections only from Cloudflare (a firewall with Cloudflare's IP ranges, or a Cloudflare Tunnel); otherwise anyone can forge the header and dodge the rate limit on `/auth/*` and `POST /users`.

### RequestHandled

- The audit layer turns every request into a `RequestHandled`: `request_id`, actor, company, method, route template (`/partners/{id}`, or the fixed marker `[unmatched]` when no route matched, never the raw path, which may hold an e-mail or a CPF: decided 2026-11-22, board question 8), route parameters and query string, status, duration, IP, and user agent. It is the outermost layer after the request id, so it also sees requests rejected with 401, 403, 404, and 429.
- For `GET`, the event is written before the response goes out, and if the write fails, the request fails with 500. For the other methods, it is written after the response is built, and a failure is only logged, because the change is already recorded by its `ActionPerformed`.
- The actor and company come from the response extensions, where the Caller and Actor layer copies them; a request rejected before that layer is recorded as anonymous.
- Request bodies, cookies, codes, tokens, and keys are never recorded.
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

CREATE INDEX events_pending_idx ON outbox.events (event_type, created_at, id) WHERE failed_at IS NULL;
```

- Every module's subscribers are registered at startup. The dispatcher only takes event types that have at least one subscriber, so an event published before its subscriber exists waits until it does.
- It wakes up on `LISTEN outbox`, and every 5 seconds as a fallback. Then, while there are events: it opens a transaction, takes up to 20 with `outbox::claim`, hands each one to every subscriber of its type, one after the other, and commits. It keeps going while a batch claimed any row, even when none of them decoded.
- `outbox::claim` receives the event types that have subscribers and filters by them, so it reads `events_pending_idx`:

```sql
SELECT id, event_type, payload FROM outbox.events
WHERE failed_at IS NULL AND next_attempt_at <= now() AND event_type = ANY($1)
ORDER BY created_at, id
LIMIT $2
FOR UPDATE SKIP LOCKED
```
- When all of an event's subscribers succeed, the event is deleted (`outbox::delete`). When one fails, `outbox::retry` records the error and schedules a new attempt with exponential backoff; after the 10th attempt, the event gets `failed_at` and stays in the table to be investigated, with its payload cleared if it is sensitive. A failed event is never deleted automatically.
- An event that fails for good is logged at `error` level, with its id and type. The operator puts failed events back in the queue with the binary's `requeue-failed` command, in the server's console (EasyPanel): `requeue-failed --id <uuid>` for one event, or `requeue-failed --type <EventType>` for every failed event of a type. It calls the kernel's `outbox::requeue`, prints how many events went back, and exits. Sensitive events, whose payload was cleared, never go back: a login code has expired by then anyway.
- A retried event goes to all of its subscribers again; their inboxes make that harmless.
- Logs never include payloads, only the event's id and type.

## OpenAPI

- `openapi.rs` merges every module's `ApiDoc` into one spec, with the API's title and version, its security schemes (`session`: the `session` cookie; `integration_key`: `Authorization: Bearer`), and the `X-Company-Id` header. The header is documented on every authenticated operation except the routes without a company (Middleware, Caller and Actor): `/users`, `/auth/*`, `/me`, `/me/purge`, `/me/purge/cancel`, `/me/contact-changes`, `/companies`, `/companies/{id}/purge`, `/companies/{id}/purge/cancel`, and `/company-exports`. A new route without a company is added to that list in `openapi.rs`; every other route, session-only ones included (`/me/membership`, the owner-only `purge`s, `PATCH /finance/settings`, `/dashboard`), gets the header.
- `export-openapi` writes the spec, pretty-printed, to `backend/openapi.json` and exits. It needs no database or environment variables.
- With `APP_ENV=development`, the API also serves the spec at `GET /openapi.json` and a reference UI (`utoipa-scalar`) at `GET /docs`, outside the middleware. In production neither exists.

## Port adapters

Each adapter implements a module's port by calling another module's public query, in `src/adapters/`.

| Port | Adapter | Calls |
|---|---|---|
| `weighing::PartnerDirectory`, `inventory::PartnerDirectory`, and `finance::PartnerDirectory` | `PartyPartnerDirectory` | `party::find_partners`; `inventory::PartnerDirectory` also uses `party::find_partner_ids_including_removed` |
| `inventory::MembershipDirectory` and `weighing::MembershipDirectory` | `PartyMembershipDirectory` | `party::find_membership` |
| `notification::RecipientDirectory` | `PartyRecipientDirectory` | `party::find_member_contacts` and `party::find_user_contacts` |
| `auth::UserDirectory` | `PartyUserDirectory` | `party::find_user_by_contact` |
| `weighing::ProductCatalog` and `fiscal::ProductCatalog` | `InventoryProductCatalog` | `inventory::find_products` |
| `finance::ProductCatalog` (with `removed`) | `InventoryProductCatalog` | `inventory::find_products_including_removed` |
| `weighing::HarvestCatalog` and `finance::HarvestCatalog` | `InventoryHarvestCatalog` | `inventory::find_harvests` |
| `finance::StockDirectory` | `InventoryStockDirectory` | `inventory::find_balances` |
| `party::StockDirectory` | `InventoryStockDirectory` | `inventory::owner_has_stock` |
| `inventory::CompanyDirectory` and `fiscal::CompanyDirectory` | `PartyCompanyDirectory` | `party::find_companies` |
| `finance::TicketDirectory` and `fiscal::TicketDirectory` | `WeighingTicketDirectory` | `weighing::find_tickets` |
| `fiscal::FinanceDirectory` | `FinanceOperationDirectory` | `finance::find_sales` and `finance::find_operation_ids` |
| `fiscal::PartnerDirectory` | `PartyPartnerDetails` | `party::find_partner_details` |
| `audit::ActorDirectory` | `AuditActorDirectory` | `party::find_member_names` and `auth::find_key_names` |
| `data_export::CompanyDataSource` | one per module: `PartyCompanyData`, `InventoryCompanyData`, `WeighingCompanyData`, `FinanceCompanyData`, `FiscalCompanyData`, and `AuditCompanyData` | each module's `export_company` |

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

Each job calls a usecase of its module as `System`. A run takes `pg_try_advisory_lock` with the job's own key on a dedicated connection and skips the run if another instance holds it, so only one instance runs each job at a time.

| Job | Runs | Calls |
|---|---|---|
| Audit partitions | at startup and daily | `audit`'s `EnsurePartitionsUseCase`: the partitions of the current month and the next two |
| Audit ungroup | at startup only, after the audit partitions and before the dispatcher and the jobs start (lock key `0x5343_5643_0015`) | `audit`'s `UngroupPurgedUsersUseCase`: the records of users and partners purged before 2026-11-22 still grouped under one id (approved by the user 2026-11-22; idempotent, so a later startup finds nothing to do). A failure is logged and the server still starts (decided 2026-11-22); the next startup retries |
| Notification retention | daily (lock key `0x5343_5643_0014`) | `notification`'s `PurgeOldDeliveriesUseCase`: deliveries sent more than 90 days ago |
| Unconfirmed users | daily | `party`'s `PurgeUnconfirmedUsersUseCase`: users not confirmed within 24 hours |
| Auth cleanup | daily | `auth`'s `CleanUpUseCase`: old codes and sessions; then the kernel's `outbox::expire_sensitive`, in its own transaction: every sensitive event whose `expires_at` has passed, with a subscriber or not |
| Ticket stock | every minute | `weighing`'s `RequestTicketStockUseCase`: tickets whose links are now complete |
| Ticket alerts | every hour | `weighing`'s `AlertAwaitingTicketsUseCase`: tickets more than 24 hours without reaching the stock |
| Notes in processing | every 5 minutes | `fiscal`'s `CheckProcessingInvoicesUseCase`: notes SEFAZ hasn't answered yet |
| Certificate expiry | daily, at 08:00 Brasília time | `fiscal`'s `AlertExpiringCertificatesUseCase`: warns the owners before the A1 certificate expires |
| Scheduled user purges | every minute (lock key `0x5343_5643_0016`) | `party`'s `StartScheduledUserPurgesUseCase`: users whose own-account purge was scheduled and is now due |
| Scheduled company purges | every minute | `party`'s `StartScheduledCompanyPurgesUseCase`: purge requests whose 24 hours have passed |
| Company exports | every minute | `data_export`'s `BuildCompanyExportsUseCase`: builds the .zip of the exports waiting |
| Expired exports | daily | `data_export`'s `ExpireCompanyExportsUseCase`: deletes the files whose 30 days have passed |
