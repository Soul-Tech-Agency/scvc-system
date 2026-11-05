# Rubricas (catálogo por companhia)

**Route:** `/folha/configuracoes/rubricas` (second tab of "Configurações da folha") · **Layout:** App · **Users:** the owner, the manager with Folha · **Permission to open:** owner or `payroll:read`; create and edit need `payroll:update` · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

Feature: `payroll.md` AC-4, AC-5, AC-24. Frame: `overview.md`. Patterns: 6.1, 6.2, 6.3, 6.4, 6.6, 6.9, 6.26, 8, 9. Model: `finance/categories.md`.

## Purpose

The accountant's codes ("rubricas") are different in each company, so each company has its own catalog. Every line of a run points to one rubric. A rubric says what its line **is** for the arithmetic: a provento, a desconto, or only informative, and whether it enters the INSS, FGTS and IRRF bases; and what it is for **management**: its category, which is how the reports group the lines.

The farm arrives with the 11 codes of October/2026 (AC-5): 150 Horas extras 50%, 250 Reflexo extras DSR, 512 Gratificação de função, 807 Vantagens férias, 931 1/3 das férias, 8781 Dias normais, 8783 Dias férias, 812 INSS férias, 821 INSS diferença férias, 937 Adiantamento de férias, 998 INSS. The grain merchant's catalog starts empty.

## Layout

```
Folha                                              [ + Nova rubrica ]
Configurações da folha:  Encargos do empregador  [Rubricas]
[ (lupa) Buscar por código ou descrição ] [Natureza: Todas v] [Categoria: Todas v] [Situação: Ativas v]
+---------------------------------------------------------------------------------------+
| Código  Descrição                  Natureza     Entra em        Categoria        Uso   |
| 150     Horas extras 50%           [+ Provento] INSS FGTS IRRF  Hora extra       3 folhas |
| 812     INSS férias                [− Desconto] —               INSS empregado   1 folha  |
| 8781    Dias normais               [+ Provento] INSS FGTS IRRF  Salário          6 folhas |
+---------------------------------------------------------------------------------------+
1–11 de 11
```

The filter bar is 6.26: search + 3 filters = 4 controls, so no "Mais filtros". Phone: search and "Filtros" button in one row (6.26a), rows become blocks: code and description as title, nature badge at the end, then "Entra em INSS, FGTS" and the category in `text-muted-foreground`, the menu at the top right.

## Components

`PageHeader`, `SectionNav`, `FilterBar`, `DataTable` (client-side sort by code, 20 per page), `Badge` (nature, state), `DropdownMenu`, `Dialog` (the form: 6 fields), `ConfirmDialog` (inactivate), `Field*`, `RadioGroup`, `Checkbox`, `Select`, `Empty`, `Alert`.

## Columns

| Column | Content | Alignment | API |
|---|---|---|---|
| Código | the accountant's code, `tabular-nums`, monospaced digits | left | `code` |
| Descrição | text; an inactive rubric in `text-muted-foreground` with its badge "Inativa" | left | `description`, `active` |
| Natureza | badge: Provento · Desconto · Informativa (overview 5) | left | `nature` |
| Entra em | three tokens "INSS", "FGTS", "IRRF" as small `outline` badges for the bases it belongs to; "—" when none; the accessible text is "Entra nas bases: INSS, FGTS" | left | `in_inss_base`, `in_fgts_base`, `in_irrf_base` |
| Categoria | the management category | left | `management_category` |
| Uso | "{n} folhas" / "Nunca usada" (the number of runs with a line of it; a count, not a value) | right | `usage_count` |
| (Ações) | `MoreHorizontal` menu named "Ações da rubrica {código}" | right | — |

The 9 management categories, in this order, as in the brief (value in parentheses): Salário (`salary`), Hora extra (`overtime`), DSR (`dsr`), Férias (`vacation`), 1/3 de férias (`vacation_third`), Adiantamento (`advance`), Gratificação (`bonus`), INSS empregado (`employee_inss`), Outros (`other`).

## Filters

| Control | Options | URL | API |
|---|---|---|---|
| Busca | text over code and description | `busca` | `search` |
| Natureza | Todas, Provento, Desconto, Informativa | `natureza` | `nature` |
| Categoria | Todas + the 9 categories | `categoria` | `management_category` |
| Situação | Ativas (default), Inativas, Todas | `situacao` | `status` |

