# Backend

Modular monolith in Rust: a Cargo workspace where each business module is a crate with three Clean Architecture layers: `enterprise`, `application`, and `infra`.

**Stack:** Rust, Tokio, Axum, sqlx 0.9, PostgreSQL 15+.

## Docs to read

Read only what the task needs. Claude Code loads a folder's `CLAUDE.md` when you read a file inside that folder, so never read a doc that is already in your context.

| Task | Docs |
|---|---|
| Work in a module | this file + `crates/<module>/CLAUDE.md` |
| Work in `crates/shared_kernel/` (a new event, a shared value object) | this file + `crates/shared_kernel/CLAUDE.md` |
| Work in `app/` (wiring, middleware, dispatcher, adapters, jobs) | this file + `app/CLAUDE.md` |
| `inventory` product categories | `crates/inventory/docs/product-categories.md` |
| A new module | `docs/CLAUDE-module-template.md` |

A module's `CLAUDE.md` already says what it needs from other modules (events, payloads, ports). Don't read other modules' docs or code unless the task changes them.

## Workspace

```
backend/
├── Cargo.toml          # [workspace]: every crate in members; shared versions in [workspace.dependencies]
├── app/                # binary: wiring, middleware, outbox dispatcher, port adapters, jobs
├── crates/
│   ├── shared_kernel/  # Caller and Actor, errors, pagination, events, outbox and inbox SQL, shared value objects
│   └── <module>/       # party, auth, notification, inventory, weighing, finance, fiscal, audit, data_export
└── docs/               # module template
```

## Boundary rules (non-negotiable)

1. A module never depends on another module: module crates depend only on `shared_kernel` and external libraries, and `shared_kernel` depends on no module.
2. Modules talk in two ways only: changes go through events (see Events), and reads go through ports (see Queries between modules).
3. Each module owns its tables, in a Postgres schema named after it (`party.users`). No module reads or writes another module's tables, not even in a `JOIN`. There are no foreign keys between modules: a reference to another module's record is just its UUID.
4. Only `app` depends on the modules: it runs their migrations, implements their ports, builds their gateways, mounts their routers, and registers their subscribers.

## Module structure

```
crates/<module>/                # English name, snake_case
├── Cargo.toml
├── CLAUDE.md                   # the module's business rules
├── build.rs                    # cargo:rerun-if-changed=migrations, so a new migration is embedded on incremental builds
├── sqlx.toml                   # schema and migrations table (see Migrations)
├── migrations/
└── src/
    ├── lib.rs
    ├── application/
    │   ├── gateways/           # traits for external services; only in modules that call one
    │   ├── ports/              # traits for reads from other modules
    │   ├── queries/            # read-only queries offered to other modules
    │   ├── repositories/
    │   │   ├── traits/         # person_repository.rs
    │   │   └── fakes/          # person_repository.rs (in memory, tests only)
    │   └── usecases/
    │       └── person/         # get.rs, list.rs, register.rs, update.rs, remove.rs, purge.rs
    ├── enterprise/
    │   ├── entities/           # person.rs
    │   └── value_objects/      # person/role.rs
    └── infra/
        ├── database/           # repository implementations (sqlx)
        ├── gateways/           # gateway implementations
        ├── http/               # Axum handlers and router
        ├── events/             # subscribers
        └── jobs/               # entry points of the module's jobs, which app schedules
```

- Every folder has a `mod.rs`, and every file or folder is declared in the `mod.rs` one level up: `usecases/mod.rs` → `person/mod.rs` → `get.rs`.
- `gateways/` and `ports/` also have a `fakes/` folder. Every `fakes` module is declared as `#[cfg(test)] pub(crate) mod fakes;`.
- `lib.rs` declares the layers without `pub` (`mod application; mod enterprise; mod infra;`) and exposes with `pub use` only what `app` uses: the router builder, the subscribers, the job entry points, `migrate`, `PERMISSIONS`, `COMPANY_KINDS`, `ApiDoc`, the port traits, the public queries, and the gateway implementations.

