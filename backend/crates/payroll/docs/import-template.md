# Payroll import template (CSV)

`GET /payroll/import-template?format=csv` downloads `modelo-folha.csv`. One row per rubric line; the employee's fields repeat on each of their rows and must agree.

| Column | Required | Format |
|---|---|---|
| `competencia` | yes | `mm/aaaa`, equal to the competência chosen in the import |
| `tipo_folha` | yes | `mensal`, `ferias`, `13_1`, `13_2`, `rescisao` or `adiantamento`, equal to the type chosen |
| `cpf` | yes | 11 digits, with or without punctuation, valid check digits |
| `nome` | no | checked against the partner; a difference is a warning |
| `cargo` | yes | text |
| `salario_base` | yes | money, up to 2 decimals |
| `horas_mes` | yes | hours, up to 2 decimals (`220,00`) |
| `codigo_rubrica` | yes | a code of the company's catalog, active |
| `referencia` | no | quantity, hours, days or %, up to 3 decimals |
| `valor` | yes | money, up to 2 decimals |
| `base_inss`, `base_fgts`, `valor_fgts`, `base_irrf` | yes | money, up to 2 decimals |

- **Detection (the API decides):** UTF-8 (with or without BOM), else Windows-1252 (Excel's default; control characters in `cargo` are refused); separator `;`, tab or `,` from the header line; per value, the decimal mark is the last of `,`/`.` when both appear, `,` when only commas appear, and `.` when a single dot is followed by 1, 2 or 4+ digits (a single dot followed by exactly 3 digits, or several dots, are thousands).
- **Limits:** 5 MB, 5.000 data rows and 64 columns, counted while parsing. In a `,`-separated file a `referencia` like `30.000` is read as thousands and warned (`number_ambiguous`). `.xls` is refused ("Salve como .xlsx ou .csv"). `.xlsx` is recognized but not parsed yet (`xlsx_unavailable`): it needs the `calamine` dependency (QA [Security] gate).
- **Mapping:** the form field `columns` (JSON `{ "<template field>": "<file column>" }`) or a saved `mapping_id`; unmapped fields use the template names. Header matching ignores case, accents and repeated spaces.
- **Problems:** `{row, column, code, severity, message}`; errors fail the import, warnings (`name_mismatch`, `rubric_repeated`, `number_ambiguous`) don't. Messages never carry names, CPFs are masked (`123.***.***-09`), and echoed cell text is cut to 12 characters. **Any export of problems to CSV/XLSX must neutralize formulas** (prefix `'` to a cell starting with `=`, `+`, `-` or `@`).
- **Commit:** within 24 h of validation (410 `import_expired`), re-parsing the stored file with the saved mapping after checking its SHA-256 (409 `import_file_changed`); onto an existing run it requires `base_number` = the current version (409 `run_changed`); a second or concurrent commit returns the same version.