"Limpar filtros" returns to "Ativas". Sorting: code ascending (numeric when all digits).

## Form (Nova rubrica, Editar rubrica)

`Dialog` titled "Nova rubrica" / "Editar rubrica {código}".

| Label | Control | Required | Helper | Messages | API |
|---|---|---|---|---|---|
| Código | `Input`, up to 8 characters, letters and digits, no spaces | yes | "O código que o contador usa na folha." | "Informe o código." · API `409 rubric_code_in_use` under the field: "Já existe uma rubrica com este código." | `code` |
| Descrição | `Input`, up to 80 characters | yes | — | "Informe a descrição." | `description` |
| Natureza | `RadioGroup`, 3 options with a line each: **Provento** "Soma ao que o funcionário recebe." · **Desconto** "Tira do que o funcionário recebe." · **Informativa** "Só informa; não soma nem tira." | yes | — | "Escolha a natureza." | `nature` |
| Entra nas bases | `FieldSet` of 3 `Checkbox`: INSS, FGTS, IRRF | no | "Marque as bases em que esta rubrica entra, como na folha do contador." | — | `in_inss_base`, `in_fgts_base`, `in_irrf_base` |
| Categoria de gestão | `Select` of the 9 | yes | "Como os relatórios agrupam esta rubrica." | "Escolha a categoria." | `management_category` |

**Locking.** Once a rubric has lines in any run (`usage_count > 0`), "Código", "Natureza" and "Entra nas bases" are read-only with the line "Esta rubrica já tem lançamentos em folhas. Para mudar o código, a natureza ou as bases, inative esta e crie outra." — changing them would silently change the totals of folhas already recorded (AC-9). "Descrição" and "Categoria de gestão" stay editable (a correction of a typo or of the grouping changes no total). Before saving a change of category, a line in the dialog says "As folhas já lançadas passam a ser agrupadas nesta categoria nos relatórios."

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Editar | `payroll:update` | the form |
| Inativar | `payroll:update`, active | `ConfirmDialog` `simple`: "Inativar a rubrica {código}?"; body "Ela deixa de aparecer nas novas folhas. As folhas já lançadas continuam como estão."; buttons "Voltar" and "Inativar"; toast "Rubrica inativada." |
| Reativar | `payroll:update`, inactive | immediate; toast "Rubrica reativada." |

No "Remover": a rubric is never deleted (it may be in history). A never-used rubric can be inactivated like any other.

## Actions and calls (Architect confirms the names)

`GET /payroll/rubrics?search=&nature=&management_category=&status=&page=&per_page=` · `POST /payroll/rubrics` · `PATCH /payroll/rubrics/{id}` (with `version`) · `POST /payroll/rubrics/{id}/deactivate` and `/reactivate`. Errors: 409 `rubric_code_in_use` (under Código), 422 `rubric_locked` (field edited while used: `Alert` in the dialog with the API's message), 409 `conflict` (the `Alert` of 9).

## States and texts

| State | What the user sees |
|---|---|
| Loading | header, filter bar and 8 skeleton rows |
| Empty, default (grain merchant, nothing yet) | `Empty` icon `ListChecks`, title "Nenhuma rubrica cadastrada", text "Cadastre os códigos que o contador usa na folha. Cada linha de uma folha aponta para uma rubrica.", button "Nova rubrica" (`payroll:update`) |
| Empty, filtered | "Nada encontrado", "Nenhuma rubrica corresponde aos filtros escolhidos." + "Limpar filtros" |
| Error | `Alert` destructive + "Tentar de novo" |
| No permission | `ForbiddenState`; with `read` only the "Nova rubrica" button and the actions menu are hidden |

## Accessibility

Table `caption` "Rubricas da folha"; the nature and the bases are words, not only color; the dialog's `RadioGroup` options carry their line as the accessible description; locked fields are real `readonly` values with the reason tied by `aria-describedby`; focus after creating goes to the new row (or the page title when filtered out).

## Acceptance criteria covered

AC-4 (code, description, nature, three bases, management category), AC-5 (the seed is listed, editable by the rules above), AC-9 (the locking), AC-24.

## Open points

- Suggestion for the PO (not blocking): the grain merchant has no seed, so entering 30 or more codes by hand is slow; an "Importar rubricas" with the same template mechanism as `run-import.md` would help. Not designed here.