## Layers

**enterprise**
- Plain Rust: never imports `sqlx`, `axum`, `tokio`, `serde`, or anything from `application` or `infra`.
- Entities have private fields, getters, and two constructors that return `Result<_, DomainError>`: `new(...)` generates the id and validates every invariant; `restore(...)` rebuilds the entity from the database with its existing id.
- Value objects are immutable, validated on creation, and compared by value (`Clone`, `PartialEq`, `Eq`). The shared ones (`Document`, `Phone`, `Email`, `Address`, `Permission`, `Channel`, `PartnerType`, `LoginCodePurpose`, `TicketStockKind`, `MovementKind`, `TransferPurpose`, `CompanyKind`) come from `shared_kernel`: use them, never redefine them.

**application**
- Depends only on `enterprise` and `shared_kernel`.
- Repositories, ports, and gateways are `#[async_trait]` traits, injected as `Arc<dyn Trait>`, each with an in-memory fake.
- Usecases never write events or audit records themselves: they hand them to the repository together with the change (see Events and Audit).

**infra**
- `database/`: `Pg<Entity>Repository` implements the trait with sqlx. Rows are private `FromRow` structs turned into entities with `restore`. No sqlx type leaves `infra` (see Errors).
- `http/`: handlers only turn the HTTP request into the usecase's `Request`, call `handle`, and turn `data` into a response type that derives `Serialize` (see HTTP). No business rules.
- `events/` and `gateways/`: see Events and Gateways.
- `jobs/`: one function per job that `app` runs on a schedule (e.g., `party::purge_unconfirmed_users(pool, request_id)`). It builds the usecase with its `Pg` repositories and calls it as `System`; `app` only schedules it (see Jobs in `app/CLAUDE.md`).

## Usecases

One file per usecase (`usecases/person/get.rs`), with these items in this order:

1. `<Action><Entity>Request`: the data the usecase receives.
2. `<Action><Entity>Response`: the result in `data`; `list` responses also have `meta` (see Pagination).
3. `<Action><Entity>UseCase`: holds the repositories, ports, and gateways it uses.
4. Its `impl`, with `new(...)`, which only stores the dependencies, and `handle(...)`, which holds all the logic.
5. `#[cfg(test)] mod tests`, using the fakes. Usecase tests never touch the database.

```rust
pub struct GetPersonRequest {
    pub id: Uuid,
}

pub struct GetPersonResponse {
    pub data: Person,
}

pub struct GetPersonUseCase {
    person_repository: Arc<dyn PersonRepository>,
}

impl GetPersonUseCase {
    pub fn new(person_repository: Arc<dyn PersonRepository>) -> Self {
        Self { person_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPersonRequest,
    ) -> Result<GetPersonResponse, UseCaseError> {
        actor.require("person:read")?;

        let person = self
            .person_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("person"))?;

        Ok(GetPersonResponse { data: person })
    }
}
```

- Names use the entity in the singular (`GetPartnerUseCase`), except `list` (`ListPartnersUseCase`). Other usecases follow the same pattern (`RemoveAllSessionsUseCase`); the module's `CLAUDE.md` names them.
- `data` holds the entity acted on: the entity for `get`, `register`, and `update`; `Vec<Entity>` for `list`; the entity with `deleted_at` set for `remove`; the entity as it was before deletion for `purge`.
- Who is calling is never in the `Request`: it is the first argument of `handle`. Usecases on a company's data receive `&Actor`; the others (sign-up, login, the user's own profile, creating a company, listing the user's companies) receive `&Caller`. Both carry the `request_id` and the caller, which events and audit records need.

## Deletion

