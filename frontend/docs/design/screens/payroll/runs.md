# Folhas (lista das folhas por competência)

**Route:** `/folha` · **Layout:** App · **Users:** the owner, the manager with Folha, the clerk who records the accountant's payroll · **Permission to open:** owner or `payroll:read`; "Nova folha" and "Importar" need `payroll:create` · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

Feature: `payroll.md` AC-6, AC-8, AC-9, AC-22, AC-24, AC-35. Frame: `overview.md`. Patterns: 6.1, 6.2, 6.6, 6.9, 6.16, 6.26/6.26a, 7.1, 8, 9. Model: `finance/employee-payments.md`.

## Purpose

List the payroll runs the accountant calculated and the company recorded, one line per run and version, newest competência first. The member sees at a glance which months are recorded, which totals match the accountant's, which runs have the accountant's PDF, and which month is missing.

By default only the **latest version** of each run is listed and reversed runs are hidden (AC-9: reports use the latest version); the filter "Versões" shows the history.

## Layout

```
Folhas                                    [ Importar ] [ + Nova folha ]
A folha que o contador calculou, registrada mês a mês. O sistema não recalcula.

(!) Falta a folha mensal de 10/2026.                          [ Registrar ]   <- 6.16 strip (see below)

[ Competência: Últimos 12 meses v ] [ Tipo: Todos v ] [ Totais: Todos v ] [ (sliders) Mais filtros ]
+----------------------------------------------------------------------------------------------+
| Competência  Tipo        Funcion.  Proventos      Descontos     Líquido        Situação  PDF |
| 09/2026      [Mensal]    5         R$ 14.902,10   R$ 1.890,02   R$ 13.012,08   [Confere]  PDF |
|              Manual · v1                                                                      |
| 08/2026      [Mensal]    5         R$ 14.902,10   R$ 1.890,02   R$ 13.012,08   [Não confere]  — |
|              Importada · v2 (atual)                                                           |
+----------------------------------------------------------------------------------------------+
1–12 de 12
```

Phone (360 px): "Competência" inline, "Filtros (n)" sheet; each run is a list item: competência as the link and the badges at the end; second line "Mensal · Importada · v2"; third "Líquido R$ 13.012,08"; fourth the totals badge and, when present, "PDF do contador". "Importar" and "Nova folha" go under the title, full width, 44 px.

## Components

`PageHeader`, `FilterBar` (6.26) with `MonthRangeFilter`, `DataTable` with `mobileRow` and the pager, `Badge` (overview 5), `PayrollMoney`, `Alert` (the strip), `DropdownMenu`, `ConfirmDialog` (reverse, in `run.md`), `Empty`, `Skeleton`, `RequirePermission`.

## Filters

Default: the last 12 months, every type, every totals state, latest versions only, newest first, 20 per page.

| Control | Visible | Options | URL | API |
|---|---|---|---|---|
| Competência | main (phone inline) | the presets of `MonthRangeFilter` (Este mês, Mês passado, Últimos 3 meses, Últimos 6 meses, Últimos 12 meses (default), Este ano, Todo o período, Personalizado) | `periodo`, `mes_de`, `mes_ate` | `from_competence`, `to_competence` |
| Tipo | main | Todos os tipos; Mensal; Férias; 13º (1ª parcela); 13º (2ª parcela); Rescisão; Adiantamento | `tipo` | `run_type` |
| Totais | main | Todos; Confere; Não confere; Sem totais do contador | `totais` | `totals_status` (derived by the API) |
| Origem | more | Todas; Manual; Importada | `origem` | `source` |
| Versões | more | Só a mais recente (default); Todas as versões; Só estornadas | `versoes` | `versions` (`latest`, `all`, `reversed`) |

5 filters: 3 main + "Mais filtros" with 2 (6.26). The two hidden ones become chips when active. "Limpar filtros" goes back to the defaults above. A change goes to page 1. Pages opened from other screens use `?competencia=yyyy-mm` (shows that month only).

## Columns

