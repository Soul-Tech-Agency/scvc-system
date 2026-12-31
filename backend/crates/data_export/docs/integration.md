# data_export: integration

**What `app` wires.** `router(pool, file_storage)`, `subscribers(pool, file_storage)`, and the jobs `build_company_exports(pool, request_id, company_directory, company_data_sources, file_storage)` (every minute; returns how many exports became ready) and `expire_company_exports(pool, request_id, file_storage)` (daily; returns how many expired), all sharing one `Arc<dyn FileStorage>`: the kernel's gateway (feature `storage`, see `crates/shared_kernel/docs/file-storage.md`), the same one `app` hands to `tasks`.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `CompanyDataSource` | `folder()`: the module's folder in the .zip (`companhia`, `estoque`, `balanca`, `financeiro`, `fiscal`, `compras_internas`, `tarefas`, `funcionarios`, `folha`, `secagem`, `lavoura`, `paineis`, `auditoria`); `count_rows(company_id)`: the rows the module tells before its files are asked for, 0 from a module that doesn't count; `files(company_id, page)`: one page of the module's files for the export, each an `ExportEntry` with its path inside the .zip and its bytes, or the key of a file in the bucket (a stored entry), as an `ExportBatch { entries, has_more }`; the usecase gets one source per module | one adapter per module, calling `party::export_company`, `inventory::export_company`, `weighing::export_company`, `finance::export_company`, `procurement::export_company`, `staff::export_company`, `drying::export_company`, `farming::export_company`, and `payroll::export_company` (all at once, page 1), and `fiscal::export_company_page`, `tasks::export_company_page`, `audit::export_company_page`, and `dashboard::find_company_dashboards` with `party::find_current_member_ids` (paged: bounded pages of notes for `fiscal`, the CSVs and then 100 photos and videos per page as stored entries for `tasks`, one month of change records per page for `audit`, 200 dashboards per page for `dashboard`), so a company's notes, files, and change records never sit in memory at once; `count_rows` from `audit::count_export_rows` (every write leaves a change record, so it stands for the modules that don't count), `tasks::count_export_rows` and `finance::count_export_rows` (what one of its records stands for by the thousand) |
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
    async fn count_rows(&self, company_id: Uuid) -> Result<i64, UseCaseError> { Ok(0) }
    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError>;
}

#[async_trait]
pub trait CompanyDirectory: Send + Sync {
    async fn document(&self, company_id: Uuid) -> Result<Option<String>, UseCaseError>;
}
```

- `count_rows` is called once per source, before any `files`: a row of more than 1 KB counts once for each KB, and the build is refused when they add up to more than 500,000 (see Refusals in `docs/building.md`).
- `files` is called with `FIRST_PAGE` (1), then with the next page while the last answer had `has_more`; an empty page is fine. A module that hands everything at once answers `ExportBatch::last(export_company(..).await?)` for page 1 (and never gets page 2). A module with many files (the notes' XML and PDF) answers a bounded page each time, in a deterministic order, so the pages neither repeat nor skip a file.
- `None` from `document`, any error from a port, a call over 5 minutes, or more than 100,000 pages from one module fails that build (retried with the backoff in How an export works in `docs/building.md`).

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `CompanyExportReady` | after `build` | `export_id`, `company_id`, `company_name`, `requested_by`, `owner_ids`, `expires_at`, `owners_can_download` (`false` when only the one who asked can download it, as in every event stored before the field) | `party` (purges the company) and `notification` (tells the owners) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyExportRequested` | `party` | registers the export |
| `UserPurged` | `party` | ends the user's access to the exports, and expires those nobody else can download (see `purge_user` in `docs/downloads.md`) |

## Tables

All tables live in the `data_export` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `data_export.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
