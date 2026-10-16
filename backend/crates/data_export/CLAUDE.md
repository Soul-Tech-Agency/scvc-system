# Module: data_export

Builds the .zip with all of a company's data before the company is purged, keeps it in file storage for 30 days, and lets the owner who asked for the purge download it. The platform keeps none of a purged company's data: this file is how the owner keeps it, notes included.

**Not this module's responsibility:**
- Deciding when a company is purged, and purging it: `party` module (see Purging a company in `crates/party/CLAUDE.md`)
- Each module's data and the files it contributes: each module's `export_company` public query
- Sending the messages: `notification` module

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Exportação dos dados da companhia | `CompanyExport` |
| Arquivo .zip | the export's file (`ExportFile`) |

## How an export works

1. When a scheduled purge starts, `party` publishes `CompanyExportRequested`. `RegisterCompanyExportUseCase` saves a `CompanyExport` as `Building`, one per purge request.
2. Every minute, `app` runs `BuildCompanyExportsUseCase`, which takes the exports `Building` that are due (never failed, or whose `next_attempt_at` has come), oldest first. For each one, it reads the company's document through the `CompanyDirectory` port, gets every module's files through the `CompanyDataSource` ports, one page at a time and in the order `app` gives the sources, writes them into one .zip, streaming it to the `FileStorage` gateway, and then, in one transaction, sets the export `Ready`, with its file, `ready_at`, and `expires_at` (30 days later), and publishes `CompanyExportReady`.
3. `party` then purges the company, and `notification` tells the owner who asked and the other owners.
4. If the directory, a module, the .zip, or the storage fails, nothing is published and the upload is aborted (no partial file stays). `attempts` grows, `last_error` keeps what failed, and the export is tried again with exponential backoff: 1 minute after the first failure, doubling after each one (2, 4, 8, 16, 32 minutes), capped at 1 hour (`next_attempt_at`). A failure stops only that export: the run goes on with the next one. The company stays removed, not purged, until it succeeds.
   - `last_error` is `<step>/<kind>`: the step is `directory`, `source:<folder>`, `archive`, or `storage`; the kind is the error's variant only (`unexpected`, `conflict`, `gateway:<service>`, `not_found:<entity>`, `invalid:<field>`, `rule:<code>`, ...), or one of the build's own limits: `timeout`, `too_many_pages`, `duplicate_path`. It never holds a message, a value, or any data (e.g., `source:fiscal/unexpected`, `storage/gateway:file_storage`, `directory/timeout`).
   - Time limits: each call to a port, `CompanyDirectory::document` and every `CompanyDataSource::files` page, has 5 minutes; a call that takes longer fails the build as `directory/timeout` or `source:<folder>/timeout`. A module that keeps answering `has_more` past 100,000 pages fails it as `source:<folder>/too_many_pages`. Both follow the same backoff.
   - Audit: the `.build` failure action is recorded only on the first failure and whenever `last_error` changes, not on every retry. The other retries save `attempts`, `last_error`, and `next_attempt_at` without an action (the only repository write without one, decided to keep the audit from filling with one record a minute).
   - Logs: every failure is logged at `warn`, and every 10th failure in a row (10, 20, 30...) at `error`, with the export's id, `attempts`, `last_error`, and `next_attempt_at`; never the company's name, document, or data.
   - A database error while saving one export (ready or failed) is logged at `error` with the export's id and doesn't end the run: the others are still built, and that one is picked up again on a later run.
5. Every day, `app` runs `ExpireCompanyExportsUseCase`, which deletes the file of every `Ready` export whose `expires_at` has passed, or whose requester was purged, and sets it `Expired`. The row stays, without data (see Entities for what it keeps). An export whose file the storage fails to delete, or whose change the database fails to save, is logged at `error` with its id and stays `Ready` for the next run, and the others go on.

**Writing the .zip.** The usecase feeds the files through a bounded channel to a writer in `tokio::task::spawn_blocking`, which deflates each entry (`CompressionMethod::Deflated`, with the build's start time in Brasília as each entry's date) and hands the archive in 1 MiB chunks, through another bounded channel, to `FileStorage::put`, computing its size and SHA-256 on the way. So memory holds at most one page of a module's files, a few entries, and a few chunks, never the whole .zip or every note. The upload completes only after the writer finishes the archive; if the feed, the writer, or the upload stops, the others stop too and the upload is aborted.

