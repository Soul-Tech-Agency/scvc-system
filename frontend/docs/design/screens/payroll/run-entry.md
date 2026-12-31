# Registrar folha (entrada manual e nova versão)

**Route:** `/folha/nova` (`?competencia=yyyy-mm` presets the month; `?corrigir={id}` makes it the new version of that run) · **Layout:** App · **Users:** the clerk or the manager who records what the accountant sent, the owner · **Permission:** owner or `payroll:create` (and `payroll:read`, because the form shows values) · **Company kinds:** farm and grain merchant · Desktop first; usable at 360 px but meant for a computer

Feature: `payroll.md` AC-6, AC-7, AC-8, AC-9, AC-10, AC-22, AC-24, AC-35. Frame: `overview.md`. Detail: `run.md`. Faster path: `run-import.md`. Patterns: 6.3 (the one dense numeric form), 6.5, 6.8, 6.12, 6.17, 7.1, 7.2, 7.14, 9. It is **not** a `StepForm` (6.20): the work is typing a table, so the form is one dense page with a sticky summary and a final review block; the reasons are below.

## Purpose

Type the accountant's payroll for one competência: the header, then each employee with the rubric lines and the bases the accountant reported, then confirm. The form **does not calculate payroll**: it adds up what is typed (proventos, descontos, líquido) so the clerk can compare with the accountant's page before saving, and the saved run is compared again on `run.md`. A correction is a new version, never an edit (AC-9): `?corrigir={id}` loads the latest version into the same form; saving creates version n+1 and the previous one stays.

Why not steps: 6.20's steps are for answering questions about a new record. Here one step is the whole job (a grid for 5 to 40 employees), and the clerk needs to move between employees and the totals freely, so the page is one form with three sections and a summary that is always visible.

## Layout

```
< Folhas
Registrar folha                                     (Nova versão da folha de 10/2026)

1  A folha
   Competência [10/2026]  Tipo [Mensal v]  Origem: Manual
   PDF do contador (opcional)  [ Escolher arquivo ]
   Totais do contador (opcional)  Proventos [R$ ]  Descontos [R$ ]  Líquido [R$ ]
   Motivo da correção (new version only)  [..............................]

2  Funcionários                       [ + Adicionar funcionário ]  [ Colar de planilha ]
   +-- Ana Souza (Tratorista) ----------------------------------------------- [Remover] --+
   | Funcionário [Ana Souza v]  Cargo [Tratorista]  Salário base [R$ 3.100,00]            |
   | Horas/mês [220,00]  Centro de custo [Máquina v][Trator 1 v]                          |
   | Rubricas                                                                             |
   |  Rubrica               Referência   Valor           Natureza                    [x]  |
   |  [8781 Dias normais v] [30,00]      [R$ 3.100,00]   Provento                         |
   |  [150 Horas extras 50%v][12,50]     [R$ 168,75]     Provento                         |
   |  [+ Adicionar rubrica]                                                               |
   |  Bases do contador: Base INSS [R$] Base FGTS [R$] Valor FGTS [R$] Base IRRF [R$]     |
   |  Proventos R$ 3.268,75 · Descontos R$ 340,00 · Líquido R$ 2.928,75                   |
   +--------------------------------------------------------------------------------------+
   ...

3  Conferir
   Calculado pelo que você digitou:   Proventos R$ 15.149,70  Descontos R$ 1.952,49  Líquido R$ 13.197,21
   Totais do contador:                 R$ 15.149,70           R$ 1.952,49            R$ 13.197,21   [Confere]
   [ Cancelar ]                                                  [ Registrar folha ]
```

