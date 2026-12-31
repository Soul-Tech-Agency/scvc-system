# Importar folha (CSV ou Excel)

**Route:** `/folha/importar` · **Layout:** App · **Users:** the clerk or the manager who has the accountant's spreadsheet, the owner · **Permission:** owner or `payroll:create` (and `payroll:read`) · **Company kinds:** farm and grain merchant · Desktop first; works at 360 px

Feature: `payroll.md` AC-10 (template, column mapping, bad row reported with line and reason, **never half-imports a run**), AC-11 (phase 2, designed for, not built). Frame: `overview.md`. Manual path: `run-entry.md`. Patterns: 6.17 (`FileInput`), 6.20 (steps), 6.4, 6.8, 9.

## Purpose

Bring in a whole run from a spreadsheet in three steps: choose the file, say which column is which, see what would be imported and what is wrong. The import is **atomic**: while any row has an error, nothing is imported and the button is off; the clerk fixes the file and chooses it again. The result is an ordinary run (source "Importada") that is then checked on `run.md`.

Phase 2 (AC-11, not built): importing the accountant's own export layout and extracting from the PDF will arrive as **another source of the same step 3**: the preview and the atomic import stay, only steps 1 and 2 change. This is why the preview is its own step with its own data contract (`ImportPreview`), and why step 1 has a place for "Tipo de arquivo" with one option today.

**As built for Excel (2026-12-30, FOL F19):** the server reads only the first visible sheet, with the template's column names, so there is no "Planilha" field, step 2 is skipped, and the page goes from step 1 to step 3. The note under step 1 says "No Excel, só a primeira aba visível é lida, com as linhas escondidas. As colunas precisam ter os nomes do modelo, e as horas vão como número (220,00), não como hora (220:00)." The template is downloaded only as CSV.

## The steps (`StepForm`, 6.20, with `Conferir` as step 3; no draft, no files kept)

| # | Step | Questions | API |
|---|---|---|---|
| 1 | O arquivo | Competência · Tipo da folha · Arquivo · Planilha (Excel with several) · PDF do contador (opcional) | `competence`, `run_type`, `file`, `sheet`, `document` |
| 2 | As colunas | for each field of the template, which column of the file | `mapping` |
| 3 | Conferir | the preview and the errors; the button "Importar folha" | `import_id` |

Progress "Etapa 1 de 3". The steps are not a draft: nothing is stored in the browser (overview 2). `Voltar` keeps the choices of the page; closing the page loses them.

## Step 1: O arquivo

```
Importar folha                                   Etapa 1 de 3
Competência [10/2026]   Tipo da folha [Mensal v]
Arquivo (CSV ou Excel)  [ Escolher arquivo ]   folha-outubro.xlsx  (48 KB)
Planilha  [Folha v]              <- only for Excel with more than one sheet
PDF do contador (opcional)  [ Escolher arquivo ]

Não tem o arquivo no formato? [ Baixar modelo (Excel) ] [ Baixar modelo (CSV) ]  [ Como preencher ]
                                                    [ Cancelar ] [ Continuar ]
```

| Label | Control | Required | Helper | Messages | API |
|---|---|---|---|---|---|
| Competência, Tipo da folha | as `run-entry.md` | yes | — | the same, with `run_exists` shown at step 3 | `competence`, `run_type` |
| Arquivo | `FileInput` single, `accept=".csv,.xlsx,.xls"`, up to 5 MB [Q-PF11 default] | yes | "CSV separado por ponto e vírgula ou vírgula, ou Excel. A primeira linha tem os nomes das colunas." | "Use um arquivo CSV ou Excel (.csv, .xlsx)." · "O arquivo passa de 5 MB. Escolha um menor." · "O arquivo está vazio." · "Não foi possível ler o arquivo. Confira se ele abre no Excel." | `file` |
| Planilha | `Select` of the sheets, only for Excel with more than one; the first with data is preselected | when shown | "A planilha que tem a folha." | — | `sheet` |
| PDF do contador | `FileInput` single, `.pdf` | no | "O PDF fica anexado à folha." | as `run-entry.md` | `document` |
| Tipo de arquivo | hidden in v1 (a single option "Planilha no modelo do sistema"); phase 2 adds "Exportação do contador" and "PDF" here | — | — | — | `layout` |