- `remove` is a soft delete (sets `deleted_at`); `purge` is a hard `DELETE`, irreversible.
- `get` and `list` ignore removed records, unless the module's `CLAUDE.md` says otherwise.
- Uniqueness ignores removed records: use a partial unique index (`CREATE UNIQUE INDEX ... WHERE deleted_at IS NULL`).

## Authorization

- Permissions are `resource:action`: the resource is the entity in snake_case (`partner`), and the action is `create` (`register`), `read` (`get` and `list`), `update` (`update`), or `delete` (`remove`). `purge` has no permission: only the company owner runs it. The module's `CLAUDE.md` gives the permission of any other usecase.
- Each module exports its permissions in `pub const PERMISSIONS: &[&str]`.
- `Owner` has every permission; `Restricted` only those granted to it. Integration keys (programs such as the scale automation) carry a fixed list and are never owners. `System` (subscribers and jobs) passes every check.
- A usecase on a company's data starts with `actor.require("partner:create")?`, or `actor.require_owner()?` when only the owner can run it. A usecase with a `&Caller` that needs a logged-in user starts with `let user_id = caller.require_user()?;`.
- Every table with a company's data has a `company_id`. Usecases always filter by `actor.company_id()`, never by a company id received in the `Request`.

## Company kinds

Each company has a kind (`CompanyKind`, from `shared_kernel`), and each module serves some kinds. A module that doesn't serve the active company's kind doesn't exist for it: the scale is only for grain merchants, and a future livestock module will be only for farms.

- Each module exports the kinds it serves in `pub const COMPANY_KINDS: &[CompanyKind]`.
- `app` answers 404 `not_found` to a module's routes when the active company's kind isn't in its `COMPANY_KINDS` (see `app/CLAUDE.md`). Usecases never check the kind.

| Module | `COMPANY_KINDS` |
|---|---|
| `party`, `auth`, `notification`, `audit`, `inventory`, `finance`, `fiscal`, `data_export` | `Farm`, `GrainMerchant` |
| `weighing` | `GrainMerchant` |

A new kind means a `CompanyKind` variant, a migration that updates the `CHECK` constraint on `party.companies`, and adding it to the `COMPANY_KINDS` of each module that serves it.

## Errors

Errors are only `shared_kernel` types, written with `thiserror`. Modules never define error enums.

| Error | Use for | HTTP |
|---|---|---|
| `DomainError::Invalid { field, message }` | invalid data in a value object or entity | 422 `invalid` |
| `DomainError::Rule { code, message }` | a broken business rule (`code` e.g. `insufficient_stock`) | 422, the rule's `code` |
| `UseCaseError::Unauthenticated` | a `&Caller` usecase that needs a user got an anonymous caller | 401 `unauthenticated` |
| `UseCaseError::Forbidden(_)` | a missing permission (returned by `require`) | 403 `forbidden` |
| `UseCaseError::NotFound(entity)` | a record, or a reference to another module, that doesn't exist in the company | 404 `not_found` |
| `UseCaseError::Conflict { code, message }` | a conflict the usecase detects (e.g., a ticket resent with other data) | 409, the conflict's `code` |
| `UseCaseError::RateLimited { code, message }` | a per-user limit the usecase detects | 429, the limit's `code` |
| `UseCaseError::Gateway { service, source }` | an external service failed | 502 `gateway_error` |
| `RepositoryError::Conflict(_)` | a unique or foreign key violation, or a version mismatch | 409 `conflict` |
| `RepositoryError::Unexpected(source)` | any other database error | 500 `internal` |

- Entities and value objects return `DomainError`, repositories `RepositoryError`, and usecases `UseCaseError`; `?` converts.
- A repository returns `Option` when the record may not exist, and the usecase turns `None` into `NotFound`.
- In `infra/database`, a unique or foreign key violation becomes `RepositoryError::Conflict`, and any other sqlx error becomes `Unexpected`, keeping it as the source.
- `message` is shown to users, so it is in pt-BR (`"Saldo insuficiente."`); `code` and `field` are English snake_case.

## Pagination