A **sticky summary bar** (bottom of the viewport on every width; 6.22's sticky bar on phones) shows "Calculado: Proventos … · Descontos … · Líquido …", the badge against the accountant's totals when informed, the count "{n} funcionários", and the primary button "Registrar folha". At 360 px the employee blocks stack, each rubric line is a small block (rubrica on top, then Referência and Valor side by side) and the bar shows only the líquido and the button.

## Section 1: A folha

| Label | Control | Required | Default | Helper | Messages | API |
|---|---|---|---|---|---|---|
| Competência | `MonthInput` (7.5) | yes | `?competencia` or the previous month | "O mês trabalhado." | "Informe o mês." · API `409 run_exists` for a type that allows one run per month: `Alert` "Já existe uma folha {tipo} de {mm/aaaa}. Para mudar, corrija a que existe." with the link "Abrir a folha" | `competence` |
| Tipo da folha | `Select`: Mensal · Férias · 13º (1ª parcela) · 13º (2ª parcela) · Rescisão · Adiantamento | yes | Mensal | "A mensal é a folha do mês. As outras são as que o contador calcula à parte." | "Escolha o tipo." | `run_type` |
| Origem | plain text "Manual" (a `LabeledValue`; the import sets "Importada") | — | — | — | — | `source` |
| PDF do contador | `FileInput` single (6.17), `accept=".pdf"`, size limit of document-attachments | no | — | "O PDF fica anexado à folha. Não é lido pelo sistema." | "Use um arquivo PDF." · "O arquivo passa de {limite}. Escolha um menor." | the attachment (sent after the run exists, as the observation's files) |
| Totais do contador: Proventos, Descontos, Líquido | `MoneyInput` x3, a `FieldSet` "Totais do contador (opcional)" | no; if one is filled, the three are required | empty | "Os totais que estão no PDF. A tela confere com o que você digitar abaixo." | "Informe os três totais ou nenhum." | `accountant_totals` |
| Motivo da correção | `Input`, no limit shown (10.000 at most), only with `?corrigir` | no | empty | "Aparece no histórico de versões." | — | `reason` |

When the type is 13º, Férias, Rescisão or Adiantamento, a helper under the type says "Os valores desta folha consomem as provisões de férias e de 13º dos funcionários." for Férias and 13º (AC-16) and nothing for the others.

## Section 2: Funcionários and rubric lines

Each employee is a `section` (an `h3` with the employee's name once chosen, a visible block with a border, no card in card) with a header row of fields and a grid of lines.

| Label | Control | Required | Default | Messages | API |
|---|---|---|---|---|---|
| Funcionário | `PartnerCombobox` of the type employee (6.12), each employee only once per run | yes | empty | "Escolha o funcionário." · "Este funcionário já está na folha." | `employee_id` |
| Cargo | `Input`, up to 60 | yes | the last run's position for that employee | "Informe o cargo." | `position` |
| Salário base | `MoneyInput` | yes | the last run's | "Informe o salário base." | `base_salary` |
| Horas/mês | `DecimalInput` (7.14) with unit "h", 2 decimals | yes | the last run's, else "220,00" | "Informe as horas por mês." | `hours_per_month` |
| Centro de custo | `CostCenterPicker`: kind then record | yes | the last run's; for a new employee his registered area, else "Administrativo" (AC-37) | "Escolha o centro de custo." | `cost_center_kind`, `cost_center_id` |
| Rubrica (per line) | combobox of the **active** rubrics of the company, "{código} {descrição}", search by either; shows "Natureza" beside the picker as a text | yes | empty | "Escolha a rubrica." · "Esta rubrica já está nesta linha do funcionário." (a rubric may repeat when the accountant repeats it? see Q-PF4: default one line per rubric per employee) | `rubric_id` |
| Referência | `DecimalInput` (7.14), unit chosen by the rubric when it has one (dias, horas), 2 decimals | no | empty | — | `reference` |
| Valor | `MoneyInput` | yes | empty | "Informe o valor." · "Informe um valor maior que zero." (the **sign** comes from the rubric's nature, never typed) | `amount` |
| Base INSS · Base FGTS · Valor FGTS · Base IRRF | `MoneyInput` x4 in a `FieldSet` "Bases do contador" | yes (zero allowed, e.g. an employee without IRRF base) | empty | "Informe a base." | `inss_base`, `fgts_base`, `fgts_value`, `irrf_base` |

Per employee, a live line "Proventos … · Descontos … · Líquido …" (derived on the screen from the typed lines by the natures; informativa excluded) in `aria-live="polite"` that announces only when the member leaves a field. "Adicionar rubrica" appends a line and focuses its picker; "Remover" on a line is immediate (nothing is saved yet) and focus goes to the previous line or "Adicionar rubrica". "Remover" on an employee asks `ConfirmDialog` `simple` when he has lines: "Tirar {nome} da folha?" / "As linhas digitadas dele serão descartadas." / "Voltar" and "Tirar da folha".

**Colar de planilha.** A `Dialog` with a `Textarea`: the clerk pastes a block copied from a spreadsheet (tab-separated) with the columns of the import template; it fills the employees of section 2 and shows the same row-by-row errors as the import (`run-import.md` 3), keeping nothing half-filled. Optional shortcut; the real bulk path is the import.

**Keyboard.** Tab goes field to field in the visual order; in the lines grid Enter on the last field of a line adds a new line (the usual spreadsheet habit) and Ctrl+Enter submits; the sticky button is always reachable.

## Section 3: Conferir

A `FiguresRow` with the three derived totals and, when the accountant's totals were typed, the same table of `run.md` (Calculado, Contador, Diferença, `TotalsBadge`). If they differ, the `Alert` (`warning`) is shown **before** saving: "Os totais que você digitou não batem com os do contador. Você pode registrar assim; a diferença fica marcada na folha." — never a block (AC-8). A second `Alert` (`info`) for a correction: "Esta será a versão {n+1} da folha de {mm/aaaa}. A versão {n} continua no histórico." The button "Registrar folha" (or "Registrar nova versão") is the only primary button on the page.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar folha | validates all sections, sends one request with the whole run; success toast "Folha de 10/2026 registrada." (or "Nova versão da folha de 10/2026 registrada."), goes to `/folha/{id}`; the PDF, if chosen, is sent right after (status shown on the detail page; a failure says "A folha foi registrada, mas o PDF não foi enviado. Anexe o PDF na folha." with a toast and the block's button) | `POST /payroll/runs` (`payroll_run_create`) with `supersedes_run_id` when correcting |
| Cancelar | goes back; if dirty, the guard `ConfirmDialog` of `employee-form.md`: "Descartar a folha?" / "Os valores digitados serão perdidos. Eles não ficam guardados neste navegador." / "Voltar" and "Descartar" | none |

**No draft, on purpose.** The forms of 6.20 keep a draft in the browser; this one does not, because it holds salaries (overview 2). Leaving a dirty form asks as above (also on closing the tab, `beforeunload`). Q-PF1 asks the Architect whether a server-side draft is worth it for long runs; the answer for the first version is the import, which is the way to enter large runs.

## Errors

| Case | Where |
|---|---|
| 422 `invalid` with `field` (including indexed paths such as `employees[2].lines[0].amount`) | under that field; the section is scrolled into view and focus moves to the first invalid field; a summary `Alert` at the top of section 3 says "Há {n} campos para corrigir." with links to the first three |
| 409 `run_exists` | the `Alert` in section 1 above |
| 422 `rubric_inactive` or `rubric_not_found` | under the rubric of the line with the API's message; the combobox reloads |
| 422 `employee_not_found` | under the employee picker |
| 409 `conflict` (a correction of a version that is no longer the latest) | `Alert` at the top: "Esta folha foi corrigida por outra pessoa enquanto você digitava. Atualize para ver a versão mais recente." with "Atualizar" (reloads the form with the newer version; the typed data is lost, so the button asks first: "Os valores digitados serão perdidos") |
| 403 | toast; permissions refresh |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Loading the form for a correction | skeleton of the three sections |
| Rubric catalog empty | section 2 is replaced by `Empty` "Nenhuma rubrica cadastrada" with the link "Cadastrar rubricas" (to `rubrics.md`) |
| Employee list empty (no employee registered) | the picker says "Nenhum funcionário cadastrado." with a link to `/funcionarios/novo` |
| Read-only member | the route shows `ForbiddenState` (no `create`) |

## Accessibility

- Each employee `section` is labelled by its `h3`; the lines grid is a `table` with column headers so a screen reader reads "Rubrica 8781, Referência 30,00, Valor R$ 3.100,00"; on phones it is a list of `fieldset`s with the same names.
- The nature is a word beside the picker, not a color. Error messages are tied by `aria-describedby`; the first invalid field takes focus on submit.
- The sticky bar does not cover the focused field (scroll padding equal to its height); the summary is `role="status"` but announced only on blur, to avoid reading salaries aloud while typing.
- Money inputs follow 7.1 (digits fill from the right); decimal inputs 7.14.

## Acceptance criteria covered

AC-6 (header, type, source, PDF), AC-7 (employees, rubric lines, bases), AC-8 (the warning before saving), AC-9 (new version, reason), AC-10 (manual entry), AC-35 (who records), AC-37 (default cost center of a new employee).

## API needs

`POST /payroll/runs` accepting the whole run in one request (header, `accountant_totals`, employees with `lines[]` and bases, `supersedes_run_id`, `reason`), atomic (all or nothing); `GET /payroll/runs/{id}/draft-defaults` or the last run's per-employee defaults (position, base salary, hours, cost center) to prefill; the indexed `field` paths in 422; one-run-per-month rules per type (`run_exists`) — the 13º, férias and rescisão runs may be several per month (Q-PF4 asks the Architect which types are unique per competência and whether a rubric may repeat on one employee).

## Open points

- Q-PF1 server-side draft; Q-PF4 uniqueness of run per type and of a rubric per employee (both Architect).
