# Crate: shared_kernel

What every module shares: `Caller` and `Actor`, errors, pagination, events, the outbox and inbox SQL, and the value objects used by more than one module. It depends on no module and holds no module's business rules.

This file is the index of the kernel's docs: the features and the structure are below, and the rest live in the topic files in `crates/shared_kernel/docs/`, read only when the task touches their subject.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `crates/shared_kernel/docs/value-objects.md` | How enums are stored, `Document` (CPF and CNPJ), and every other shared value object (`Phone`, `Email`, `Permission` and `PAYROLL_READ`, `Channel`, `Address`, `CompanyKind`, `PartnerType`, ...), `text::normalize_for_search`, and `retention` | using, adding, or changing a shared value object or enum, a search normalizer, or a retention period |
| `crates/shared_kernel/docs/caller-and-actor.md` | `CallerKind`, `Caller`, `Actor`, `Origin`, and their permission checks | changing who calls or the permission checks, or building actors in tests |
| `crates/shared_kernel/docs/errors-and-http.md` | `DomainError`, `RepositoryError`, `UseCaseError`, their HTTP status, code, and message, the HTTP extractors, and pagination (`PageRequest`, `Page`, `PageMeta`) | changing an error, its response, an extractor, or pagination |
| `crates/shared_kernel/docs/events.md` | `Event`, `EventEnvelope`, `EventSubscriber`, `InboxEntry`, `ActionPerformed`, `RequestHandled`, and the catalog of every event | adding or changing an event or its payload, or writing a subscriber |
| `crates/shared_kernel/docs/outbox-and-inbox.md` | The outbox and inbox functions and their SQL | changing the outbox or the inbox, or a repository that writes events |
| `crates/shared_kernel/docs/register-retries.md` | `IdempotentJson`, `idempotency::{once, find, claim, sweep}`, the table each module creates, its 7-day life, and the rules of a replay | making a register answer the same record when its request is sent again with the same `Idempotency-Key` |
| `crates/shared_kernel/docs/data-export.md` | `ExportEntry`, `CsvWriter`, and `CsvField` for the company data export | writing or changing a module's `export_company` |
| `crates/shared_kernel/docs/nfe.md` | The NF-e/CT-e XML reader (`nfe::read`, `read_verified`), `AccessKey` with the alphanumeric CNPJ, the H2 locator, the hostile-input pre-scan, signature verdicts, `TrustAnchors`, `company_role` | reading an NF-e or CT-e XML, an access key, or a signature verdict |
| `crates/shared_kernel/docs/typeset.md` | The embedded Typst renderer: the sandboxed `World`, the embedded fonts and `covers`, `Typesetter` with its per-company and process permits, `Job` and `Rendered`, the time cap and `comemo` eviction | rendering a document or form with Typst, or changing the renderer |
| `crates/shared_kernel/docs/file-storage.md` | The `FileStorage` gateway, the files sent in parts (`StagedUploads`, `UploadPrecheck`, `UploadPurpose`, ADR 0029), the bucket's keys, `S3FileStorage` and the development folder, and the rules for users' files (types, limits, sending, viewing, removal, export, purge, personal data, `OriginalName`) | storing, serving, or removing a file, or changing the storage or its configuration |

## Features

| Feature | Adds | Enabled by |
|---|---|---|
| (default) | everything not listed below | every crate |
| `postgres` | the `outbox` and `inbox` functions, `idempotency::{find, claim, sweep}` and the period locks `period_lock` (sqlx) | modules (for `infra/database`) and `app` |
| `http` | `IntoResponse` for `UseCaseError`, the extractors (axum), and the OpenAPI schemas of `ErrorBody` and `PageMeta` (utoipa) | modules (for `infra/http`) and `app` |
| `export` | `ExportEntry` and the CSV writer of the company data export (chrono-tz, rust_decimal); see `crates/shared_kernel/docs/data-export.md` | the modules with an `export_company` query, `data_export`, and `app` |
| `storage` | the `FileStorage` gateway, `MediaType::sniff` and `sniff_for` with `MediaPolicy`, `OriginalName`, the staged uploads (`StagedUploads`, `UploadPrecheck`), and the `InMemoryFileStorage` and `InMemoryStagedUploads` fakes; see `crates/shared_kernel/docs/file-storage.md` | the modules that keep files (`data_export`, `tasks`) and `app` |
| `photo` | `photo::decode` and `photo::preview`, with the limits of a photo and the one decoding queue of the process (image, tokio); see Sending in `crates/shared_kernel/docs/file-storage.md`; and `print_image`, which writes again the images printed in documents (see Images to print there) | `finance`, `printable_forms`, `tasks` |
| `nfe` | the NF-e/CT-e reader `nfe` (roxmltree); see `crates/shared_kernel/docs/nfe.md` | `fiscal` (and, with ADR 0016/0018, `finance`) |
| `nfe-testing` | `nfe` plus `TrustAnchors::empty()`, for tests only | other crates' dev-dependencies |
| `typeset` | the embedded Typst renderer `typeset` (ADR 0035 D1, D8, D10); see `crates/shared_kernel/docs/typeset.md` | `printable_forms` |
| `typeset-testing` | `typeset` plus `typeset::testing::render_png` (PNG pages through `typst-render`) and `page_texts` (each page's text), for golden tests only | dev-dependencies |

The crate's own tests enable every feature (a dev-dependency on itself), so `cargo test -p shared_kernel` runs every test.

## Structure

```
src/
├── lib.rs
├── actor.rs            # CallerKind, Caller, Actor, Origin
├── error.rs            # DomainError, RepositoryError, UseCaseError
├── pagination.rs       # PageRequest, Page, PageMeta
├── http.rs             # feature http
├── idempotency.rs      # RequestKey, Attempt, Stored, Outcome, once
├── events/
│   ├── mod.rs          # Event, EventEnvelope, EventSubscriber, InboxEntry
│   ├── audit.rs        # ActionPerformed, RequestHandled
│   └── <module>.rs     # the events each module publishes: party.rs, auth.rs, inventory.rs, weighing.rs
├── export/             # feature export: entry.rs (ExportEntry), csv.rs (CsvWriter, CsvField)
├── postgres/           # feature postgres: outbox.rs, inbox.rs, idempotency.rs, period_lock.rs
├── storage/            # feature storage: FileStorage, MediaType, OriginalName, the in-memory fake
├── photo.rs            # feature photo: decode, preview
├── print_image.rs      # feature photo: print_image, PrintImage, ImagePurpose
├── nfe/                # feature nfe: access_key, depth, locate, read, verdict, anchors
├── typeset/            # feature typeset: mod.rs (Typesetter, Job), world.rs, fonts.rs and fonts/ (DejaVu Sans, Liberation Sans and Serif, their notices)
├── text.rs             # normalize_for_search
├── retention.rs        # FISCAL_DOCUMENT_YEARS, COUNTING, retained_until, purgeable_through
└── value_objects/      # one file per value object
```
