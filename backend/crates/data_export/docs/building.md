# data_export: building and expiring an export

## How an export works

1. When a scheduled purge starts, `party` publishes `CompanyExportRequested`. `RegisterCompanyExportUseCase` saves a `CompanyExport` as `Building`, one per purge request.
2. Every minute, `app` runs `BuildCompanyExportsUseCase`, which takes the exports `Building` that are due (never failed, or whose `next_attempt_at` has come), oldest first. For each one, it reads the company's document through the `CompanyDirectory` port, gets every module's files through the `CompanyDataSource` ports, one page at a time and in the order `app` gives the sources, writes them into one .zip, streaming it to the `FileStorage` gateway, and then, in one transaction, sets the export `Ready`, with its file, `ready_at`, and `expires_at` (30 days later), and publishes `CompanyExportReady`.
3. `party` then purges the company, and `notification` tells the owner who asked and the other owners.
4. If the directory, a module, the .zip, or the storage fails, nothing is published and the upload is aborted (no partial file stays). `attempts` grows, `last_error` keeps what failed, and the export is tried again with exponential backoff: 1 minute after the first failure, doubling after each one (2, 4, 8, 16, 32 minutes), capped at 1 hour (`next_attempt_at`). A failure stops only that export: the run goes on with the next one. The company stays removed, not purged, until it succeeds.
   - `last_error` is `<step>/<kind>`: the step is `directory`, `source:<folder>`, `archive`, or `storage`; the kind is the error's variant only (`unexpected`, `conflict`, `gateway:<service>`, `not_found:<entity>`, `invalid:<field>`, `rule:<code>`, ...), or one of the build's own limits: `timeout`, `too_many_pages`, `duplicate_path`, `missing_file` (a stored entry whose object isn't in the bucket). It never holds a message, a value, or any data (e.g., `source:fiscal/unexpected`, `storage/gateway:file_storage`, `directory/timeout`).
   - Time limits: each call to a port, `CompanyDirectory::document` and every `CompanyDataSource::files` page, has 5 minutes; a call that takes longer fails the build as `directory/timeout` or `source:<folder>/timeout`. A module that keeps answering `has_more` past 100,000 pages fails it as `source:<folder>/too_many_pages`. Both follow the same backoff.
   - Audit: the `.build` failure action is recorded only on the first failure and whenever `last_error` changes, not on every retry. The other retries save `attempts`, `last_error`, and `next_attempt_at` without an action (the only repository write without one, decided to keep the audit from filling with one record a minute).
   - Logs: every failure is logged at `warn`, and every 10th failure in a row (10, 20, 30...) at `error`, with the export's id, `attempts`, `last_error`, and `next_attempt_at`; never the company's name, document, or data.
   - A database error while saving one export (ready or failed) is logged at `error` with the export's id and doesn't end the run: the others are still built, and that one is picked up again on a later run.
5. Every day, `app` runs `ExpireCompanyExportsUseCase`, which deletes the file of every `Ready` export whose `expires_at` has passed, or that nobody can download anymore (every owner on its list was purged), and sets it `Expired`. The row stays, without data (see Entities for what it keeps). An export whose file the storage fails to delete, or whose change the database fails to save, is logged at `error` with its id and stays `Ready` for the next run, and the others go on.

**Writing the .zip.** The usecase feeds the files through a bounded channel to a writer in `tokio::task::spawn_blocking`, which deflates each entry (`CompressionMethod::Deflated`, with the build's start time in Brasília as each entry's date) and hands the archive in 1 MiB chunks, through another bounded channel, to `FileStorage::put`, computing its size and SHA-256 on the way. A stored entry (a photo, a video) is read with `FileStorage::get` and fed to the writer in chunks as it arrives, never whole; a missing object fails the build as `source:<folder>/missing_file`, and a storage failure while reading it as `source:<folder>/gateway:file_storage`. So memory holds at most one page of a module's files, a few entries, and a few chunks, never the whole .zip, every note, or a video. The upload completes only after the writer finishes the archive; if the feed, the writer, or the upload stops, the others stop too and the upload is aborted.

## Entities

### CompanyExport

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | the purged company |
| purge_request_id | `Uuid` | `party`'s purge request; unique, so a repeated event creates nothing |
| company_name | `String` | from the event, for the list and the messages |
| requested_by | `Uuid` | the owner who asked |
| owner_ids | `Vec<Uuid>` | the company's owners when the purge was requested, for the messages; never changed |
| other_downloader_ids | `Vec<Uuid>` | the owners other than the one who asked who can still download it: in `new`, `owner_ids` without him and without repeats; a purged owner is taken out; empty on an export registered before ADR 0059 |
| status | `ExportStatus` | `Building`, `Ready`, or `Expired` |
| attempts | `i32` | failed builds; starts at 0; kept when `Ready` |
| last_error | `Option<String>` | only while `Building` after a failure: what failed last (`<step>/<kind>`, see How an export works) |
| next_attempt_at | `Option<DateTime<Utc>>` | only while `Building` after a failure: when to try again (1 minute after the first failure, doubling, at most 1 hour); set with `last_error`, both cleared when `Ready` |
| file | `Option<ExportFile>` | only while `Ready`: the storage `key`, the file `name` (see Contents in `docs/contents-and-format.md`), `size_bytes`, and `sha256`; removed when `Expired` |
| ready_at | `Option<DateTime<Utc>>` | set when `Ready`; kept when `Expired` |
| expires_at | `Option<DateTime<Utc>>` | 30 days after `ready_at` |
| requester_purged_at | `Option<DateTime<Utc>>` | when the owner who asked was purged (`UserPurged`); ends his access; with `other_downloader_ids` empty, nobody can download it and a `Ready` export is expired at once |
| created_at | `DateTime<Utc>` | set in `new` |

- Only a `Building` export becomes `Ready` or records a failure (otherwise `export_not_building`), and only a `Ready` one becomes `Expired` (otherwise `export_not_ready`). The entity keeps the status and its data in one enum, so a `Building` export never has a file or dates, and an `Expired` one never has a file.
- A `Ready` export can be downloaded until `expires_at`, by the one who asked while he isn't purged and by those in `other_downloader_ids`. From `expires_at` on, or once nobody is left, the download is `NotFound` and the export is due for expiry, even before the daily job deletes its file.
- Every read that returns an export answers it as it is at the time of the read (`seen_at(now)`): a `Ready` export whose `expires_at` is at or before now is answered `Expired`, without its file (so `list` shows no size), keeping `ready_at` and `expires_at`. The stored row stays `Ready` until the daily job deletes its file and saves it `Expired`.
- An `Expired` row keeps `id`, `company_id`, `purge_request_id`, `company_name`, `requested_by`, `owner_ids`, `other_downloader_ids`, `status`, `attempts`, `ready_at`, `expires_at`, `requester_purged_at`, and `created_at`; its file (`key`, `name`, `size_bytes`, `sha256`) is deleted with the object, and it never has `last_error` or `next_attempt_at`.
- A `Building` export is due for build when it never failed or its `next_attempt_at` has come. `record_failure(last_error, at)` grows `attempts`, sets `next_attempt_at = at + min(1 min × 2^(attempts − 1), 1 h)`, and tells whether the error is new (the first failure, or a `last_error` different from the one before).

### Value objects

- `ExportStatus`: `Building`, `Ready`, or `Expired`. Stored as `building` / `ready` / `expired`.
- `ExportFile`: `key` (only `company-exports/<export_id>.zip`, the id as a lowercase hyphenated UUID; any other key, such as one with `..` or `//`, is refused), `name` (letters, digits, hyphens, and dots, ending in `.zip`), `size_bytes` (zero or more), and `sha256` (64 lowercase hex digits).

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | `System` only | `RegisterCompanyExportUseCase`, called by the `CompanyExportRequested` subscriber |
| build | `System` only | `BuildCompanyExportsUseCase`, run every minute by `app`; see How an export works |
| expire | `System` only | `ExpireCompanyExportsUseCase`, run daily by `app` |
| get / update / remove / purge | — | not exposed |

- Each change records an `ActionPerformed` (`data_export.company_export.register`, `.build`, and `.expire`, with the status, attempts, size, and SHA-256, never the data, the key, or the file name; `data_export.user_purged` with counts only, `{ "expired", "building", "kept" }`, where `kept` are the `Ready` ones other owners can still download). `register`, `build`, and `expire` are recorded as `System` of the export's company; a failed build is also a `.build` action, with `attempts`, `last_error`, and `next_attempt_at`, but only on the first failure and when `last_error` changes. Each download is a `RequestHandled`, like any request.

## Errors

| Code | HTTP | Message | When |
|---|---|---|---|
| `export_not_building` | 422 | A exportação não está mais em preparo. | only `System` meets it: marking `Ready` or recording a failure on an export that isn't `Building` |
| `export_not_ready` | 422 | A exportação não está pronta. | only `System` meets it: expiring an export that isn't `Ready` |

## Tables

All tables live in the `data_export` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `data_export.company_exports` | exports; unique `purge_request_id`; `owner_ids` and `other_downloader_ids` (default empty) are `UUID[]`; `requester_purged_at` nullable; `last_error` and `next_attempt_at` nullable, set together and only while `building`; `CHECK`s tie `ready_at` and `expires_at` to the status; index on `requested_by`; a partial index on the `building` ones, for the job |
| `data_export.export_files` | the file of each `ready` export, 1:1 (primary key `export_id`): `key`, `name`, `size_bytes`, `sha256`; deleted when the export expires |
