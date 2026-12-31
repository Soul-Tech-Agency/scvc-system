# data_export: contents and format of the .zip

## Contents

One .zip, named `<company name>-<document>-<yyyy-mm-dd>.zip` (the name with letters, digits, and hyphens only; the date of `ready_at` in Brasília time). Accents are removed (`São João` → `Sao-Joao`), every run of other characters becomes one hyphen, and an empty part is left out. The name is kept in the export's file, because the company no longer exists when the owner downloads it.

| Folder | From | Files |
|---|---|---|
| `/` | this module | `LEIA-ME.txt` (UTF-8 with BOM, CRLF, the last entry written): the company's name and document, when it was exported (`dd/mm/aaaa HH:mm`, Brasília), what each folder present holds, the formats below, and that keeping the notes' XML for 5 years is the company's legal duty |
| `companhia/` | `party` | the company, its members (with their e-mails and phones), its partners, and the partners' payment accounts |
| `estoque/` | `inventory` | products, harvests, movements and their lines (`movimentos.csv`'s `Origem` includes the origins `grain_debt`, `Dívida de grão`, and `ticket_residue`, `Resíduo da limpeza`), balances, and the grain-debt actions (`acoes_dividas_de_grao.csv`; its `Motivo` and `Motivo do estorno` are free text and personal data) |
| `balanca/` | `weighing` | scales, tickets, participants, discounts, corrections, scale codes |
| `financeiro/` | `finance` | accounts, transactions, categories, titles, installments, settlements, contracts, fixations, links, purchases, sales, withdrawals, the company's grain that left without a buyer (`retiradas_da_companhia.csv`, its `Motivo` being personal data), input purchases, the lousa's history, freight, settings, the payments to employees, the taxes withheld from purchases (the registry, the producers' settings, each purchase's withholdings, the months), and the classification standards (`padroes_de_classificacao.csv`, the items of each product's standard; `classificacao_dos_contratos.csv`, each sale contract's items), what crosses with another company of the same owner (ADR 0025), the other company only by its name: the last column of `baixas.csv` (`Conta de outra companhia`), `lancamentos.csv` (`Pagamento para outra companhia`) and `titulos.csv` (`Companhia`), the links (`vinculos_de_contas.csv`) and the offered accounts (`contas_oferecidas.csv`), the balances closed in both companies at once (`acertos_entre_companhias.csv`), the partner contracts (`contratos_de_socios.csv`), the sócio's position (ADR 0042 D8.5: `socios_precos_de_referencia.csv`, every reference price, the history included; `socios_contas_pagas_em_nome.csv`, every "Pago em nome do sócio" mark, the unmarked ones with who, when and the reason, `Motivo para desmarcar` being personal data), the service contracts (ADR 0034: `contratos_de_servico.csv`, `linhas_dos_contratos_de_servico.csv`, `tickets_dos_contratos_de_servico.csv` with each link's statement, `medicoes.csv`, `itens_das_medicoes.csv`; `tickets_dos_contratos_de_servico.csv` ends with `Peso medido (kg)`; `contratos_de_servico.csv` keeps its two old waiver columns until release B drops them; the waiver of ADR 0034 D15: `alocacoes_de_isencao_das_retiradas.csv`, `cobrancas_de_isencao_excedida.csv` (its `Motivo`, a dismissal's free-text reason, is personal data) and `reducoes_das_cobrancas_de_isencao.csv`; `retiradas.csv` has `Isenta pelo contrato de serviço`, `Quantidade isenta (kg)` and `Quantidade cobrada (kg)`, then `Isenção da taxa` (`Sócio` or empty, ADR 0039), and ends with `Quantidade coberta pelo saldo (kg)` (empty: the whole quantity); `configuracoes.csv` has `Prazo da cobrança de isenção (dias úteis)`, then ends with `Retiradas de sócios sem taxa` (`Sim`/`Não`, ADR 0039)), and the attachments: the contracts' signed copies (`anexos_dos_contratos.csv`, files in `contratos-assinados/compra/` and `contratos-assinados/venda/`), the service contracts' signed copies (`anexos_dos_contratos_de_servico.csv`, files in `contratos-assinados/servico/`) and the partner contracts' notes (`anexos_dos_contratos_de_socios.csv`: the columns of `anexos_dos_contratos.csv` without `Nome original` and with `Id da carga`, files in `contratos-de-socios/`); every attachment is a row, removed ones with an empty path, and only those kept, of a contract kept, have a file |
| `fiscal/` | `fiscal` | the fiscal profile (never the certificate), tax profiles and rules (`regras_fiscais.csv`, with the content of the version in force on the export date), the rules' versions (`vigencias_das_regras_fiscais.csv`, one row per version, `Vale a partir de` empty for "desde sempre"), products' fiscal data, notes and SEFAZ's answers, and every note's XML and PDF |
| `compras_internas/` | `procurement` | the purchase requests with their choice, approval, purchase, cancellation, and expense, their quotes with their files, and the approval setting |
| `tarefas/` | `tasks` | areas, sectors and their caretakers, tasks with their responsibles, steps, comments and changes of status, observations, routines and their runs, the report's recipients, and every photo and video not removed, in `tarefas/fotos-e-videos/<aaaa-mm-dd>/<área>/<setor>/<ponto>/` |
| `lavoura/` | `farming` | a farm's propriedades, talhões, plantios, applications and their items, and colheitas |
| `funcionarios/` | `staff` | the employees (kinds `Registrado`, `Diarista` and `PJ`, with the salary, pay day and salary category of those who have one), their punches and the punches' adjustments, the closed months, the expected hours (`horarios_previstos.csv`) and the absences (`ausencias.csv`), the launched salary months (`salarios_lancados.csv`: due month and reference month, amount, due date, status, payment and payable ids), the months whose launches were stopped (`salarios_parados.csv`), and, later, the face-check consents (never a photo) |
| `folha/` | `payroll` | the charge profiles and their terceiros, rubrics, cost centers, revenue codes, the runs with every version, employee line and rubric line, the runs' documents, the guides with their revenue-code lines and finance titles, the allocations and their shares, the provision openings, the import mappings and imports, and the payroll documents (`documentos_folha.csv`), with the files not yet purged in `folha/arquivos/` (see `crates/payroll/docs/data-export.md`) |
| `secagem/` | `drying` | a cerealista's drying cost items, dryers, silos, shifts, and readings |
| `cameras/` | `monitoring` | the cameras (`cameras.csv`: id, name, location, retention in days, created and removed), removed ones included; never the publish secret's hash, the stream events, or the recordings |
| `formularios/` | `printable_forms` | the issued documents (`emitidos.csv`, with the values as printed), every template version as JSON in `formularios/modelos/<slug>-<tail>/` (`v<n>.json` per published version, `rascunho.json` for the draft), and every issued PDF in `formularios/emitidos/<slug>-<tail>/` (see `crates/printable_forms/docs/export.md`) |
| `paineis/` | `dashboard` | one JSON per current member who has a dashboard, `paineis/<user_id>.json`: `user_id`, `layout` (the cards with their titles, formulas and params) and `updated_at` (UTC, RFC 3339). Never a computed value and never a name: the reader matches `user_id` with `membros.csv`. A title is personal data |
| `auditoria/` | `audit` | the company's change records, one file per month of the change in Brasília time (`alteracoes-AAAA-MM.csv`), or `alteracoes.csv` with the header only when there are none |

Each module's `export_company` lists its exact files (see Public queries in its `docs/integration.md`, or in `crates/audit/CLAUDE.md` for `audit`). Never in the .zip: the A1 certificate and its password, integration keys, sessions, codes, request records, the messages sent, and the face-check photos (biometric data, see `crates/staff/docs/face-check.md`).

A folder appears only when its module hands at least one file: a farm's `weighing` source hands none, so its .zip has no `balanca/`. Every file a source hands must be inside the source's folder (`<folder>/...`), and no two files may share a path, compared without case (`estoque/Saldos.csv` and `estoque/saldos.csv` would overwrite each other when extracted on Windows or macOS); otherwise the build fails like any other failure (`source:<folder>/invalid:path` or `source:<folder>/duplicate_path`).

### Value objects

- `Readme`: the text of `LEIA-ME.txt`.

### Errors

| Code | HTTP | Message | When |
|---|---|---|---|
| `invalid` (`path`) | 422 | O caminho do arquivo da exportação é inválido. | only in the build's log: a module's file outside its folder |

## Format

Every module's CSV files follow these rules:

- Separated by `;`, UTF-8 with BOM, with a header line in pt-BR (e.g., `Data da 2ª pesagem`), so they open in Excel in Brazil. Each line ends with CRLF (RFC 4180).
- Each row keeps its id (UUID) and the ids it points to, so files can be joined (a movement's lines, a title's installments, a member's user id in the audit's `actor_id`).
- Money in reais with a decimal comma and no thousands separator (`1234,56`); quantities in the product's unit (kg, L, or units) with a decimal comma (`18000,5`); percentages and measured values with a decimal comma.
- Dates as `dd/mm/aaaa` and times as `dd/mm/aaaa HH:mm`, in Brasília time. A time whose seconds matter (the audit's `occurred_at`) is `dd/mm/aaaa HH:mm:ss`.
- Enum values as users read them, in pt-BR (`Entrada`, `Saída`, `A prazo`); booleans as `Sim` or `Não`; an empty field for none.
- A field with `;`, `"`, or a line break is quoted with `"` (RFC 4180).
- A text value that starts with `=`, `+`, `-`, `@`, a tab, or a carriage return gets a `'` in front, so a spreadsheet never runs it as a formula (OWASP's CSV injection guidance). Only text is guarded: money, quantities, decimals, whole numbers, and dates never are (a negative amount stays `-0,50`).
- Files that aren't CSV (the notes' XML and PDF, the photos and videos, the contracts' signed copies and the partner contracts' notes) go exactly as stored; the photos and videos are streamed from the bucket (stored entries, see `crates/shared_kernel/docs/data-export.md`).
- The kernel's `export` feature implements these rules: `ExportEntry`, `CsvWriter`, and `CsvField` (see `crates/shared_kernel/docs/data-export.md`).