"Baixar modelo (Excel/CSV)" calls the template endpoint (6.18, button with `Spinner` "Baixando…"); the file is named `modelo-folha.xlsx` / `modelo-folha.csv` and has, in a second sheet "Instruções" (Excel) or in a text file next to it, the same content as "Como preencher".

**Como preencher** (`Sheet` side right; full screen on phones): the documented template (AC-10). One row per **rubric line**; the fields about the employee and the accountant's bases repeat on every row of that employee and must be equal.

| Column | Meaning | Example | Rule |
|---|---|---|---|
| cpf | CPF of the employee (registered as employee) | 123.456.789-09 | with or without punctuation; the employee must exist |
| cargo | position | Tratorista | text |
| salario_base | base salary | 3.100,00 | money |
| horas_mes | hours per month | 220 | number |
| centro_custo_tipo | talhao, maquina, silo or administrativo | maquina | one of four |
| centro_custo_nome | name of the record; empty for administrativo | Trator 1 | must exist |
| codigo_rubrica | the accountant's code | 8781 | must exist in the catalog and be active |
| referencia | days or hours | 30 | optional |
| valor | amount of the line, positive | 3.100,00 | money, the sign comes from the rubric |
| base_inss, base_fgts, valor_fgts, base_irrf | the accountant's bases for the employee | 15.149,70 | money, equal on the rows of the same employee |
| total_proventos, total_descontos, total_liquido | the accountant's run totals (optional); fill on the first row only | 15.149,70 | money |

Numbers in the Brazilian form ("1.234,56") or plain ("1234.56") are accepted; dates are not used. Names of columns are matched without case or accents in step 2. The helper link "Baixar modelo" is repeated in this sheet. The exact column set is the Architect's; this table is the screen's working proposal.

**Step 1 → 2** reads the file in the browser only far enough to show the header row and the first rows in step 2 (the API receives the file at step 3, see Actions).

## Step 2: As colunas

