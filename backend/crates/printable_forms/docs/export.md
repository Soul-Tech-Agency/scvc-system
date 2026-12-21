# Export (ADR 0035 D13, A2.9; AC-42, AC-70)

`export_company_page(pool, company_id, page)` answers `(entries, has_more)`, read in one `REPEATABLE READ, READ ONLY` snapshot per page.

- **Page 1:** `formularios/emitidos.csv` and the template versions as JSON, `formularios/modelos/<slug>-<tail>/v<n>.json` per published version and `rascunho.json` for the draft. `<slug>` is the template's current name through `normalize_for_search` with hyphens (`modelo` when empty); `<tail>` the last 12 hex digits of its id, so paths are unique by construction.
- **Pages 2 and on:** the stored PDFs, 500 per page, oldest first, as `ExportEntry::stored_checked` with the recorded size and SHA-256, at `formularios/emitidos/<slug>-<tail>/<template name slug>-<number, 4+ digits>.pdf` (the name stored at issue, AC-50).

## `formularios/emitidos.csv`

| Column | Value |
|---|---|
| `id`, `modelo_id` | the issued form and its template |
| `modelo` | the template name stored at issue |
| `versao`, `numero` | the version and the number |
| `emitido_em`, `emitido_por_id` | issued at (Brasília, with seconds) and the issuer's id |
| `duplicado_de_id`, `duplicado_de_numero` | empty until slice 2 |
| `arquivo` | the PDF's path inside the export |
| `valores` | `field_values` as JSON (the snapshot as printed) |
| `tipo` | `documento` or `ficha` |
| `dados` | `nenhum`, `parceiro`, `contrato_compra`, `contrato_venda` (empty on a ficha) |
| `registro_id` | the contract's or partner's id, empty when none |

Every text goes through `CsvField::text` (the spreadsheet formula guard). `search_text` is never exported.