Every `list` is paginated.

- The `Request` has a `PageRequest` (`page` from 1; `per_page` from 1 to 100, default 20; anything else is `DomainError::Invalid`). Repository `list` methods take it and return `Page<Entity>` (`items`, `total`).
- The `Response` is `{ data: Vec<Entity>, meta: PageMeta }`, with `page`, `per_page`, and `total` in `meta`.
- Every list has a deterministic order that ends with a unique column (by default `created_at DESC, id DESC`); otherwise rows repeat or vanish between pages.

## HTTP

- Routes: register `POST /partners` (201); list `GET /partners?page=1&per_page=20&<filters>`; get `GET /partners/{id}`; update `PATCH /partners/{id}` with only the fields that change; remove `DELETE /partners/{id}`; purge `POST /partners/{id}/purge`; any other usecase `POST /partners/{id}/<action>`, unless the module's `CLAUDE.md` says otherwise. Everything else answers 200.
- Resources are plural kebab-case (`/participant-aliases`). The company never goes in the path: it is the active company, resolved by `app`.
- A free-text search filter is always named `search`, and a filter by CPF or CNPJ `document`: the audit records their values as `[anonymized]` (see `app/CLAUDE.md`).
- Bodies are `{ "data": ... }`, plus `"meta"` for lists; errors are `{ "error": { "code", "message", "field" } }`, with `field` only for `invalid`. JSON fields are snake_case, dates ISO 8601 with offset, quantities integers.
- Handlers get the caller with the kernel's `Actor` or `Caller` extractor, read input only with the kernel's `ApiJson`, `ApiQuery`, and `ApiPath` (so malformed input gets the same error body), and return `Result<_, UseCaseError>`. File uploads are the one exception: axum's `Multipart`, with its errors turned into 400 `bad_request`.
- Every route is documented in the OpenAPI spec (see OpenAPI).

## OpenAPI

The API's contract is an OpenAPI spec generated from the code with `utoipa`; the frontend generates its types from it.

