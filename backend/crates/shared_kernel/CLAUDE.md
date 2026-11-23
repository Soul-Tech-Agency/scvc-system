# Crate: shared_kernel

What every module shares: `Caller` and `Actor`, errors, pagination, events, the outbox and inbox SQL, and the value objects used by more than one module. It depends on no module and holds no module's business rules.

## Features

| Feature | Adds | Enabled by |
|---|---|---|
| (default) | everything not listed below | every crate |
| `postgres` | the `outbox` and `inbox` functions (sqlx) | modules (for `infra/database`) and `app` |
| `http` | `IntoResponse` for `UseCaseError`, the extractors (axum), and the OpenAPI schemas of `ErrorBody` and `PageMeta` (utoipa) | modules (for `infra/http`) and `app` |

## Structure

```
src/
├── lib.rs
├── actor.rs            # CallerKind, Caller, Actor, Origin
├── error.rs            # DomainError, RepositoryError, UseCaseError
├── pagination.rs       # PageRequest, Page, PageMeta
├── http.rs             # feature http
├── events/
│   ├── mod.rs          # Event, EventEnvelope, EventSubscriber, InboxEntry
│   ├── audit.rs        # ActionPerformed, RequestHandled
│   └── <module>.rs     # the events each module publishes: party.rs, auth.rs, inventory.rs, weighing.rs, finance.rs
├── postgres/           # feature postgres: outbox.rs, inbox.rs
└── value_objects/      # one file per value object
```

## Value objects

Enums are stored and serialized as the snake_case text listed for each one: `#[serde(rename_all = "snake_case")]`, plus `as_str()` and `FromStr` (an unknown value is `DomainError::Invalid`) for the database. `Channel::WhatsApp` also needs `#[serde(rename = "whatsapp")]`, because `snake_case` would turn it into `whats_app`.

### Document

CPF or CNPJ. Input may come masked; the value is kept without punctuation, in uppercase, always as text (`VARCHAR(14)`), never as a number. After normalization, 11 characters means CPF and 14 means CNPJ.

- CPF: 11 digits, check digits by modulo 11.
- CNPJ: 14 characters. The first 12 accept digits and letters (alphanumeric CNPJ, issued since 2026-07-31), and the last 2 (check digits) are always digits. Numeric and alphanumeric CNPJs coexist.
- CNPJ check digits: each character's value is its ASCII code minus 48 (`'0'` = 0, `'9'` = 9, `'A'` = 17, `'Z'` = 42). Modulo 11 with weights `5,4,3,2,9,8,7,6,5,4,3,2` for the first digit and `6,5,4,3,2,9,8,7,6,5,4,3,2` for the second, which includes the first digit. Remainder 0 or 1 → digit 0; otherwise, 11 − remainder.
- Reject sequences of a single repeated character (`00000000000000`, `11111111111`), which pass the calculation.
- Required tests: `12ABC34501DE35` (valid alphanumeric CNPJ), `11222333000181` (valid numeric CNPJ), `52998224725` (valid CPF), and the same three with the last digit changed (invalid).
- `root()`: the whole CPF, or the first 8 characters of a CNPJ (matriz and filiais share them). Documents with the same root belong to the same owner.

### The others

