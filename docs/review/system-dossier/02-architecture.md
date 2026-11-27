# 02 — Architecture

Section of the SCVC Sistemas System Dossier (external architecture and domain review).

- **Source analysed:** production lineage at `ed520ad6e` (`origin/build/first-round`, checked out read-only at `/home/dev/projects/scvc-system.wt/dossier`). All paths below are relative to the repository root unless stated.
- **Method:** read-only reading of code, module `CLAUDE.md` files, `docs/`, and static scans (SQL strings without `company_id`, cross-schema table references, frontend import closure → API operations). Nothing was built, run or migrated.
- **Status vocabulary:** IMPLEMENTED (code + tests), PARTIAL, SPEC ONLY, IDEA, NOT STARTED. Work on unmerged branches is labelled **IN PROGRESS — branch X, not in production**.

---

## 1. Repository layout

| Path | What it is | Status |
|---|---|---|
| `backend/` | Rust Cargo workspace (edition 2024, Rust 1.94): modular monolith. `backend/Cargo.toml` `[workspace] members` = `app`, `mcp`, 16 crates under `crates/` | IMPLEMENTED |
| `backend/app/` | The API binary: wiring, middleware, outbox dispatcher, port adapters, gateways, jobs (`backend/app/CLAUDE.md`). Owns only the `outbox` schema (`backend/app/migrations/20261014193222_create_outbox_events.up.sql`) | IMPLEMENTED |
| `backend/crates/<module>/` | One crate per bounded context, layers `enterprise` / `application` / `infra` (`backend/docs/architecture.md`), each with its own `migrations/` and `sqlx.toml` (own Postgres schema) | IMPLEMENTED |
| `backend/crates/shared_kernel/` | Shared types, errors, events, outbox/inbox SQL, value objects; depends on no module | IMPLEMENTED |
| `backend/mcp/` | Separate binary: MCP server for the AI assistant (Claude connector), HTTP-only adapter over the API (`backend/mcp/CLAUDE.md`) | IMPLEMENTED |
| `backend/assistant-operations.txt` | Classification of every OpenAPI operationId for the assistant (476 lines of operations) | IMPLEMENTED |
| `backend/openapi.json` | Merged OpenAPI spec, exported by `app` (`backend/app/docs/openapi.md`); source of frontend types and of the assistant catalog | IMPLEMENTED |
| `frontend/` | Next.js App Router + TypeScript, pnpm, shadcn/ui, TanStack Query, openapi-fetch (`frontend/CLAUDE.md`). 184 `page.tsx` | IMPLEMENTED |
| `desktop/scale-app/` | Windows tray app (Tauri) reading the scale program's DB and posting tickets; its own Cargo workspace (`desktop/scale-app/CLAUDE.md`) | PARTIAL (Windows shell unverified, see §8) |
| `deploy/` | `docker-compose.yml` for EasyPanel (postgres, api, mcp, web, optional rustfs, backup services), `env.example`, `tests/backup-scripts.sh` | IMPLEMENTED |
| `docs/adr/` | ADRs 0001–0026, 0031, 0032 on this lineage (0027–0030, 0033–0035 only on branches, see §10) | — |
| `docs/product/` | Backlog and feature specs (user stories, AC-n) | — |
| `docs/deploy/` | `easypanel.md`, `mcp.md`, `release-scheduled-salary.md` | — |
| `docs/ops/` | `server-setup.md` and two ad-hoc SQL scripts (`farm-grain-merchant-records.sql`, `weighing-stale-kg.sql`) | — |
| `docs/delivery/` | Board, decisions log, delivery log (orchestration record) | — |
| `.github/workflows/` | Only `scale-app.yml` on this lineage. **No backend or frontend CI workflow found** on `origin/main` | NOT FOUND |

---

## 2. Modules (bounded contexts)

Boundary rules (`backend/CLAUDE.md`, "Boundary rules (non-negotiable)"): a module depends only on `shared_kernel`; changes cross modules by events, reads by ports; each module owns one Postgres schema named after it; no cross-module JOIN or FK; only `app` depends on modules.

**Verified in Cargo manifests:** every `backend/crates/*/Cargo.toml` `[dependencies]` lists `shared_kernel` and no other module crate (fiscal additionally depends on external `fiscal-core`/`fiscal-crypto`/`fiscal-sefaz`). `backend/app/Cargo.toml` depends on all 16 crates. `backend/mcp/Cargo.toml` depends on no workspace crate (only axum, reqwest, rmcp, serde, sha2, tokio, …). So **no crate depends on another crate's internals**; the boundary is enforced by Cargo itself.

| Module | Responsibility (one line) | `COMPANY_KINDS` | Source |
|---|---|---|---|
| `party` | Users, companies, members (roles, permissions), partners, partner types, company links | Farm, GrainMerchant | `backend/crates/party/CLAUDE.md` |
| `auth` | Passwordless login (codes), sessions, confirmations, integration keys, the assistant's OAuth server and confirmations; authenticates every request | Farm, GrainMerchant | `backend/crates/auth/CLAUDE.md` |
| `notification` | Sends e-mail (SMTP) and WhatsApp (Evolution API) on behalf of other modules | Farm, GrainMerchant | `backend/crates/notification/CLAUDE.md` |
| `audit` | Request records (every API request, reads included) and change records | Farm, GrainMerchant | `backend/crates/audit/CLAUDE.md` |
| `inventory` | Products, safras, stock ledger per owner/harvest (entries, exits, transfers incl. between companies, adjustments, losses), average cost | Farm, GrainMerchant | `backend/crates/inventory/CLAUDE.md` |
| `weighing` | Scales, tickets, alias linking (scale codes → partners/products/discounts), stock request per ticket, alerts | GrainMerchant | `backend/crates/weighing/CLAUDE.md` |
| `finance` | Accounts, payables/receivables, settlements, grain contracts and fixations, lousa, purchases/sales/withdrawals, input purchases, freight, withholdings, documents, inter-company payments | Farm, GrainMerchant (some features grain-merchant only, enforced only in screens) | `backend/crates/finance/CLAUDE.md`, `backend/docs/authorization.md` |
| `fiscal` | NF-e issued through SEFAZ, received notes (producer note, CT-e), tax rules/profiles, invoice import, A1 certificates | Farm, GrainMerchant | `backend/crates/fiscal/CLAUDE.md` |
| `data_export` | Builds the .zip of a company's data before its purge, keeps it 30 days for the owner | (mounted without kind check) | `backend/crates/data_export/CLAUDE.md` |
| `tasks` | Tasks, (routines, see §2.1), daily sector inspection with observations, photos, videos | Farm, GrainMerchant | `backend/crates/tasks/CLAUDE.md` |
| `staff` | Employees (CLT, PJ, diaristas), employment record, time clock | Farm, GrainMerchant | `backend/crates/staff/CLAUDE.md` |
| `procurement` | Purchase requests, quotes, choice, approval, purchase | Farm, GrainMerchant | `backend/crates/procurement/CLAUDE.md` |
| `drying` | Grain merchant's dryer: cost per saca, drying log per shift | GrainMerchant | `backend/crates/drying/CLAUDE.md` |
| `farming` | Propriedades, talhões, plantios, applications, colheitas, cost per saca | Farm | `backend/crates/farming/CLAUDE.md` |
| `payroll` | Payroll as reported by the accountant, per competência; derived charges, provisions, allocation (ADR 0017) | Farm, GrainMerchant | `backend/crates/payroll/CLAUDE.md` |
| `shared_kernel` | See §3 | — | `backend/crates/shared_kernel/CLAUDE.md` |

Company kind gate: `backend/app/src/middleware/company_kind.rs` `serving(router, kinds)` answers 404 to a module's routes when the active company's kind is not in its `COMPANY_KINDS` (`backend/app/docs/middleware.md`, last paragraphs). Finance's grain-merchant-only features are **not** enforced in the API (backlog #59, `backend/docs/authorization.md`).

### 2.1 Doc/code drift found in modules

- **`tasks` routines:** `backend/crates/tasks/CLAUDE.md` lists `docs/routines.md`, `Routine`/`RoutineRun`, and permissions `routine:*` (present in `tasks::PERMISSIONS`), and `backend/app/docs/jobs.md` lists jobs "Routine runs" (`CreateRoutineRunsUseCase`) and "Daily report" (`SendDailyReportsUseCase`). On this lineage `backend/crates/tasks/src/application/usecases/` has `area, attachment, company_data, daily_report (get only), observation, sector, task` and **no routine usecases**, no routine migration in `backend/crates/tasks/migrations/`, and `backend/app/src/jobs/mod.rs` `all()` registers **neither job**. Status of routines and the sent daily report on production: **SPEC ONLY / NOT FOUND in code** despite being documented. (Consistent with the project memory that some work was lost in a stale lineage.)
- **MCP doc vs classification:** `backend/mcp/CLAUDE.md` says `staff_*`, `audit_*`, `party_member_*` and payment accounts are absent because the API classes them `closed`; `backend/assistant-operations.txt` classes `audit_*` (4) and `party_member_get/list/list_names`, `party_partner_payment_account_get/list` as `full_read` and staff has 5 `full_read` + 9 `write`. The classification file is what the gate enforces (`backend/app/src/assistant_operations.rs`), so for a `full` connection those are reachable. The doc sentence is stale.

---

## 3. `shared_kernel` contents