| Column | Content | Alignment | API |
|---|---|---|---|
| Competência | `MM/yyyy` as the link to `/folha/{id}`; under it "{Origem} · v{n}" and, for a superseded version in the "Todas as versões" view, the badge Substituída; for a reversed one, Estornada | left, `tabular-nums` | `competence`, `source`, `version_number`, `status` |
| Tipo | `RunTypeBadge` | left | `run_type` |
| Funcionários | count | right | `employee_count` |
| Proventos | `PayrollMoney` | right | `total_earnings` (derived) |
| Descontos | `PayrollMoney` | right | `total_deductions` (derived) |
| Líquido | `PayrollMoney` | right | `total_net` (derived) |
| Situação | `TotalsBadge`: Confere / Não confere (with "Dif. R$ 12,00" under it in `text-muted-foreground`) / Sem totais do contador | left | `totals_status`, `net_difference` |
| PDF | an icon-and-text link "PDF" (`FileText`) opening the viewer of 6.18 when the PDF is attached; "—" otherwise (with the accessible text "Sem PDF do contador") | left | `has_accountant_pdf` |
| (Ações) | menu "Ações da folha de {mm/aaaa}" | right | — |

Totals are derived by the API from the lines; the list only shows them. A hidden value (no `payroll:read`) never reaches this screen.

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Ver folha | always | `/folha/{id}` |
| Corrigir (nova versão) | `payroll:create`, latest version, not reversed | `/folha/nova?corrigir={id}` |
| Ver conciliação (not drawn until its page exists) | `payroll:read`, run type Mensal | `/folha/conciliacao?competencia=yyyy-mm` |
| Ver encargos | `payroll:read` | `/folha/encargos?competencia=yyyy-mm` |
| Estornar folha | `payroll:create`, latest version, not reversed; separated, `text-destructive` | the estorno confirmation of `run.md` |

## The attention strip (6.16)

An `Alert` (`warning`, `role="status"`) between the header and the filters, title "Folhas que precisam de você", one line each, only when its count is above 0 and the list is not already filtered to it; counts of the whole company, not of the filters:

- "Falta a folha mensal de {mm/aaaa}." with the button "Registrar" (to `/folha/nova?competencia=`), for the **previous** month when no monthly run is recorded after the 10th day of the current month (the rule and the day are the Architect's; Q-PF9 default: the API sends `missing_competences`). Not drawn without `payroll:create`.
- "{n} folhas com totais que não conferem." with "Ver" (sets `totais=nao-confere`).
- "{n} folhas sem o PDF do contador." with "Ver".

A failed count draws no strip; the list works.

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova folha (`payroll:create`) | `/folha/nova` | none |
| Importar (`payroll:create`) | `/folha/importar` | none |
| Open, filter, page | URL then query | `GET /payroll/runs?from_competence=&to_competence=&run_type=&totals_status=&source=&versions=&page=&per_page=` → `{ data: [PayrollRunSummary], meta: { page, per_page, total, missing_competences, counts: { mismatch, no_pdf } } }` |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and filter bar, 8 skeleton rows (5 items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, default | `Empty` icon `FileSpreadsheet`, title "Nenhuma folha registrada", text "Registre aqui a folha que o contador calculou, mês a mês, à mão ou importando uma planilha. O sistema guarda os números do contador; não recalcula.", buttons "Nova folha" and "Importar" (`payroll:create`) |
| Empty, filtered | `Empty` icon `SearchX`, "Nada encontrado", "Nenhuma folha corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros." + "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Read-only | no "Nova folha", "Importar", "Corrigir", "Estornar" |

## Responsive and accessibility

Between 768 and 1023 px "Funcionários" goes under the competência; the table scrolls inside its container only if it still does not fit (6.1). Table `caption` "Lista de folhas de pagamento"; the totals state is a word with an icon and the difference is written; the polite result count after a filter ("12 folhas"). The strip is the first thing after the header, announced once.

## Acceptance criteria covered

AC-6 (type, source, PDF indicator), AC-8 (the totals state in the list), AC-9 (latest by default, history in the filter), AC-22 (only with Folha), AC-35 (who can record).

## Open points

- Q-PF9 (Architect): where the "missing month" is decided (the API) and from which day.