**What `app` wires.** `router(pool, file_storage)`, `subscribers(pool, file_storage)`, and the jobs `build_company_exports(pool, request_id, company_directory, company_data_sources, file_storage)` (every minute; returns how many exports became ready) and `expire_company_exports(pool, request_id, file_storage)` (daily; returns how many expired), all sharing one `Arc<dyn FileStorage>` (an `S3FileStorage`).

## Contents

One .zip, named `<company name>-<document>-<yyyy-mm-dd>.zip` (the name with letters, digits, and hyphens only; the date of `ready_at` in Brasília time). Accents are removed (`São João` → `Sao-Joao`), every run of other characters becomes one hyphen, and an empty part is left out. The name is kept in the export's file, because the company no longer exists when the owner downloads it.

| Folder | From | Files |
|---|---|---|
| `/` | this module | `LEIA-ME.txt` (UTF-8 with BOM, CRLF, the last entry written): the company's name and document, when it was exported (`dd/mm/aaaa HH:mm`, Brasília), what each folder present holds, the formats below, and that keeping the notes' XML for 5 years is the company's legal duty |
| `companhia/` | `party` | the company, its members (with their e-mails and phones), and its partners |
| `estoque/` | `inventory` | products, harvests, movements and their lines, balances |
| `balanca/` | `weighing` | scales, tickets, participants, discounts, corrections, scale codes |
| `financeiro/` | `finance` | accounts, transactions, categories, titles, installments, settlements, contracts, fixations, links, purchases, sales, withdrawals, input purchases, the lousa's history, freight, settings |
| `fiscal/` | `fiscal` | the fiscal profile (never the certificate), tax profiles and rules, products' fiscal data, notes and SEFAZ's answers, and every note's XML and PDF |
| `auditoria/` | `audit` | the company's change records, one file per month of the change in Brasília time (`alteracoes-AAAA-MM.csv`), or `alteracoes.csv` with the header only when there are none |

Each module's `export_company` lists its exact files (see Public queries in its `CLAUDE.md`). Never in the .zip: the A1 certificate and its password, integration keys, sessions, codes, request records, and the messages sent.

A folder appears only when its module hands at least one file: a farm's `weighing` source hands none, so its .zip has no `balanca/`. Every file a source hands must be inside the source's folder (`<folder>/...`), and no two files may share a path, compared without case (`estoque/Saldos.csv` and `estoque/saldos.csv` would overwrite each other when extracted on Windows or macOS); otherwise the build fails like any other failure (`source:<folder>/invalid:path` or `source:<folder>/duplicate_path`).

## Format

Every module's CSV files follow these rules:

