# Crate: shared_kernel

What every module shares: `Caller` and `Actor`, errors, pagination, events, the outbox and inbox SQL, and the value objects used by more than one module. It depends on no module and holds no module's business rules.

## Features

| Feature | Adds | Enabled by |
|---|---|---|
| (default) | everything not listed below | every crate |
| `postgres` | the `outbox` and `inbox` functions (sqlx) | modules (for `infra/database`) and `app` |
| `http` | `IntoResponse` for `UseCaseError`, the extractors (axum), and the OpenAPI schemas of `ErrorBody` and `PageMeta` (utoipa) | modules (for `infra/http`) and `app` |
| `export` | `ExportEntry` and the CSV writer of the company data export (chrono-tz, rust_decimal); see Data export | the modules with an `export_company` query, `data_export`, and `app` |

The crate's own tests enable every feature (a dev-dependency on itself), so `cargo test -p shared_kernel` runs every test.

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
│   └── <module>.rs     # the events each module publishes: party.rs, auth.rs, inventory.rs, weighing.rs
├── export/             # feature export: entry.rs (ExportEntry), csv.rs (CsvWriter, CsvField)
├── postgres/           # feature postgres: outbox.rs, inbox.rs
└── value_objects/      # one file per value object
```

## Value objects

Enums are stored and serialized as the snake_case text listed for each one: `#[serde(rename_all = "snake_case")]`, plus `as_str()` and `FromStr` (an unknown value is `DomainError::Invalid`) for the database. `Channel::WhatsApp` also needs `#[serde(rename = "whatsapp")]`, because `snake_case` would turn it into `whats_app`. Each enum also has `ALL` (every variant) and `Display` (the stored text), and with the `http` feature derives `ToSchema`, so modules can use it in their OpenAPI types.

### Document

CPF or CNPJ. Input may come masked; the value is kept without punctuation, in uppercase, always as text (`VARCHAR(14)`), never as a number. After normalization, 11 characters means CPF and 14 means CNPJ.

- CPF: 11 digits, check digits by modulo 11.
- CNPJ: 14 characters. The first 12 accept digits and letters (alphanumeric CNPJ, issued since 2026-07-31), and the last 2 (check digits) are always digits. Numeric and alphanumeric CNPJs coexist.
- CNPJ check digits: each character's value is its ASCII code minus 48 (`'0'` = 0, `'9'` = 9, `'A'` = 17, `'Z'` = 42). Modulo 11 with weights `5,4,3,2,9,8,7,6,5,4,3,2` for the first digit and `6,5,4,3,2,9,8,7,6,5,4,3,2` for the second, which includes the first digit. Remainder 0 or 1 → digit 0; otherwise, 11 − remainder.
- Reject sequences of a single repeated character (`00000000000000`, `11111111111`), which pass the calculation.
- Required tests: `12ABC34501DE35` (valid alphanumeric CNPJ), `11222333000181` (valid numeric CNPJ), `52998224725` (valid CPF), and the same three with the last digit changed (invalid).
- `root()`: the whole CPF, or the first 8 characters of a CNPJ (matriz and filiais share them). Documents with the same root belong to the same owner.
- `kind()` returns a `DocumentKind`: `Cpf` or `Cnpj`.

### The others

