# Relatórios da folha (custo do empregador)

**Routes:** `/folha/relatorios` (Resumo mensal) · `/folha/relatorios/custo-por-funcionario` · `/folha/relatorios/centros-de-custo` · `/folha/relatorios/comparativo` · **Layout:** App · **Users:** the owner and the manager (the cost of the people), the financial clerk · **Permission:** reports 1, 2 and 4: owner or `payroll:read`. Report 3 (cost per cost center): owner, or `payroll:read`, or `payroll_summary:read` (aggregates only, see 3) · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

Feature: `payroll.md` AC-17, AC-19, AC-20, AC-21, AC-22, AC-28, AC-30, AC-37. Frame: `overview.md`. Model: `finance/category-report.md`, `finance/employee-payments-summary.md`. Patterns: 6.1 (a report scrolls inside its container), 6.2 (`MonthRangeFilter`), 6.26, 6.6, 7.1, 7.3, 8, 9. A `SectionNav` named "Relatórios da folha" lists the four reports ("Resumo mensal", "Custo por funcionário", "Custo por centro de custo", "Fazenda × Cerealista"); a member without `payroll:read` sees only the third one, so the `SectionNav` is not drawn for him.

## 0. The cost, in one place (AC-17, AC-28)

**Custo do empregador do mês** (per employee, per cost center, per company) = **proventos** + **encargos reais** + **provisões**:

- Proventos: from the latest version of the month's runs; descontos and informativa lines excluded. Employee INSS and IRRF are **not** employer cost (they are withheld from the pay).
- Encargos reais: the **guide's value where a guide exists, else the estimate** (the guide prevails, AC-14/AC-28), **pro-rated by each employee's base** (the FGTS base, AC-17). The header of a report says how much of the charges is guide and how much is estimate: "Encargos: R$ 1.620,97 (guias R$ 1.211,94 · estimados R$ 409,03)".
- Provisões: the month's accrual (`provisions.md`), with the profile's charges.

Everything is derived at read time (principle); a report never stores a total. A figure that uses an unconfirmed profile carries the badge "Confirme com o contador" in the report header; a figure that uses a split not yet confirmed carries "inclui rateio pendente de revisão".

## 1. Chart rules (the design system has only the `--chart-*` tokens)

The system has no chart guidance beyond `tokens-color.md` (`chart-1..5`, marks at 3:1, "never as the only way to tell series apart", Recharts through shadcn charts). These rules are proposed for a new 6.27 and used here:

- **A table first, a chart second.** Every chart summarizes a table on the same page; the table is the accessible version and is never behind a toggle. The chart sits above the table, under the filters.
- **Few series, fixed meaning.** At most 4 series. A meaning keeps its token across the folder: Proventos `chart-1`, Encargos `chart-3`, Provisões `chart-2`; in the comparison, **Fazenda `chart-1`** and **Cerealista `chart-4`**.
- **Color is never alone.** Series also differ by a **pattern** (solid, diagonal hatch, dots) in bars and by a **marker** shape in lines; each series is labelled **directly** (end of the line, or on the bar group) and a text legend with the pattern swatch is always shown. Marks 3:1 against the surface in light and dark.
- **Bars from zero.** Money bars start at R$ 0,00; no dual axis; ticks written in full ("R$ 12.000,00"; the system has no abbreviations, 7.3); gridlines are light dividers.
- **Stacks only for parts of a whole** (proventos + encargos + provisões = custo). To compare two companies: grouped bars, not stacked.
- **Words for the headline.** Each chart has an `h2` and a one-sentence takeaway generated from the data ("Custo total de 10/2026: R$ 17.200,00, 8,4% a mais que em 09/2026."), which is also the `aria-label` of the chart (`role="img"`).
- **Tooltips on hover and on keyboard focus** (arrow keys move over the marks), with the month and values with "R$"; never the only place for a value.
- **Motion:** none under `prefers-reduced-motion`; otherwise a short draw-in on first load only.
- **Partial data:** a month without data is a gap and "sem folha" in the table; a chart with fewer than 2 points is replaced by its table.
- **Phones:** the chart keeps 6 months and scrolls horizontally inside its container; the table becomes blocks.

## 2. Reports 1 and 2

### 2.1 Resumo mensal (`/folha/relatorios`) (AC-20)

```
Relatórios da folha:  [Resumo mensal]  Custo por funcionário  Custo por centro de custo  Fazenda × Cerealista
[ Meses: Últimos 12 meses v ]                                       (the only filter; natural width)
Custo total do empregador de 10/2026: R$ 18.443,98, 8,4% a mais que em 09/2026.     <- takeaway
(stacked columns: Proventos / Encargos / Provisões per month)
Mês      Proventos     Descontos    Líquido       Encargos est.  Encargos reais  Provisões    Custo total   Encargos % folha
10/2026  R$ 15.149,70  R$ 1.952,49  R$ 13.197,21  R$ 1.620,97    R$ 1.654,06     R$ 1.640,22  R$ 18.443,98  10,9%   [Confirme com o contador]
09/2026  ...
Total do período
```