A `Table` with one row per field of the template: "Campo do sistema" (with "obrigatório" in text for the required ones), "Coluna do arquivo" (`Select` of the file's column headers plus "Não usar"), and "Exemplo" (the first value of the chosen column, `text-muted-foreground`). The selects are **pre-filled** by matching the header names (without case, accents, underscores); a field that could not be matched shows "Escolha a coluna" with the row marked. Below, "Primeiras linhas do arquivo": the first 5 rows as a read-only table, so the clerk sees what they are mapping.

Also on this step: the decimal format (`Select` "Formato dos números": Automático (default) · 1.234,56 · 1234.56) and, for a CSV, the separator ("Detectado: ponto e vírgula" with `Select` Ponto e vírgula · Vírgula · Tabulação). Changing either refreshes the example column.

"Continuar" is enabled when every required field has a column and no column is used twice (message under the row "Esta coluna já foi usada em “{campo}”."). Phone: each field is a block (name; select; example).

## Step 3: Conferir (the validation preview)

The file goes to the API now (`POST /payroll/imports`, a dry run that stores nothing as payroll) and the page shows the result of the validation, never a partial import.

```
Conferir                                                  Etapa 3 de 3
O arquivo tem 5 funcionários e 31 linhas de rubrica.
Calculado do arquivo:  Proventos R$ 15.149,70 · Descontos R$ 1.952,49 · Líquido R$ 13.197,21   [Confere]

(x) 3 linhas com problema. Nada foi importado. Corrija o arquivo e escolha-o de novo.
Linha  Campo           Problema
14     codigo_rubrica  A rubrica 9999 não existe no catálogo. [Cadastrar rubricas]
22     cpf             Nenhum funcionário com o CPF 987.654.321-00.
27     valor           O valor “abc” não é um número.
[ Baixar lista de problemas (CSV) ]

Funcionários do arquivo
Nome            Cargo       Centro de custo    Proventos    Descontos   Líquido
Ana Souza       Tratorista  Máquina: Trator 1  R$ 3.100,00  R$ 340,00   R$ 2.760,00
                                         [ Voltar ]   [ Trocar o arquivo ]   [ Importar folha ]  (off while there are problems)
```

- **Preview of the data** when there are no problems: the summary line (employees, lines), the derived totals and, if the file carries the accountant's totals, the comparison (`TotalsBadge`; a mismatch is a warning, never a block, AC-8), and the table of employees (name, cargo, cost center, proventos, descontos, líquido, FGTS); a row opens the same lines `Sheet` of `run.md` in read-only form.
- **Problems** are listed by file line (the line number of the original file, counting the header as line 1), field (the column name from the file), and reason in plain words. Up to 50 shown, then "Mais {n} problemas. Baixe a lista para ver todos." ("Mais 1 problema." for one) with the CSV download. Problem types: missing required value, not a number, negative or zero amount, unknown rubric / inactive rubric, unknown employee (CPF), unknown cost center, the bases differ across the rows of the same employee, the same rubric twice for an employee (Q-PF4), the competência already has a run of this type (`run_exists`: "Já existe uma folha Mensal de 10/2026. Para mudar, corrija a que existe." with the link).
- **The button "Importar folha" is `disabled` while there is any problem** and a line under it says why ("Corrija os 3 problemas do arquivo para importar."). "Trocar o arquivo" goes to step 1 with the competência and type kept.
- A warning that is not an error (`Alert` warning, does not block): rubrics of nature informativa with a value; a totals mismatch; an employee of the last run missing from the file ("Ana Souza estava na folha de 09/2026 e não está neste arquivo.").
- The first problem takes focus when the preview loads (`role="alert"` once on the summary).

## Actions

| Action | What it does | Call |
|---|---|---|
| Baixar modelo | downloads the template | `GET /payroll/import-template?format=xlsx\|csv` |
| Continuar (step 1 → 2) | reads headers locally | none |
| Continuar (step 2 → 3) | sends file, `mapping`, `competence`, `run_type`, number format, separator | `POST /payroll/imports` (`payroll_import_validate`) → `{ import_id, employee_count, line_count, totals, accountant_totals|null, employees: [..], problems: [{ row, column, code, message }], warnings: [..] }` |
| Importar folha | creates the run from the validated import, atomically; toast "Folha de 10/2026 importada." and goes to `/folha/{id}`; the PDF, if chosen, goes right after (as `run-entry.md`) | `POST /payroll/imports/{import_id}/commit` (`payroll_import_commit`); the dry run keeps the parsed rows server-side for a short time (Q-PF11) |
| Baixar lista de problemas | CSV of all problems | `GET /payroll/imports/{import_id}/problems` |

If the commit fails after a good preview (409 `run_exists` raised in the meantime, 422 because a rubric was inactivated), the page returns to step 3 with the new problems; nothing was created.

## States and texts

| State | What the user sees |
|---|---|
| Reading the file (step 1 → 2) | the button "Lendo o arquivo…"; error "Não foi possível ler o arquivo. Confira se ele abre no Excel." |
| Validating (step 2 → 3) | skeleton of the preview and the polite status "Conferindo o arquivo…" |
| Importing | the button "Importando…", both buttons disabled |
| Timeout or network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the steps keep the choices |
| No permission | `ForbiddenState` |
| A file with only the header row | step 1 refuses: "O arquivo não tem linhas de dados." |

## Accessibility

Step headings and progress per 6.20; the mapping `Table` has a `caption` "Colunas do arquivo" and each select is named "Coluna do arquivo para {campo}"; the problems `Table` has a `caption` "Problemas do arquivo", the line number is the first column, and the download button is the first control after it; all texts are plain, no color-only state. The files are never kept in a draft (6.20).

## Acceptance criteria covered

AC-10 (template with documentation, mapping, validation preview, bad rows by line and reason, atomic), AC-11 (the preview/commit split and the "Tipo de arquivo" slot designed for phase 2), AC-6 (source "Importada", PDF), AC-8 (totals warning), AC-24 (the import is one change record).

## API needs

The template endpoint; `POST /payroll/imports` (multipart, dry run, per-row problems with `row`, `column`, `code`, `message`); `POST /payroll/imports/{id}/commit` (idempotent, atomic); `GET /payroll/imports/{id}/problems`; file limits (Q-PF11: 5 MB and 5.000 rows proposed); detection of CSV separator and decimal mark in the API or the client (the screen assumes the **client reads the header**, the API validates).

## Open points

- Q-PF11 (Architect): file size and row limits; how long the dry run is kept; whether the client or the API parses.