`backend/crates/shared_kernel/src/` (features in `Cargo.toml`: `postgres`, `http`, `export`, `storage`, `nfe`, `nfe-testing`):

| Area | Content | File |
|---|---|---|
| Caller/Actor | `CallerKind` (Anonymous, User(id), Integration(id), System; an assistant is a User caller carrying `with_assistant_connection`), `Caller` (`require_user`), `Actor` (company id, owner flag, permissions; `require(permission)`, `require_owner()`, `system(request_id, company_id)`), `AssistantConfirmation` extension | `src/actor.rs` |
| Errors | `DomainError` (`Invalid{field}`, `Rule{code}`), `RepositoryError` (`Conflict`, `Unexpected`), `UseCaseError` (Domain, Repository, Unauthenticated, Forbidden, FieldRule, ForbiddenBecause, StockShortfall, NotFound, …), `StockShortfall` | `src/error.rs` |
| HTTP | Extractors `Actor`, `Caller`, `ApiPath`, `ApiQuery` (`impl FromRequestParts`), `CompanyRejection`, `ActorUse`, error bodies (`company_required`, etc.) | `src/http.rs` |
| Pagination | `PageRequest`, `Page<T>`, `PageMeta` | `src/pagination.rs` |
| Events | Event structs per publishing module (`events/{audit,auth,data_export,farming,finance,fiscal,inventory,party,procurement,staff,weighing}.rs`), `EventEnvelope`, `EventSubscriber`; catalog of 63 events in `docs/events.md` | `src/events/` |
| Outbox/inbox | `postgres::outbox::{enqueue, enqueue_events, claim, delete, retry, requeue}`, `postgres::inbox::{record, contains}` | `src/postgres/` |
| Money | Integer cents; `MONEY_CAP_CENTS` = R$ 100 bilhões; `capped_money(field, cents)` | `src/value_objects/money.rs` |
| Quantities | **No shared quantity type**: quantities are `i64` in the product unit's smallest unit (grams, ml, units), defined by `inventory` (`backend/crates/inventory/CLAUDE.md`, "Quantities") | — |
| Value objects | `Document` (CPF/CNPJ, `root()`), `Phone`, `Email`, `Address`, `Channel`, `CompanyKind`, `PartnerType`, `Permission` + `OWNER_GRANTED_PERMISSIONS` (`shared_account:use`), `MovementKind`, `TicketStockKind`, `TransferPurpose`, `LoginCodePurpose` | `src/value_objects/` |
| Other | `calendar`, `clock`, `retention`, `file_key`, `text::normalize_for_search`, `export` (CSV/zip entries), `storage` (`FileStorage` trait, memory fake, media types), `nfe` (XML signature verification, access key, c14n) | `src/*` |

Postgres helpers: there is no generic repository/tenant helper; each repository writes its own SQL with bind parameters.

---

## 4. How modules talk to each other

| Mechanism | How | Evidence |
|---|---|---|
| **Events (writes across modules)** | Transactional outbox: usecase builds `EventEnvelope`, repository calls `outbox::enqueue` in the same transaction as the change; table `outbox.events` (`id, event_type, payload JSONB, sensitive, attempts, next_attempt_at, last_error, failed_at`). `app/src/dispatcher.rs` delivers at least once (LISTEN + polling, retries, failed events, `requeue-failed` command). Subscribers (69 `impl EventSubscriber for` found in `crates/`) call their own usecase as `Actor::system(request_id, company_id)`; idempotency through each module's `<schema>.inbox` table and `inbox::record` in the same transaction | `backend/docs/events-and-queries.md`, `backend/app/docs/outbox-dispatcher.md`, `backend/crates/shared_kernel/src/postgres/` |
| **Ports (reads across modules)** | Consumer declares an `#[async_trait]` port in `application/ports/`; provider exposes read-only `application/queries/` functions taking an explicit `company_id`; `app/src/adapters/*.rs` (43 adapter files, e.g. `party_partner_directory.rs`, `inventory_stock_directory.rs`, `finance_operation_directory.rs`) implement the port by calling the provider's query | `backend/docs/events-and-queries.md`, `backend/app/docs/port-adapters.md` |
| **Gateways** | External services (SMTP, Evolution, SEFAZ, S3 `FileStorage`, scale-program host) built once in `app/src/gateways/` | `backend/app/CLAUDE.md` |
| **Direct calls** | None between module crates (impossible without a Cargo dependency). `app` calls module public queries directly in middleware (e.g. `party::find_membership`, `auth::authenticate_*`, `auth::claim_confirmed_item`, `finance::find_title_partner_id`, `staff::find_employee_partner_ids`) | `backend/app/src/middleware/caller.rs`, `assistant_confirmation.rs` |
| **Shared DB reads** | One Postgres database, one DB role (`scvc`) for every schema; **no per-schema GRANTs and no row-level security** (no `GRANT`/`CREATE ROLE`/`CREATE POLICY` in any backend `.sql`). The schema-per-module boundary is a convention enforced by code review. Scan of all non-test SQL for references to another module's schema found **one exception in production code**: `backend/app/src/adapters/inventory_stock_directory.rs` `InventoryStockDirectory::is_reversed` queries `inventory.movements` directly from `app` (no `company_id`, by design: documented in its doc comment as a boolean for an id finance already holds). The other cross-schema hits are in `app/src/adapters/testing.rs`, which is `#[cfg(test)]` (`app/src/adapters/mod.rs`) | static scan |

---

## 5. Company separation (multi-tenancy)

### 5.1 Model

- Shared database, shared schemas, **application-level isolation only**: every company-owned table has `company_id`; usecases filter by `actor.company_id()`, never by a company id from the request (`backend/docs/authorization.md`, "Authorization").
- No Postgres RLS, no per-tenant schema or role (see §4).

### 5.2 Enforcement path (request → repository)

1. **Authentication** — `backend/app/src/middleware/authentication.rs` `authenticate`: `session` cookie → `auth::authenticate_session`; `Authorization: Bearer <id>.<secret>` → `auth::authenticate_key`; `Bearer sca_…` → `auth::authenticate_assistant_token`, only with `X-Mcp-Secret == MCP_INTROSPECTION_SECRET` (constant time) and resource == `MCP_PUBLIC_URL` (functions in `backend/crates/auth/src/infra/database/queries.rs`).
2. **CSRF** — `middleware/csrf.rs`: cookie writes need `Origin` in `ALLOWED_ORIGINS`.
3. **Company context** — `backend/app/src/middleware/caller.rs` `identify` → `active_company`:
   - user: header `X-Company-Id` (parsed UUID) → `party::find_membership(pool, company_id, user_id)` (`backend/crates/party/src/infra/database/queries.rs`), SQL `… FROM party.members m JOIN party.companies c … WHERE m.company_id = $1 AND m.user_id = $2 AND m.deleted_at IS NULL AND c.deleted_at IS NULL` → `Actor` with role, permissions, kind; not a member → `CompanyRejection::NotAMember` (403), malformed → 400;
   - integration key: the key's own company, `X-Company-Id` ignored;
   - assistant token: header must name exactly one of the connection's active companies (`pick`, `assistant_company_header`), then membership is re-read.
4. **Extractor** — `backend/crates/shared_kernel/src/http.rs` `impl FromRequestParts for Actor`: company-scoped handlers cannot run without an `Actor` (403/400/401/`company_required`).
5. **Kind gate** — `middleware/company_kind.rs` `serving`.
6. **Usecase** — e.g. `backend/crates/party/src/application/usecases/partner/get.rs` `handle`: `actor.require("partner:read")?` then `find_by_id(actor.company_id(), request.id)`.
7. **Repository SQL** — e.g. `backend/crates/party/src/infra/database/partner_repository.rs` `find_by_id`: `WHERE p.company_id = $1 AND p.id = $2 AND p.deleted_at IS NULL`.
8. **Ports** — adapters pass `company_id` explicitly; providers "always filter by the `company_id` it receives" (`backend/docs/events-and-queries.md`).

### 5.3 Where it could leak — scan results

Static scan of every non-test SQL string referencing `<schema>.<table>` without the text `company_id`: **288 hits** (auth 59, party 40, finance 63, weighing 27, fiscal 24, procurement 18, inventory 9, tasks 8, drying 8, data_export 7, audit 7, shared_kernel 5, farming 5, notification 4, staff 2, app 2). Triage by pattern (sampled, not every hit read):

| Pattern | Examples | Assessment |
|---|---|---|
| Child-table reads/deletes keyed by a parent id already loaded company-scoped | `finance.installments WHERE title_id = ANY($1)` (`title_repository.rs`), `procurement.quotes WHERE request_id = ANY($1)`, `weighing.ticket_products WHERE ticket_id = ANY($1)`, `fiscal.sefaz_answers WHERE invoice_id = ANY($1)` | Safe if the parent ids come from a company-filtered query (the observed pattern). No defence in depth |
| Lock-then-act by id | `drying/.../dryer_repository.rs` `purge`: `SELECT … WHERE company_id = $1 AND id = $2 FOR UPDATE` then `DELETE FROM drying.dryers WHERE id = $1` | Safe: company checked under lock first |
| `count(*)` with dynamic `WHERE` appended (`QueryBuilder`) | `finance.contracts`, `inventory.movements m`, `audit.request_records` (`push_filter` adds `WHERE company_id = …`) | False positives of the scan; company filter is pushed at runtime |
| User-level (no company) data | `auth.sessions`, `auth.login_codes`, `party.users` | By design |
| Cross-company by design | `finance.intercompany_payments WHERE id = $1 FOR UPDATE`, `finance.sharing_links WHERE id = $1` (`intercompany_repository.rs`, `sharing_repository.rs`); `inventory` transfers between companies; `app` `is_reversed` | Intentional; guarded in usecases (owner of both companies / same document root / membership checks) |
| Jobs (System actor, all companies) | `weighing.ticket_alerts` scans (`ticket_alerts.rs`), `fiscal.invoice_imports` expiry delete, `finance.document_idempotency` cleanup, `data_export` building | Expected cross-company; correctness relies on each row carrying its own `company_id` when it publishes events or sends messages |

