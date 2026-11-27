# Module: data_export

Builds the .zip with all of a company's data before the company is purged, keeps it in file storage for 30 days, and lets the owner who asked for the purge download it. The platform keeps none of a purged company's data: this file is how the owner keeps it, notes included.

**Not this module's responsibility:**
- Deciding when a company is purged, and purging it: `party` module (see Purging a company in `crates/party/docs/company-purge.md`)
- Each module's data and the files it contributes: each module's `export_company` public query
- Sending the messages: `notification` module
- The storage gateway and its implementation: the kernel's `FileStorage` (feature `storage`), built by `app`

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/building.md` | How an export works (register, build, retries and backoff, `last_error`, expiry), writing the .zip, `CompanyExport` and its states, the `register`, `build`, and `expire` usecases, the audit, their errors and tables | changing how an export is built, retried, or expired, or the export's data |
| `docs/contents-and-format.md` | The .zip's name, folders, and `LEIA-ME.txt`, what never goes in it, the path rules, and the CSV format every module's `export_company` follows | writing or changing any module's `export_company`, or the .zip's layout |
| `docs/downloads.md` | The `list`, `download`, and `purge_user` usecases and routes (`/company-exports`), and the download's `not_found` | the owner's exports screen, the download, or what happens when the requester is purged |
| `docs/file-storage.md` | The export's keys in the platform's bucket; the `FileStorage` gateway and `S3FileStorage` are the kernel's (`crates/shared_kernel/docs/file-storage.md`) | changing where the .zip is kept, or the upload |
| `docs/integration.md` | What `app` wires, the `CompanyDataSource` and `CompanyDirectory` ports, the events published and consumed, the inbox | wiring the module, adding a module's data source, or changing its events |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Exportação dos dados da companhia | `CompanyExport` |
| Arquivo .zip | the export's file (`ExportFile`) |

## This module's permissions

None: `PERMISSIONS` is empty. Only the user who asked reaches an export, through the routes in `docs/downloads.md`.

## Pending (do not implement until defined)

1. **Every owner downloads the export (#102, decided 2026-11-27, see `docs/downloads.md`):** open, with the PO's proposals: (a) when one of those owners is purged, only his access ends and the file stays for the others (proposal), instead of the file being deleted as today; (b) the other owners' notice reads "A companhia {company_name} foi apagada do {app_name} a pedido de {requester_name}. O arquivo com os dados dela fica disponível para você baixar por 30 dias, até {expires_on}." (proposal).
