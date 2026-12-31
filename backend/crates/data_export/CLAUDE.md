# Module: data_export

Builds the .zip with all of a company's data before the company is purged, keeps it in file storage for 30 days, and lets every owner the company had when the purge was requested download it. The platform keeps none of a purged company's data: this file is how the owners keep it, notes included.

**Not this module's responsibility:**
- Deciding when a company is purged, and purging it: `party` module (see Purging a company in `crates/party/docs/company-purge.md`)
- Each module's data and the files it contributes: each module's `export_company` public query
- Sending the messages: `notification` module
- The storage gateway and its implementation: the kernel's `FileStorage` (feature `storage`), built by `app`

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/building.md` | How an export works (register, build, retries and backoff, refusals, `last_error`, expiry), writing the .zip, `CompanyExport` and its states, the `register`, `build`, and `expire` usecases, the audit, their errors and tables | changing how an export is built, retried, or expired, or the export's data |
| `docs/contents-and-format.md` | The .zip's name, folders, and `LEIA-ME.txt`, what never goes in it, the path rules, and the CSV format every module's `export_company` follows | writing or changing any module's `export_company`, or the .zip's layout |
| `docs/downloads.md` | The `list`, `download`, and `purge_user` usecases and routes (`/company-exports`), and the download's `not_found` | the owner's exports screen, the download, or what happens when an owner is purged |
| `docs/file-storage.md` | The export's keys in the platform's bucket; the `FileStorage` gateway and `S3FileStorage` are the kernel's (`crates/shared_kernel/docs/file-storage.md`) | changing where the .zip is kept, or the upload |
| `docs/integration.md` | What `app` wires, the `CompanyDataSource` and `CompanyDirectory` ports, the events published and consumed, the inbox | wiring the module, adding a module's data source, or changing its events |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Exportação dos dados da companhia | `CompanyExport` |
| Arquivo .zip | the export's file (`ExportFile`) |

## This module's permissions

None: `PERMISSIONS` is empty. Only the owners on the export's own list reach it (ADR 0059), through the routes in `docs/downloads.md`.

## Pending (do not implement until defined)

Nothing for now.
