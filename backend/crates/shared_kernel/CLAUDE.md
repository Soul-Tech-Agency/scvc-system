# Crate: shared_kernel

What every module shares: `Caller` and `Actor`, errors, pagination, events, the outbox and inbox SQL, and the value objects used by more than one module. It depends on no module and holds no module's business rules.

This file is the index of the kernel's docs: the features and the structure are below, and the rest live in the topic files in `crates/shared_kernel/docs/`, read only when the task touches their subject.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `crates/shared_kernel/docs/value-objects.md` | How enums are stored, `Document` (CPF and CNPJ), and every other shared value object (`Phone`, `Email`, `Permission`, `Channel`, `Address`, `CompanyKind`, `PartnerType`, ...) | using, adding, or changing a shared value object or enum |
| `crates/shared_kernel/docs/caller-and-actor.md` | `CallerKind`, `Caller`, `Actor`, `Origin`, and their permission checks | changing who calls or the permission checks, or building actors in tests |
| `crates/shared_kernel/docs/errors-and-http.md` | `DomainError`, `RepositoryError`, `UseCaseError`, their HTTP status, code, and message, the HTTP extractors, and pagination (`PageRequest`, `Page`, `PageMeta`) | changing an error, its response, an extractor, or pagination |
| `crates/shared_kernel/docs/events.md` | `Event`, `EventEnvelope`, `EventSubscriber`, `InboxEntry`, `ActionPerformed`, `RequestHandled`, and the catalog of every event | adding or changing an event or its payload, or writing a subscriber |
| `crates/shared_kernel/docs/outbox-and-inbox.md` | The outbox and inbox functions and their SQL | changing the outbox or the inbox, or a repository that writes events |
| `crates/shared_kernel/docs/data-export.md` | `ExportEntry`, `CsvWriter`, and `CsvField` for the company data export | writing or changing a module's `export_company` |
| `crates/shared_kernel/docs/file-storage.md` | The `FileStorage` gateway, the bucket's keys, `S3FileStorage` and the development folder, and the rules for users' files (types, limits, sending, viewing, removal, export, purge, personal data) | storing, serving, or removing a file, or changing the storage or its configuration |

## Features

| Feature | Adds | Enabled by |
|---|---|---|
| (default) | everything not listed below | every crate |
| `postgres` | the `outbox` and `inbox` functions (sqlx) | modules (for `infra/database`) and `app` |
| `http` | `IntoResponse` for `UseCaseError`, the extractors (axum), and the OpenAPI schemas of `ErrorBody` and `PageMeta` (utoipa) | modules (for `infra/http`) and `app` |
| `export` | `ExportEntry` and the CSV writer of the company data export (chrono-tz, rust_decimal); see `crates/shared_kernel/docs/data-export.md` | the modules with an `export_company` query, `data_export`, and `app` |
| `storage` | the `FileStorage` gateway, `MediaType::sniff` and `sniff_for` with `MediaPolicy`, and the `InMemoryFileStorage` fake; see `crates/shared_kernel/docs/file-storage.md` | the modules that keep files (`data_export`, `tasks`) and `app` |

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
├── storage/            # feature storage: FileStorage, MediaType, the in-memory fake
└── value_objects/      # one file per value object
```
