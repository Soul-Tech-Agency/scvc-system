# Export (ADR 0035 D13, A2.9; AC-42, AC-70)

`export_company_page(pool, members, company_id, page)` answers `(entries, has_more)`, read in one `REPEATABLE READ, READ ONLY` snapshot per page.

- **Page snapshot (as finance's statements, ADR 0045 R12.5):** page 1 always takes a process-local snapshot per company of the issued form ids to export (`ORDER BY issued_at, id`) and of each template's folder. Later pages take their forms from that list by position, `has_more` comes from it, and it is dropped after the last page. A form issued after page 1 waits for the next export, and a template renamed mid-export keeps its page-1 folder, so the CSV `arquivo`, `modelos/` and the PDFs always agree.
- **Binding:** every page of a company runs in one process, in the same `files()` loop of `build_company_exports`. When the snapshot is missing (a restart between pages), the page re-reads it, which keeps the old risk of a shifted page for that one export.

- **Page 1:** `formularios/emitidos.csv` and the template versions as JSON, `formularios/modelos/<slug>-<tail>/v<n>.json` per published version and `rascunho.json` for the draft. `<slug>` is the template's current name through `normalize_for_search` with hyphens (`modelo` when empty); `<tail>` the last 12 hex digits of its id, so paths are unique by construction.
- **Pages 2 and on:** the stored PDFs, 500 per page, oldest first, as `ExportEntry::stored_checked` with the recorded size and SHA-256, at `formularios/emitidos/<slug>-<tail>/<template name slug>-<number, 4+ digits>.pdf` (the name stored at issue, AC-50).

## `formularios/emitidos.csv`

| Column | Value |
|---|---|
| `id`, `modelo_id` | the issued form and its template |
| `modelo` | the template name stored at issue |
| `versao`, `numero` | the version and the number |
| `emitido_em`, `emitido_por_id`, `emitido_por` | issued at (Brasília, with seconds), the issuer's id and name (through `MemberNames`, empty for who is no longer a member) |
| `duplicado_de_id`, `duplicado_de_numero` | empty until slice 2 |
| `arquivo` | the PDF's path inside the export |
| `valores` | `field_values` as JSON (the snapshot as printed) |
| `tipo` | `documento` or `ficha` |
| `dados` | `nenhum`, `parceiro`, `contrato_compra`, `contrato_venda` (empty on a ficha) |
| `registro_id` | the contract's or partner's id, empty when none |

Every text goes through `CsvField::text` (the spreadsheet formula guard). `search_text` is never exported.
