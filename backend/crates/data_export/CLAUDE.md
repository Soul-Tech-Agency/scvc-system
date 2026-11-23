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
| Exportação dos dados da empresa | `CompanyExport` |
| Arquivo .zip | the export's file (`ExportFile`) |

## How an export works

1. When a scheduled purge starts, `party` publishes `CompanyExportRequested`. `RegisterCompanyExportUseCase` saves a `CompanyExport` as `Building`, one per purge request.
2. Every minute, `app` runs `BuildCompanyExportsUseCase`, which takes the exports `Building`, oldest first. For each one, it gets every module's files through the `CompanyDataSource` port, writes them into one .zip, streaming it to the `FileStorage` gateway, and then, in one transaction, sets the export `Ready`, with its file, `ready_at`, and `expires_at` (30 days later), and publishes `CompanyExportReady`.
3. `party` then purges the company, and `notification` tells the owner who asked and the other owners.
4. If a module or the storage fails, nothing is published: the failure is logged at `error` level with the export's id (never the data), `attempts` grows, and the next run tries again. The company stays removed, not purged, until it succeeds.
5. Every day, `app` runs `ExpireCompanyExportsUseCase`, which deletes the file of every `Ready` export whose `expires_at` has passed and sets it `Expired`. The row stays, without data.

## Contents

One .zip, named `<company name>-<document>-<yyyy-mm-dd>.zip` (the name with letters, digits, and hyphens only; the date of `ready_at` in Brasília time).

| Folder | From | Files |
|---|---|---|
| `/` | this module | `LEIA-ME.txt`: the company, when it was exported, what each folder holds, the formats below, and that keeping the notes' XML for 5 years is the company's legal duty |
| `empresa/` | `party` | the company, its members (with their e-mails and phones), and its partners |
| `estoque/` | `inventory` | products, harvests, movements and their lines, balances |
| `balanca/` | `weighing` | scales, tickets, participants, discounts, corrections, scale codes |
| `financeiro/` | `finance` | accounts, transactions, categories, titles, installments, settlements, contracts, fixations, links, purchases, sales, withdrawals, input purchases, the lousa's history, freight, settings |
| `fiscal/` | `fiscal` | the fiscal profile (never the certificate), tax profiles and rules, products' fiscal data, notes and SEFAZ's answers, and every note's XML and PDF |
| `auditoria/` | `audit` | the company's change records |

Each module's `export_company` lists its exact files (see Public queries in its `CLAUDE.md`). Never in the .zip: the A1 certificate and its password, integration keys, sessions, codes, request records, and the messages sent.

## Format

Every module's CSV files follow these rules:

- Separated by `;`, UTF-8 with BOM, with a header line in pt-BR (e.g., `Data da 2ª pesagem`), so they open in Excel in Brazil.
- Each row keeps its id (UUID) and the ids it points to, so files can be joined (a movement's lines, a title's installments, a member's user id in the audit's `actor_id`).
- Money in reais with a decimal comma and no thousands separator (`1234,56`); quantities in the product's unit (kg, L, or units) with a decimal comma (`18000,5`); percentages and measured values with a decimal comma.
- Dates as `dd/mm/aaaa` and times as `dd/mm/aaaa HH:mm`, in Brasília time.
- Enum values as users read them, in pt-BR (`Entrada`, `Saída`, `A prazo`); an empty field for none.
- A field with `;`, `"`, or a line break is quoted with `"` (RFC 4180).
- Files that aren't CSV (the notes' XML and PDF) go exactly as stored.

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
| attempts | `i32` | failed builds; starts at 0 |
| file | `Option<ExportFile>` | once `Ready`: the storage `key`, `size_bytes`, and `sha256`; removed when `Expired` |
| ready_at | `Option<DateTime<Utc>>` | |
| expires_at | `Option<DateTime<Utc>>` | 30 days after `ready_at` |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `ExportStatus`: `Building`, `Ready`, or `Expired`. Stored as `building` / `ready` / `expired`.

## This module's permissions

None: `PERMISSIONS` is empty. Only the user who asked reaches an export, through the routes below.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | `System` only | `RegisterCompanyExportUseCase`, called by the `CompanyExportRequested` subscriber |
| build | `System` only | `BuildCompanyExportsUseCase`, run every minute by `app`; see How an export works |
| expire | `System` only | `ExpireCompanyExportsUseCase`, run daily by `app` |
| list | the user themselves | `GET /company-exports`, with `&Caller`: the exports the user asked for, newest first: company name, status, size, `ready_at`, `expires_at`; never the storage key |
| download | the user themselves | `GET /company-exports/{id}/download`, with `&Caller`: streams the .zip from storage, with `Content-Disposition: attachment` and its name; only the user who asked, only while `Ready`; anything else is `NotFound` |
| purge_user | `System` only | `PurgeUserExportsUseCase`, called by the `UserPurged` subscriber: the user's `Ready` exports are expired at once (file deleted); one still `Building` is built anyway, so the company's purge goes on, and is expired at once when it is ready |
| get / update / remove / purge | — | not exposed |

- These routes have no active company, because the company no longer exists; `app` mounts them like the user's own profile.
- Each change records an `ActionPerformed` (`data_export.company_export.register`, `.build`, and `.expire`, with the status, size, and SHA-256, never the data; `data_export.user_purged` with counts only). Each download is a `RequestHandled`, like any request.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `CompanyDataSource` | `files(company_id)`: one module's files for the export, each with its path inside the .zip and its bytes; the usecase gets one source per module | one adapter per module, calling `party::export_company`, `inventory::export_company`, `weighing::export_company`, `finance::export_company`, `fiscal::export_company`, and `audit::export_company`; an adapter may hand a module's files in pages, so a company's notes never sit in memory at once |

## Gateways

External services this module calls (see Gateways in `backend/CLAUDE.md`).

| Gateway | Service | Configuration |
|---|---|---|
| `FileStorage` | S3-compatible object storage (e.g., Cloudflare R2, Backblaze B2): `put(key, stream)`, `get(key)`, and `delete(key)`, with server-side encryption | environment variables read by `app`: the endpoint, region, bucket, and access key |

- The bucket is private: files are never public, and there are no pre-signed links; downloads go through the API, behind the user's session.
- Keys are `company-exports/<export_id>.zip`.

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
| `data_export.company_exports` | exports; unique `purge_request_id`; `owner_ids` is a `UUID[]`; index on `requested_by`; a partial index on the `building` ones, for the job |
| `data_export.export_files` | the file of each `ready` export, 1:1 (primary key `export_id`): `key`, `size_bytes`, `sha256` |
| `data_export.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

From the rules review of 2026-11-23. Options, recommendation, and impact for each item are in `docs/product/decisoes-para-o-luan.md` (at the repository root), under the item's code. Until each one is decided, the rules above stand. Nothing of this module is built yet (backlog #14).

1. **Export on demand (PENDENTE — decisão do Luan; B4.15, backlog #47):** today an export exists only for a company purge (`purge_request_id`, unique and required); exporting without purging was out of scope of #14. Proposed: an owner may ask for the same .zip at any time, kept 30 days, one at a time per company.
2. **Who downloads the .zip, reopening proposal (PENDENTE — decisão do Luan; B4.16, backlog #48):** decided in `docs/product/features/company-data-export.md` (Decisions: "Other owners: only a notice"; AC-16: "Only the owner who asked lists and downloads the export") and here (`requested_by`, "the only one who can download it"). The review proposes that every owner at the export's start (`owner_ids`) can download it for the 30 days. The decided rule stands until the user reopens it.