- `Phone`: kept in E.164 (`+5514999999999`). Input may come masked; a Brazilian number without a country code gets `+55`.
- `Email`: kept in lowercase, trimmed, with a simple format check.
- `Email`, `Phone`, `Document`, and `Address` implement `Debug` by hand and never print their values (`Document` prints only its kind), and so do the events with personal data or secrets (`UserRegistered` prints only `user_id` and `confirmation_channel`; `LoginCodeRequested` leaves out `destination` and `code`), so logging them can't leak personal data.
- `Permission`: `resource:action`, where the action is `create`, `read`, `update`, or `delete`. `Permission::new(value, catalog: &[&str])` also requires it to be in the catalog `app` builds from every module's `PERMISSIONS`.
- `PermissionKinds`: which company kinds each permission applies to, built by `app` with `PermissionKinds::new(entries)` from every module's `PERMISSIONS` and `COMPANY_KINDS` (an entry `(permission, kinds)` per permission; every permission in the catalog has one). `applies_to(permission, kind)` is `true` only when the permission has an entry that lists the kind: a permission without an entry applies to no kind (fails closed). `check_new_grants(granted, held, kind)` checks only the permissions in `granted` not already in `held`, and refuses any that doesn't apply to the kind with `DomainError::Rule` code `permission_not_for_company_kind` ("Esta permissão não se aplica a este tipo de empresa."); used by `party` (member `register` and `update`) and `auth` (integration key `register` and `update`).
- `Channel`: `Email` or `WhatsApp` (`email` / `whatsapp`). SMS isn't used for now.
- `LoginCodePurpose`: `SignUp`, `Login`, `ContactChange`, `CompanyPurge`, or `UserPurge` (`sign_up` / `login` / `contact_change` / `company_purge` / `user_purge`; `UserPurge` decided 2026-11-22, see User purge confirmation in `crates/auth/CLAUDE.md`).
- `TicketStockKind`: `Entry` or `Exit` (`entry` / `exit`).
- `Address`: `street`, `number`, `complement` (optional), `district`, `city`, `city_code` (the IBGE code, 7 digits), `state` (one of the 27 UFs, two uppercase letters), and `zip` (the CEP, 8 digits, kept without the mask). Used by `party` (partners) and `fiscal` (the issuer).
- `MovementKind`: `Entry`, `Exit`, `Transfer`, `Adjustment`, `Loss`, or `Reversal` (`entry` / `exit` / `transfer` / `adjustment` / `loss` / `reversal`). Used by `inventory` (its movements) and `finance` (reading `MovementRegistered`).
- `TransferPurpose`: `Purchase`, `Sale`, or `Correction` (`purchase` / `sale` / `correction`): why a transfer inside a company changes the stock's owner. Used by `inventory` (its transfers) and `finance` (reading `MovementRegistered`).
- `CompanyKind`: `Farm` or `GrainMerchant` (`farm` / `grain_merchant`; Fazenda / Cerealista): the kind of business a company is. Used by `party` (a company's kind) and by every module's `COMPANY_KINDS` (see Company kinds in `backend/CLAUDE.md`).
- `PartnerType`: used by `party` (a partner's types) and `weighing` (a participant's role in a ticket). Adding a type means adding a variant and, in every module that stores it, a migration that updates the `CHECK` constraint on its columns.

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Customer` | `customer` | Cliente |
| `Producer` | `producer` | Produtor |
| `Carrier` | `carrier` | Transportadora |
| `GrainMerchant` | `grain_merchant` | Cerealista |
| `Driver` | `driver` | Motorista |

## Caller and Actor

`app` builds them for every request; subscribers and jobs build the `System` ones.

```rust
pub enum CallerKind {
    Anonymous,
    User(Uuid),
    Integration(Uuid),
    System,
}

pub struct Caller {
    request_id: Option<Uuid>,
    kind: CallerKind,
}

impl Caller {
    pub fn new(request_id: Option<Uuid>, kind: CallerKind) -> Self;
    pub fn system(request_id: Option<Uuid>) -> Self;
    pub fn request_id(&self) -> Option<Uuid>;
    pub fn kind(&self) -> &CallerKind;
    pub fn user_id(&self) -> Option<Uuid>;
    pub fn require_user(&self) -> Result<Uuid, UseCaseError>;
}

pub struct Actor {
    caller: Caller,
    company_id: Uuid,
    owner: bool,
    permissions: BTreeSet<String>,
}

impl Actor {
    pub fn user(request_id: Option<Uuid>, user_id: Uuid, company_id: Uuid, owner: bool, permissions: BTreeSet<String>) -> Self;
    pub fn integration(request_id: Option<Uuid>, key_id: Uuid, company_id: Uuid, permissions: BTreeSet<String>) -> Self;
    pub fn system(request_id: Option<Uuid>, company_id: Uuid) -> Self;
    pub fn caller(&self) -> &Caller;
    pub fn company_id(&self) -> Uuid;
    pub fn user_id(&self) -> Option<Uuid>;
    pub fn is_owner(&self) -> bool;
    pub fn has(&self, permission: &str) -> bool;
    pub fn require(&self, permission: &'static str) -> Result<(), UseCaseError>;
    pub fn require_owner(&self) -> Result<(), UseCaseError>;
}

pub trait Origin {
    fn caller(&self) -> &Caller;
    fn company(&self) -> Option<Uuid>;
}
```

- `is_owner` is true for owners and `System`. `has` is true for owners, `System`, and the permissions in the list.
- `require` returns `UseCaseError::Forbidden(permission)`, and `require_owner` returns `Forbidden("owner")`. `require_user` returns `Unauthenticated` for an anonymous caller and `Forbidden("user")` for an integration or `System`.
- `Origin` is implemented by `Caller` (no company) and `Actor` (its company). `EventEnvelope::new` and `ActionPerformed::new` take either one.
- Tests build actors with these constructors, e.g., `Actor::user(None, user_id, company_id, true, BTreeSet::new())` for an owner.

## Errors

```rust
#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("invalid {field}: {message}")]
    Invalid { field: &'static str, message: String },
    #[error("{message}")]
    Rule { code: &'static str, message: String },
}

#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("unexpected repository error")]
    Unexpected(#[source] Box<dyn std::error::Error + Send + Sync>),
}

#[derive(Debug, thiserror::Error)]
pub enum UseCaseError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("missing permission: {0}")]
    Forbidden(&'static str),
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{message}")]
    Conflict { code: &'static str, message: String },
    #[error("{service} failed")]
    Gateway {
        service: &'static str,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}
```

With the `postgres` feature, the kernel implements `From<sqlx::Error> for RepositoryError`, so repositories just use `?`: a unique violation or an exclusion violation (`23P01`, e.g., two overlapping periods under an `EXCLUDE` constraint) becomes `Conflict` with the constraint's name, and any other error `Unexpected`, keeping it as the source. Modules never write this conversion themselves.

With the `http` feature, `UseCaseError` implements axum's `IntoResponse` (modules can't, because of the orphan rule). The body is `{ "error": { "code": "...", "message": "...", "field": "..." } }`, with `field` only for `Invalid`. Neither 500 nor 502 shows the error's details in the body. A 500 logs the repository error; a 502 logs only the service's name, never the provider's message, which could hold personal data or credentials. The body's type is `ErrorBody`, which derives `ToSchema`, so every module's OpenAPI can reference it.

| Error | Status | `code` | `message` |
|---|---|---|---|
| `DomainError::Invalid` | 422 | `invalid` | its own |
| `DomainError::Rule` | 422 | its own | its own |
| `UseCaseError::Unauthenticated` | 401 | `unauthenticated` | Faça login para continuar. |
| `UseCaseError::Forbidden` | 403 | `forbidden` | Você não tem permissão para esta ação. |
| `UseCaseError::NotFound` | 404 | `not_found` | Registro não encontrado. |
| `UseCaseError::Conflict` | 409 | its own | its own |
| `UseCaseError::Gateway` | 502 | `gateway_error` | Serviço externo indisponível. Tente novamente em instantes. |
| `RepositoryError::Conflict` | 409 | `conflict` | Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente. |
| `RepositoryError::Unexpected` | 500 | `internal` | Erro interno. Tente novamente. |
| input rejected by an extractor | 400 | `bad_request` | Requisição inválida. |
| a route that exists, called with another HTTP method (`app`'s fallback) | 405 | `method_not_allowed` | Requisição inválida. (final, confirmed by the user 2026-11-22, board question 9) |
| no active company (`Actor` extractor) | 400 | `company_required` | Selecione uma empresa. |

## HTTP extractors (feature `http`)

- `ApiJson<T>`, `ApiQuery<T>`, and `ApiPath<T>` work like axum's `Json`, `Query`, and `Path`, but a rejection answers 400 `bad_request` with the error body.
- `Caller` and `Actor` implement `FromRequestParts`, reading what `app`'s middleware puts in the request extensions. `Caller` is always there. `Actor` is there only when the request has an active company; without it, the extractor answers 401 `unauthenticated` for an anonymous caller and 400 `company_required` otherwise.
- `ActiveCompanyKind(CompanyKind)`: the active company's kind, put in the request extensions by `app`'s middleware together with the `Actor`; as an extractor, it answers 500 `internal` when missing, so only handlers of routes that always have an active company use it.

## Pagination

```rust
pub struct PageRequest {
    page: u32,
    per_page: u32,
}

impl PageRequest {
    pub fn new(page: Option<u32>, per_page: Option<u32>) -> Result<Self, DomainError>;
    pub fn page(&self) -> u32;
    pub fn per_page(&self) -> u32;
    pub fn limit(&self) -> i64;
    pub fn offset(&self) -> i64;
}

pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
}

pub struct PageMeta {
    pub page: u32,
    pub per_page: u32,
    pub total: i64,
}

impl PageMeta {
    pub fn new(request: &PageRequest, total: i64) -> Self;
}
```

`page` defaults to 1 and `per_page` to 20; `page` below 1 or `per_page` outside 1–100 is `DomainError::Invalid`.

```rust
pub fn parse_ids(value: Option<&str>) -> Result<Option<Vec<Uuid>>, DomainError>;
```

`parse_ids` reads a list route's `ids` filter (`docs/architecture/frontend-api-gaps.md`, section 2.1, at the repository root): the query value as text (`ids: Option<String>`), a comma-separated list of UUIDs, spaces around each trimmed. `None` when absent; more than 100 values, or any value that isn't a UUID (an empty one included), is `DomainError::Invalid` with field `ids` and the message "Requisição inválida.". The repository filters with `id = ANY($n::UUID[])`.

## Events

```rust
pub trait Event: Serialize + DeserializeOwned {
    const TYPE: &'static str;
    const SENSITIVE: bool = false;
}

pub struct EventEnvelope {
    pub id: Uuid,
    pub event_type: String,
    pub occurred_at: DateTime<Utc>,
    pub request_id: Option<Uuid>,
    pub actor: CallerKind,
    pub sensitive: bool,
    pub payload: serde_json::Value,
}

impl EventEnvelope {
    pub fn new<E: Event>(origin: &impl Origin, event: &E) -> Self;
    pub fn decode<E: Event>(&self) -> Result<E, serde_json::Error>;
}

#[async_trait]
pub trait EventSubscriber: Send + Sync {
    fn name(&self) -> &'static str;
    fn event_type(&self) -> &'static str;
    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
}

pub struct InboxEntry {
    pub event_id: Uuid,
    pub subscriber: &'static str,
}
```

- `EventEnvelope::new` generates the id (`Uuid::now_v7()`), sets `occurred_at` to now, copies `request_id` and `actor` from the origin, and serializes the payload. The envelope derives `Serialize`/`Deserialize`: the outbox stores it whole.
- `EventEnvelope::new` never fails: when the event doesn't serialize, the payload is `null`, and the outbox refuses to store it (see Outbox and inbox).
- `EventEnvelope` implements `Debug` by hand and never prints the payload (only `id`, `event_type`, `occurred_at`, `request_id`, `actor`, and `sensitive`), so logging an envelope can't leak a code or personal data.
- A subscriber handles one event type. Its `name()` is stable and unique: `<module>.<EventType>` (`weighing.PartnerPurged`). Its inbox entry is `InboxEntry { event_id: event.id, subscriber: self.name() }`.
- `handle` returns an error to have the event delivered again later. An error message never includes the payload.

### ActionPerformed and RequestHandled

Both are `Event`s consumed by `audit`.

```rust
pub struct ActionPerformed {
    pub request_id: Option<Uuid>,
    pub actor: CallerKind,
    pub company_id: Option<Uuid>,
    pub action: String,
    pub entity: String,
    pub entity_id: Uuid,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub personal_fields: Vec<String>,
    pub subject_ids: Vec<Uuid>,
    pub other_company_id: Option<Uuid>,
}

impl ActionPerformed {
    pub fn new(origin: &impl Origin, action: &str, entity: &str, entity_id: Uuid) -> Self;
    pub fn before(self, state: serde_json::Value) -> Self;
    pub fn after(self, state: serde_json::Value) -> Self;
    pub fn personal_fields<S: Into<String>>(self, paths: impl IntoIterator<Item = S>) -> Self;
    pub fn subject_ids(self, ids: impl IntoIterator<Item = Uuid>) -> Self;
    pub fn other_company(self, company_id: Uuid) -> Self;
    pub fn envelope(&self) -> EventEnvelope;
}

pub struct RequestHandled {
    pub request_id: Uuid,
    pub actor: CallerKind,
    pub company_id: Option<Uuid>,
    pub method: String,
    pub route: String,
    pub params: serde_json::Value,
    pub status: u16,
    pub duration_ms: u64,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}
```

`ActionPerformed::new` takes `request_id`, `actor`, and `company_id` from the origin; `envelope()` wraps it with its own `request_id` and `actor`.

`other_company_id` (`#[serde(default)]`, left out of the JSON when `None`) is the second company whose audit also lists the change: only a transfer between companies sets it, to the destination (see Records of two companies in `crates/audit/CLAUDE.md`).

### Catalog

Every event, its payload, and who publishes and consumes it. Ids are `Uuid`, times `DateTime<Utc>`, contacts and codes `String`.

| Event | Payload | Publisher | Consumers |
|---|---|---|---|
| `UserRegistered` | `user_id`, `email`, `phone`, `confirmation_channel: Channel` | `party` | `auth` |
| `UserConfirmed` | `user_id` | `auth` | `party` |
| `InputPurchaseRejected` | `input_purchase_id`, `company_id`, `code` | `inventory` | `finance` |
| `ContactVerified` | `user_id`, `channel: Channel`, `destination` | `auth` | `party` |
| `UserPurgeRequested` | `purge_request_id`, `user_id`, `channel: Channel`, `destination` | `party` | `auth` |
| `UserPurgeConfirmed` | `purge_request_id`, `user_id` | `auth` | `party` |
| `UserRemoved` | `user_id` | `party` | `auth` |
| `UserPurged` | `user_id` | `party` | `auth`, `notification`, `audit`, `data_export` |
| `ContactChangeRequested` | `user_id`, `channel: Channel`, `destination` (the new e-mail or phone) | `party` | `auth` |
| `ContactChangeConfirmed` | `user_id`, `channel: Channel`, `destination` | `auth` | `party` |
| `MemberAdded` | `company_id`, `company_name`, `user_id` | `party` | `notification` |
| `MemberRemoved` | `company_id`, `user_id` | `party`: member `remove` (by an owner, by `member:delete`, or the member leaving), member `purge` of a membership still active (a purge of an already removed membership publishes nothing: its `remove` already did), and user `remove` (`DELETE /me`), once per membership it removes | `dashboard` |
| `CompanyRemoved` | `company_id` | `party` | `auth` |
| `CompanyPurgeRequested` | `purge_request_id`, `company_id`, `user_id`, `channel: Channel`, `destination` (the owner's e-mail or phone) | `party` | `auth` |
| `CompanyPurgeConfirmed` | `purge_request_id`, `user_id` | `auth` | `party` |
| `CompanyPurgeScheduled` | `company_id`, `company_name`, `requested_by`, `purge_at` | `party` | `notification` |
| `CompanyPurgeCanceled` | `company_id`, `company_name`, `canceled_by: Option<Uuid>` | `party` | `notification` |
| `CompanyExportRequested` | `purge_request_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>` | `party` | `data_export` |
| `CompanyExportReady` | `export_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>`, `expires_at` | `data_export` | `party`, `notification` |
| `CompanyPurged` | `company_id` | `party` (company `purge`, not built yet: the struct exists so subscribers can be written) | `weighing`, `inventory`, `finance`, `fiscal`, `auth`, `audit`, `dashboard` |
| `PartnerPurged` | `partner_id`, `company_id` | `party` | `weighing`, `audit` |
| `ProductPurged` | `product_id`, `company_id` | `inventory` | `weighing` |
| `LoginCodeRequested` (sensitive) | `user_id`, `purpose: LoginCodePurpose`, `channel: Channel`, `destination`, `code`, `expires_at` | `auth` | `notification` |
| `TicketStockRequested` | `ticket_id`, `company_id`, `kind: TicketStockKind`, `product_id`, `owner_id: Option<Uuid>`, `counterparty_id: Option<Uuid>`, `harvest_id: Option<Uuid>`, `quantity_grams: i64`, `occurred_at` | `weighing` | `inventory` |
| `TicketStockPosted` | `ticket_id`, `company_id`, `movement_id` | `inventory` | `weighing` |
| `TicketStockRejected` | `ticket_id`, `company_id`, `code` | `inventory` | `weighing` |
| `TicketStockReversalRequested` | `ticket_id`, `company_id`, `movement_id` | `weighing` | `inventory` |
| `TicketStockReversed` | `ticket_id`, `company_id`, `movement_id` | `inventory` | `weighing` |
| `TicketStockReversalRejected` | `ticket_id`, `company_id`, `code` | `inventory` | `weighing` |
| `TicketsAwaitingStockDetected` | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_count: i64` | `weighing` | `notification` |
| `MovementRegistered` | `movement_id`, `company_id`, `product_id`, `category: String` (the product's category as stored, e.g., `grain`), `kind: MovementKind`, `transfer_purpose: Option<TransferPurpose>`, `counterparty_id: Option<Uuid>`, `source_ticket_id: Option<Uuid>`, `input_purchase_id: Option<Uuid>`, `purchase_id: Option<Uuid>`, `reverses_id: Option<Uuid>`, `reversed_kind: Option<MovementKind>` and `reversed_transfer_purpose: Option<TransferPurpose>` (`#[serde(default)]`; set only on a `Reversal`, from the reversed movement), `occurred_at`, `changes: Vec<BalanceChange>` (`company_id`, `product_id`, `owner_id: Option<Uuid>`, `harvest_id: Option<Uuid>`, `delta: i64`) | `inventory` | `finance` |
| `PurchaseRegistered` | `purchase_id`, `company_id`, `producer_id`, `product_id`, `harvest_id: Option<Uuid>`, `quantity: i64`, `occurred_at` | `finance` | `inventory` |
| `PurchaseRejected` | `purchase_id`, `company_id`, `code` | `inventory` | `finance` |
| `InputPurchaseRegistered` | `input_purchase_id`, `company_id`, `occurred_at`, `items: Vec<InputPurchaseItem>` (`product_id`, `quantity: i64`, `cost: i64`) | `finance` | `inventory` |
| `CertificateExpiryDetected` | `company_id`, `company_name`, `expires_at`, `days_left: i64` | `fiscal` | `notification` |
| `ActionPerformed` | see above | every module | `audit` |
| `RequestHandled` | see above | `app` | `audit` |

## Outbox and inbox (feature `postgres`)

The `outbox.events` table is created by `app`'s migration (see `app/CLAUDE.md`): `id`, `event_type`, `payload` (the whole envelope, `JSONB`), `sensitive`, `created_at`, `attempts`, `next_attempt_at`, `last_error`, `failed_at`. Each module's first migration creates its inbox:

```sql
CREATE TABLE <module>.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
```

```rust
pub mod outbox {
    pub async fn enqueue(conn: &mut PgConnection, action: &ActionPerformed, events: &[EventEnvelope]) -> Result<(), RepositoryError>;
    pub async fn enqueue_events(conn: &mut PgConnection, events: &[EventEnvelope]) -> Result<(), RepositoryError>;
    pub async fn claim(conn: &mut PgConnection, event_types: &[String], limit: i64) -> Result<Claimed, RepositoryError>;
    pub async fn delete(conn: &mut PgConnection, id: Uuid) -> Result<(), RepositoryError>;
    pub async fn retry(conn: &mut PgConnection, id: Uuid, error: &str) -> Result<(), RepositoryError>;
    pub async fn requeue(conn: &mut PgConnection, id: Option<Uuid>, event_type: Option<&str>) -> Result<u64, RepositoryError>;
    pub async fn expire_sensitive(conn: &mut PgConnection) -> Result<u64, RepositoryError>;

    pub struct Claimed {
        pub events: Vec<EventEnvelope>,
        pub rows: usize,
    }
}

pub mod inbox {
    pub async fn record(conn: &mut PgConnection, table: &'static str, entry: &InboxEntry) -> Result<bool, RepositoryError>;
    pub async fn contains(conn: &mut PgConnection, table: &'static str, entry: &InboxEntry) -> Result<bool, RepositoryError>;
}
```

- `enqueue` writes the `ActionPerformed` and the events. `enqueue_events` is only for writes that change no data (e.g., `inventory` refusing a ticket). Both end with `SELECT pg_notify('outbox', '')`, which Postgres delivers on commit.
- `claim`, `delete`, and `retry` are used only by `app`'s dispatcher, inside its transaction:

```sql
SELECT id, event_type, payload FROM outbox.events
WHERE failed_at IS NULL AND next_attempt_at <= now() AND event_type = ANY($1)
ORDER BY created_at, id
LIMIT $2
FOR UPDATE SKIP LOCKED;
```

- `claim` reads `payload` as a `serde_json::Value` and decodes each row into an `EventEnvelope` on its own, so one bad row never blocks the others. `events` holds the rows that decoded and `rows` counts every row claimed, so the dispatcher keeps draining after a batch where nothing decoded. A row that doesn't decode is left out of `events` and, in the same transaction, marked failed (`attempts = attempts + 1`, `failed_at = now()`, `last_error = 'undecodable envelope'`, and its payload cleared to `'{}'` if it is sensitive); it is logged at `error` level with its id and type only.

- `retry` records a failed delivery. It first reads the event's `sensitive` and `payload->'payload'->>'expires_at'`, and computes `expired` in Rust: the event is sensitive and `expires_at` parses as RFC 3339 and is not after now. A missing or invalid `expires_at` is not expired, so it never breaks the retry. Then:

```sql
UPDATE outbox.events SET
  attempts        = attempts + 1,
  last_error      = CASE WHEN sensitive THEN 'sensitive event failed' ELSE $2 END,
  next_attempt_at = now() + LEAST(power(2, attempts) * interval '5 seconds', interval '1 hour'),
  failed_at       = CASE WHEN attempts + 1 >= 10 OR $3 THEN now() END,
  payload         = CASE WHEN sensitive AND (attempts + 1 >= 10 OR $3) THEN '{}'::jsonb ELSE payload END
WHERE id = $1;
```

- A sensitive event's `last_error` is never the subscriber's message, which could hold data from the payload; the dispatcher's log for it also carries only the id and type.
- Every sensitive event carries `expires_at` in its payload (`LoginCodeRequested` does). On the first failed attempt after it, the payload is cleared and the event is marked failed at once: the secret is useless by then, and `requeue` never takes it back. Without an `expires_at`, it is cleared at the 10th attempt.

- `requeue` is used only by `app`'s `requeue-failed` command. It takes an id, an event type, or both, puts the matching failed events that aren't sensitive back in the queue, returns how many, and ends with `SELECT pg_notify('outbox', '')`:

```sql
UPDATE outbox.events SET
  attempts        = 0,
  last_error      = NULL,
  failed_at       = NULL,
  next_attempt_at = now()
WHERE failed_at IS NOT NULL AND NOT sensitive
  AND ($1::uuid IS NULL OR id = $1)
  AND ($2::text IS NULL OR event_type = $2);
```

- `expire_sensitive` is used only by `app`'s auth cleanup job. It locks the pending sensitive events (`sensitive AND failed_at IS NULL`, `FOR UPDATE SKIP LOCKED`), keeps those whose `expires_at` has passed (checked in Rust as in `retry`), and marks them failed with `last_error = 'sensitive event expired'` and the payload cleared to `'{}'`, whether or not their type has a subscriber. It returns how many.
- `enqueue` and `enqueue_events` refuse an envelope whose payload is `null` (its event failed to serialize) with `RepositoryError::Unexpected`, writing nothing. Every event is a struct with named fields, so its payload is a JSON object, never `null`; a unit struct (`struct Ping;`) would serialize to `null` and always be rejected, so an event never is one.

- `inbox::record` runs `INSERT ... ON CONFLICT DO NOTHING` and returns `true` when it inserted. `table` is a constant such as `"weighing.inbox"`, so the SQL is built with `AssertSqlSafe(format!(...))`.
- `inbox::contains` is for a subscriber whose effect can't be in the transaction (sending a message): it checks before acting.