- Separated by `;`, UTF-8 with BOM, with a header line in pt-BR (e.g., `Data da 2ª pesagem`), so they open in Excel in Brazil. Each line ends with CRLF (RFC 4180).
- Each row keeps its id (UUID) and the ids it points to, so files can be joined (a movement's lines, a title's installments, a member's user id in the audit's `actor_id`).
- Money in reais with a decimal comma and no thousands separator (`1234,56`); quantities in the product's unit (kg, L, or units) with a decimal comma (`18000,5`); percentages and measured values with a decimal comma.
- Dates as `dd/mm/aaaa` and times as `dd/mm/aaaa HH:mm`, in Brasília time. A time whose seconds matter (the audit's `occurred_at`) is `dd/mm/aaaa HH:mm:ss`.
- Enum values as users read them, in pt-BR (`Entrada`, `Saída`, `A prazo`); booleans as `Sim` or `Não`; an empty field for none.
- A field with `;`, `"`, or a line break is quoted with `"` (RFC 4180).
- A text value that starts with `=`, `+`, `-`, `@`, a tab, or a carriage return gets a `'` in front, so a spreadsheet never runs it as a formula (OWASP's CSV injection guidance). Only text is guarded: money, quantities, decimals, whole numbers, and dates never are (a negative amount stays `-0,50`).
- Files that aren't CSV (the notes' XML and PDF) go exactly as stored.
- The kernel's `export` feature implements these rules: `ExportEntry`, `CsvWriter`, and `CsvField` (see Data export in `crates/shared_kernel/CLAUDE.md`).

## Entities

### CompanyExport

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | the purged company |
| purge_request_id | `Uuid` | `party`'s purge request; unique, so a repeated event creates nothing |
| company_name | `String` | from the event, for the list and the messages |
| requested_by | `Uuid` | the owner who asked; the only one who can download it |
| owner_ids | `Vec<Uuid>` | the company's owners when the purge started, for the messages |
| status | `ExportStatus` | `Building`, `Ready`, or `Expired` |
| attempts | `i32` | failed builds; starts at 0; kept when `Ready` |
| last_error | `Option<String>` | only while `Building` after a failure: what failed last (`<step>/<kind>`, see How an export works) |
| next_attempt_at | `Option<DateTime<Utc>>` | only while `Building` after a failure: when to try again (1 minute after the first failure, doubling, at most 1 hour); set with `last_error`, both cleared when `Ready` |
| file | `Option<ExportFile>` | only while `Ready`: the storage `key`, the file `name` (see Contents), `size_bytes`, and `sha256`; removed when `Expired` |
| ready_at | `Option<DateTime<Utc>>` | set when `Ready`; kept when `Expired` |
| expires_at | `Option<DateTime<Utc>>` | 30 days after `ready_at` |
| requester_purged_at | `Option<DateTime<Utc>>` | when the owner who asked was purged (`UserPurged`); a `Ready` export with it is expired at once |
| created_at | `DateTime<Utc>` | set in `new` |

- Only a `Building` export becomes `Ready` or records a failure (otherwise `export_not_building`), and only a `Ready` one becomes `Expired` (otherwise `export_not_ready`). The entity keeps the status and its data in one enum, so a `Building` export never has a file or dates, and an `Expired` one never has a file.
- A `Ready` export can be downloaded until `expires_at`, and only while its requester isn't purged. From `expires_at` on, or as soon as `requester_purged_at` is set, the download is `NotFound` and the export is due for expiry, even before the daily job deletes its file.
- Every read that returns an export answers it as it is at the time of the read (`seen_at(now)`): a `Ready` export whose `expires_at` is at or before now is answered `Expired`, without its file (so `list` shows no size), keeping `ready_at` and `expires_at`. The stored row stays `Ready` until the daily job deletes its file and saves it `Expired`.
- An `Expired` row keeps `id`, `company_id`, `purge_request_id`, `company_name`, `requested_by`, `owner_ids`, `status`, `attempts`, `ready_at`, `expires_at`, `requester_purged_at`, and `created_at`; its file (`key`, `name`, `size_bytes`, `sha256`) is deleted with the object, and it never has `last_error` or `next_attempt_at`.
- A `Building` export is due for build when it never failed or its `next_attempt_at` has come. `record_failure(last_error, at)` grows `attempts`, sets `next_attempt_at = at + min(1 min × 2^(attempts − 1), 1 h)`, and tells whether the error is new (the first failure, or a `last_error` different from the one before).

### Value objects

- `ExportStatus`: `Building`, `Ready`, or `Expired`. Stored as `building` / `ready` / `expired`.
- `ExportFile`: `key` (only `company-exports/<export_id>.zip`, the id as a lowercase hyphenated UUID; any other key, such as one with `..` or `//`, is refused), `name` (letters, digits, hyphens, and dots, ending in `.zip`), `size_bytes` (zero or more), and `sha256` (64 lowercase hex digits).
- `Readme`: the text of `LEIA-ME.txt`.

## This module's permissions

None: `PERMISSIONS` is empty. Only the user who asked reaches an export, through the routes below.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | `System` only | `RegisterCompanyExportUseCase`, called by the `CompanyExportRequested` subscriber |
| build | `System` only | `BuildCompanyExportsUseCase`, run every minute by `app`; see How an export works |
| expire | `System` only | `ExpireCompanyExportsUseCase`, run daily by `app` |
| list | the user themselves | `GET /company-exports`, with `&Caller`: the exports the user asked for, newest first: company name, status, size, `ready_at`, `expires_at`; never the storage key; a `Ready` export from its `expires_at` on is answered `expired`, without size, even before the daily job runs |
| download | the user themselves | `GET /company-exports/{id}/download`, with `&Caller`: streams the .zip from storage, with `Content-Disposition: attachment` and its name; only the user who asked, only while `Ready`, before `expires_at`, and while the requester isn't purged; anything else is `NotFound` |
| purge_user | `System` only | `PurgeUserExportsUseCase`, called by the `UserPurged` subscriber: the user's `Ready` exports are expired at once (file deleted); one still `Building` is built anyway, so the company's purge goes on, and is expired at once when it is ready |
| get / update / remove / purge | — | not exposed |

- These routes have no active company, because the company no longer exists; `app` mounts them like the user's own profile. Both need a logged-in user (`&Caller`, `require_user`): anonymous is 401, an integration key 403.
- `list` answers `id`, `company_name`, `status`, `size_bytes`, `ready_at`, and `expires_at`; never the storage key nor the file name.
- `download` answers `Content-Type: application/zip`, `Content-Disposition: attachment; filename="<name>"`, `Content-Length` when the storage gives it, and `Cache-Control: no-store`. A file missing from the storage is `NotFound`; a storage failure is 502.
- Each change records an `ActionPerformed` (`data_export.company_export.register`, `.build`, and `.expire`, with the status, attempts, size, and SHA-256, never the data, the key, or the file name; `data_export.user_purged` with counts only, `{ "expired", "building" }`). `register`, `build`, and `expire` are recorded as `System` of the export's company; a failed build is also a `.build` action, with `attempts`, `last_error`, and `next_attempt_at`, but only on the first failure and when `last_error` changes. Each download is a `RequestHandled`, like any request.
- `purge_user` deletes the files of the user's `Ready` exports first; if the storage fails, it changes nothing and the event is delivered again. Then, in one transaction with its inbox entry and one action, it sets those exports `Expired` and sets `requester_purged_at` on the user's exports not `Expired`, so one that becomes `Ready` meanwhile is expired by `build` right after it is ready (after saving it `Ready`, `build` reads `requester_purged_at` again and, when set, deletes the file and expires it at once), or, if that fails, by the daily job. Its download is `NotFound` from the moment `requester_purged_at` is set.

## Errors

| Code | HTTP | Message | When |
|---|---|---|---|
| `not_found` | 404 | Registro não encontrado. | `download` of an export that isn't the user's, isn't `Ready`, has passed `expires_at`, whose requester was purged, or whose file is missing |
| `export_not_building` | 422 | A exportação não está mais em preparo. | only `System` meets it: marking `Ready` or recording a failure on an export that isn't `Building` |
| `export_not_ready` | 422 | A exportação não está pronta. | only `System` meets it: expiring an export that isn't `Ready` |
| `invalid` (`path`) | 422 | O caminho do arquivo da exportação é inválido. | only in the build's log: a module's file outside its folder |

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `CompanyDataSource` | `folder()`: the module's folder in the .zip (`companhia`, `estoque`, `balanca`, `financeiro`, `fiscal`, `auditoria`); `files(company_id, page)`: one page of the module's files for the export, each an `ExportEntry` with its path inside the .zip and its bytes, as an `ExportBatch { entries, has_more }`; the usecase gets one source per module | one adapter per module, calling `party::export_company`, `inventory::export_company`, `weighing::export_company`, and `finance::export_company` (all at once, page 1), and `fiscal::export_company_page` and `audit::export_company_page` (paged: bounded pages of notes for `fiscal`, one month of change records per page for `audit`), so a company's notes and change records never sit in memory at once |
| `CompanyDirectory` | `document(company_id)`: the company's CPF or CNPJ, without punctuation, or `None`; it must answer for a removed company, which isn't purged until its export is ready | an adapter calling a `party` query that also finds removed companies |

```rust
pub const FIRST_PAGE: u32 = 1;

pub struct ExportBatch {
    pub entries: Vec<ExportEntry>,
    pub has_more: bool,
}

impl ExportBatch {
    pub fn last(entries: Vec<ExportEntry>) -> Self;
}

#[async_trait]
pub trait CompanyDataSource: Send + Sync {
    fn folder(&self) -> &'static str;
    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError>;
}

#[async_trait]
pub trait CompanyDirectory: Send + Sync {
    async fn document(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError>;
}
```

- `files` is called with `FIRST_PAGE` (1), then with the next page while the last answer had `has_more`; an empty page is fine. A module that hands everything at once answers `ExportBatch::last(export_company(..).await?)` for page 1 (and never gets page 2). A module with many files (the notes' XML and PDF) answers a bounded page each time, in a deterministic order, so the pages neither repeat nor skip a file.
- `None` from `document`, any error from a port, a call over 5 minutes, or more than 100,000 pages from one module fails that build (retried with the backoff in How an export works).

## Gateways

External services this module calls (see Gateways in `backend/CLAUDE.md`).

| Gateway | Service | Configuration |
|---|---|---|
| `FileStorage` | S3-compatible object storage (e.g., Cloudflare R2, Backblaze B2): `put(key, stream)`, `get(key)`, and `delete(key)`, with server-side encryption when the provider takes it | environment variables read by `app`: the endpoint, region, bucket, access key, and whether to ask for server-side encryption |

```rust
pub type ByteStream = BoxStream<'static, Result<Bytes, UseCaseError>>;

pub struct StoredFile {
    pub size_bytes: Option<u64>,
    pub body: ByteStream,
}

#[async_trait]
pub trait FileStorage: Send + Sync {
    async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError>;
    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError>;
    async fn delete(&self, key: &str) -> Result<(), UseCaseError>;
}
```

- `put` stores the object only when the body ends cleanly; an error item in the body aborts the upload and is returned. `get` answers `None` for a missing object. `delete` of a missing object succeeds.
- The bucket is private: files are never public, and there are no pre-signed links for users; downloads go through the API, behind the user's session.
- Keys are `company-exports/<export_id>.zip`.
- The bucket should have a lifecycle rule that aborts incomplete multipart uploads after a day or so: the gateway aborts the upload of every failed build, but an upload cut by a crash or a restart leaves its parts in the bucket (billed, invisible as an object) until the rule removes them.
- Plain AWS S3 answers 403, not 404, for a missing key when the access key lacks `s3:ListBucket` on the bucket. Grant it (with `s3:GetObject`, `s3:PutObject`, `s3:DeleteObject`, and `s3:AbortMultipartUpload`), or a download whose object is gone shows 502 `gateway_error` instead of 404. R2 and B2 answer 404 either way.
- `S3FileStorage` (built by `app` from `S3Settings { endpoint, region, bucket, access_key_id, secret_access_key, server_side_encryption }`) uses `rusty-s3` with path-style URLs (`<endpoint>/<bucket>/<key>`) signed for one hour, over `reqwest` without redirects. `put` is a multipart upload in 8 MiB parts (so up to 10,000 parts, 80 GB), completed only after the whole body arrives and aborted on any failure; a completion answered with an `<Error>` body is a failure. Timeouts: 10 s to connect, 60 s between reads, 30 s per control request, 5 min per part; a download has no total limit.
- Server-side encryption: with `server_side_encryption` on, the upload asks for `x-amz-server-side-encryption: AES256` (signed). It is off by default, because not every S3-compatible provider takes the header (some, like R2, encrypt every object at rest on their own). Turn it on only for a provider whose documentation says it supports SSE-S3 (`AES256`).
- A signed URL is never logged nor kept in an error (`reqwest::Error::without_url()`); failures are logged at `warn` with the operation and the status only. The settings' `Debug` hides the access key and the secret.

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `CompanyExportReady` | after `build` | `export_id`, `company_id`, `company_name`, `requested_by`, `owner_ids`, `expires_at` | `party` (purges the company) and `notification` (tells the owners) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyExportRequested` | `party` | registers the export |
| `UserPurged` | `party` | expires the user's exports (see `purge_user`) |

## Tables

All tables live in the `data_export` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `data_export.company_exports` | exports; unique `purge_request_id`; `owner_ids` is a `UUID[]`; `requester_purged_at` nullable; `last_error` and `next_attempt_at` nullable, set together and only while `building`; `CHECK`s tie `ready_at` and `expires_at` to the status; index on `requested_by`; a partial index on the `building` ones, for the job |
| `data_export.export_files` | the file of each `ready` export, 1:1 (primary key `export_id`): `key`, `name`, `size_bytes`, `sha256`; deleted when the export expires |
| `data_export.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

Nothing for now.