**No query was found that returns another company's data to a user request**, but the review was sampling-based; the absence of RLS means any future missed filter is a direct leak. Known and documented exposures:

1. **Inter-company transfer lines expose the other company's ids** — `GET /movements` and `GET /movements/{id}` return the other company's line with its `product_id`, `owner_id`, `harvest_id` (open "Pending" item 2 in `backend/crates/inventory/CLAUDE.md`). Data export omits them; the API does not.
2. **Inter-company features** (by design, guarded): company links farm↔cerealista (`backend/crates/party/docs/company-links.md`, ADR 0002: read only by a member of both companies), sharing links and payments with another company's account (`backend/crates/finance/docs/sharing-links.md`, `intercompany-payments.md`, ADR 0025: owner of both; only names cross), stock transfers between companies of the same owner (`backend/crates/inventory/docs/transfers-and-reversals.md`: same document root, membership in the destination via `MembershipDirectory`).
3. **Background jobs** run as `System` (passes every permission check, `backend/docs/authorization.md`) across all companies (§9). Isolation there is per-row, not per-caller.
4. **Exports** — `data_export` reads each module through `export_company(company_id)` adapters (`app/src/adapters/*_company_data.rs`); downloads are limited to `requested_by` (`company_export_repository.rs`, `WHERE id = ANY($1) AND requested_by = $2 AND status = 'ready'`).
5. **Audit records without company** (sign-up, login) are planned to be visible only to platform admins, which do not exist yet (`backend/crates/audit/CLAUDE.md` Pending 1).
6. **MCP layer** — see §7.5: company chosen by the model per call, checked twice (MCP and API).
7. **Rate limits in memory, per instance** (`backend/app/docs/middleware.md`): not an isolation leak, but a second instance would split budgets.

---

## 6. Auth, users, roles and permissions

| Topic | What exists | Status | Evidence |
|---|---|---|---|
| Login | Passwordless: `POST /auth/codes` (e-mail or phone) → 6-digit code by e-mail or WhatsApp (event `LoginCodeRequested` → `notification`); `POST /auth/sessions` with contact + code → session cookie. Uniform 202 to prevent enumeration. Codes: HMAC-SHA256 with `AUTH_CODE_SECRET`, 10 min, single use, 5 tries per code, 1/min and 5/h per destination, 20 codes and 20 wrong tries per user per 24 h | IMPLEMENTED | `backend/crates/auth/docs/login-and-sessions.md`, `codes-and-security.md` |
| Sign-up | `POST /users` (party) → `UserRegistered` → `auth` sends `SignUp` code → confirming logs in | IMPLEMENTED | same |
| Sessions | `auth.sessions`: token stored as SHA-256, 30 days, never extended; list/end one/end all; ended on contact change and user removal | IMPLEMENTED | `login-and-sessions.md` |
| TOTP / 2FA | **None for normal users.** TOTP only designed for a platform admin (ADR 0014, accepted 2026-11-05). No `/admin` or `grant-admin` code found in `backend/app/src`, `crates/auth/src`, `crates/party/src` | SPEC ONLY | `docs/adr/0014-platform-admin.md` |
| Roles | `Role` = `Owner` or `Restricted` per membership; owner has every permission; at least one owner per company (`last_owner`) | IMPLEMENTED | `backend/crates/party/docs/companies-and-members.md` |
| Permissions | `resource:action` strings; each module exports `pub const PERMISSIONS`; `app` concatenates them into the catalog served by `GET /permissions` (labels in frontend). Counts: finance 64, fiscal 17, weighing 14, party 13, tasks 13, farming 12, inventory 11, drying 10, procurement 9, staff 6, auth 4, payroll 3, audit 2, data_export 0, notification 0 (~178). `shared_account:use` only grantable by an owner | IMPLEMENTED | `backend/crates/*/src/lib.rs`, `backend/docs/authorization.md` |
| Checking | In each usecase: `actor.require("x:y")?` / `actor.require_owner()?` / `caller.require_user()?` (`shared_kernel/src/actor.rs`); handlers never check. The assistant gate additionally pre-checks the permission parsed from each operation's documented 403 | IMPLEMENTED | `backend/docs/authorization.md`, `backend/app/docs/middleware.md` item 14 |
| Integration keys | Per company, `<id>.<secret>` (32 random bytes, SHA-256 stored), fixed permission list, never owner, never `integration_key:*` nor payment-account writes | IMPLEMENTED | `backend/crates/auth/docs/integration-keys.md` |
| Assistant OAuth | Authorization code + PKCE S256, CIMD clients on an allow-list, consent page in frontend (`/conectar-assistente`), access `sca_` 1 h, refresh `scr_` 30 days with rotation and reuse detection; per-company scope `read` or `full` (`partners_titles` retired); multi-company behind `ASSISTANT_MULTI_COMPANY` | IMPLEMENTED | `backend/crates/auth/docs/assistant.md`, ADR 0001/0004/0005 |
| Owner-only actions | company remove/purge, `update_assistant`, sharing links, purge of any entity (`purge` has no permission) | IMPLEMENTED | `backend/docs/authorization.md`, party docs |

---

## 7. MCP / AI-assistant layer

### 7.1 Components

- `backend/mcp/` (binary `mcp`, port 8081): Streamable HTTP, stateless (`rmcp`). Introspects every `sca_` token at `POST {API_INTERNAL_URL}/oauth/introspect` on every request (only a negative cache, 60 s). Calls the API over HTTP with the member's token + `X-Mcp-Secret` + `X-Company-Id` (`backend/mcp/CLAUDE.md`).
- API side: class gate `backend/app/src/assistant_gate.rs` (`admits`, `check_member`, `check_write`), operation table `backend/app/src/assistant_operations.rs` (built from embedded spec + `assistant-operations.txt`, fail closed), confirmation gate `backend/app/src/middleware/assistant_confirmation.rs` (`gate`), rate limit `middleware/assistant_rate_limit.rs`, confirmations store in `auth` (`backend/crates/auth/src/infra/confirmations.rs` `claim_confirmed_item`, `finish_confirmed_item`; hashing in `backend/crates/auth/src/enterprise/entities/assistant_confirmation.rs` `canonical`, `item_sha256`, `batch_sha256`, `batch_sha256_with_summary`).

### 7.2 MCP tools

`whoami`, `list_companies`, `list_read_operations`, `read` (all connections); for a company consented `full`: `list_operations`, `describe_operation`, `preview_write`, `apply_confirmed`, `attachment_upload_link` (`backend/mcp/src/attach.rs`); legacy `party_preview_partners`, `finance_preview_titles` (`backend/mcp/src/writes.rs`) for old `partners_titles` connections. Tool list built in `backend/mcp/src/tools.rs` `tools()`.

### 7.3 Operation classes

Classes (header of `backend/assistant-operations.txt`): `read` (any scope), `full_read` (full only), `internal` (MCP plumbing), `write_pt` (partners/titles legacy scope + full), `write` and `write_s` (sensitive, own enricher; full only), `purge` (always refused: "O assistente não apaga nada de forma definitiva…"), `closed` (always refused). Totals: read 126, full_read 41, internal 4, write_pt 4, write 135, write_s 18, purge 21, closed 127 = 476 operations. A route without a line → 403 (fail closed). A sensitive write without its enricher stays `closed` (test `a_sensitive_write_without_its_enricher_stays_closed_until_its_slice` in `assistant_operations.rs`). The complete list is in Annex B.

### 7.4 Preview → confirm flow and binding

1. `preview_write` (MCP, writes nothing in modules): validates items `{operation_id, path_params, query?, body?}` against the OpenAPI schema, reads each edited record for `before` values and binds the read `version` into the body, runs enrichers (soft/physical removal lines, negative-balance lines, NF-e preview via `POST /invoices/issue/preview`, settlement totals, employee filters), builds per-item `summary` lines, then **registers the batch** at `POST /assistant/confirmations`.
2. API registration: `assistant_gate::check_write` on each item (scope, write class, no percent-encoded path params, body/no-body, ADR 0004 Decision 7 deny rules: own connection only, cannot enable assistant, cannot create owners or grant `member:*`, NF-e needs `document_sha256`, environment only homologation), plus the member's permission parsed from the operation's 403 (`app/src/fixtures/assistant-requirements.txt`). `auth` stores `auth.assistant_confirmations` + `auth.assistant_confirmation_items`.
3. Binding stored server-side:
   - token `scc_` + 256 random bits, stored as SHA-256, shown once;
   - owner = member + company + connection;
   - `item_sha256` = SHA-256 of canonical JSON `{method, path (with query), body}`;
   - `batch_sha256` = SHA-256 of the ordered item hashes, **plus the summary lines** when present;
   - `expires_at` = 10 minutes;
   - item state machine `pending → running → done|failed` (conditional UPDATE), at most 100 items.
