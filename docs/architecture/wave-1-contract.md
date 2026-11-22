# Wave 1 contract: notification (#3), audit (#4), inventory (#5)

What the three modules and `app` promise each other, so three Backend Developers can build them in parallel on top of slice #0 (integrated at `7ef72a1a`). The rules stay in the module docs: [notification](../../backend/crates/notification/CLAUDE.md), [audit](../../backend/crates/audit/CLAUDE.md), [inventory](../../backend/crates/inventory/CLAUDE.md), [backend](../../backend/CLAUDE.md), [app](../../backend/app/CLAUDE.md). Conventions not repeated here come from [slice-0-contract.md](slice-0-contract.md): runtime `FromRow` queries with `#[sqlx::test]` tests, `lib.rs` shape, OpenAPI schema names, rule errors as `DomainError::Rule`.

## 1. Scope and what is excluded

A subscriber is built when its event's publisher exists or ships in this wave; the rest come with the feature that publishes it. Events published here with no subscriber yet (`MovementRegistered`, `ProductPurged`) wait in the outbox, as designed.

| Module | In wave 1 | Out (with the feature that brings it) |
|---|---|---|
| `notification` | the `Delivery` entity and table; `SendCodeUseCase` with the four code templates (`LoginCode`, `SignUpCode`, `ContactChangeCode`, `CompanyPurgeCode`, all from `LoginCodeRequested`); `SendMemberAddedUseCase` (`MemberAdded`, see section 3); `PurgeUserDeliveriesUseCase` (`UserPurged`); `MessageGateway` with `ChannelRouter`, `SmtpGateway`, `EvolutionGateway`, `LogGateway`; the `RecipientDirectory` port | `send_alert` (#6 weighing), `send_certificate_alert` (#13), `send_company_purge_scheduled`, `send_company_purge_canceled`, `send_company_export_ready` (#14) |
| `audit` | `RequestRecord` and `ChangeRecord` register (from `RequestHandled`, `ActionPerformed`), get, list; `AnonymizeRecordsUseCase` for `UserPurged` and `PartnerPurged`; `purged_subjects` and late records; `EnsurePartitionsUseCase` | the `CompanyPurged` subscriber and `export_company` (#14) |
| `inventory` | products, harvests (with `costs`), manual movements (`register`, `get`, `list`, `reverse`), transfers between companies, stock balances, average cost; `find_products`, `find_harvests`, `find_balances`; publishes `MovementRegistered` and `ProductPurged` | tickets: `post_ticket_stock`, `reverse_ticket_stock` and their events (#6); `register_input_purchase_entries`, `register_purchase_transfer`, `PurchaseRejected` (#9); the `CompanyPurged` subscriber and `export_company` (#14) |

**Excluded because they are under "Pending"** (never implemented until the user defines them):
- `notification` Pending 1: SMS.
- `audit` Pending 1: records without a company are not exposed by any route (platform admin).
- `inventory` Pending 1: storage fee; nothing about it is built.

In wave 1, `inventory`'s `reverse` can only meet a `Sale` transfer (a `Purchase` transfer and an `InputPurchase` entry come from `finance` in #9); its code still follows the full rule. The database `CHECK`s on `origin` already accept every `MovementOrigin` value, so #6 and #9 add no migration for them.

## 2. Owners of the shared files and the slice plan

Every shared file has one owner. Nobody else edits it; a need goes to its owner.

| File | Owner | When |
|---|---|---|
| `backend/Cargo.toml` (members and `[workspace.dependencies]`), `backend/Cargo.lock`, `backend/deny.toml` | **W1-K** | in W1-K; later changes go back to W1-K's owner. At integration, the Maestro resolves `Cargo.lock` by regenerating it |
| `crates/shared_kernel/**` (code and `CLAUDE.md` catalog) | **W1-K** | section 3 |
| Each new crate's skeleton: `Cargo.toml`, `sqlx.toml`, empty `migrations/`, the layered folders, and `lib.rs` with the exact signatures of sections 4–6 and `todo!()` bodies | **W1-K** | so W1-W compiles against it at once |
| Everything else inside `crates/notification`, `crates/audit`, `crates/inventory` | W1-N, W1-A, W1-I | after W1-K |
| `backend/app/**` (`main.rs`, `config.rs`, adapters, dispatcher registration, jobs, `.env.example`), `backend/openapi.json` | **W1-W** | section 7 |

Module developers add no dependency themselves: W1-K puts in each crate's `Cargo.toml` every dependency section 4–6 names (from `[workspace.dependencies]`), so `Cargo.lock` stays stable while they work.

**Slices**

| Slice | Owner (proposed) | Depends on | Content |
|---|---|---|---|
| W1-K | Backend Dev A (built the kernel in S0a/S0b) | — | section 3, the three crate skeletons, workspace dependencies (`lettre`, `reqwest`), `cargo deny check` green |
| W1-N | Backend Dev 1 | W1-K | `notification`, section 4 |
| W1-A | Backend Dev 2 | W1-K | `audit`, section 5 |
| W1-I | Backend Dev 3 | W1-K | `inventory`, section 6 |
| W1-W | the slice #0 `app` developer (S3) | W1-K to start; W1-N, W1-A, W1-I merged to finish | section 7 |

W1-K is small and goes first. Then W1-N, W1-A, W1-I, and W1-W run in parallel; W1-W wires against the stubs and finishes, with `openapi.json`, once the three are merged. Each slice goes through `backend-qa`, and `security-qa` reviews the wave as a whole.

## 3. shared_kernel additions

All from the kernel's catalog, unchanged; none is sensitive and none has `expires_at`.

```rust
// value_objects: text_enum, serde snake_case, ToSchema with feature http
pub enum MovementKind { Entry, Exit, Transfer, Adjustment, Loss, Reversal }   // entry / exit / transfer / adjustment / loss / reversal
pub enum TransferPurpose { Purchase, Sale, Correction }                        // purchase / sale / correction

// events/party.rs
pub struct MemberAdded { pub company_id: Uuid, pub company_name: String, pub user_id: Uuid }   // TYPE "MemberAdded"

// events/inventory.rs
pub struct ProductPurged { pub product_id: Uuid, pub company_id: Uuid }                          // TYPE "ProductPurged"
pub struct MovementRegistered {                                                                  // TYPE "MovementRegistered"
    pub movement_id: Uuid,
    pub company_id: Uuid,
    pub product_id: Uuid,
    pub category: String,
    pub kind: MovementKind,
    pub transfer_purpose: Option<TransferPurpose>,
    pub counterparty_id: Option<Uuid>,
    pub source_ticket_id: Option<Uuid>,
    pub input_purchase_id: Option<Uuid>,
    pub purchase_id: Option<Uuid>,
    pub reverses_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub changes: Vec<BalanceChange>,
}
pub struct BalanceChange { pub company_id: Uuid, pub product_id: Uuid, pub owner_id: Option<Uuid>, pub harvest_id: Option<Uuid>, pub delta: i64 }
```

- Each event gets a round-trip test and its exact JSON test, like `CallerKind`: these payloads are frozen once published.
- `MemberAdded` is published by `party` in #1; `notification` consumes it in this wave, so both sides use the kernel's struct.
- Nothing else is added: `Template`, `ActorKind`, and `ProductCategory` belong to their modules.

## 4. notification

No routes, no `ApiDoc`, `PERMISSIONS` empty. Rules: [How a message is sent](../../backend/crates/notification/CLAUDE.md#how-a-message-is-sent), [Templates](../../backend/crates/notification/CLAUDE.md#templates), [Gateways](../../backend/crates/notification/CLAUDE.md#gateways).

```rust
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()>;
pub const PERMISSIONS: &[&str] = &[];
pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
pub fn subscribers(pool: PgPool, gateway: Arc<dyn MessageGateway>, recipients: Arc<dyn RecipientDirectory>, config: NotificationConfig)
    -> Vec<Arc<dyn EventSubscriber>>;   // notification.LoginCodeRequested, notification.MemberAdded, notification.UserPurged

#[derive(Clone, Debug)]
pub struct NotificationConfig { pub app_name: String }

// port, application/ports/recipient_directory.rs
pub struct MemberRecipient { pub user_id: Uuid, pub name: String, pub email: Email, pub phone: Phone, pub owner: bool }
pub struct UserRecipient { pub user_id: Uuid, pub name: String, pub email: Email, pub phone: Phone }
#[async_trait]
pub trait RecipientDirectory: Send + Sync {
    async fn members(&self, company_id: Uuid) -> Result<Vec<MemberRecipient>, UseCaseError>;
    async fn users(&self, ids: &[Uuid]) -> Result<Vec<UserRecipient>, UseCaseError>;
}

// gateway, application/gateways/message_gateway.rs
pub struct Message { pub channel: Channel, pub destination: String, pub template: Template, pub subject: Option<String>, pub body: String }
#[async_trait]
pub trait MessageGateway: Send + Sync {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError>;
}
pub use enterprise::value_objects::Template;

// implementations, infra/gateways/
pub struct SmtpConfig { pub host: String, pub port: u16, pub username: String, pub password: String, pub from: String }
pub struct EvolutionConfig { pub api_url: String, pub instance: String, pub instance_token: String }
impl SmtpGateway { pub fn new(config: SmtpConfig) -> Result<Self, Box<dyn Error + Send + Sync>>; }
impl EvolutionGateway { pub fn new(config: EvolutionConfig) -> Result<Self, Box<dyn Error + Send + Sync>>; }
impl LogGateway { pub fn new() -> Self; }
impl ChannelRouter { pub fn new(email: Arc<dyn MessageGateway>, whatsapp: Arc<dyn MessageGateway>) -> Self; }
```

- `Message`, `SmtpConfig`, and `EvolutionConfig` implement `Debug` by hand: never the body (it can hold a code), the destination, the password, or the token.
- `LogGateway` is the development fake: it logs channel, destination, subject, and body at `info` and returns `Ok(None)`. It is the only place a code may reach a log, and only when `APP_ENV=development` (section 7).
- Libraries: `lettre` (`smtp-transport`, `builder`, `tokio1-rustls-tls`, no default features) and `reqwest` (`json`, `rustls-tls`, no default features), so no OpenSSL. Both clients time out at 10 seconds.
- Each delivery saved goes with its `ActionPerformed` (`notification.delivery.register`); `PurgeUserDeliveriesUseCase` records one `notification.user_purged` with the count.
- `SendCodeUseCase` returns `Ok` without writing when `expires_at` has passed, so the dispatcher deletes the event.
- `notification.deliveries` has `CHECK`s restricting `channel` to `email`/`whatsapp` and `template` to the eleven `Template` values. **Kept as the doc says, pending the user:** deliveries stay until their user is purged (no retention period).

## 5. audit

Rules: [audit](../../backend/crates/audit/CLAUDE.md).

```rust
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()>;
pub const PERMISSIONS: &[&str] = &["request_record:read", "change_record:read"];
pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
pub use infra::http::ApiDoc;
pub fn router(pool: PgPool) -> Router;
pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>>;
    // audit.RequestHandled, audit.ActionPerformed, audit.UserPurged, audit.PartnerPurged
pub fn ensure_partitions_usecase(pool: PgPool) -> EnsurePartitionsUseCase;
pub struct EnsurePartitionsRequest;
pub struct EnsurePartitionsResponse { pub created: u64 }
impl EnsurePartitionsUseCase {
    pub async fn handle(&self, caller: &Caller, request: EnsurePartitionsRequest) -> Result<EnsurePartitionsResponse, UseCaseError>;
}
```

**Routes** (all with an `Actor`; only the active company's records):

| Route | Permission | Filters |
|---|---|---|
| `GET /request-records`, `GET /request-records/{id}` | owner or `request_record:read` | `from`, `to`, `actor_id`, `route`, `method`, `status` |
| `GET /change-records`, `GET /change-records/{id}` | owner or `change_record:read` | `from`, `to`, `actor_id`, `action`, `entity`, `entity_id`, `request_id` |

- `from` and `to` are date-times with offset, the period `[from, to)` on `occurred_at`; both optional. The same names and meaning serve every period filter in this wave.
- `RequestRecordData`: every field of `RequestRecord`; `ChangeRecordData`: every field of `ChangeRecord`. `actor_kind` is `user` / `integration` / `system` / `anonymous`.
- A record of another company, or without a company, is 404 (Pending 1).

**Decisions**

- Partitions are by calendar month in UTC (`[YYYY-MM-01 00:00Z, next month)`), named `audit.request_records_YYYY_MM` and `audit.change_records_YYYY_MM`. There is no `DEFAULT` partition: a record whose month has no partition fails and is retried by the outbox.
- `EnsurePartitionsUseCase` (`System` only) covers every month from **2026-11** (the outbox may hold events since slice #0) up to the current month + 2. It first reads which partitions exist (`pg_inherits` joined with `pg_class`), creates only the missing ones, each in its own transaction with `SET LOCAL lock_timeout = '5s'`, and is idempotent.
- **Dynamic SQL exception:** the partition DDL (`CREATE TABLE ... PARTITION OF ... FOR VALUES FROM (...) TO (...)`) can't take bind parameters, so it is built with `format!` and wrapped in `AssertSqlSafe`. Its only inputs are the parent table, from a Rust enum of the two parents, and the month and bounds, from `chrono` dates formatted by the code; never request or event data. This is the second and last allowed use of `AssertSqlSafe`, besides the kernel's `inbox` ([slice-0-contract.md](slice-0-contract.md), section 4). Every other query in this wave is a constant `&'static str` (or `concat!` of constants).
- Indexes are declared on the partitioned parents only, so every partition inherits them. The per-company index is `(company_id, occurred_at, id)` on both tables (it serves the lists' `occurred_at DESC, id DESC` order).
- **Registering** a `RequestRecord` or `ChangeRecord` is `INSERT ... ON CONFLICT (id, occurred_at) DO NOTHING`, with no inbox row: `id` is the event's id and `occurred_at` the envelope's, so a redelivery hits the same key. `audit.inbox` is used only by the purge subscribers. Registering writes no `ActionPerformed`.
- **Anonymization batching** (`UserPurged`, `PartnerPurged`), several transactions, resumable:
  1. One transaction records the subject in `purged_subjects` (`ON CONFLICT DO NOTHING`, then reads the stored `replacement_id`, so a redelivery reuses it). From then on, late records are anonymized at registration.
  2. Then batches of at most 500 records, one transaction each, selecting the records that still carry the purged id (`actor_id = $id`, or `subject_ids @> ARRAY[$id]`). Anonymizing replaces that id, so a done record no longer matches: the batches need no cursor, and a crash resumes where it stopped.
  3. When a batch comes back empty, a last transaction writes the inbox entry and one `ActionPerformed` (`audit.records.anonymize`, actor `System`, counts only).
- `ActorKind` comes from the envelope's `CallerKind`; `actor_id` is the user's or key's id.
- `CHECK`s on `purged_subjects`: `kind IN ('user', 'partner', 'company')`, and `replacement_id` is `NOT NULL` for `user` and `partner` and `NULL` for `company`.
- **Kept as the doc says, pending the user:** `purged_subjects` gives late records the same random `replacement_id` (not a pseudonym derived from the id).
- `purged_subjects.subject_hash` is the SHA-256 of the id's 16 bytes, hex lowercase.

## 6. inventory

Rules: [inventory](../../backend/crates/inventory/CLAUDE.md) and its [product categories](../../backend/crates/inventory/docs/product-categories.md).

```rust
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()>;
pub const PERMISSIONS: &[&str];   // product:*, harvest:*, movement:create, movement:read, stock_balance:read
pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
pub use infra::http::ApiDoc;
pub fn router(pool: PgPool, partners: Arc<dyn PartnerDirectory>, memberships: Arc<dyn MembershipDirectory>, companies: Arc<dyn CompanyDirectory>) -> Router;
// no subscribers in wave 1: they come with #6, #9, and #14

// ports, application/ports/
#[async_trait] pub trait PartnerDirectory: Send + Sync {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError>;
    async fn names(&self, company_id: Uuid, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
#[async_trait] pub trait MembershipDirectory: Send + Sync {
    async fn allows(&self, company_id: Uuid, user_id: Uuid, permission: &str) -> Result<bool, UseCaseError>;
}
#[async_trait] pub trait CompanyDirectory: Send + Sync {
    async fn documents(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, Document>, UseCaseError>;
}

// public queries, application/queries/ (take &PgPool, skip removed records, empty input → empty output)
pub struct ProductSummary { pub id: Uuid, pub name: String, pub category: String, pub subcategory: Option<String>, pub unit: String }
pub async fn find_products(pool: &PgPool, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<ProductSummary>, RepositoryError>;
pub struct HarvestSummary { pub id: Uuid, pub name: String, pub crop: String, pub starts_on: NaiveDate, pub ends_on: NaiveDate }
pub async fn find_harvests(pool: &PgPool, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<HarvestSummary>, RepositoryError>;
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BalanceKey { pub product_id: Uuid, pub owner_id: Option<Uuid>, pub harvest_id: Option<Uuid> }
pub async fn find_balances(pool: &PgPool, company_id: Uuid, keys: &[BalanceKey]) -> Result<HashMap<BalanceKey, i64>, RepositoryError>;
    // one entry per key asked, 0 when there is no balance
```

- Category, subcategory, unit, and crop cross the boundary as their stored text (`grain`, `corn`, `kilogram`), as the doc says; `ProductCategory` stays inside `inventory`.
- `MembershipDirectory::allows` is true for an owner, or a member holding `permission`; false for a non-member or a removed company.

**Routes** (standard routes of `backend/CLAUDE.md`; quantities in the unit's smallest unit, money in cents, both integers)

| Resource | Routes | Filters |
|---|---|---|
| products | `POST/GET /products`, `GET/PATCH/DELETE /products/{id}`, `POST /products/{id}/purge` | `category`, `subcategory`, `search` |
| harvests | `POST/GET /harvests`, `GET/PATCH/DELETE /harvests/{id}`, `POST /harvests/{id}/purge`, `GET /harvests/{id}/costs` | `crop`, `date` (`YYYY-MM-DD`: harvests containing it) |
| movements | `POST/GET /movements`, `GET /movements/{id}`, `POST /movements/{id}/reverse` | `product_id`, `owner_id`, `harvest_id`, `kind`, `used_in_harvest_id`, `origin`, `origin_id`, `from`, `to` |
| stock balances | `GET /stock-balances` | `product_id`, `owner_id`, `harvest_id`, `category`, `subcategory` |

`POST /movements` body (`RegisterMovementBody`); the server sets the signs, so every `quantity` is positive:

```json
{ "kind": "entry | exit | transfer | adjustment | loss",
  "occurred_at": "optional, not in the future; default now",
  "reason": "required for adjustment and loss",
  "product_id": "…", "owner_id": "optional", "harvest_id": "optional, grain only", "quantity": 1000,
  "cost": "entry and adjustment increase of a non-grain product only",
  "direction": "increase | decrease, adjustment only",
  "counterparty_id": "exit only, optional",
  "used_in_harvest_id": "exit and loss of a non-grain product only, optional",
  "transfer_purpose": "sale | correction, transfer inside one company only",
  "destination": { "company_id": "optional, another company", "product_id": "required when company_id is set",
                   "owner_id": "optional", "harvest_id": "optional" } }
```

- `MovementData`: `id`, `company_id`, `kind`, `origin`, `origin_id`, `transfer_purpose`, `reason`, `counterparty_id`, `used_in_harvest_id`, `occurred_at`, `created_at`, `lines` (`line`, `company_id`, `product_id`, `owner_id`, `harvest_id`, `quantity` signed, `cost` signed).
- `ProductData`: `id`, `name`, `category`, `subcategory`, `unit`, `created_at`, `deleted_at`. `HarvestData`: `id`, `name`, `crop`, `starts_on`, `ends_on`, `created_at`, `deleted_at`. `deleted_at` is `null` except in the response of `remove`, which returns the entity with it set (`backend/CLAUDE.md`, Usecases). `StockBalanceData`: `product_id`, `owner_id`, `harvest_id`, `quantity`, `value`, and the average cost (see question 2). `HarvestCostsData`: `items` (`product_id`, `quantity`, `cost`) and `total`.
- Partner names are not in these responses: the frontend reads them from `party` (doc, Stock and owners).

**Events published in wave 1:** `MovementRegistered` (every movement, same transaction, per the doc's mapping from `origin`) and `ProductPurged`. `ActionPerformed` actions: `inventory.product.*`, `inventory.harvest.*`, `inventory.movement.register`, `inventory.movement.reverse`.

**Rule codes** (`DomainError::Rule`; texts in question 1): from the doc, `harvest_overlap`, `harvest_has_stock`, `harvest_in_use`, `insufficient_stock`, `movement_not_reversible`, `companies_not_same_owner`; named here for rules the doc states without a code, `product_has_stock` (product `remove`), `product_in_use` (product `purge`), `name_in_use` (product and harvest names).

**Data and concurrency** (Database Architect's review, 2026-11-21; the doc's Concurrency and Tables sections say the same)

- **Harvest overlap without an extension (decided):** no `btree_gist`, no exclusion constraint. Harvest `register` and `update` take `pg_advisory_xact_lock(hashtextextended('inventory.harvest:' || company_id || ':' || crop, 0))`, then look for an overlapping harvest of that crop not removed (`harvest_overlap`), then write, in the same transaction. The lock serializes only that company's harvests of that crop. Plus `CHECK (ends_on >= starts_on)` on `inventory.harvests`. Reason: the production database is shared with the current system and installing an extension there is still an open user decision; the lock gives the same guarantee without one.
- **Kernel (W1-K):** an exclusion violation (SQLSTATE `23P01`) also becomes `RepositoryError::Conflict`, like a unique violation.
- **Locks when registering a movement:** first `SELECT ... FOR SHARE` on the products and the harvests it uses, ordered by id; product and harvest `remove` and `purge` take `FOR UPDATE` on their row, so they can't pass their "no stock" or "never used" check while a movement is being written.
- **Balances, in canonical order** `(company_id, product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST)`: the movement locks the existing balances it touches with `SELECT ... FOR UPDATE` in that order, then applies each line. This read before the write is the **explicit exception** to the doc's "never read and then written", needed by the average cost; the write itself stays guarded:
  - decrease of a product outside `Grain`, and of a `Purchase` transfer's origin: `UPDATE ... SET quantity = quantity - $q, value = CASE WHEN quantity = $q THEN 0 ELSE GREATEST(value - round(value::numeric * $q / quantity)::bigint, 0) END WHERE ... AND quantity >= $q`; no row affected is `insufficient_stock`. Every other grain decrease is unguarded and may leave the balance negative (superseded 2026-11-23, #32: see [negative-grain-balance-db.md](negative-grain-balance-db.md), section 5). The line's `cost` is `round(value::numeric * $q / quantity)` (half up, in `numeric`) computed from the row read under `FOR UPDATE`, which nobody can change before the `UPDATE` (`RETURNING` would show the new values);
  - increase: the doc's `INSERT ... ON CONFLICT ... DO UPDATE`, adding the cost.
- **Balance constraints (superseded 2026-11-23, #32):** the original `CHECK (quantity >= 0)` on `stock_balances` is replaced by the trigger `stock_balances_quantity_guard`, which refuses a quantity below 0 unless the product is `Grain`; `CHECK (value >= 0)` stays. See [negative-grain-balance-db.md](negative-grain-balance-db.md).
- **Foreign keys inside the module are composite, with the company**, so a row can never point to another company's product or harvest: `products` and `harvests` get `UNIQUE (company_id, id)`, and `movement_lines (company_id, product_id)` → `products (company_id, id)`, `movement_lines (company_id, harvest_id)` → `harvests (company_id, id)`, `movements (company_id, used_in_harvest_id)` → `harvests (company_id, id)`, `stock_balances (company_id, product_id)` → `products (company_id, id)`, `stock_balances (company_id, harvest_id)` → `harvests (company_id, id)`. A `NULL` `harvest_id` or `used_in_harvest_id` skips the check (`MATCH SIMPLE`, the default). A transfer's destination line uses its own `company_id`, so it must reference the destination company's product.
- **`movement_lines` copies** the movement's `occurred_at` and `created_at`, with an index on `(company_id, created_at DESC, movement_id DESC)` for the lists of the active company.
- **Rules checked under a lock live in the repository's transaction, but the error is the usecase's:** such a repository method returns `Result<<Name>Outcome, RepositoryError>`, an enum with the success and each rule that can fail there (e.g. `HarvestSaveOutcome::{Saved, Overlap}`, `MovementSaveOutcome::{Saved, InsufficientStock}`, `ProductRemoveOutcome::{Removed, HasStock}`, `…PurgeOutcome::{Purged, InUse}`). A rule outcome writes nothing; the usecase turns it into its `DomainError::Rule` code. `RepositoryError` stays for database failures and conflicts only.

## 7. app wiring

All of it is W1-W's, in `backend/app/`.

- **Startup:** run `notification::migrate`, `audit::migrate`, `inventory::migrate` after `party` and `auth`; add `audit::PERMISSIONS` and `inventory::PERMISSIONS` to the catalog; merge `audit::router` and `inventory::router` with `restrict_to_kinds`; add both `ApiDoc`s to `module_docs`; regenerate `openapi.json`.
- **Adapters** (`src/adapters/`, one file each):

| Adapter | Implements | Calls |
|---|---|---|
| `PartyRecipientDirectory` | `notification::RecipientDirectory` | `party::find_member_contacts`, `party::find_user_contacts` |
| `PartyPartnerDirectory` | `inventory::PartnerDirectory` | `party::find_partners` |
| `PartyMembershipDirectory` | `inventory::MembershipDirectory` | `party::find_membership`: `owner \|\| permissions.contains(permission)` |
| `PartyCompanyDirectory` | `inventory::CompanyDirectory` | `party::find_companies` |

- **Gateways:** with `APP_ENV=development`, `ChannelRouter::new(LogGateway, LogGateway)`; in production, `ChannelRouter::new(SmtpGateway, EvolutionGateway)`.
- **Configuration:** `APP_NAME` is required always. `SMTP_HOST`, `SMTP_PORT` (`u16`), `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM`, `EVOLUTION_API_URL`, `EVOLUTION_INSTANCE`, `EVOLUTION_INSTANCE_TOKEN` are required in production and ignored in development. A missing or invalid one, or a gateway `new` that fails, is a configuration error: the binary exits with failure. `.env.example` lists them all.
- **Subscribers:** add `notification::subscribers(...)` and `audit::subscribers(pool)`.
- **Jobs:** `AuditPartitionsJob`, lock key `0x5343_5643_0004`, daily, calling `audit::ensure_partitions_usecase` with `Caller::system(None)`. It also runs once at startup **before** the dispatcher starts, and a failure there stops the startup, so no audit record arrives without its month's partition.
- Next free job lock key: `0x5343_5643_0005`.
- **Pool size:** `DATABASE_MAX_CONNECTIONS` (optional, default 20; a value that isn't a positive integer is a configuration error) sets the `PgPool`'s `max_connections`. The dispatcher's `PgListener` holds one connection for its whole life, and the audit layer writes a `GET`'s `RequestHandled` on a second connection while the request's own may still be checked out, so the pool must leave room for both. `.env.example` lists it.
- **Panics:** tower-http's `CatchPanicLayer` (feature `catch-panic`, added to the workspace by W1-K) sits right inside the request id and audit layers, so a panicking request is still recorded with status 500. Its response is the kernel's standard 500 `ErrorBody` (`internal`, "Erro interno. Tente novamente."). The panic goes to the log at `error`, without its payload in the response.

## 8. Migrations

Each module has its own schema and its own `_sqlx_migrations` table (`sqlx.toml`), so versions can't clash across modules; the blocks below keep the order readable and leave room. A new migration takes the next free minute in its module's block (rename the file `sqlx migrate add -r` creates).

| Schema | `sqlx.toml` table | Block reserved | Already used |
|---|---|---|---|
| `outbox` (`app`) | `outbox._sqlx_migrations` | `20261120000000`–`20261120005900` | `20261120000000` |
| `party` | `party._sqlx_migrations` | `20261120000000`–`20261120115900` | `20261120000000` |
| `auth` | `auth._sqlx_migrations` | `20261120120000`–`20261120235900` | `20261120120000` |
| `notification` | `notification._sqlx_migrations` | `20261121010000`–`20261121015900` | — |
| `audit` | `audit._sqlx_migrations` | `20261121020000`–`20261121025900` | — |
| `inventory` | `inventory._sqlx_migrations` | `20261121030000`–`20261121035900` | — |

- Each new module's first migration (`<block start>_create_<module>_tables`) creates every table of its doc, its inbox, and its indexes. The tables are empty then, so plain `CREATE INDEX` is fine; later indexes on large tables follow the `CONCURRENTLY` rule.
- No migration creates an extension: `inventory` checks harvest overlaps without `btree_gist` (section 6).
- `audit`'s first migration creates the partitioned parents only; partitions come from `EnsurePartitionsUseCase` (section 5).
- Every migration starts with `SET LOCAL lock_timeout = '5s'` and has its down file.

## 9. Questions for the user

Business decisions this contract doesn't take. Until answered, W1-I uses the placeholders below and changes only the texts later.

1. **Texts of `inventory`'s rule errors** (pt-BR, users read them). Placeholders:

| Code | Placeholder |
|---|---|
| `insufficient_stock` | Saldo insuficiente. (since 2026-11-23, #32: only for products outside `Grain` and for a `Purchase` transfer's origin; a grain balance may go negative, see [negative-grain-balance-db.md](negative-grain-balance-db.md)) |
| `harvest_overlap` | Já existe uma safra desta cultura neste período. |
| `harvest_has_stock` | A safra ainda tem saldo em estoque. |
| `harvest_in_use` | A safra já foi usada em movimentos e não pode ser apagada. |
| `product_has_stock` | O produto ainda tem saldo em estoque. |
| `product_in_use` | O produto já foi usado em movimentos e não pode ser apagado. |
| `movement_not_reversible` | Este movimento não pode ser estornado. |
| `companies_not_same_owner` | Só é possível transferir entre empresas do mesmo dono (mesmo CPF ou raiz de CNPJ). |
| `name_in_use` | Já existe um produto / uma safra com este nome. |

2. **Average cost in `GET /stock-balances`:** the doc says each balance comes "with its `value` and average cost", but the quantity is in grams, milliliters, or units, so cents per gram or milliliter is usually below 1 cent. In what unit is the average cost shown (per kg, per L, per unit), and how is it rounded? Recommendation: the API returns `average_cost` in cents per kg, L, or unit, rounded half up, for display only; the stock keeps using `value` and `quantity`.
3. **Retention of `notification.deliveries`** (Database Architect): they hold destinations (personal data) and stay until their user is purged. Should they expire after a period? Until answered, the doc's behavior holds.
4. **Late audit records of a purged subject** (Database Architect): they get the subject's random `replacement_id` from `purged_subjects`; the alternative is a pseudonym derived from the id. Until answered, the doc's behavior holds.
