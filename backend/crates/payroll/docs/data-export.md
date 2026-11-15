# payroll: company export (`folha/`)

ADR 0017 "Data export (Q5)". `payroll::export_company(pool, company_id)` hands every payroll row of the company, in one read-only `REPEATABLE READ` transaction, as the `folha/` folder of the owner's pre-purge export (`app`'s `PayrollCompanyData`, page 1 only). A company without any payroll row gets no file, so no `folha/` folder.

| File | Rows |
|---|---|
| `perfis_encargos.csv`, `perfis_encargos_terceiros.csv` | every charge-profile version (rates in %, FAP with 4 decimals) and its terceiros |
| `rubricas.csv`, `centros_custo.csv`, `codigos_receita.csv`, `modelos_importacao_folha.csv` | reference data, removed ones with `Removido em` |
| `folhas.csv`, `folha_versoes.csv`, `folha_funcionarios.csv`, `folha_rubricas.csv`, `folha_documentos.csv` | runs, every version (reversals included), employee lines, rubric lines, attached documents |
| `guias_folha.csv`, `guias_folha_componentes.csv`, `guias_folha_titulos.csv` | guides, their revenue-code lines and linked finance titles, with the history (superseded, unlinked, removed) |
| `rateios.csv`, `rateios_percentuais.csv` | allocations and their shares |
| `saldos_iniciais_provisoes.csv`, `importacoes_folha.csv` | provision openings and imports |
| `documentos_folha.csv` + `arquivos/<document id>.<pdf\|csv\|xlsx>` | every stored document; only those not yet purged (`purged_at` empty) have a file, streamed from the bucket as a checked stored entry (size and SHA-256) |

People appear only by id (employee, partner, user): their names are in `companhia/` and `funcionarios/`. Enum values are written in pt-BR, following `crates/data_export/docs/contents-and-format.md`.
