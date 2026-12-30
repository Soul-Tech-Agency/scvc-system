# Payroll import template (CSV and Excel)

`GET /payroll/import-template?format=csv` downloads `modelo-folha.csv`. One row per rubric line; the employee's fields repeat on each of their rows and must agree. An `.xlsx` (FOL F19) has the same columns, rules and problems; its template isn't downloadable yet (`format=xlsx` answers `xlsx_unavailable`): the CSV one opened and saved in Excel works.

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
- **Limits:** 5 MB, 5.000 data rows and 64 columns, counted while parsing. In a `,`-separated file a `referencia` like `30.000` is read as thousands and warned (`number_ambiguous`). `.xls` and a file with a password are refused ("Salve como .xlsx sem senha ou .csv").
- **Excel (`application/import/xlsx.rs`):**
  - Read with `zip` and `roxmltree`, already in the workspace, not with the `calamine` of ADR 0017. `office_type` checks the archive first (macros, encryption, repeated names, ZIP64), two files at a time; then each part opens to at most 10 MB and `depth::within_spreadsheet_limits` (300,000 elements, 256 namespace declarations (each data bar takes two), 32 KB in the tags that hold them, no DOCTYPE or entity) and 700,000 nodes, texts and comments included, and the cells' text adds up to at most 5 MB. Anything outside is `file_unreadable`.
  - Only the first visible sheet; others visible are warned (`other_sheets_ignored`, with how many). Hidden rows and columns are read, as when Excel saves a CSV; hidden rows are warned (`hidden_rows_read`, with how many). `detected.separator` and `detected.encoding` are `null`.
  - Nothing is run or fetched: a formula is the result Excel saved, and without one it is `formula_without_value`. When the workbook says the saved results may be old (`fullCalcOnLoad`, `calcMode="manual"`, `calcCompleted="0"`, as files made by other programs do), any formula is `formula_outdated`. Both messages give the way out: save the file again in Excel on the computer, or send a CSV. `#REF!` and the like are `cell_error`. A cell with a time format (`h:mm`, `[h]:mm`) is always `time_cell`: Excel keeps 180:00 as 7.5 days. Each stops at the first such cell and names it (`Célula J12`), whatever its column.
  - A number cell is read by its value, never as thousands. One shown with 2 or more decimals is rounded half up to what is shown, as Excel's own CSV; one shown with fewer, or without a format, isn't rounded: its cents are kept, and more decimals than the column takes is `number_invalid`. A percentage cell is `number_invalid`, never 0,3 for 30%.
  - A date cell is its month (`10/2026`): Excel turns a typed `10/2026` into a date. A CPF kept as a number gets its leading zeros back; a rubric code doesn't: one the cell shows with zeros its number doesn't have (12 as `0012`, by the format `0000` or `"00"0`) is `rubric_zeros_lost`, to be typed as text.
  - A text cell stays text, also when it starts with `=`, `+`, `-` or `@`. A single dot before 3 digits in one warns `number_ambiguous`.
- **Mapping:** the form field `columns` (JSON `{ "<template field>": "<file column>" }`) or a saved `mapping_id`; unmapped fields use the template names. Header matching ignores case, accents and repeated spaces. A mapped column that appears twice in the header is `column_repeated`, in a CSV too.
- **Problems:** `{row, column, code, severity, message}`; errors fail the import, warnings (`name_mismatch`, `rubric_repeated`, `number_ambiguous`, `other_sheets_ignored`, `hidden_rows_read`) don't. Messages never carry names, CPFs are masked (`123.***.***-09`), and echoed cell text is cut to 12 characters. **Any export of problems to CSV/XLSX must neutralize formulas** (prefix `'` to a cell starting with `=`, `+`, `-` or `@`).
- **Commit:** within 24 h of validation (410 `import_expired`), re-parsing the stored file with the saved mapping after checking its SHA-256 (409 `import_file_changed`); onto an existing run it requires `base_number` = the current version (409 `run_changed`); a second or concurrent commit returns the same version.
- **The stored file** is written before the import's rows and guarded until the commit is known (`usecases/document/unsaved.rs`). After an error or an interrupted request, it is deleted only when `ImportRepository::is_saved` finds no document; `add` and `is_saved` meet on an advisory lock of the file's id, so a commit in progress is waited for (`lock_timeout` 5 s). A document found is a success; when that can't be read, the file stays, a warning with the document's id is logged and the error is answered.