- `Phone`: kept in E.164 (`+5514999999999`). Input may come masked; a Brazilian number without a country code gets `+55`.
- `Email`: kept in lowercase, trimmed, with a simple format check; whitespace and control characters (such as NUL) are rejected.
- `Permission`: `resource:action`, where the action is `create`, `read`, `update`, or `delete`. `Permission::new(value, catalog: &[&str])` also requires it to be in the catalog `app` builds from every module's `PERMISSIONS`.
- `Channel`: `Email` or `WhatsApp` (`email` / `whatsapp`). SMS isn't used for now.
- `LoginCodePurpose`: `SignUp`, `Login`, `ContactChange`, or `CompanyPurge` (`sign_up` / `login` / `contact_change` / `company_purge`).
- `TicketStockKind`: `Entry` or `Exit` (`entry` / `exit`).
- `Address`: `street`, `number`, `complement` (optional), `district`, `city`, `city_code` (the IBGE code, 7 digits), `state` (one of the 27 UFs, two uppercase letters), and `zip` (the CEP, 8 digits, kept without the mask). Used by `party` (partners) and `fiscal` (the issuer). Built with `Address::new(AddressFields { .. })`, a struct with the same fields (`complement: Option<String>`); text fields (`street`, `number`, `complement`, `district`, `city`) are trimmed, a blank complement becomes `None`, and each field has a getter. A text field with a control character (such as a line break or NUL) or above 200 characters is `DomainError::Invalid` on that field ("A rua tem caracteres inválidos.", "A rua deve ter no máximo 200 caracteres."); the 200-character limit is a technical guard, to be confirmed with the user.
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
    #[error("{message}")]
    RateLimited { code: &'static str, message: String },
    #[error("{service} failed")]
    Gateway {
        service: &'static str,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}
```

With the `postgres` feature, the kernel implements `From<sqlx::Error> for RepositoryError` (modules can't, because of the orphan rule), so `?` converts sqlx errors in `infra/database`: a unique or foreign key violation becomes `Conflict` with the constraint's name, and any other error becomes `Unexpected`, keeping it as the source.

With the `http` feature, `UseCaseError` implements axum's `IntoResponse` (modules can't, because of the orphan rule). The body is `{ "error": { "code": "...", "message": "...", "field": "..." } }`, with `field` only for `Invalid`. For 500 and 502, the details go only to the log. The body's type is `ErrorBody { error: ErrorDetail { code, message, field: Option<String> } }`, which derives `ToSchema`, so every module's OpenAPI can reference it. `ErrorBody::new(code, message)` builds one without `field`, and `http::error_response(status, code, message)` turns one into a response, for errors that aren't a `UseCaseError` (`app`'s 405, 429, and 503).

| Error | Status | `code` | `message` |
|---|---|---|---|
| `DomainError::Invalid` | 422 | `invalid` | its own |
| `DomainError::Rule` | 422 | its own | its own |
| `UseCaseError::Unauthenticated` | 401 | `unauthenticated` | Faça login para continuar. |
| `UseCaseError::Forbidden` | 403 | `forbidden` | Você não tem permissão para esta ação. |
| `UseCaseError::NotFound` | 404 | `not_found` | Registro não encontrado. |
| `UseCaseError::Conflict` | 409 | its own | its own |
| `UseCaseError::RateLimited` | 429 | its own | its own |
| `UseCaseError::Gateway` | 502 | `gateway_error` | Serviço externo indisponível. Tente novamente em instantes. |
| `RepositoryError::Conflict` | 409 | `conflict` | Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente. |
| `RepositoryError::Unexpected` | 500 | `internal` | Erro interno. Tente novamente. |
| input rejected by an extractor | 400 | `bad_request` | Requisição inválida. |
| no active company (`Actor` extractor) | 400 | `company_required` | Selecione uma companhia. |

## HTTP extractors (feature `http`)

- `ApiJson<T>`, `ApiQuery<T>`, and `ApiPath<T>` work like axum's `Json`, `Query`, and `Path`, but a rejection answers 400 `bad_request` with the error body.
- `Option<ApiJson<T>>` is for an optional body: an empty body (with or without a `Content-Type`) is `None`; any other body is read as `ApiJson<T>`, with the same 400 and the route's body limit.
- `Caller` and `Actor` implement `FromRequestParts`, reading what `app`'s middleware puts in the request extensions. `Caller` is always there. `Actor` is there only when the request has an active company; without it, the extractor answers 401 `unauthenticated` for an anonymous caller and 400 `company_required` otherwise.
- `http::CompanyRejection` (`MalformedHeader` or `NotAMember`) is what `app` puts in the extensions instead of an `Actor` when the `X-Company-Id` header can't give one. Only the `Actor` extractor answers it (400 `bad_request` or 403 `forbidden`), so a route that takes only the `Caller` ignores the header.
- `http::ActorUse` is a flag `app` puts in the extensions next to an `Actor`; the `Actor` extractor sets it when it hands the `Actor` to a handler (`is_used()`), so `app` knows the request acted on a company (see RequestHandled in `app/CLAUDE.md`). Cloning it shares the flag.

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
- A subscriber handles one event type. Its `name()` is stable and unique: `<module>.<EventType>` (`weighing.PartnerPurged`). Its inbox entry is `InboxEntry { event_id: event.id, subscriber: self.name() }`.
- `handle` returns an error to have the event delivered again later. An error message never includes the payload: the outbox keeps it in `last_error`. A subscriber maps a `decode` error to a fixed text (`event.decode().map_err(|_| "could not decode the <EventType> payload")?`), because serde's message can echo a payload value.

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
}

impl ActionPerformed {
    pub fn new(origin: &impl Origin, action: &str, entity: &str, entity_id: Uuid) -> Self;
    pub fn before(self, state: serde_json::Value) -> Self;
    pub fn after(self, state: serde_json::Value) -> Self;
    pub fn personal_fields<S: Into<String>>(self, paths: impl IntoIterator<Item = S>) -> Self;
    pub fn subject_ids(self, ids: impl IntoIterator<Item = Uuid>) -> Self;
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

### Catalog

Every event, its payload, and who publishes and consumes it. Ids are `Uuid`, times `DateTime<Utc>`, contacts and codes `String`.

| Event | Payload | Publisher | Consumers |
|---|---|---|---|
| `UserRegistered` | `user_id`, `email`, `phone`, `confirmation_channel: Channel` | `party` | `auth` |
| `UserConfirmed` | `user_id` | `auth` | `party` |
| `UserRemoved` | `user_id` | `party` | `auth` |
| `UserPurged` | `user_id` | `party` | `auth`, `notification`, `audit`, `data_export` |
| `ContactChangeRequested` | `user_id`, `channel: Channel`, `destination` (the new e-mail or phone) | `party` | `auth` |
| `ContactChangeConfirmed` | `user_id`, `channel: Channel`, `destination` | `auth` | `party` |
| `MemberAdded` | `company_id`, `company_name`, `user_id` | `party` | `notification` |
| `CompanyRemoved` | `company_id` | `party` | `auth` |
| `CompanyPurgeRequested` | `purge_request_id`, `company_id`, `user_id`, `channel: Channel`, `destination` (the owner's e-mail or phone) | `party` | `auth` |
| `CompanyPurgeConfirmed` | `purge_request_id`, `user_id` | `auth` | `party` |
| `CompanyPurgeScheduled` | `company_id`, `company_name`, `requested_by`, `purge_at` | `party` | `notification` |
| `CompanyPurgeCanceled` | `company_id`, `company_name`, `canceled_by: Option<Uuid>` | `party` | `notification` |
| `CompanyExportRequested` | `purge_request_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>` | `party` | `data_export` |
| `CompanyExportReady` | `export_id`, `company_id`, `company_name`, `requested_by`, `owner_ids: Vec<Uuid>`, `expires_at` | `data_export` | `party`, `notification` |
| `CompanyPurged` | `company_id` | `party` | `weighing`, `inventory`, `finance`, `fiscal`, `auth`, `audit` |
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
| `MovementRegistered` | `movement_id`, `company_id`, `product_id`, `category: String` (the product's category as stored, e.g., `grain`), `kind: MovementKind`, `transfer_purpose: Option<TransferPurpose>`, `counterparty_id: Option<Uuid>`, `source_ticket_id: Option<Uuid>`, `input_purchase_id: Option<Uuid>`, `purchase_id: Option<Uuid>`, `reverses_id: Option<Uuid>`, `occurred_at`, `changes: Vec<BalanceChange>` (`company_id`, `product_id`, `owner_id: Option<Uuid>`, `harvest_id: Option<Uuid>`, `delta: i64`) | `inventory` | `finance` |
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
    pub async fn claim(conn: &mut PgConnection, event_types: &[String], limit: i64) -> Result<Vec<EventEnvelope>, RepositoryError>;
    pub async fn delete(conn: &mut PgConnection, id: Uuid) -> Result<(), RepositoryError>;
    pub async fn retry(conn: &mut PgConnection, id: Uuid, error: &str) -> Result<(), RepositoryError>;
    pub async fn requeue(conn: &mut PgConnection, id: Option<Uuid>, event_type: Option<&str>) -> Result<u64, RepositoryError>;
}

pub mod inbox {
    pub async fn record(conn: &mut PgConnection, table: &'static str, entry: &InboxEntry) -> Result<bool, RepositoryError>;
    pub async fn contains(conn: &mut PgConnection, table: &'static str, entry: &InboxEntry) -> Result<bool, RepositoryError>;
}
```

- `enqueue` writes the `ActionPerformed` and the events. `enqueue_events` is only for writes that change no data (e.g., `inventory` refusing a ticket). Both end with `SELECT pg_notify('outbox', '')`, which Postgres delivers on commit. `enqueue_events(&[])` writes nothing and sends no notification.
- `claim`, `delete`, and `retry` are used only by `app`'s dispatcher, inside its transaction:

```sql
SELECT payload FROM outbox.events
WHERE failed_at IS NULL AND next_attempt_at <= now() AND event_type = ANY($1)
ORDER BY created_at, id
LIMIT $2
FOR UPDATE SKIP LOCKED;

UPDATE outbox.events SET
  attempts        = attempts + 1,
  last_error      = $2,
  next_attempt_at = now() + LEAST(power(2, attempts) * interval '5 seconds', interval '1 hour'),
  failed_at       = CASE WHEN attempts + 1 >= 10 THEN now() END,
  payload         = CASE WHEN attempts + 1 >= 10 AND sensitive THEN '{}'::jsonb ELSE payload END
WHERE id = $1;
```

- `claim` with no event types returns nothing. A stored envelope that `claim` can't decode isn't returned: it goes to `retry`, so it follows the backoff and ends failed instead of blocking every batch.
- `requeue` is used only by `app`'s `requeue-failed` command. It takes an id, an event type, or both, puts the matching failed events that aren't sensitive back in the queue, returns how many, and ends with `SELECT pg_notify('outbox', '')`. With neither an id nor a type, it returns 0 and changes nothing:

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

- `inbox::record` runs `INSERT ... ON CONFLICT DO NOTHING` and returns `true` when it inserted. `table` is a constant such as `"weighing.inbox"`, so the SQL is built with `AssertSqlSafe(format!(...))`; a `table` that isn't a lowercase `schema.table` is refused with `RepositoryError::Unexpected`.
- `inbox::contains` is for a subscriber whose effect can't be in the transaction (sending a message): it checks before acting.

## Data export (feature `export`)

What every module's `export_company` query needs to hand its files to `data_export`, written in the Format of `crates/data_export/CLAUDE.md`.

```rust
pub struct ExportEntry {
    path: String,
    bytes: Vec<u8>,
}

impl ExportEntry {
    pub fn new(path: impl Into<String>, bytes: Vec<u8>) -> Result<Self, DomainError>;
    pub fn path(&self) -> &str;
    pub fn bytes(&self) -> &[u8];
    pub fn into_parts(self) -> (String, Vec<u8>);
}

pub struct CsvField<'a>(Cow<'a, str>);

impl<'a> CsvField<'a> {
    pub fn empty() -> Self;
    pub fn text(value: impl Into<Cow<'a, str>>) -> Self;
    pub fn uuid(value: Uuid) -> Self;
    pub fn integer(value: i64) -> Self;
    pub fn money(cents: i64) -> Self;
    pub fn quantity(value: i64, decimals: u8) -> Self;
    pub fn decimal(value: Decimal) -> Self;
    pub fn date(value: NaiveDate) -> Self;
    pub fn date_time(value: DateTime<Utc>) -> Self;
    pub fn date_time_seconds(value: DateTime<Utc>) -> Self;
    pub fn boolean(value: bool) -> Self;
    pub fn as_str(&self) -> &str;
}

pub struct CsvWriter<const N: usize> { .. }

impl<const N: usize> CsvWriter<N> {
    pub fn new(header: [&str; N]) -> Self;
    pub fn row(&mut self, fields: [CsvField<'_>; N]);
    pub fn finish(self, path: impl Into<String>) -> Result<ExportEntry, DomainError>;
}
```

- `ExportEntry` is one file inside the .zip: its path, with the module's folder (`balanca/tickets.csv`, `fiscal/notas/emitidas/<access_key>.xml`), and its bytes. The path is relative, with `/` between folders; an empty path, a leading `/`, an empty, `.`, or `..` segment, a `\`, a `:`, or a control character is `DomainError::Invalid` on `path` ("O caminho do arquivo da exportação é inválido."). Its `Debug` shows the path and the size, never the bytes. Files that aren't CSV (the notes' XML and PDF) go into an `ExportEntry` exactly as stored.
- `CsvWriter::new` writes the UTF-8 BOM and the header line (in pt-BR); each `row` takes exactly one field per column, checked by the compiler, and a writer needs at least one column. Fields are separated by `;` and each line ends with CRLF (RFC 4180). A value with `;`, `"`, CR, or LF is quoted with `"`, doubling its `"`; the header is quoted the same way. In a file of one column, an empty value is written as `""`, so its row isn't read as a blank line.
- `CsvField` turns each value into its text. Only `text` is guarded against formulas: the other constructors write numbers, dates, ids, and fixed words, never guarded (a negative amount stays `-0,50`).

| Constructor | For | Example |
|---|---|---|
| `empty()`, `CsvField::default()` | no value; an `Option` is `value.map(CsvField::uuid).unwrap_or_default()` | (an empty field) |
| `text` | text as stored, and enum values already turned into the pt-BR words users read (`Entrada`, `Saída`, `A prazo`); a value that starts with `=`, `+`, `-`, `@`, a tab, or a carriage return gets a `'` in front, so a spreadsheet never runs it as a formula (OWASP CSV injection) | `Saída`, `'=SOMA(A1)` |
| `uuid` | ids and the ids they point to, lowercase with hyphens | `0192f1c2-7a3b-7c4d-8e5f-60718293a4b5` |
| `integer` | counts and whole numbers (weights in whole kilograms) | `18000` |
| `money` | money kept in cents: reais with two decimals after a comma, no thousands separator | `1234,56`, `-0,50` |
| `quantity(value, decimals)` | an integer kept in the smallest unit, shown in the product's unit: `decimals` is 3 for grams to kg and milliliters to L, 0 for units; trailing zeros are dropped | `18000,5`, `18000`, `0,001` |
| `decimal` | percentages and measured values kept as `rust_decimal`, with a comma and no trailing zeros | `3,125`, `18` |
| `date` | a business date (`NaiveDate`) | `07/03/2026` |
| `date_time` | a time, in Brasília (`America/Sao_Paulo`) | `15/10/2026 10:05` |
| `date_time_seconds` | a time with its seconds, in Brasília, where the seconds matter (audit's `occurred_at`) | `15/10/2026 10:05:59` |
| `boolean` | yes or no, as users read it | `Sim`, `Não` |
