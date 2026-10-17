# data_export: contents and format of the .zip

## Contents

One .zip, named `<company name>-<document>-<yyyy-mm-dd>.zip` (the name with letters, digits, and hyphens only; the date of `ready_at` in Brasília time). Accents are removed (`São João` → `Sao-Joao`), every run of other characters becomes one hyphen, and an empty part is left out. The name is kept in the export's file, because the company no longer exists when the owner downloads it.

| Folder | From | Files |
|---|---|---|
| `/` | this module | `LEIA-ME.txt` (UTF-8 with BOM, CRLF, the last entry written): the company's name and document, when it was exported (`dd/mm/aaaa HH:mm`, Brasília), what each folder present holds, the formats below, and that keeping the notes' XML for 5 years is the company's legal duty |
| `companhia/` | `party` | the company, its members (with their e-mails and phones), its partners, and the partners' payment accounts |
| `estoque/` | `inventory` | products, harvests, movements and their lines, balances |
| `balanca/` | `weighing` | scales, tickets, participants, discounts, corrections, scale codes |
| `financeiro/` | `finance` | accounts, transactions, categories, titles, installments, settlements, contracts, fixations, links, purchases, sales, withdrawals, input purchases, the lousa's history, freight, settings, and the taxes withheld from purchases (the registry, the producers' settings, each purchase's withholdings, the months) |
| `fiscal/` | `fiscal` | the fiscal profile (never the certificate), tax profiles and rules, products' fiscal data, notes and SEFAZ's answers, and every note's XML and PDF |
| `auditoria/` | `audit` | the company's change records, one file per month of the change in Brasília time (`alteracoes-AAAA-MM.csv`), or `alteracoes.csv` with the header only when there are none |

Each module's `export_company` lists its exact files (see Public queries in its `docs/integration.md`, or in `crates/audit/CLAUDE.md` for `audit`). Never in the .zip: the A1 certificate and its password, integration keys, sessions, codes, request records, and the messages sent.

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
- Files that aren't CSV (the notes' XML and PDF) go exactly as stored.
- The kernel's `export` feature implements these rules: `ExportEntry`, `CsvWriter`, and `CsvField` (see `crates/shared_kernel/docs/data-export.md`).