- Every handler has `#[utoipa::path]` with its method, path, parameters, request body, every response it can give (the success, and each error status with the kernel's `ErrorBody`), the security it needs, and a `tag` with the module's name.
- Every operation has an explicit `operation_id`, unique across the whole API and stable: `<module>_<entity>_<usecase>` in snake_case, where `<entity>` is the entity whose Usecases table in the module's `CLAUDE.md` lists the usecase, and `<usecase>` is the usecase's name in that table (`party_user_register`, `party_user_request_contact_change`, `party_partner_list`, `auth_login_code_confirm_contact_change`, `audit_change_record_list`). When two routes serve the same usecase, the second adds what tells it apart (`auth_session_remove` and `auth_session_remove_current`). `app`'s own routes have no Usecases table and use `app_<resource>_<action>` (`app_health_get`, `app_permission_list`). utoipa's default, the function's name, repeats across modules and breaks the frontend's generated types; `app` has a test that fails when two operations share an id.
- Request and response types derive `ToSchema` (and `IntoParams` for query strings and paths) next to `Serialize`/`Deserialize`, in `infra/http`. Enums keep their snake_case values; money and quantities are integers, ids `uuid`, times `date-time`, and dates `date`.
- Each module's `infra/http` has a `#[derive(OpenApi)] pub struct ApiDoc` listing its paths and schemas, exported in `lib.rs`; `app` merges them (see `app/CLAUDE.md`).
- The spec is committed in `backend/openapi.json`. After changing a route or a request or response type, regenerate it with `cargo run -p app -- export-openapi`. A spec out of date is a defect.

## Events

Changes reach other modules through events, saved in a transactional outbox in Postgres and delivered by `app`. An event is never lost and never sent for a change that was rolled back.

- Event structs live in `shared_kernel`, named in the past tense (`PartnerPurged`), with simple payloads (ids, text, numbers, dates, kernel enums), never entities. A new event also goes into the catalog in `crates/shared_kernel/CLAUDE.md`.
- **Publishing:** the usecase builds `EventEnvelope::new(actor, &PartnerPurged { .. })` and hands it, with the `ActionPerformed`, to the repository write method, which saves the change and calls the kernel's `outbox::enqueue` in the same transaction.
- **Subscribing:** a subscriber in `infra/events/` implements the kernel's `EventSubscriber` for one event type, decodes the payload, and calls a usecase of its own module with `Actor::system(event.request_id, company_id)` or `Caller::system(event.request_id)`.
- **Idempotency:** delivery is at least once. The usecase's `Request` carries an `InboxEntry`, and its repository write method calls the kernel's `inbox::record` in the same transaction as the change; if the event was already recorded, it writes nothing else.
- Events don't arrive in order. When order matters, compare the event's `occurred_at` with what is stored.
- **Sensitive events** carry a secret (only `LoginCodeRequested`, with a login code). Subscribers ignore them once the secret has expired, and they never go to a log.
- **Payloads only grow.** A published event may still be in the outbox when a new version starts, so a payload only gains fields, as `Option` or with `#[serde(default)]`. A field is never renamed or removed, nor its type changed; a breaking change is a new event type, and the old one keeps its subscribers until none of it is left in the outbox.

## Queries between modules

A module reads another module's data only through a port:

1. The consumer declares an `#[async_trait]` trait in `application/ports/`, named after what it needs, returning `Result<_, UseCaseError>`, and exports it in `lib.rs`.
2. The provider offers read-only functions in `application/queries/`, exported in `lib.rs`. They take the pool and an explicit `company_id`, and return DTOs (`PartnerSummary`), never entities.
3. `app` implements the trait with an adapter that calls the provider's query. Tests use a fake from `application/ports/fakes/`.

The port `weighing` declares in `application/ports/partner_directory.rs`:

```rust
#[async_trait]
pub trait PartnerDirectory: Send + Sync {
    async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError>;
    async fn names(&self, company_id: Uuid, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError>;
}
```

- Ports only read. Anything that changes another module's state goes through an event.
- Methods take lists of ids, never one call per row.
- The provider always filters by the `company_id` it receives.
- Before saving a reference to another module (`partner_id`, `product_id`), the usecase checks it through the port and returns `UseCaseError::NotFound` if it doesn't exist in the company.

## Gateways

External services (SMTP, the WhatsApp API, SEFAZ) are called only through a gateway: a trait in `application/gateways/`, an implementation in `infra/gateways/`, and a fake. `app` builds the implementations from environment variables. Credentials never go to the database, the repository, or a log; the only exception is each company's A1 certificate, kept encrypted by `fiscal`. A failed call returns `UseCaseError::Gateway`.

## Audit

The `audit` module records every request and every change.

- Every usecase that changes data builds an `ActionPerformed`, and every repository write method takes it as a required parameter, so a change without an audit record doesn't compile. Reads don't build one.

```rust
let action = ActionPerformed::new(actor, "party.partner.update", "partner", partner.id())
    .before(before)
    .after(after)
    .personal_fields(["/name", "/phone", "/document"])
    .subject_ids([partner.id()]);
```

- The action is `<module>.<entity>.<usecase>`. `before` and `after` are `serde_json::Value`s built in `application` from the entity's getters (entities don't derive serde); `register` has no `before`, and `purge` has no `after`.
- `personal_fields` are the JSON Pointer paths (RFC 6901) of every value in `before`/`after` that holds personal data, one per list element (`/participants/0/name`). Personal data: names of users and partners, e-mails, phones, documents, state registrations, addresses (street, number, complement, district, and CEP; the city, its code, and the state don't identify a person on their own), plates, codes that may hold a document (a scale's participant code), every free text a user types (descriptions, notes, reasons), IPs, and user agents.
- `subject_ids` are the ids of the people the data is about (users, partners).
- A subscriber that deletes or unlinks data because of `UserPurged`, `PartnerPurged`, or `CompanyPurged` records one `ActionPerformed` for the whole operation: action `<module>.<event in snake_case>` (`weighing.partner_purged`), the entity and id of what was purged, and only counts in `after`.
- Access codes, session tokens, and key secrets never go into an audit record, an event (except `LoginCodeRequested`), or a log.
- Fakes keep the `ActionPerformed`s and events they receive, so tests can assert on them.