Columns follow AC-20: proventos, descontos, líquido, encargos estimados, encargos reais (guias; "—" when none), provisões, custo total do empregador, encargos como % da folha (encargos usados ÷ proventos, 1 decimal, 7.3). The filter is `MonthRangeFilter` (default last 12 months), a lone filter at its natural width (6.26). A month row links to `/folha/{id}` when it has one run. Months with no run show "sem folha". A footer row sums the period (the % is the period's). Phone: a block per month with the same fields as a `dl`.

URL `periodo`, `mes_de`, `mes_ate`; API `GET /payroll/reports/monthly?from_competence=&to_competence=` → `{ rows: [{ competence, earnings, deductions, net, estimated_charges, actual_charges, charges_used, provisions, total_cost, charges_pct, uses_unconfirmed_profile, has_pending_allocation }] }`.

### 2.2 Custo por funcionário ao longo do tempo (`/folha/relatorios/custo-por-funcionario`) (AC-21)

Filters: **Funcionário** (`PartnerCombobox` employee, "Todos os funcionários" default), **Meses** (default last 12). Two states:

- **One employee chosen** (also reached by "Ver custo do funcionário" from other screens, `?funcionario={id}`): the stacked columns of the monthly cost (proventos, encargos, provisões) and the table: Mês, Proventos, Encargos, Provisões, Custo total, Variação (vs the previous month, "+R$ 120,00" / "−R$ 40,00"; the accessible name says "a mais"/"a menos"), with footers "Média mensal" and "Total". A terminated employee shows months up to the last.
- **Todos:** no chart; a matrix table, rows employees, columns the months (custo total, `tabular-nums`), first column sticky, a "Total" and a "Média" column; it scrolls inside its container (6.1). A cell links to the one-employee state at that month. Phone: a block per employee with the last 6 months and a link "Ver todos os meses".

API `GET /payroll/reports/employee-cost?employee_id=&from_competence=&to_competence=` → `{ rows: [{ employee_id, employee_name, months: [{ competence, earnings, charges, provisions, total }] }] }`. Individual values: needs `payroll:read`; the endpoint answers 403 otherwise (AC-30).

## 3. Custo por centro de custo (`/folha/relatorios/centros-de-custo`) (AC-19, AC-21, AC-22)

**Built (FOL F14), smaller than the design below:** "Custo por setor", one month at a time (`competencia`, default the last month), a table with Setor, Tipo and Custo and the total, no chart and no split into proventos, encargos and provisões. Permission: `payroll_summary:read` or `payroll:read`. API `GET /payroll/reports/cost-centers?competence=`.

**Small groups (replaces Q-PF2's recommendation):** a sector with one person shows "Uma pessoa só" instead of the value to who lacks `payroll:read`, an `Alert` says how many are hidden and that they are out of the total, and the footer reads "Total dos setores mostrados". The screen doesn't promise that the value can't be found: the charges and other months give it by subtraction. With `payroll:read` every value shows, with "É o custo de uma pessoa só." under the sector.

Filters: **Meses** (default the last 3 months) and **Tipo** (Todos, Talhão, Máquina, Silo, Administrativo): two filters, no "Mais filtros". Table grouped by kind (rows "Talhões", "Máquinas", "Silos", "Administrativo", each with a subtotal and its centers):

| Column | Content |
|---|---|
| Centro de custo | the name (link to the cost screen of that talhão/machine/silo when the member can open it) |
| Proventos · Encargos · Provisões | the allocated share of each, by the splits of `allocation.md` |
| Custo da folha | total |
| % do total | of the period's total, 1 decimal |

Chart above the table: bars of "Custo da folha" per kind (4 bars). Takeaway: "Talhões concentram 62% do custo da folha em 10/2026."

**What each member sees (AC-22):** the table is **aggregated per cost center in every case**: no employee name, no per-person figure. With `payroll:read` each row can be expanded ("Ver funcionários") into the share of each employee in that center; without it the control is not drawn and the API never sends it. The report is open to `payroll_summary:read` even without Folha. The warning "Inclui rateio pendente de revisão de {n} funcionários." (`Alert` `warning`, no names, AC-37) appears for **everyone** when it applies; the badge "Confirme com o contador" too.

**Small groups (Q-PF2).** A center with a single allocated employee makes the aggregate equal to that person's cost. By the user's rule (aggregated totals per cost center for everyone) the figure is shown; the owner is asked whether a center with fewer than 2 employees must be hidden or merged for members without Folha. Recommended: show it, as decided.

The existing cost screens get a line "Mão de obra (folha)" (overview 8; AC-19): the cost of a talhão, a machine, and a silo includes the allocated cost, as an **aggregate** visible to whoever opens that screen, with the link "Ver na folha" only for members with `payroll:read` or `payroll_summary:read`.

API `GET /payroll/reports/cost-centers?from_competence=&to_competence=&kind=` → `{ groups: [{ kind, totals, centers: [{ id, name, earnings, charges, provisions, total, pct, employees?: [..] }] }], meta: { pending_allocation_count, uses_unconfirmed_profile } }` (`employees` only with `payroll:read`).

## 4. Fazenda × Cerealista (`/folha/relatorios/comparativo`) (AC-21)

Side by side for the same months, to see the weight and the charge structure of the two employers. It reads **two companies**, independent of the active company, so it has its own two pickers.

```
Fazenda × Cerealista
[ Meses: Últimos 12 meses v ]  [ Fazenda: Fazenda Palmeirinhas v ]  [ Cerealista: SCVC Cerealista v ]
(grouped columns per month: Fazenda chart-1 solid · Cerealista chart-4 hatched)
Custo total do empregador em 10/2026: Fazenda R$ 18.443,98 · Cerealista R$ 31.340,00.

                        Fazenda Palmeirinhas        SCVC Cerealista
Funcionários            5                           9
Proventos               R$ 15.149,70                R$ 22.100,00
Encargos (usados)       R$ 1.620,97  10,7%          R$ 6.250,00  28,3%
  FGTS                  R$ 1.211,94                 R$ 1.768,00
  INSS patronal         R$ 0,00                     R$ 4.420,00
  RAT × FAP             R$ 0,00                     R$ 0,00
  Terceiros             R$ 409,03                   R$ 1.281,80
Provisões               R$ 1.640,22                 R$ 2.990,00
Custo total             R$ 18.443,98                R$ 31.340,00
Custo por funcionário   R$ 3.688,80                 R$ 3.482,22
```

(The numbers are illustrations.)

- **Pickers:** "Fazenda" lists the companies of kind Farm the member belongs to, "Cerealista" those of kind GrainMerchant; each defaults to the first. Both required. If the member has Folha in only one of them, the other column shows "Sem permissão para ver a folha desta companhia." and the chart draws only the visible series with a note. A member with only one company of those kinds sees one column and the line "Você participa de uma só companhia."
- **Period:** one `MonthRangeFilter` for both; the table shows the **last month of the period** by default with a "Mês" `Select` to choose another month inside it; the chart shows the whole period.
- **Comparing structure:** the % beside the encargos is the share of proventos; the breakdown rows make the rule differences visible (the farm pays no INSS patronal or RAT, the cerealista does). A cell that uses an estimate (no guide yet) has the word "estimado"; an unconfirmed profile carries its badge in that company's column header.
- **Not summed:** no "Total do grupo" in v1 (separate employers); Q-PF15 asks the PO if a consolidated line is wanted.
- API `GET /payroll/reports/compare?farm_company_id=&merchant_company_id=&from_competence=&to_competence=` (cross-company read; each side checked against the member's `payroll:read` in that company; a side without it returns `forbidden: true` and no figures).

## States and texts (all reports)

| State | What the user sees |
|---|---|
| Loading | the real header and filters; a skeleton block with the chart's height and 6 rows |
| Empty | `Empty` icon `ChartColumn`, "Nenhuma folha neste período", "Registre as folhas para ver o custo do empregador.", button "Mudar o período" and, with `payroll:create`, "Registrar folha" |
| Partial months | the rows "sem folha" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState`; report 3 for a member with neither permission is also `ForbiddenState` |
| One side without permission (comparison) | as in 4 |

## Responsive and accessibility

- Charts: `role="img"` with the takeaway as label; the data table on the page; patterns plus labels plus legend; arrow keys read the marks one by one; nothing only on hover.
- Tables: `caption`, `scope`, money with "R$", sign and word for the variation; the sticky first column of the matrix keeps its header for screen readers.
- Reflow at 320 px: the chart container scrolls, the page does not; filters follow 6.26a (one line at 1280 px, phone sheet).
- The polite result announcement after a filter says counts and periods, never salaries.

## Acceptance criteria covered

AC-17 (the cost formula), AC-19 (allocation feeds the cost reports), AC-20 (monthly summary with all the listed figures), AC-21 (cost per employee over time, per cost center, Fazenda × Cerealista), AC-22/AC-30 (aggregates for everyone, individual values only with Folha), AC-28 (guide prevails), AC-37 (the pending-allocation warning in the reports).

## Open points

- Q-PF15 (PO): a consolidated group line in the comparison.
- Q-PF5 (Architect/PO): which existing cost screens receive "Mão de obra (folha)".
