# Module structure and layers

## Module structure

```
crates/<module>/                # English name, snake_case
├── Cargo.toml
├── CLAUDE.md                   # the module's business rules
├── build.rs                    # cargo:rerun-if-changed=migrations, so a new migration is embedded on incremental builds
├── sqlx.toml                   # schema and migrations table (see Migrations in `docs/database.md`)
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
- Usecases never write events or audit records themselves: they hand them to the repository together with the change (see `docs/events-and-queries.md` and `docs/gateways-and-audit.md`).

**infra**
- `database/`: `Pg<Entity>Repository` implements the trait with sqlx. Rows are private `FromRow` structs turned into entities with `restore`. No sqlx type leaves `infra` (see `docs/http.md`, Errors).
- `http/`: handlers only turn the HTTP request into the usecase's `Request`, call `handle`, and turn `data` into a response type that derives `Serialize` (see `docs/http.md`). No business rules.
- `events/` and `gateways/`: see `docs/events-and-queries.md` and `docs/gateways-and-audit.md`.
- `jobs/`: one function per job that `app` runs on a schedule (e.g., `party::purge_unconfirmed_users(pool, request_id)`). It builds the usecase with its `Pg` repositories and calls it as `System`; `app` only schedules it (see `app/docs/jobs.md`).

## Creating a module

1. `cargo new --lib crates/<module>`, or `cargo init --lib crates/<module>` if the folder already exists (e.g., holding only its `CLAUDE.md`), and check that it was added to `members`.
2. Create the structure above, with `sqlx.toml` and `migrations/`, and the `CLAUDE.md` from `docs/CLAUDE-module-template.md` if it doesn't exist. Add the module to the table in Company kinds (`docs/authorization.md`).
3. In `app`: run its `migrate`, mount its router, register its subscribers, implement its ports, and build its gateways.
