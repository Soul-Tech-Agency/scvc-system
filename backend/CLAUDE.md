# Backend

Modular monolith in Rust: a Cargo workspace where each business module is a crate with three Clean Architecture layers: `enterprise`, `application`, and `infra`.

**Stack:** Rust, Tokio, Axum, sqlx 0.9, PostgreSQL 15+.

This file is the index of the backend's technical rules: the rules every task needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Docs to read

Read only what the task needs. Claude Code loads a folder's `CLAUDE.md` when you read a file inside that folder, so never read a doc that is already in your context.

Read the index (`CLAUDE.md`) of each folder you change, then only the topic files the task touches. For a module, read its `CLAUDE.md` index, then only its `docs/` files for the subject of the task.

| Task | Docs |
|---|---|
| Work in a module | this file, the topic files below the task touches, and `crates/<module>/CLAUDE.md`, then only the files in `crates/<module>/docs/` for the subject of the task |
| Work in `crates/shared_kernel/` (a new event, a shared value object) | this file + `crates/shared_kernel/CLAUDE.md`, then only the files in `crates/shared_kernel/docs/` the task touches |
| Work in `app/` (wiring, middleware, dispatcher, adapters, jobs) | this file + `app/CLAUDE.md`, then only the files in `app/docs/` the task touches |
| `inventory` product categories | `crates/inventory/docs/product-categories.md` |
| A new module | `docs/CLAUDE-module-template.md` |

A module's `CLAUDE.md` already says what it needs from other modules (events, payloads, ports). Don't read other modules' docs or code unless the task changes them.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/architecture.md` | Module structure (folders, `mod.rs`, `lib.rs`), the layers `enterprise`, `application`, and `infra`, and creating a module | creating files or folders in a module, or a new module |
| `docs/usecases.md` | The shape of a usecase (`Request`, `Response`, `UseCase`), naming, `&Actor` and `&Caller`, and deletion (`remove`, `purge`) | writing or changing a usecase |
| `docs/authorization.md` | Permissions, owners, integration keys, `System`, company isolation, and company kinds (`COMPANY_KINDS`) | adding a permission or a usecase, or a company kind |
| `docs/http.md` | Errors and their HTTP status, pagination, routes and bodies, extractors, money (cents and the R$ 100 bilhões cap), and the OpenAPI spec | writing a handler, a route, an error, a `list`, or any money input |
| `docs/events-and-queries.md` | Publishing and subscribing to events, idempotency, payloads, and ports between modules | publishing or consuming an event, or reading another module's data |
| `docs/gateways-and-audit.md` | External services through gateways, and `ActionPerformed` (actions, personal fields, subjects) | calling an external service, or any usecase that changes data |
| `docs/database.md` | Table design (nullable columns, 1:1 tables, `origin`/`origin_id`), concurrency with `version`, and migrations per module (`sqlx.toml`, `migrate`) | creating or changing tables, repositories, or migrations |
| `docs/production-data.md` | Changing what is already in production: migration rules, rules change forward, stored JSON | writing any migration, or changing a rule, an event payload, or stored JSON |
| `docs/testing.md` | Unit and migration tests, and the validation commands | writing tests, and before finishing any task |

## Workspace

```
backend/
├── Cargo.toml          # [workspace]: every crate in members; shared versions in [workspace.dependencies]
├── app/                # binary: wiring, middleware, outbox dispatcher, port adapters, jobs
├── crates/
│   ├── shared_kernel/  # Caller and Actor, errors, pagination, events, outbox and inbox SQL, shared value objects
│   └── <module>/       # party, auth, notification, inventory, weighing, finance, fiscal, audit, data_export, tasks, staff, procurement, drying; specified, not built yet: farming
└── docs/               # topic files and the module template
```

## Boundary rules (non-negotiable)

1. A module never depends on another module: module crates depend only on `shared_kernel` and external libraries, and `shared_kernel` depends on no module.
2. Modules talk in two ways only: changes go through events (see `docs/events-and-queries.md`, Events), and reads go through ports (see `docs/events-and-queries.md`, Queries between modules).
3. Each module owns its tables, in a Postgres schema named after it (`party.users`). No module reads or writes another module's tables, not even in a `JOIN`. There are no foreign keys between modules: a reference to another module's record is just its UUID.
4. Only `app` depends on the modules: it runs their migrations, implements their ports, builds their gateways, mounts their routers, and registers their subscribers.

## Conventions

- Minimal changes: only what the task needs. No refactoring, renaming, or reformatting outside it.
- No inline comments in code.
- No `unwrap()` or `expect()` outside tests.
- Identifiers and docs (`.md`) in English; texts users read (error messages, notifications) in pt-BR.
- Ids are UUID v7 (`Uuid::now_v7()`); times are `DateTime<Utc>`, stored as `TIMESTAMPTZ`. A date or month the business sees, taken from a time (a `NaiveDate`, the start of a month), is in Brasília time (`America/Sao_Paulo`, with `chrono-tz`), not UTC: 22:00 in Brasília is already the next day in UTC.
- Money is integer cents, and every money input is capped at R$ 100 bilhões (see Money in `docs/http.md`).
- SQL always uses bind parameters. In sqlx 0.9, a query string built at runtime must be wrapped in `AssertSqlSafe(...)`.
- Items under "Pending" in a `CLAUDE.md` are not implemented.