## Concurrency

When a rule spans several entities (e.g., "every company has at least one owner"), the main entity is loaded with its dependents and has a `version` column. `save` writes everything in one transaction, only if the version is unchanged (`UPDATE ... SET version = version + 1 WHERE id = $1 AND version = $2`); if no row is affected, it returns `RepositoryError::Conflict` and writes nothing.

## Table design

Tables have few columns that can be `NULL`. A column is nullable only when "no value" is a normal state for any row: `deleted_at`, the time of a state a row may never reach (`confirmed_at`), a truly optional field (a complement, a note), or a reference whose absence means something (`owner_id` `NULL` = the company's own stock).

- **Fields that exist together** (an address, bank details, a certificate) go in their own table, 1:1 with the main one: its primary key is the main row's id, and its columns are `NOT NULL`. No row means no group. In the entity, the group stays an `Option` of a struct or value object, and the repository reads and writes both tables in one transaction.
- **Data of only one kind or stage of a row** (the SEFAZ data of an issued note, the payment of a freight the company pays) goes in its own table the same way.
- **Where a row comes from**, when it can come from several places, is a pair of columns: `origin` (text, restricted by a `CHECK`) and `origin_id` (`NULL` only for an origin without a record, such as `manual`). Never one column per possible origin. In the entity, it is an enum with data.
- **A link between two records of the same module is stored on one side only**: the title points to the purchase that generated it, and the purchase doesn't keep the title's id.
- **A record that changes several things of the same kind** (a stock movement changing two balances) is a header plus one row per line, never a set of `destination_*` columns.
- When a nullable column depends on a kind, a `CHECK` constraint ties them (e.g., `counterparty_id` only on an `exit`).

## Migrations

Each module has its own Postgres schema and migrations, through sqlx 0.9's per-crate `sqlx.toml`. The `sqlx` dependency needs the `sqlx-toml` and `migrate` features, and sqlx-cli is installed with `cargo install sqlx-cli --features postgres,sqlx-toml`.

```toml
[migrate]
create-schemas = ["party"]
table-name = "party._sqlx_migrations"
```

- Table names are always schema-qualified (`party.users`), in migrations and in queries. Never change `search_path`.
- Run sqlx-cli from inside the module folder, so it picks up the module's `sqlx.toml`: `cd crates/<module> && sqlx migrate add -r <description>`, and `sqlx migrate run`.
- `lib.rs` exposes `migrate`, which `app` calls at startup:

```rust
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}
```

## Changing what is already in production

Production holds real data, and a release never loses, corrupts, or silently changes a record that exists. `app` runs the migrations at startup, so every rule below holds for every migration.

**Migrations**

- A migration is never edited or deleted once committed: it may have run in production, and sqlx refuses to start when an applied migration changed. A fix is a new migration.
- Changes are additive first (expand, then contract). To rename or reshape a column or a table: add the new one, copy the data into it in the same migration, and switch the code to it; drop the old one only in a later release, as a task of its own. Never `RENAME` or `DROP` in the release that introduces the replacement.
- A new `NOT NULL` column has a `DEFAULT`, or is filled in the same migration before the constraint is set.
- A destructive or narrowing change (dropping a column or a table, narrowing a type, removing a value from a `CHECK`, or adding a `CHECK`, a unique index, or a `NOT NULL` over existing rows) is made only when the task says the user approved it. The migration first proves that no row breaks it: a `DO` block that raises an exception when any row would, so the migration fails and changes nothing.
- A value stored as text for an enum is only ever added. Renaming one is adding the new value, moving the rows, and removing the old value in a later release.
- A migration moves or reshapes data; it never changes its meaning (a quantity, a price, an amount, a status). Business data is corrected through usecases (a reversal, an adjustment, a `Correction` transfer), so the correction is audited.
- Data a migration copies is checked in the same migration: a `DO` block compares the row counts, and the sums of money and quantities, between the old place and the new one, and raises an exception when they differ.
- Every migration starts with `SET LOCAL lock_timeout = '5s'`, so it fails instead of blocking the system when a table is busy. An index on a large table (movements, movement lines, tickets, audit records, outbox events) is created with `CREATE INDEX CONCURRENTLY`, in a migration of its own that starts with sqlx's `-- no-transaction` directive and uses `SET lock_timeout`.
- Every migration has its down file (`-r`), for development. Production only rolls forward: a mistake is fixed by a new migration, because the down file of a destructive step can't bring data back.

**Rules change forward**

- A new or changed business rule applies to the records created from then on. Existing records keep what was decided when they were made (a priced sale, a movement's cost, a withdrawal's fee). Changing past records is the user's explicit decision, carried out through usecases, never by recomputing them.

**Stored JSON**

- Events stay in the outbox while a new version starts, and failed ones can wait for days, so every later version must read them (see Events). The same goes for stored JSON read back by the code, such as `fiscal`'s `TaxRule.taxes`: a new version still reads the old shape.

## Conventions

- Minimal changes: only what the task needs. No refactoring, renaming, or reformatting outside it.
- No inline comments in code.
- No `unwrap()` or `expect()` outside tests.
- Identifiers and docs (`.md`) in English; texts users read (error messages, notifications) in pt-BR.
- Ids are UUID v7 (`Uuid::now_v7()`); times are `DateTime<Utc>`, stored as `TIMESTAMPTZ`. A date or month the business sees, taken from a time (a `NaiveDate`, the start of a month), is in Brasília time (`America/Sao_Paulo`, with `chrono-tz`), not UTC: 22:00 in Brasília is already the next day in UTC.
- SQL always uses bind parameters. In sqlx 0.9, a query string built at runtime must be wrapped in `AssertSqlSafe(...)`.
- Items under "Pending" in a `CLAUDE.md` are not implemented.

## Creating a module

1. `cargo new --lib crates/<module>`, or `cargo init --lib crates/<module>` if the folder already exists (e.g., holding only its `CLAUDE.md`), and check that it was added to `members`.
2. Create the structure above, with `sqlx.toml` and `migrations/`, and the `CLAUDE.md` from `docs/CLAUDE-module-template.md` if it doesn't exist. Add the module to the table in Company kinds.
3. In `app`: run its `migrate`, mount its router, register its subscribers, implement its ports, and build its gateways.

## Tests

- Unit tests live in each usecase file and use the fakes. Entities and value objects test their invariants in their own files.
- A usecase is finished only when its tests are written and pass.
- Every migration that copies, moves, or reshapes existing data has a migration test, written with it, in `backend/tests/migrations/` (the `backend/tests/` crate, a workspace crate of its own, is created with the first one). With `#[sqlx::test]` and the local Postgres, the test applies the module's migrations before it, inserts rows in the old shape (including edge cases: `NULL`s, removed rows, zeros, the largest values), applies the new migration, and checks that every row is in its new place with the same values.
- End-to-end tests come at the end of the project, also in `backend/tests/`. Don't write them now.

## Validation

While working, use `cargo check -p <crate>` and `cargo test -p <crate>`. Before finishing any task, run once from `backend/`:

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

If the project uses the `sqlx::query!` macros, run `cargo sqlx prepare --workspace` after changing queries. If a route or its types changed, run `cargo run -p app -- export-openapi`.