4. `apply_confirmed` (MCP `writes.rs` `apply_confirmed`): takes the preview's `apply` object `{company_id, confirmation, items}` unchanged, recomputes the batch hash, sends each item with header `Assistant-Confirmation: <token>; item=<i>; batch=<sha256>`.
5. API on each write (`assistant_confirmation::gate` → `auth::claim_confirmed_item`): wrong owner → 404; expired → 409 `confirmation_expired`; batch hash differs, unknown index, or **the actual request (method, path+query, body) hashes to a different `item_sha256`** → 409 `confirmation_changed`; done/failed → replay stored summary, never re-run; running < 2 min → `confirmation_running`; ≥ 2 min → `confirmation_unconfirmed`. Then the route runs normally, including its usecase permission check, and `finish_confirmed_item` stores only `{data:{id}}` or `{error:{code,message}}`.
6. Production NF-e (issue/retry/cancel not in homologation): confirmation marked `approval: required`; writes answer 409 `confirmation_awaiting_approval` until the member approves on the screen (`/assistente/aprovar`, session-only routes `POST /assistant/confirmations/{id}/approve|refuse`).

**What prevents applying something different from the preview:** the per-item hash comparison against the real HTTP request and the batch hash (including the summary text), owner binding, 10-min expiry, single-use items, and `version` (optimistic concurrency) bound into the body. **What it does not prevent:** the member sees the preview only through the LLM's relay of the `summary` (except production NF-e, approved on the system's own screen). A model that misrepresents the preview to the member is not technically prevented; the API only guarantees that what is applied equals what was registered.

### 7.5 Company selection

- Introspection returns `companies: [{company_id, scope}]`; every tool takes `company_id` (required on writes even with one company; optional on reads only with exactly one). A company outside the list → refusal; the `apply` object carries `company_id` and an apply for another company is refused (`backend/mcp/CLAUDE.md`, "Companies").
- API re-checks: `X-Company-Id` must appear exactly once, be a UUID, and match an active company of the connection (`caller.rs` `assistant_company_header`, `pick`); membership is re-read; confirmations are bound to the company.
- Server instructions tell the model to use only the company the member named and never copy writes across companies (MCP server instructions); this is a prompt-level control, the technical control is the per-company scope + header check.
- Employees' data: outside `full` scope the MCP filters employee partners out of reads (`GET /assistant/employees`) and the API refuses writes touching employees (A5); in `full`, staff and employee data are reachable.
- Minimization: list answers drop document/phone/email/address; token-shaped values block an answer; `*payment_account*` fields dropped.
- Limits: 60 calls/min per member and per company; 300 write items/h per member and per company (API counter is authoritative), in memory.

---

## 8. Desktop scale app

- **What:** Windows tray app (Tauri 2, `desktop/scale-app/app/src-tauri`) that reads a scale program's local database read-only (adapter `crates/source-bj` for brand BJ), keeps a durable SQLite queue, and sends finished tickets (`desktop/scale-app/CLAUDE.md`; spec `docs/product/features/scale-app.md`; ADR 0006).
- **How it talks to the backend:** `POST /tickets` (weighing) with an **integration key** (`Authorization: Bearer <id>.<secret>`) stored in Windows Credential Manager (`crates/secrets` `CredentialSecretStore`); company comes from the key. Idempotency via an `event_id` created once at enqueue and reused on retries (`docs/queue.md`). Contract tests read `backend/openapi.json`. The API serves `GET /scale-program` (download metadata from GitHub releases, `SCALE_APP_DOWNLOAD_BASE_URL`, gateway `HttpScaleProgramHost`).
- **Status:** core, secrets, shell, BJ adapter: IMPLEMENTED (tests in default members). Tauri shell and screens: PARTIAL, "unverified until the Windows CI job (D4) builds them"; updater pubkey/endpoints and icons pending; BJ adapter assumptions pending scale facts (`desktop/scale-app/CLAUDE.md`, Pending).

---

## 9. Deploy, migrations and background jobs

- **Topology** (`deploy/docker-compose.yml`, EasyPanel Compose service, Git source): `postgres` (16, TZ America/Sao_Paulo), `api` (backend `Dockerfile` target `api`, :8080), `mcp` (target `mcp`, :8081), `web` (Next.js, :3000, `NEXT_PUBLIC_API_URL` build arg), optional `rustfs` (S3-compatible, profile), `backup-role`, `backup` and `backup-files` (encrypted daily copies to Cloudflare R2), and `backup-gate`. Nothing published on the host; EasyPanel's proxy (Traefik) routes by domain. Containers hardened (`no-new-privileges`, `cap_drop: ALL`, non-root uid 10001).
- **Image:** `backend/Dockerfile` multi-stage, `cargo build --release --locked -p app -p mcp`, runtime `debian:bookworm-slim`.
- **Migrations at startup: yes.** `backend/app/docs/startup.md` step 2: create the pool, run `app`'s migrations, then each module's `migrate` (each module's own `_sqlx_migrations` in its schema). The compose makes `api` wait for `backup-gate` (a one-shot dump on every deploy) to exit 0 before starting and migrating.
- **Single instance assumed:** rate limits and caches are in memory; jobs use Postgres advisory locks (`backend/app/src/jobs/mod.rs` `run_once`, `pg_try_advisory_lock`).
- **Secrets:** environment only (EasyPanel); full variable list in `backend/app/CLAUDE.md`.
- **Jobs registered** (`backend/app/src/jobs/mod.rs` `all`): `audit_partitions` (startup + daily), `unconfirmed_users` (daily), `auth_clean_up` (daily), `ticket_stock` (1 min), `ticket_reposts` (1 min, first 5 min), `ticket_alerts` (hourly) **or** `awaiting_alerts` (1 min) per `AWAITING_ALERT_MODE`, `certificate_expiry` (daily 08:00), `scheduled_company_purges` (1 min), `company_exports` (1 min), `expired_exports` (daily), `expired_documents` (daily 03:00), `salary_launch` (daily 00:05 + at startup). When the NF-e gateway started: `notes_in_processing` (5 min), `invoice_import_zips`, `invoice_import_expiry`, `invoice_files_move`, `fiscal_note_snapshots` (once after startup), and `fiscal_retention` when `FISCAL_RETENTION_PURGE_ENABLED=true`. Plus the outbox dispatcher (`backend/app/src/dispatcher.rs`). Documented but **not registered**: "Routine runs" and "Daily report" (§2.1).
- **CI:** no backend/frontend workflow on this lineage (only `.github/workflows/scale-app.yml`). Branch `origin/agent/w190` carries ADR 0033 D14 CI triggers and a license gate (IN PROGRESS, not in production).

---

## 10. In-flight architecture (not in production)

| Item | Branch | What changes architecturally |
|---|---|---|
| New module `monitoring` (live cameras) | **IN PROGRESS — branches `origin/port/cameras-service-contracts` (crate only, not wired in `app`), `origin/agent/c85a`, `origin/agent/c85i` (wired: `app/src/middleware/service_auth.rs`, `media_auth_rate.rs`, `jobs/stream_watch.rs`, `stream_event_cleanup.rs`, `adapters/monitoring_company_data.rs`, `deploy/media/*`), not in production** | ADR 0033 (accepted 2026-11-25): MediaMTX media server on a separate VPS over Tailscale; a second internal listener in `app` (`/internal/media/auth`, HTTP Basic `mediamtx` + `MEDIA_AUTH_SECRET`, no Caller/Actor/class gate, not in OpenAPI); decision table where viewer tokens are bound to camera **and company** (row 8); the MediaMTX Control API is excluded from auth and protected only by network (accepted risk Q-P7); RTMP in clear accepted (D11). `monitoring` depends only on `shared_kernel` |
| License gate | same branches (`.github/scripts/license-gate.mjs`, `.github/workflows/license-gate.yml`) | CI check of dependency licenses (ADR 0033 D14), not a product licence |
| Service contracts (cleaning, drying) in `finance` | **IN PROGRESS — `origin/agent/c84a`, `origin/port/cameras-service-contracts`, not in production** | ADR 0034; new finance aggregate, wired in `app` (S1-A) |
| Chunked resumable upload; custom dashboard | **IN PROGRESS — ADR files on `origin/agent/w190` and the branches above, not in production** | ADR 0029, ADR 0030 (accepted 2026-11-26, rebuilt after loss); `MemberRemoved` recorded by the `Company` aggregate |
| Printable forms (Typst) | **IN PROGRESS — `origin/agent/fa-arch`, not in production; "Not built"** | ADR 0035 |
| Withholding competence | **IN PROGRESS — `origin/agent/whf1`, not in production** | ADR 0028, finance + fiscal changes |

---

## 11. Open questions for the product owner

**Cross-cutting / platform**
1. Is application-level isolation (no RLS, one DB role for every schema) an accepted risk, or should defence in depth (RLS on `company_id`, per-module roles) be planned?
2. Production runs one API instance (rate limits in memory). Is horizontal scaling planned? If so, shared counters are needed first.
3. No backend/frontend CI workflow exists on the production lineage. Is that intended until ADR 0033 D14 lands?
4. Platform admin and TOTP (ADR 0014) are accepted but not built. Until then, who handles account recovery, document disputes and audit records that have no company (auth/party/audit Pending items)?

**tasks**
5. Routines (`Routine`, `RoutineRun`, `routine:*` permissions) and the daily report job are documented but missing from production code. Were they lost with the stale lineage, and should they be rebuilt (and in what order versus #80/#81)?

**inventory**
6. Should `GET /movements` and `GET /movements/{id}` hide the other company's `product_id`, `owner_id`, `harvest_id` on inter-company transfers, as the data export already does (Pending 2)?
7. Storage fee: confirm it stays unbuilt and that nothing new may block it.

**finance**
8. When will the grain-merchant-only finance features (lousa, grain purchases, withdrawals, contracts, withholdings, harvest closing) be enforced by company kind in the API, not only in the screens (backlog #59)?
9. Should manual records be able to reference a partner, so a partner purge anonymizes their text (Pending)?

**auth**
10. Equalize response timing on `POST /auth/sessions` (SEC-04)?
11. Outsider lock-out (R-01): accept, or add a notification or other mitigation?

**AI assistant (auth/app/mcp)**
12. In a `full` connection the assistant reaches staff (5 reads, 9 writes), audit records, member lists and partner payment accounts (`full_read`). Is that the intended product scope? The MCP doc says these are `closed`.
13. The member sees non-NF-e previews only through the model's relay. Should more sensitive writes (settlements, member changes, deletions) need approval on the system's own screen, like production NF-e?
14. Should `ASSISTANT_MULTI_COMPANY` be turned on in production? (Default `false` in compose.)

**weighing / desktop scale app**
15. Scale facts (units, time columns, cancel flag, product name) are still pending for the BJ adapter. Who supplies them, and when does the Windows build get verified?
16. Should the `register` record get subjects when participants are linked later (Pending)?

**procurement / notification / payroll / staff**
17. Procurement typed names (requester, buyer, stores) are never anonymized by a person's purge. Is that acceptable?
18. Notification: SMS stays out of scope? What to show when a name cannot be found?
19. Payroll: DCTFWeb/DARF and FGTS Digital revenue codes, and the farm's code for the 13th advance (Pending A3-S, A5-1).
20. Staff face check: which provider, and when?

**monitoring (in progress)**
21. ADR 0033 Q-P13 (how the recordings disk is unlocked), and confirming the accepted risks: Control API protected only by network, RTMP in clear.

---

## Annex A. Frontend route map

Source: every `frontend/src/app/**/page.tsx` (184). Route groups `(app)` (logged in, active company) and `(public)` are stripped. The "Page component" column is the feature component the page imports. "Backend modules (ops)" counts the distinct OpenAPI operationIds reached through the page's static import closure. The closure is matched against `.GET/.POST/...("/path")` calls of the typed client (`frontend/src/lib/api/client.ts`, which adds `X-Company-Id`) and mapped to `backend/openapi.json`. This over-approximates, because shared components bring in their hooks. Shell calls on every page are left out: `party_user_get` (`GET /me`), `party_company_list`, `party_company_get`, `data_export_company_export_list`. An `app` module means an `app_*` operation such as `GET /permissions`. Data is always fetched client-side with TanStack Query; there are no Next.js route handlers or server actions for business data (`frontend/CLAUDE.md`).

| Route | Page component (feature) | Backend modules (ops) |
|---|---|---|
| `/` | ContractsSummaryHome (finance), IncompletePartnersCard (party) | finance(8), party(5), inventory(2), staff(1) |
| `/anexar` | AssistantAttachPage (finance) | finance(20) |
| `/assistente/aprovar` | AssistantApprovalPage (assistant-approval) | auth(3) |
| `/assistentes` | AssistantConnectionsPage (auth) | auth(6), party(1) |
| `/auditoria/alteracoes` | ChangeRecordsPage (audit) | party(3), audit(2), auth(2) |
| `/auditoria/alteracoes/[id]` | ChangeRecordPage (audit) | party(3), audit(2), auth(2) |
| `/auditoria/requisicoes` | RequestRecordsPage (audit) | party(3), audit(2), auth(2) |
| `/auditoria/requisicoes/[id]` | RequestRecordPage (audit) | party(3), audit(2), auth(2) |
| `/balanca/balancas` | ScalesPage (weighing) | weighing(12), party(2) |
| `/balanca/balancas/[id]` | ScaleEditPage (weighing) | weighing(11), party(3) |
| `/balanca/balancas/nova` | ScaleCreatePage (weighing) | weighing(11), party(3) |
| `/balanca/codigos` | CodesRedirect (weighing) | weighing(6), party(2) |
| `/balanca/codigos/descontos` | DiscountAliasesPage (weighing) | weighing(20), inventory(2), party(2) |
| `/balanca/codigos/participantes` | ParticipantAliasesPage (weighing) | weighing(20), inventory(2), party(2) |
| `/balanca/codigos/produtos` | ProductAliasesPage (weighing) | weighing(20), inventory(2), party(2) |
| `/balanca/tickets` | TicketsPage (weighing) | weighing(20), inventory(5), party(2) |
| `/balanca/tickets/[id]` | - | weighing(15), finance(7), inventory(5), party(2) |
| `/balanca/tickets/[id]/corrigir` | TicketCorrectionPage (weighing) | weighing(15), inventory(2), party(2) |
| `/cadastro` | SignUpFromUrl (party) | party(3) |
| `/chaves-de-integracao` | IntegrationKeysPage (auth) | auth(5), app(1) |
| `/chaves-de-integracao/[id]` | IntegrationKeyEditPage (auth) | auth(5), app(1) |
| `/chaves-de-integracao/nova` | IntegrationKeyCreatePage (auth) | auth(5), app(1) |
| `/comercial/capacidade-de-recebimento` | ReceivingCapacityPage (finance) | finance(1) |
| `/comercial/compras` | PurchasesPage (finance) | finance(37), inventory(7), farming(2), party(2), weighing(2) |
| `/comercial/compras/[id]` | PurchasePage (finance) | finance(40), fiscal(5), inventory(4) |
| `/comercial/compras/[id]/impostos` | PurchaseWithholdingPage (finance) | finance(25), inventory(2) |
| `/comercial/compras/nova` | PurchaseFormPage (finance) | finance(34), inventory(6), party(2) |
| `/comercial/compras/pedidos` | PurchaseRequestsPage (procurement) | procurement(18), inventory(2) |
| `/comercial/compras/pedidos/[id]` | PurchaseRequestPage (procurement) | procurement(18) |
| `/comercial/compras/pedidos/[id]/editar` | EditPurchaseRequestPage (procurement) | procurement(18), inventory(2) |
| `/comercial/compras/pedidos/configuracoes` | ProcurementSettingsPage (procurement) | procurement(18) |
| `/comercial/compras/pedidos/novo` | NewPurchaseRequestPage (procurement) | procurement(18), inventory(2) |
| `/comercial/contratos` | ContractsPage (finance) | finance(25), inventory(4), farming(2), party(2) |
| `/comercial/contratos-de-socios` | PartnerContractsPage (finance) | finance(18), inventory(4), farming(2), party(2) |
| `/comercial/contratos-de-socios/[id]` | PartnerContractPage (finance) | finance(16) |
| `/comercial/contratos-de-socios/[id]/editar` | PartnerContractEditPage (finance) | finance(9), inventory(4), party(2) |
| `/comercial/contratos-de-socios/novo` | PartnerContractNewPage (finance) | finance(9), inventory(4), party(2) |
| `/comercial/contratos/[id]` | ContractPage (finance) | finance(29), inventory(2), party(2) |
| `/comercial/contratos/[id]/editar` | ContractEditPage (finance) | finance(13), inventory(5), party(2) |
| `/comercial/contratos/novo` | ContractCreatePage (finance) | finance(13), inventory(5), party(2) |
| `/comercial/fechamentos-de-safra/[id]` | HarvestClosingPage (finance) | finance(6), inventory(2) |
| `/comercial/fechamentos-de-safra/novo` | HarvestClosingFormPage (finance) | finance(6), inventory(2) |
| `/comercial/lousa` | BoardPricesPage (finance) | finance(11), inventory(2) |
| `/comercial/padroes-de-classificacao` | QualityStandardsPage (finance) | finance(3) |
| `/comercial/padroes-de-classificacao/[produtoId]` | QualityStandardEditPage (finance) | finance(3), inventory(2) |
| `/comercial/padroes-de-classificacao/novo` | QualityStandardNewPage (finance) | finance(3), inventory(2) |
| `/comercial/posicao-da-safra` | HarvestPositionEntry (finance) | finance(7), inventory(2), farming(1) |
| `/comercial/retiradas` | WithdrawalsPage (finance) | finance(30), inventory(7), farming(2), party(2), weighing(2) |
| `/comercial/retiradas/[id]` | WithdrawalPage (finance) | finance(30), inventory(7), farming(2), party(2), weighing(2) |
| `/comercial/vendas` | SalesPage (finance) | finance(37), inventory(7), farming(2), party(2), weighing(2) |
| `/comercial/vendas/[id]` | SalePage (finance) | finance(46), inventory(7), fiscal(5), farming(2), party(2), weighing(2) |
| `/companhia` | CompanySettings (party) | party(12), auth(1) |
| `/companhia/apagar` | ActiveCompanyPurgePage (party) | party(4), auth(1) |
| `/companhias` | CompanyPickerFromUrl (party) | (shell only) |
| `/companhias/exportacoes` | COMPANY (data_export), CompanyExportsPage (data_export) | fiscal(4) |
| `/companhias/nova` | CompanyCreateFromUrl (party) | party(5), auth(1) |
| `/companhias/removidas` | RemovedCompaniesPage (party) | party(4), auth(1) |
| `/companhias/removidas/[id]/apagar` | RemovedCompanyPurgePage (party) | party(4), auth(1) |
| `/conectar-assistente` | AssistantConsentPage (auth) | auth(7), party(1) |
| `/confirmar` | ConfirmCodeFromUrl (auth) | auth(5) |
| `/entrar` | SignInFromUrl (auth) | auth(1) |
| `/estoque/movimentos` | MovementsPage (inventory) | inventory(13), party(2) |
| `/estoque/movimentos/[id]` | MovementPage (inventory) | inventory(11), finance(5), party(2) |
| `/estoque/movimentos/novo` | MovementFormPage (inventory) | inventory(16), finance(5), party(2) |
| `/estoque/produtos` | ProductsPage (inventory) | inventory(13), party(2) |
| `/estoque/produtos/[id]` | ProductEditPage (inventory) | inventory(13), party(2) |
| `/estoque/produtos/novo` | ProductCreatePage (inventory) | inventory(13), party(2) |
| `/estoque/safras` | HarvestsPage (inventory) | inventory(13), party(2) |
| `/estoque/safras/[id]` | HarvestEditPage (inventory) | inventory(13), party(2) |
| `/estoque/safras/[id]/custos` | HarvestCostsPage (inventory) | inventory(7) |
| `/estoque/safras/nova` | HarvestCreatePage (inventory) | inventory(13), party(2) |
| `/estoque/saldos` | StockBalancesPage (inventory) | inventory(6), party(2) |
| `/financeiro/categorias` | CategoriesPage (finance) | finance(6) |
| `/financeiro/comissoes` | CommissionsPage (finance) | finance(14), inventory(4), farming(2), party(2) |
| `/financeiro/compras-de-insumos` | InputPurchasesPage (finance) | finance(14), inventory(7), farming(2), party(2), weighing(2) |
| `/financeiro/compras-de-insumos/[id]` | InputPurchasePage (finance) | finance(9), fiscal(5), inventory(3), weighing(2) |
| `/financeiro/compras-de-insumos/nova` | InputPurchaseFormPage (finance) | finance(32), inventory(3), party(2) |
| `/financeiro/configuracoes` | FinanceSettingsPage (finance) | finance(3), party(2) |
| `/financeiro/contas` | AccountsPage (finance) | finance(6) |
| `/financeiro/contas-a-pagar` | TitlesPage (finance) | finance(42), farming(6), inventory(4), party(2) |
| `/financeiro/contas-a-pagar/[id]` | TitlePage (finance) | finance(36), farming(6), inventory(2) |
| `/financeiro/contas-a-pagar/[id]/editar` | TitleEditPage (finance) | finance(11), farming(6), inventory(2), party(2) |
| `/financeiro/contas-a-pagar/nova` | TitleCreatePage (finance) | finance(11), farming(6), inventory(2), party(2) |
| `/financeiro/contas-a-receber` | TitlesPage (finance) | finance(42), farming(6), inventory(4), party(2) |
| `/financeiro/contas-a-receber/[id]` | TitlePage (finance) | finance(36), farming(6), inventory(2) |
| `/financeiro/contas-a-receber/[id]/editar` | TitleEditPage (finance) | finance(11), farming(6), inventory(2), party(2) |
| `/financeiro/contas-a-receber/nova` | TitleCreatePage (finance) | finance(11), farming(6), inventory(2), party(2) |
| `/financeiro/contas/[id]` | AccountEditPage (finance) | finance(6) |
| `/financeiro/contas/entre-companhias` | SharedAccountsPage (finance) | finance(23) |
| `/financeiro/contas/nova` | AccountCreatePage (finance) | finance(6) |
| `/financeiro/fretes` | FreightsPage (finance) | finance(11), inventory(6), farming(2), party(2), weighing(2) |
| `/financeiro/fretes/[id]` | FreightEditPage (finance) | finance(5), fiscal(5), inventory(2), party(2), weighing(2) |
| `/financeiro/fretes/novo` | FreightCreatePage (finance) | finance(5), fiscal(5), inventory(2), party(2), weighing(2) |
| `/financeiro/impostos-retidos` | WithholdingsPage (finance) | finance(26), inventory(6), farming(2), party(2) |
| `/financeiro/impostos-retidos/impostos` | WithholdingTaxesPage (finance) | finance(8) |
| `/financeiro/impostos-retidos/impostos/[id]` | WithholdingTaxEditPage (finance) | finance(8), party(2) |
| `/financeiro/impostos-retidos/impostos/novo` | WithholdingTaxCreatePage (finance) | finance(8), party(2) |
| `/financeiro/lancamentos` | TransactionsPage (finance) | finance(35), farming(6), inventory(4), party(2) |
| `/financeiro/lancamentos/[id]/editar` | TransactionEditPage (finance) | finance(35), farming(6), inventory(2) |
| `/financeiro/lancamentos/novo` | TransactionFormPage (finance) | finance(35), farming(6), inventory(2) |
| `/financeiro/pagamentos-a-funcionarios` | EmployeePaymentsPage (finance) | finance(11), inventory(4), farming(2), party(2), staff(1) |
| `/financeiro/pagamentos-a-funcionarios/[id]` | EmployeePaymentPage (finance) | finance(11), inventory(4), farming(2), party(2), staff(1) |
| `/financeiro/pagamentos-a-funcionarios/novo` | EmployeePaymentFormPage (finance) | finance(34), party(2), staff(1) |
| `/financeiro/pagamentos-a-funcionarios/resumo` | EmployeePaymentsSummaryPage (finance) | finance(5), staff(1) |
| `/financeiro/relatorio-de-gastos` | ExpenseReportPage (finance) | finance(1) |
| `/financeiro/relatorio-de-gastos/imprimir` | ExpenseReportPrintPage (finance) | finance(1) |
| `/financeiro/resumo-por-categoria` | CategoryReportPage (finance) | finance(6) |
| `/fiscal/importar` | ImportStartPage (fiscal) | (shell only) |
| `/fiscal/importar/[id]` | ImportBatchPage (fiscal) | (shell only) |
| `/fiscal/notas` | InvoicesPage (fiscal) | fiscal(10) |
| `/fiscal/notas/[id]` | - | finance(14), fiscal(10) |
| `/fiscal/notas/[id]/editar` | InvoiceEditPage (fiscal) | fiscal(10), finance(8) |
| `/fiscal/notas/anexar` | InvoiceAttachPage (fiscal) | fiscal(10), finance(8) |
| `/fiscal/perfil` | ProfilePage (fiscal) | fiscal(8) |
| `/fiscal/perfis` | TaxProfilesPage (fiscal) | fiscal(16) |
| `/fiscal/perfis/parceiros` | PartnerTaxProfilesPage (fiscal) | fiscal(16), party(2) |
| `/fiscal/produtos` | ProductTaxesPage (fiscal) | fiscal(6), inventory(2) |
| `/fiscal/regras` | TaxRulesPage (fiscal) | fiscal(16) |
| `/fiscal/regras/[id]` | TaxRuleEditPage (fiscal) | fiscal(16) |
| `/fiscal/regras/nova` | TaxRuleCreatePage (fiscal) | fiscal(16) |
| `/folha` | RunsPage (payroll) | payroll(8), fiscal(4) |
| `/folha/[id]` | RunPage (payroll) | payroll(13), fiscal(4), party(1) |
| `/folha/configuracoes` | ChargeProfilePage (payroll) | payroll(4) |
| `/folha/configuracoes/rubricas` | RubricsPage (payroll) | payroll(5) |
| `/folha/encargos` | ChargesPage (payroll) | payroll(9), fiscal(4) |
| `/folha/importar` | RunImportPage (payroll) | payroll(10), fiscal(4) |
| `/folha/nova` | RunEntryPage (payroll) | payroll(13), fiscal(4) |
| `/folha/provisoes` | ProvisionsPage (payroll) | payroll(14), fiscal(4) |
| `/funcionarios` | EmployeesPage (staff) | staff(20), party(7) |
| `/funcionarios/[id]` | EmployeePage (staff) | staff(20), party(7) |
| `/funcionarios/[id]/editar` | EmployeeEditPage (staff) | staff(20), party(7), finance(1) |
| `/funcionarios/[id]/ponto` | EmployeeTimeSheetPage (staff) | staff(20), party(7) |
| `/funcionarios/[id]/ponto/[mes]/folha` | TimeSheetPrintPage (staff) | staff(20), party(7) |
| `/funcionarios/novo` | EmployeeCreatePage (staff) | staff(20), party(7), finance(1) |
| `/inicio` | EmployeeHome (staff) | staff(20), party(7) |
| `/lavoura/aplicacoes` | ApplicationsPage (farming) | farming(19), inventory(6) |
| `/lavoura/aplicacoes/[id]` | ApplicationPage (farming) | farming(7), inventory(4) |
| `/lavoura/aplicacoes/nova` | ApplicationFormPage (farming) | farming(11), inventory(6) |
| `/lavoura/colheitas` | HarvestRecordsPage (farming) | farming(19), inventory(2), party(2) |
| `/lavoura/colheitas/[id]` | HarvestRecordPage (farming) | farming(11), inventory(2), party(2) |
| `/lavoura/colheitas/nova` | HarvestRecordCreatePage (farming) | farming(11), inventory(2), party(2) |
| `/lavoura/comparacao` | HarvestComparisonPage (farming) | farming(15), inventory(2) |
| `/lavoura/plantios/[id]` | PlantingPage (farming) | farming(25), inventory(4) |
| `/lavoura/propriedades` | PropertiesPage (farming) | farming(14) |
| `/lavoura/talhoes` | FieldsPage (farming) | farming(14) |
| `/lavoura/talhoes/[id]` | FieldFormPage (farming) | farming(14), inventory(2) |
| `/lavoura/talhoes/novo` | FieldFormPage (farming) | farming(14), inventory(2) |
| `/licencas` | ThirdPartyLicensesPage (finance), LICENSES (finance) | (shell only) |
| `/membros` | MembersPage (party) | party(16), auth(1) |
| `/membros/[id]` | MemberEditPage (party) | party(5), app(1), finance(1) |
| `/membros/novo` | MemberAddPage (party) | party(5), app(1), finance(1) |
| `/meu-ponto` | MyTimePage (staff) | staff(20), party(7) |
| `/parceiros` | PartnersPage (party) | party(5) |
| `/parceiros/[id]` | PartnerEditPage (party) | party(10), app(1), finance(1) |
| `/parceiros/[id]/contas-para-pagamento` | PaymentAccountsPage (party) | party(10) |
| `/parceiros/[id]/contas-para-pagamento/[accountId]` | PaymentAccountEditPage (party) | party(15), app(1), finance(1) |
| `/parceiros/[id]/contas-para-pagamento/nova` | PaymentAccountNewPage (party) | party(15), app(1), finance(1) |
| `/parceiros/[id]/impostos-retidos` | ProducerWithholdingsPage (finance), PartnerSectionNav (party) | finance(8), party(2) |
| `/parceiros/novo` | PartnerNewPage (party) | party(10), app(1), finance(1) |
| `/perfil` | ProfilePage (party) | party(4), auth(2) |
| `/perfil/sessoes` | SessionsPage (auth) | auth(5) |
| `/ponto` | TimeClockDayPage (staff) | staff(20), party(7) |
| `/secagem/custo` | CostPage (drying) | drying(3), inventory(2), finance(1) |
| `/secagem/custo/o-que-entra` | CostItemsPage (drying) | drying(11), finance(1) |
| `/secagem/secadores` | DryersPage (drying) | drying(16) |
| `/secagem/silos` | SilosPage (drying) | drying(16) |
| `/secagem/turnos` | ShiftsPage (drying) | drying(16), inventory(2), party(1) |
| `/secagem/turnos/[id]` | ShiftPage (drying) | drying(16), inventory(2), party(1) |
| `/secagem/turnos/[id]/leituras/[leituraId]` | ReadingFormPage (drying) | drying(16), inventory(2), party(1) |
| `/secagem/turnos/[id]/leituras/nova` | ReadingFormPage (drying) | drying(16), inventory(2), party(1) |
| `/secagem/turnos/novo` | ShiftFormPage (drying) | drying(16), inventory(2), party(1) |
| `/tarefas` | TasksPage (tasks) | tasks(21), party(1) |
| `/tarefas/[id]` | TaskPage (tasks) | tasks(12) |
| `/tarefas/[id]/editar` | TaskEditPage (tasks) | tasks(21), party(1) |
| `/tarefas/areas` | AreasPage (tasks) | tasks(21) |
| `/tarefas/minhas` | MyTasksPage (tasks) | tasks(12) |
| `/tarefas/nova` | TaskCreatePage (tasks) | tasks(21), party(1) |
| `/tarefas/observacoes` | ObservationsPage (tasks) | tasks(21), party(1) |
| `/tarefas/observacoes/[id]` | ObservationPage (tasks) | tasks(12) |
| `/tarefas/observacoes/[id]/editar` | EditObservationPage (tasks) | tasks(21) |
| `/tarefas/observacoes/nova` | NewObservationPage (tasks) | tasks(21) |
| `/tarefas/resumo` | MonthSummaryPage (tasks) | tasks(21), party(1) |
| `/tarefas/setores/[id]` | SectorEditPage (tasks) | tasks(21) |
| `/tarefas/setores/novo` | SectorCreatePage (tasks) | tasks(21) |

## Annex B. Assistant operations (complete list)

Source: `backend/assistant-operations.txt` (class per OpenAPI operationId; delete kind in parentheses where set). The module prefix is stripped from each id (e.g. `partner_get` under party = `party_partner_get`). Read = `read`, `full_read`, `internal`; write = `write_pt`, `write`, `write_s`; never reachable = `purge`, `closed`. The gate is enforced in `backend/app/src/assistant_gate.rs` and `backend/app/src/middleware/assistant_confirmation.rs`.

| Module | read | full_read | internal | write_pt | write | write_s | purge | closed |
|---|---|---|---|---|---|---|---|---|
| party | 5 | 5 | 0 | 2 | 5 | 3 | 5 | 12 |
| auth | 0 | 4 | 1 | 0 | 0 | 1 | 1 | 21 |
| audit | 0 | 4 | 0 | 0 | 0 | 0 | 0 | 0 |
| inventory | 8 | 1 | 0 | 0 | 9 | 0 | 2 | 0 |
| weighing | 10 | 0 | 0 | 0 | 11 | 0 | 2 | 1 |
| finance | 52 | 5 | 1 | 2 | 38 | 7 | 2 | 40 |
| fiscal | 12 | 3 | 0 | 0 | 11 | 6 | 1 | 11 |
| data_export | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 1 |
| tasks | 12 | 0 | 0 | 0 | 12 | 0 | 0 | 3 |
| staff | 0 | 5 | 0 | 0 | 9 | 0 | 1 | 6 |
| procurement | 4 | 1 | 0 | 0 | 12 | 1 | 0 | 0 |
| drying | 8 | 0 | 0 | 0 | 13 | 0 | 3 | 0 |
| farming | 12 | 0 | 0 | 0 | 15 | 0 | 4 | 0 |
| payroll | 3 | 11 | 0 | 0 | 0 | 0 | 0 | 31 |
| app | 0 | 1 | 2 | 0 | 0 | 0 | 0 | 1 |

**party**

- `read`: `company_get`, `company_link_list`, `partner_get`, `partner_list`, `user_get`
- `full_read`: `member_get`, `member_list`, `member_list_names`, `partner_payment_account_get`, `partner_payment_account_list`
- `write_pt`: `partner_register`, `partner_update`
- `write`: `company_cancel_purge`, `company_link_register`, `company_link_remove` (physical), `partner_remove` (soft), `user_update`
- `write_s`: `company_remove` (soft), `company_update`, `company_update_assistant`
- `purge`: `company_request_purge` (physical), `company_request_purge_removed` (physical), `member_purge` (physical), `partner_purge` (physical), `user_purge` (physical)
- `closed`: `company_cancel_purge_removed`, `company_list`, `company_register`, `member_register`, `member_remove` (soft), `member_update`, `partner_payment_account_register`, `partner_payment_account_remove` (soft), `partner_payment_account_update`, `user_register`, `user_remove` (soft), `user_request_contact_change`

**auth**

- `full_read`: `assistant_connection_list`, `integration_key_get`, `integration_key_list`, `session_list`
- `internal`: `assistant_confirmation_register`
- `write_s`: `assistant_connection_remove` (soft)
- `purge`: `login_code_confirm_company_purge` (physical)
- `closed`: `assistant_authorization_consent`, `assistant_authorization_deny`, `assistant_authorization_get`, `assistant_authorize`, `assistant_confirmation_approve`, `assistant_confirmation_get`, `assistant_confirmation_refuse`, `assistant_connection_company_remove` (soft), `assistant_introspect`, `assistant_metadata`, `assistant_revoke`, `assistant_token`, `integration_key_register`, `integration_key_remove` (soft), `integration_key_update`, `login_code_confirm_contact_change`, `login_code_register`, `session_register`, `session_remove` (soft), `session_remove_all` (soft), `session_remove_current` (soft)

**audit**

- `full_read`: `change_record_get`, `change_record_list`, `request_record_get`, `request_record_list`

**inventory**

- `read`: `harvest_costs`, `harvest_get`, `harvest_list`, `movement_get`, `movement_list`, `product_get`, `product_list`, `stock_balance_list`
- `full_read`: `movement_batch_preview`
- `write`: `harvest_register`, `harvest_remove` (soft), `harvest_update`, `movement_batch_register`, `movement_register`, `movement_reverse` (soft), `product_register`, `product_remove` (soft), `product_update`
- `purge`: `harvest_purge` (physical), `product_purge` (physical)

**weighing**

- `read`: `discount_alias_get`, `discount_alias_list`, `participant_alias_get`, `participant_alias_list`, `product_alias_get`, `product_alias_list`, `scale_get`, `scale_list`, `ticket_get`, `ticket_list`
- `write`: `discount_alias_update`, `participant_alias_update`, `product_alias_update`, `scale_register`, `scale_remove` (soft), `scale_update`, `ticket_register`, `ticket_remove` (soft), `ticket_repost`, `ticket_revert` (soft), `ticket_update`
- `purge`: `scale_purge` (physical), `ticket_purge` (physical)
- `closed`: `scale_program_get`

**finance**

- `read`: `account_get`, `account_list`, `board_price_get`, `board_price_list`, `category_get`, `category_list`, `category_report`, `commission_get`, `commission_list`, `contract_get`, `contract_link_get`, `contract_link_list`, `contract_list`, `contract_next_number`, `contracts_totals`, `document_get`, `document_list`, `expense_report_get`, `fixation_get`, `fixation_list`, `freight_get`, `freight_list`, `harvest_closing_get`, `harvest_closing_list`, `harvest_closing_preview`, `harvest_position`, `input_purchase_get`, `input_purchase_list`, `intercompany_payment_get`, `intercompany_payment_list`, `producer_withholding_get`, `purchase_get`, `purchase_list`, `purchase_withholding_list`, `quality_standard_get`, `quality_standard_list`, `receiving_capacity`, `sale_get`, `sale_list`, `settings_get`, `settlement_documents`, `settlement_get`, `settlement_list`, `title_documents`, `title_get`, `title_list`, `transaction_get`, `transaction_list`, `withdrawal_get`, `withdrawal_list`, `withholding_tax_get`, `withholding_tax_list`
- `full_read`: `employee_payment_get`, `employee_payment_list`, `employee_payment_summary`, `offered_account_list`, `sharing_link_list`
- `internal`: `attach_target_list`
- `write_pt`: `title_register`, `title_update`
- `write`: `account_register`, `account_remove` (soft), `account_update`, `board_price_register`, `board_price_remove` (physical), `category_register`, `category_remove` (soft), `category_update`, `contract_attachment_remove` (physical), `contract_close`, `contract_link_register`, `contract_link_remove` (physical), `contract_link_update`, `contract_register`, `contract_remove` (soft), `contract_update`, `fixation_register`, `fixation_remove` (physical), `freight_register`, `freight_remove` (soft), `freight_update`, `harvest_closing_close`, `harvest_closing_reopen`, `input_purchase_register`, `producer_withholding_update`, `purchase_register`, `purchase_update`, `quality_standard_update`, `sale_cancel` (soft), `sale_update`, `title_remove` (soft), `transaction_register`, `transaction_remove` (soft), `withdrawal_cancel` (soft), `withdrawal_update`, `withholding_tax_register`, `withholding_tax_remove` (soft), `withholding_tax_update`
- `write_s`: `account_transfer`, `document_link`, `settings_update`, `settlement_register`, `settlement_remove` (soft), `settlement_update`, `transaction_update`
- `purge`: `account_purge` (physical), `title_purge` (physical)
- `closed`: `account_offer_register`, `account_offer_remove` (soft), `contract_attachment_file`, `contract_attachment_preview`, `contract_attachment_send`, `document_create`, `document_duplicates`, `document_file`, `document_preview`, `document_replace`, `document_unlink` (soft), `document_update`, `document_version_file`, `document_versions`, `document_xml_preview`, `employee_payment_cancel` (soft), `employee_payment_register`, `intercompany_payment_register`, `intercompany_payment_remove` (soft), `partner_contract_attachment_file`, `partner_contract_attachment_preview`, `partner_contract_attachment_remove` (soft), `partner_contract_attachment_send`, `partner_contract_attachment_update`, `partner_contract_close`, `partner_contract_eligible_sellers`, `partner_contract_get`, `partner_contract_linkable`, `partner_contract_list`, `partner_contract_next_number`, `partner_contract_register`, `partner_contract_remove` (soft), `partner_contract_reopen`, `partner_contract_seller_balance`, `partner_contract_sellers`, `partner_contract_update`, `sharing_link_register`, `sharing_link_remove` (soft), `withdrawal_partner_contract_link`, `withdrawal_partner_contract_unlink` (soft)

**fiscal**

- `read`: `invoice_get`, `invoice_import_get`, `invoice_import_list`, `invoice_list`, `partner_tax_profile_get`, `partner_tax_profile_list`, `product_tax_get`, `product_tax_list`, `tax_profile_get`, `tax_profile_list`, `tax_rule_get`, `tax_rule_list`
- `full_read`: `invoice_issue_preview`, `invoice_retry_preview`, `profile_get`
- `write`: `invoice_import_register`, `invoice_remove` (soft), `invoice_update`, `partner_tax_profile_update` (physical), `product_tax_update`, `tax_profile_register`, `tax_profile_remove` (soft), `tax_profile_update`, `tax_rule_register`, `tax_rule_remove` (soft), `tax_rule_update`
- `write_s`: `invoice_cancel` (soft), `invoice_import_confirm`, `invoice_issue`, `invoice_retry`, `profile_set_environment`, `profile_update`
- `purge`: `invoice_purge` (physical)
- `closed`: `invoice_attach`, `invoice_download`, `invoice_download_pdf`, `invoice_import_discard` (soft), `invoice_import_file_content`, `invoice_import_file_discard` (soft), `invoice_import_file_update`, `invoice_import_file_upload`, `invoice_import_summary`, `invoice_partner_draft`, `profile_set_certificate`

**data_export**

- `full_read`: `company_export_list`
- `closed`: `company_export_download`

**tasks**

- `read`: `area_get`, `area_list`, `daily_report_get`, `observation_get`, `observation_list`, `sector_get`, `sector_list`, `task_get`, `task_list`, `task_list_mine`, `task_people`, `task_summary`
- `write`: `area_register`, `area_remove` (soft), `area_update`, `attachment_remove` (physical), `observation_register`, `observation_update`, `sector_register`, `sector_remove` (soft), `sector_update`, `task_change_status`, `task_register`, `task_update`
- `closed`: `attachment_file`, `attachment_preview`, `attachment_send`

**staff**

- `full_read`: `employee_get`, `employee_list`, `time_punch_list`, `time_sheet_day`, `time_sheet_get`
- `write`: `employee_register`, `employee_remove` (soft), `employee_terminate`, `employee_update`, `time_punch_add`, `time_punch_change`, `time_punch_disregard`, `time_sheet_close`, `time_sheet_reopen`
- `purge`: `employee_purge` (physical)
- `closed`: `employee_get_own`, `employee_salary_launches`, `employee_salary_preview`, `time_punch_list_own`, `time_punch_register_own`, `time_sheet_get_own`

**procurement**

- `read`: `purchase_request_get`, `purchase_request_list`, `quote_store_names`, `settings_get`
- `full_read`: `purchase_request_person_names`
- `write`: `purchase_request_approve`, `purchase_request_buy`, `purchase_request_cancel` (soft), `purchase_request_choose`, `purchase_request_register`, `purchase_request_reject`, `purchase_request_undo_buy` (physical), `purchase_request_undo_choice` (physical), `purchase_request_update`, `quote_register`, `quote_remove` (physical), `quote_update`
- `write_s`: `settings_update`

**drying**

- `read`: `cost_items_get`, `cost_report`, `dryer_get`, `dryer_list`, `shift_get`, `shift_list`, `silo_get`, `silo_list`
- `write`: `cost_items_update`, `dryer_register`, `dryer_remove` (soft), `dryer_update`, `reading_add`, `reading_remove` (physical), `reading_update`, `shift_register`, `shift_remove` (soft), `shift_update`, `silo_register`, `silo_remove` (soft), `silo_update`
- `purge`: `dryer_purge` (physical), `shift_purge` (physical), `silo_purge` (physical)

**farming**

- `read`: `application_get`, `application_list`, `field_get`, `field_list`, `harvest_comparison`, `harvest_record_get`, `harvest_record_list`, `planting_costs`, `planting_get`, `planting_list`, `property_get`, `property_list`
- `write`: `application_cancel` (soft), `application_register`, `application_resend`, `field_register`, `field_remove` (soft), `field_update`, `harvest_record_register`, `harvest_record_remove` (soft), `harvest_record_update`, `planting_register`, `planting_remove` (soft), `planting_update`, `property_register`, `property_remove` (soft), `property_update`
- `purge`: `field_purge` (physical), `harvest_record_purge` (physical), `planting_purge` (physical), `property_purge` (physical)

**payroll**

- `read`: `charge_profile_list`, `charges_get`, `cost_center_list`
- `full_read`: `allocation_list`, `provision_list`, `provision_opening_list`, `provision_statement`, `reconciliation_get`, `revenue_code_list`, `rubric_list`, `run_diff`, `run_get`, `run_list`, `run_versions`
- `closed`: `allocation_bulk`, `allocation_clear_month` (soft), `allocation_set`, `charge_profile_confirm`, `charge_profile_create`, `charge_profile_supersede`, `cost_center_register`, `cost_center_remove` (soft), `cost_center_update`, `document_file`, `guide_link`, `guide_unlink` (soft), `guide_update`, `import_commit`, `import_problems`, `import_template`, `import_validate`, `provision_opening_set`, `provision_opening_update`, `revenue_code_register`, `revenue_code_update`, `rubric_deactivate`, `rubric_reactivate`, `rubric_register`, `rubric_update`, `run_correct`, `run_document_attach`, `run_document_detach` (soft), `run_draft_defaults`, `run_record`, `run_reverse` (soft)

**app**

- `full_read`: `permission_list`
- `internal`: `assistant_company_list`, `assistant_employee_list`
- `closed`: `health_get`

