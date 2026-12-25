# Relatório de gastos

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/financeiro/lancamentos`. The data, the API read and the assistants' operation stay. Kept as history.

**Route:** `/financeiro/relatorio-de-gastos` · **Layout:** App · **Users:** the owner, or the member the owner chooses, who presents to the company's sócios in a meeting (the sócios are the audience, not necessarily users) · **Permission to open:** owner or `finance_report:read` (Q-7); the "Pessoal" line needs `payroll_summary:read` or `payroll:read` (Q-3); the suppliers need `title:read` (Q-7) · **Company kinds:** farm and grain merchant, one report per company (Q-8)

Rules: `docs/product/features/partner-expense-report.md` on `build/po-partner-expense-report` @ 00655aeb, slice 1 (AC-1 to AC-19), backlog #76. Finance rules: `backend/crates/finance/docs/categories-and-report.md`, `titles-and-settlements.md`; personnel: ADR 0017 (`build/arch-payroll`). The print layout (slice 2) is `expense-report-print.md`. Patterns: `design-system.md` 2.2 (display figure), 6.2, 6.6, 6.7, 7.1, 7.3, 7.4, 7.5, 8, 9, 10. The model is `category-report.md` ("Resumo por categoria"): the same table style, the same numbers, a summary and a comparison on top.

**Status of this design.** The user's answers to Q-1 to Q-9 are pending. This design follows the PO's recommendation **(a)** of each one. Every part that depends on an answer is marked **[Q-n]**, and "If the answer changes" (at the end) says what changes for each other option. **The API is ADR 0020** (`docs/adr/0020-expense-report.md`, `build/arch-partner-expense-report` @ e62c1ea8): every call and field name here follows it, and the ADR wins.

## Purpose

Answer, on one page, the sócios' question: **how much did this company spend in the period, on what, and is it more or less than before?**

- The top is a **summary** that can be shown on a screen in a meeting: the total, the comparison with two earlier periods, the five biggest lines and a bar chart.
- Below it, the **detail**: every category, the lines kept out of the total, and the biggest suppliers.
- It is a reading page. Nothing is changed here; each line leads to the contas or lançamentos behind it.

**What it is not:** a result, a DRE or the group's total. Income does not appear (out of scope), and the other company never appears (AC-2, [Q-8]).

## Menu entry

Group **Financeiro**, label **"Relatório de gastos"**, route `/financeiro/relatorio-de-gastos`, icon `Presentation`, visible with `finance_report:read` (the owner always) [Q-7], both kinds. Its place is right after "Resumo por categoria" (`system/navigation.md`).

## Layout

Desktop (≥ 1024 px), a grain merchant, October 2026, a member who sees everything:

```
+--------------------------------------------------------------------------------------+
| Relatório de gastos                              [ Imprimir ou salvar PDF ]          |
| Quanto a Cerealista Boa Safra gastou, em quê, e a comparação com antes.              |
|                                                                                      |
| [ Mês v ] [ < ] [ outubro de 2026 v ] [ > ]                                          |
|                                                                                      |
| Gastos pagos em outubro de 2026                                                      |
| R$ 184.320,50                                                                        |
| ↑ R$ 12.410,00 a mais que setembro de 2026 (+7,2%)                                   |
| ↓ R$ 3.050,00 a menos que outubro de 2025 (−1,6%)                                    |
|                                                                                      |
| Onde mais se gastou                                                                  |
| Pessoal            R$ 62.400,00  33,9%  ██████████████████████                       |
| Energia            R$ 41.880,00  22,7%  ███████████████                              |
| Frete              R$ 28.300,00  15,4%  ██████████                                   |
| Manutenção         R$ 18.910,00  10,3%  ███████                                      |
| Combustível        R$ 12.700,00   6,9%  █████                                        |
| Outras categorias  R$ 20.130,50  10,9%  ███████                                      |
|                                                                                      |
| Fora dos gastos (não entram no total)                                                |
|   Compras de grão                  R$ 2.410.300,00   ↑ 18,0% que setembro de 2026    |
|   Impostos retidos repassados         R$ 31.150,00   ↑ 11,2% que setembro de 2026    |
| A compra de grão é a mercadoria que a empresa revende. Os impostos retidos são       |
| dos produtores, só repassados ao governo.                                            |
|--------------------------------------------------------------------------------------|
| Gastos por categoria                                                                 |
| +----------------------------------------------------------------------------------+ |
| | Categoria    Pago no     % do   Comparado com        Comparado com     Venceu no   | |
| |              período    total  setembro de 2026     outubro de 2025   período      | |
| | Pessoal      62.400,00  33,9%  +2.100,00 (+3,5%)    +4.000,00 (+6,8%) 62.400,00    | |
| | Energia      41.880,00  22,7%  +9.880,00 (+30,9%)   −1.200,00 (−2,8%) 44.000,00    | |
| | ...                                                                              | |
| |----------------------------------------------------------------------------------| |
| | Total        184.320,50 100%   +12.410,00 (+7,2%)   −3.050,00 (−1,6%) 190.200,00   | |
| +----------------------------------------------------------------------------------+ |
| Pago: o que saiu no período, com juros, multa e desconto, mais os lançamentos        |
| manuais. Venceu: as parcelas com data no período, pagas ou não.                      |
|                                                                                      |
| Maiores fornecedores                                                                 |
| +----------------------------------------------------------------------------------+ |
| | Fornecedor             Pago no período   % do total   Comparado com setembro      | |
| | Copel                      R$ 41.880,00      22,7%    +R$ 9.880,00 (+30,9%)      | |
| | ... (até 10)                                                                    | |
| | Sem favorecido              R$ 3.200,00       1,7%    —                           | |
| | Outros (23 fornecedores)   R$ 30.410,50      16,5%    −R$ 1.020,00 (−3,2%)       | |
| +----------------------------------------------------------------------------------+ |
+--------------------------------------------------------------------------------------+
```

`max-w-5xl` (wider than `category-report.md` for the comparison columns). The **summary** (from the period line to "Fora dos gastos") is the block that also makes page 1 of the print (`expense-report-print.md`). The **detail** follows it, after a `Separator`.

## Components

`PageHeader`, `ReportPeriodPicker` (new, local to `features/finance`, see "The period"), `Select`, `MonthInput` (7.5), `DateInput` (7.5), `Button`, `Popover` / `Sheet`, `Money`, `Table` (not `DataTable`: no paging, a total row), `Alert`, `Empty`, `Skeleton`, `Separator`, `RequirePermission`, `ForbiddenState`. Local to `features/finance`: `ExpenseSummary`, `ChangeLine`, `CategoryBars`, `OutsideExpenses`, `ExpenseCategoryTable`, `TopSuppliersTable`, `ForgivenSummary` and `ForgivenTable` (#140; they reuse `ChangeLine` and the table's cell for the two comparisons). **No chart library is used** (see "The chart").

## The period (AC-13, AC-14) [Q-5]

A new control, `ReportPeriodPicker`, because the shared `PeriodFilter` (6.2) has no quarter or year and the report's question is per calendar unit:

| Part | Control | Options | URL |
|---|---|---|---|
| Kind | `Select`, its closed text the kind ("Mês"); accessible name "Tipo de período" | Mês (default), Trimestre, Ano, Datas | `periodo` = `mes`, `trimestre`, `ano`, `datas` |
| The unit | Mês: `MonthInput` (7.5). Trimestre: a `Select` "1º trimestre de 2026" … (the last 12 quarters, newest first). Ano: a `Select` of years (from the company's first record to this year). Datas: two `DateInput`s "De" and "Até" with "Aplicar" | — | `mes=2026-10`, `trimestre=2026-3`, `ano=2026`, or `de` and `ate` (`yyyy-MM-dd`) |
| Step | two `outline` icon buttons, `ChevronLeft` "Período anterior" and `ChevronRight` "Próximo período", for Mês, Trimestre and Ano (not Datas) | moves one unit; "Próximo período" is disabled on the current unit, with the reason in its name: "Próximo período (indisponível: o período atual é o último)" | updates the same parameters |

- **Default** (no parameter): **the last closed month**: in November 2026, October 2026 (Brasília time). The parameters are written into the URL on the first load (`replace`), so a copied link reopens the same report (AC-13).
- **Dates:** inclusive; "A data final não pode ser antes da inicial." The range is limited to 366 days, both ends counted (ADR 0020): "Escolha um período de até um ano.", under "Até" before sending, and the API's 422 `invalid` on `to` shows there too.
- **A period that has not ended** (the current month, quarter or year; dates reaching today) [Q-9]: an `Alert` `info` under the picker, "Este período ainda não terminou: os valores vão mudar até {último dia}." The comparisons use **the same days** (AC-14, Q-9 (a)): see "Comparado até o mesmo dia" below.
- **Changing** any part goes to the URL, then the query. The old numbers stay at `opacity-60` with `aria-busy` while the new ones load.
- **Phone:** the kind and the unit stack at full width; the two step buttons sit beside the unit at 44 px.

**The comparison periods** (AC-14) are named in words everywhere, never as "anterior" alone:

| Period | Previous (same length, ending the day before) | A year before |
|---|---|---|
| outubro de 2026 | setembro de 2026 | outubro de 2025 |
| 3º trimestre de 2026 | 2º trimestre de 2026 | 3º trimestre de 2025 |
| 2026 | 2025 | (not shown: it is the same as "previous") |
| 10/10/2026 a 24/10/2026 | 25/09/2026 a 09/10/2026 | 10/10/2025 a 24/10/2025 |

For a year, the two comparisons are the same period, so only one is drawn. 29 February with no match uses 28 February (AC-14); the screen shows the dates the API sends.

**Comparado até o mesmo dia** (AC-14) [Q-9]. When the period includes today, each comparison period is cut to the same number of days, and the screen says so:

| Period (today 07/11/2026) | Previous, cut | A year before, cut |
|---|---|---|
| novembro de 2026 | 01/10/2026 a 07/10/2026 | 01/11/2025 a 07/11/2025 |
| 4º trimestre de 2026 | 01/07/2026 a 07/08/2026 (same number of days, 38) | 01/10/2025 a 07/11/2025 |
| 2026 | 01/01/2025 a 07/11/2025 | (the same; one comparison) |
| 01/11/2026 a 30/11/2026 (Datas) | 02/10/2026 a 08/10/2026 (the cut previous of the same length) | 01/11/2025 a 07/11/2025 |

- **The sentence:** "Comparado até o mesmo dia: {data}." where {data} is the last day counted in the period (today, `dd/MM/yyyy`). It is one line in `text-muted-foreground` with the `CalendarClock` icon (`aria-hidden`), **right under the two `ChangeLine`s** of the summary, and repeated under the heading of "Gastos por categoria" so the detail read alone is not misleading.
- **The comparison names** become the cut dates, so the words never claim a whole month: "↑ R$ 2.410,00 a mais que 01/10/2026 a 07/10/2026 (+7,2%)"; the table headers read "Comparado com 01/10 a 07/10/2026" and "Comparado com 01/11 a 07/11/2025".
- **The current period itself** is still named as chosen ("Gastos pagos em novembro de 2026"), with the `info` alert above saying it has not ended.
- The cut dates are the API's (`previous.from`, `previous.to`, `year_before.from`, `year_before.to` and `compared_until`, ADR 0020 Decision 4); the screen never computes them. The sentence shows only when `compared_until` is not `null`.
- A period that has ended shows no sentence and compares with whole periods.

## The summary (AC-3, AC-7, AC-9)

### The total

- **Label** (above the figure): "Gastos pagos em {período}" [Q-1]. Without the "Pessoal" line (AC-9): "Gastos pagos em {período}, **sem pessoal**".
- **The figure:** the display figure (2.2), `Money`, one per page.
- **Two `ChangeLine`s**, one per comparison:
  - "{↑ or ↓} R$ {diferença} a mais que {período}" or "a menos que", then the percent in parentheses, one decimal ("+7,2%", "−1,6%", with U+2212).
  - **Same value:** "= Igual a {período} (R$ {valor})".
  - **Comparison total zero** (AC-3): "R$ {valor} a mais que {período}, que não teve gastos" with the percent "—", never "∞" or blank.
  - **Colour:** neutral (`text-muted-foreground` for the line, `foreground` for the amounts). Spending more is not "bad" on its own, so there is no red or green; the arrow and the words carry the direction.
- **AC-9, no personnel permission:** under the figure, a line in `text-muted-foreground` with `Lock`: "Pessoal: sem permissão para ver. O total não inclui o pessoal." [Q-3]
- **Offsets (AC-4, ADR 0020 Decision 3):** barter offsets count as paid. When `total.offset_paid` is above zero, a line in `text-muted-foreground` under the comparisons: "Inclui R$ {valor} pagos em grão ou insumo (permuta)." Not drawn at zero.

### Onde mais se gastou (the top 5 and the chart)

`CategoryBars`: the five biggest lines of the total (the categories plus "Pessoal" [Q-3], which competes as one line), then **"Outras categorias"** with the rest (not drawn when there are five lines or fewer).

- **Each row:** the name, `Money`, the share ("33,9%", one decimal) and a bar whose length is the share of the **biggest** row (so the biggest is full width).
- **Order:** by amount, descending; "Outras categorias" always last.
- **The share** is of the total shown (with or without personnel, as above). The shares written may not add to exactly 100,0% because of rounding; nothing is adjusted to force it.

### The chart

The bars of `CategoryBars` **are the chart** (AC-3): plain HTML and CSS, not Recharts.

- **Why:** the product has no chart yet; a bar list with written values is exact, readable at 320 px, prints in black and white (AC-22) and needs no library or a second "accessible table".
- **Look:** a track in `muted`, the bar in `chart-1` (field green), 8 px high, `rounded-sm`; in print the bar is solid black on a `border` track (`expense-report-print.md`).
- **Every bar has its values written beside it.** Colour is never the only signal (2.1, 10).
- The bars are `aria-hidden`; the list is a `ul` whose items read "Pessoal: R$ 62.400,00, 33,9% do total."

### Fora dos gastos (AC-7) [Q-2]

`OutsideExpenses`, under the bars, with the heading `h3` "Fora dos gastos (não entram no total)":

| Row | Content | API field |
|---|---|---|
| Compras de grão | `Money` of the paid amount, then a `ChangeLine` in short form against the previous period ("↑ 18,0% que setembro de 2026") | `outside.grain_purchase` (`paid`, `previous_paid`) |
| Impostos retidos repassados | the same | `outside.withheld_taxes` |

- **The sentence under it** (fixed): "A compra de grão é a mercadoria que a empresa revende. Os impostos retidos são dos produtores, só repassados ao governo." A farm with only withheld taxes shows only the second sentence.
- **A row is drawn only when its field is not `null`** (the API sends `null` when it is zero in all three periods). With both `null`, the whole block is absent (a farm, AC-7). The rows go by the category's system key, so a renamed system category stays here (ADR 0020 Decision 6).
- These rows are never in the total, the shares or the bars.

### Perdoado pelo credor, the summary line (#140, ADR 0042 amendment A14) (proposed)

Right **after** "Fora dos gastos" and its sentence, inside the summary, an `h3` **"Perdoado pelo credor"** with the `CircleSlash` icon (`aria-hidden`). It is a **separate block**: the debts the creditor forgave in the period are not paid, so they are not in "Pago", not in the total, not in the bars and not in the shares. The reader who sees the total must also see, right below, that forgiven debts exist and are apart.

```
Perdoado pelo credor
Contas a pagar que o credor perdoou. Não entram em Pago nem no total.
R$ 3.200,00 no período
↑ R$ 1.200,00 a mais que setembro de 2026 (+60,0%)
↑ R$ 3.200,00 a mais que outubro de 2025, que não teve perdão (—)
Por categoria, na tabela abaixo.
```

- **Help line (approved by the user, 2026-12-16):** "Contas a pagar que o credor perdoou. Não entram em Pago nem no total." It is the first thing under the heading, `text-muted-foreground`, never shortened.
- **The figure:** `forgiven.total.forgiven`, `Money`, normal weight (not the display figure: there is one per page), followed by "no período". The words "R$ 0,00 no período" when it is zero but a comparison is not.
- **Two `ChangeLine`s**, the same component and the same words as the total's (a zero base reads "…, que não teve perdão" with the percent "—", the equal case "= Igual a {período} (R$ {valor})"), from `forgiven.total.previous_forgiven` and `year_before_forgiven`, naming the same periods (the cut dates when the period has not ended; the sentence "Comparado até o mesmo dia" above already covers it, it is not repeated here). For a year, one `ChangeLine`, as for the total.
- **Without the personnel permission** the total is the API's (`personnel` is `null`, so it is not inside it); the line adds nothing about Pessoal (the page's `Lock` line under the total already says it). The table's total row says "sem pessoal" (below).
- **Block `null`:** nothing is drawn, no heading, no "Nenhum perdão": same rule as "Fora dos gastos". A company that never used "Perdoado pelo credor" sees the report exactly as before.
- Colour: neutral, as every `ChangeLine`; the figure is `foreground`.

## The detail

### Gastos por categoria (AC-5, AC-6, AC-8, AC-15)

`ExpenseCategoryTable`, `h2` "Gastos por categoria".

| Column | Content | Alignment | API field |
|---|---|---|---|
| Categoria | the name; a removed category still by its name, with "(removida)" in `text-muted-foreground` (AC-6); the row **"Pessoal"** carries the helper line "Pagamentos a funcionários e folha, sem nomes." [Q-3] | left | `category_id`, `category_name`, `removed`; the personnel row is `personnel` |
| Pago no período | `Money` [Q-1] | right, `tabular-nums` | `paid` |
| % do total | one decimal | right | computed by the screen: `paid / total.paid` (the API sends amounts only) |
| Comparado com {anterior} | first line the difference in R$ with its sign, second line the percent and "antes R$ {valor}" in `text-muted-foreground`; "—" for the percent when the earlier value is zero | right | `previous_paid` |
| Comparado com {um ano antes} | the same (absent for a year, see "The period") | right | `year_before_paid` |
| Venceu no período | `Money` [Q-1] | right | `due` |
| Total (`tfoot`) | the sums; the total's % is "100%". The paid total equals the summary's figure (AC-15) | right | `total` |

- **Rows:** every expense category with an amount in the period **or** in a comparison period (AC-6); none at zero in all of them. "Pessoal" is one row, whatever categories the payroll titles had (AC-8). Funrural stays in its own category (AC-10). `Compra de grão` and `Impostos retidos` are not rows (AC-7, [Q-2]).
- **Order:** by "Pago no período", descending; ties by name.
- **Without the personnel permission** (AC-9): no "Pessoal" row; the total row reads "Total sem pessoal"; above the table the same `Lock` line as the summary.
- **Each category name** is a link to what is behind it (AC-16), for whoever may read it:
  - **"Pago no período"** → `/financeiro/lancamentos?categoria={id}&sentido=saida&periodo=personalizado&de=&ate=` (`transaction:read`). The extrato finds the payments of the category's contas (ADR 0020 Decision 3). **Barter offsets do not appear there:** when the row's `offset_paid` is above zero, the menu adds, under this item, a non-interactive line in `text-muted-foreground`: "Permutas não aparecem no extrato: R$ {valor}.", so the list's sum and the row's figure can be checked against each other;
  - **"Venceu no período"** → `/financeiro/contas-a-pagar?categoria={id}&periodo=personalizado&de=&ate=` (`title:read`), whose period is the due date (`titles.md`).
  - The name opens a small `DropdownMenu` "Ver o que compõe {categoria}" with these two items, each shown only with its permission; without both, the name is plain text. "Pessoal" links to `/financeiro/pagamentos-a-funcionarios` only with `employee_payment:read`, and never to a category list (ADR 0020 Decision 3).
- **The explanation under the table** (fixed, as `category-report.md`): "Pago: o que saiu no período, com juros, multa e desconto, mais os lançamentos manuais. Venceu: as parcelas com data no período, pagas ou não."

### Perdoado pelo credor, por categoria (#140, A14) (proposed)

`ForgivenTable`, `h2` **"Perdoado pelo credor, por categoria"**, **after "Gastos por categoria" and before "Maiores fornecedores"** (the order of the API's answer: `outside`, then `forgiven`, then `suppliers`). Drawn only when `forgiven` is not `null`. Under the heading, the same help line: "Contas a pagar que o credor perdoou. Não entram em Pago nem no total." (repeated so the detail read alone is not misleading, as the "Comparado até o mesmo dia" sentence is), and, when `compared_until` is not `null`, that sentence again.

```
Perdoado pelo credor, por categoria
Contas a pagar que o credor perdoou. Não entram em Pago nem no total.
+-----------------------------------------------------------------------------------+
| Categoria         Perdoado no     Comparado com          Comparado com            |
|                   período         setembro de 2026       outubro de 2025          |
| Manutenção        R$ 2.000,00     +R$ 800,00 (+66,7%)    +R$ 2.000,00 (—)         |
| Energia           R$ 800,00       −R$ 100,00 (−11,1%)    +R$ 800,00 (—)           |
| Pessoal           R$ 400,00       +R$ 400,00 (—)         +R$ 400,00 (—)           |
|-----------------------------------------------------------------------------------|
| Total perdoado    R$ 3.200,00     +R$ 1.200,00 (+60,0%)  +R$ 3.200,00 (—)         |
+-----------------------------------------------------------------------------------+
Fora do total
| Compras de grão   R$ 500,00       +R$ 500,00 (—)        +R$ 500,00 (—)            |
| Impostos retidos repassados   (not drawn when null)                               |
Compras de grão e impostos retidos perdoados não entram no total acima, como nos gastos.
```

| Column | Content | Alignment | API field |
|---|---|---|---|
| Categoria | the category's name; a removed category by its name with "(removida)" in `text-muted-foreground` (as "Gastos por categoria"); "Pessoal" as one row, **only when `personnel` is not `null`**, with the same helper "Pagamentos a funcionários e folha, sem nomes." | left | `categories[].category_name`, `removed`; `personnel` |
| Perdoado no período | `Money`, "R$ 0,00" when zero (a row can exist for a comparison only) | right, `tabular-nums` | `forgiven` |
| Comparado com {anterior} | R$ difference with its sign, then the percent ("—" on a zero base) and "antes R$ {valor}" in `text-muted-foreground`, exactly as "Gastos por categoria"; difference and percent computed by the screen | right | `previous_forgiven` |
| Comparado com {um ano antes} | the same; absent for a year | right | `year_before_forgiven` |
| Total perdoado (`tfoot`) | the sums as the API sends them ("Total perdoado, sem pessoal" when `personnel` is `null`, as the categories table's "Total sem pessoal") | right | `forgiven.total` |

- **No "% do total" and no "Venceu" column.** A share of what? The block has no total of payments to be a share of, and the API has no `due` for it (a forgiven parcela stays inside the category table's "Venceu", the expense itself does not change). The screen computes no share.
- **Rows:** the API's order, which is by `forgiven` descending, then name; "Pessoal" is the row after the categories (it is not ranked among them, so the order stays the API's and the personnel row is the last before the total); the total row is the `tfoot`.
- **Fora do total (approved by the user 2026-12-16 after the example with values; the withheld-taxes row shows only when not zero)** (heading `h3` "Fora do total", `text-muted-foreground` caption): the rows `outside.grain_purchase` ("Compras de grão") and `outside.withheld_taxes` ("Impostos retidos repassados"), each drawn only when not `null`, with the same three figure columns, in a second `tbody` after the total row so a reader never adds them to it; the sentence under it, "Compras de grão e impostos retidos perdoados não entram no total acima, como nos gastos." (proposed). With both `null`, the sub-block is absent.
- **A removed category** still shows (the API sends it with `removed: true`).
- **No links in the first version.** The "Gastos por categoria" drill-down goes to the extrato by payment date, and a forgiven debt has no payment there; the contas list can filter `nao-cobrado=sim` by category, but its period is the **due date**, not the date of the perdão, so the sum would not match the row. See Questions.
- **"Maiores fornecedores" is unchanged:** no supplier shows a forgiven amount (the block has none).
- **A period that has not ended:** the comparison headers carry the cut dates exactly as "Gastos por categoria".

### Maiores fornecedores (AC-11, AC-12) [Q-4] [Q-7]

`TopSuppliersTable`, `h2` "Maiores fornecedores".

| Column | Content | API field |
|---|---|---|
| Fornecedor | the partner's name (a link to `/parceiros/{id}` with `partner:read`); "Parceiro removido" when `payee_name` is `null` | `suppliers.top[].payee_id`, `payee_name` |
| Pago no período | `Money` | `paid` |
| % do total | one decimal | computed by the screen, of `total.paid` |
| Comparado com {anterior} | as in the category table, one comparison only (the table stays readable) | `previous_paid` |

- **Rows** (ADR 0020 Decision 8): `suppliers.top` (up to 10, the API's order), then **"Sem favorecido"** from `suppliers.none` (contas with no payee **and every manual lançamento**, which has no payee), then **"Outros ({count} fornecedores)"** from `suppliers.others`. A `null` `none` or `others` is not drawn. Payroll payees are never here (AC-11): they are inside "Pessoal". There is no typed-name row (the free text of a lançamento is not a name; PO P-2 adjusts AC-11).
- **Who sees it:** the owner, or a member who also has `title:read` (AC-12). For anyone else the section is replaced by one line under the heading: "Fornecedores: sem permissão para ver as contas a pagar." The heading stays, so a printed report never looks complete when it is not.
- A supplier's link to its contas: `/financeiro/contas-a-pagar?parceiro={id}&periodo=personalizado&de=&ate=`. That list's period is the due date, so the link's text says so: the name opens a menu with "Ver contas com vencimento no período" (`title:read`). There is no list by payment date (ADR 0020 rejected that filter).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open; change the period | URL, then the query | `GET /finance/reports/expenses?from=&to=` (dates, `yyyy-MM-dd`, both required; `finance_report:read`; ADR 0020). Answer: `{ data: { period, previous, year_before, compared_until, total: { paid, due, previous_paid, year_before_paid, offset_paid }, categories: [ { category_id, category_name, removed, paid, due, previous_paid, year_before_paid, offset_paid } ], personnel: { paid, due, previous_paid, year_before_paid, offset_paid } \| null, outside: { grain_purchase, withheld_taxes } (each `{ paid, due, previous_paid, year_before_paid } \| null`), forgiven: { total: F, categories: [ { category_id, category_name, removed, forgiven, previous_forgiven, year_before_forgiven } ], personnel: F \| null, outside: { grain_purchase: F \| null, withheld_taxes: F \| null } } \| null (F = `{ forgiven, previous_forgiven, year_before_forgiven }`; #140, ADR 0042 A14), suppliers: { top: [ { payee_id, payee_name, paid, previous_paid } ], none: { paid, previous_paid } \| null, others: { count, paid, previous_paid } \| null } \| null } }`, amounts in cents. `personnel` is `null` without the permission (AC-9: left out, not zero); `suppliers` is `null` without `title:read` (AC-12). The shares, the R$ changes and the percents are computed by the screen (one decimal; "—" on a zero base) |
| Imprimir ou salvar PDF (`outline`, `Printer`) | opens the print layout with the same parameters: `/financeiro/relatorio-de-gastos/imprimir?{the same URL parameters}` (`expense-report-print.md`) [Q-6] | none |

There is no write and no audit (AC-19).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the header and the period picker, then the skeleton of the figure, two lines, six bars, and a table of 6 rows |
| Loading, again | the numbers at `opacity-60`, `aria-busy` |
| **No expense in the period** (AC-17) | the label and the figure "R$ 0,00", the two `ChangeLine`s as usual ("R$ 12.400,00 a menos que setembro de 2026"), then, in place of the bars, "Nenhum gasto neste período." in `text-muted-foreground`. The category table keeps the rows that had amounts in a comparison period (their "Pago" is R$ 0,00); "Fora dos gastos" and the suppliers follow the same rule |
| No expense in any of the three periods | (only when `forgiven` is also `null`; if it is not, the page uses the row above plus the "Perdoado pelo credor" blocks) `Empty` with icon `Presentation`, title "Nenhum gasto neste período.", text "Nem nos períodos comparados. Escolha outro período.", button "Mudar o período" (focuses the picker) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState`; the menu entry is absent (AC-1) |
| A farm | the same page; "Fora dos gastos" is usually absent (AC-7) |
| `forgiven` is `null` | neither "Perdoado pelo credor" block is drawn (#140); no empty message |
| `forgiven` with only comparison figures | both blocks drawn with "R$ 0,00 no período" and the rows that had a comparison (like AC-17 for the expenses) |
| `forgiven` only in Pessoal and no permission | `null`: nothing is drawn and nothing is said (the API cannot tell this from none) |
| Loading | the block's two places wait for the report; the skeleton has one line of text under "Fora dos gastos" and a 3-row table |

## Responsive (checked at 1280, 1024, 768, 360 and 320 px)

| Width | What changes |
|---|---|
| ≥ 1024 px | as the layout |
| 768 to 1023 px | the category table drops "Comparado com {um ano antes}" into the second line of "Comparado com {anterior}" (two comparisons stacked in one cell); still no sideways scroll |
| < 768 px | the header button goes under the title at full width ("Imprimir ou salvar PDF"; printing from a phone works but is not the main use). The figure stays `text-3xl`. Each `ChangeLine` wraps on two lines. `CategoryBars` rows become two lines: the name and the share on top, the amount and the bar under it. **Both tables become list rows** (as `category-report.md`): the category as the row's heading, then the pairs "Pago", "% do total", "Comparado com setembro de 2026", "Comparado com outubro de 2025", "Venceu" as `dl` pairs; the total is the last row, in `font-medium` |
| 320 px | the same as 360 px; the period picker's three parts stack (kind, then the unit with the step buttons beside it: 44 + 8 + 44 px around a unit at least 200 px wide); the `text-3xl` figure fits up to "R$ 9.999.999,99" in the 288 px left by the 16 px gutters (about 260 px at 30 px Plex Sans tabular); a bigger figure wraps after "R$" rather than scrolling. "Fora dos gastos" rows put the amount under the name below 768 px, so "R$ 2.410.300,00" never shares a line with its label. Nothing scrolls sideways (WCAG 1.4.10) |

#140 additions to the table above: **768 to 1023 px**, "Perdoado pelo credor, por categoria" folds its two comparisons into one cell as the category table does. **Below 768 px** the table becomes list rows: the category as the heading, then `dl` pairs "Perdoado", "Comparado com setembro de 2026", "Comparado com outubro de 2025"; the total row last, in `font-medium`; "Fora do total" is its own list under its heading, each row amount under the name, so "R$ 2.410.300,00" never shares a line with its label. The summary line wraps: the figure and "no período" on the first line, each `ChangeLine` on its own. At 320 px nothing scrolls sideways.

## Accessibility

- **"Perdoado pelo credor":** the summary part is an `h3` inside the summary `section`, the detail an `h2` with a hidden `caption` "Perdoado pelo credor por categoria em outubro de 2026"; the help line is the first text after each heading and is tied to the table with `aria-describedby`. The total row is the `tfoot`; "Fora do total" is a second `tbody` with its own heading and `th scope="row"` cells so a screen reader announces "Compras de grão, fora do total". The icon is `aria-hidden`; direction is in the words ("a mais", "a menos"); no color carries meaning. The block appears with the report's polite status ("Relatório atualizado para …"); nothing else is announced.
- **Headings:** `h1` "Relatório de gastos"; the summary is a `section` named by its label ("Gastos pagos em outubro de 2026"); "Onde mais se gastou" and "Fora dos gastos (não entram no total)" are `h3` inside it; "Gastos por categoria" and "Maiores fornecedores" are `h2`.
- **The figure** is text under its visible label, read as "Gastos pagos em outubro de 2026: R$ 184.320,50".
- **`ChangeLine`:** the arrow is `aria-hidden`; the words say the direction ("a mais", "a menos"); the percent is read with its sign ("mais 7,2 por cento" comes from the text "+7,2%").
- **Bars:** `aria-hidden`; their `ul` carries the values (above).
- **Tables:** hidden `caption` ("Gastos por categoria em outubro de 2026", "Maiores fornecedores em outubro de 2026"); the total is the `tfoot`; the comparison column headers name the period in words.
- **The period picker:** each part has a label; the step buttons are named with the period they go to ("Período anterior: setembro de 2026"). After a change, a polite status: "Relatório atualizado para outubro de 2026."
- **Missing permissions** are text with a `Lock` icon, never an empty space (AC-9, AC-12).
- Target sizes 44 px on phones; focus visible on every link and button.

## Acceptance criteria covered

AC-1 (menu, permission, 403), AC-2 (one company; the page never names the other), AC-3 (the summary, the comparisons, top 5, the chart, "—" for a zero base), AC-4 and AC-5 (the two columns and their explanation), AC-6 (which categories are listed; removed by name), AC-7 (Fora dos gastos), AC-8 to AC-10 (Pessoal as one line, the missing permission, Funrural in its category), AC-11 and AC-12 (suppliers and their permission), AC-13 and AC-14 (the period, the URL, the comparisons), AC-15 (the same figures as "Resumo por categoria"; the total equals the sum), AC-16 (links to what is behind each line), AC-17 (empty), AC-19 (reading only). AC-18 (the assistant) has no screen.

**#140** (`docs/product/features/waive-charges.md`, AC-28: the waivers in a period appear apart, in no sum; the report's block is ADR 0042 amendment A14): the two "Perdoado pelo credor" parts above. The texts marked (proposed) wait for the user; the heading "Perdoado pelo credor" and the help line are approved.

## Questions (#140)

1. **One place or two?** (T-2 (não cobrar): decided (a) by the user 2026-12-16, two places, on the condition that the forgiven amount never adds to the total paid.) Designed: a summary line in the summary (so a sócio who reads the total sees that debts were forgiven) and a table in the detail. Alternative: the detail table only (a lighter print page 1). Recommended: two.
2. **Links from a category row to its contas.** Decided by the user (T-3): none in v1 (the contas list's period is the due date, so the sum would not match).
3. **The print layout** (`expense-report-print.md`) does not yet carry the block. A separate task (user, 2026-12-16); not edited here.

## If the answer changes

| Q | Designed with (a) | If (b) | If (c) |
|---|---|---|---|
| Q-1 basis | headline "Pago", column "Venceu" | the figure, the bars, the shares and the comparisons use "Venceu"; the label becomes "Gastos com vencimento em {período}"; "Pago no período" moves to the last column | a `ToggleGroup` "Base: Pago · Vencimento" beside the period picker (URL `base`), the figure and the comparisons follow it, and both columns stay |
| Q-2 grain, withheld taxes | "Fora dos gastos" block | the block is removed and both are ordinary categories | only "Compras de grão" stays in the block; "Impostos retidos" becomes a category |
| Q-3 personnel | one "Pessoal" line, only with the payroll permissions | the line shows to every reader; the `Lock` lines and "sem pessoal" go away | no "Pessoal" line: payroll titles stay in their categories, as in "Resumo por categoria" |
| Q-4 suppliers | top 10 + "Outros" | the "Maiores fornecedores" section is removed | the same, plus a section "Gastos por talhão" (farm only) — a new design |
| Q-5 period | Mês, Trimestre, Ano, Datas; two comparisons | adds "Safra" to the kind (needs the harvest's dates from the API) | the picker is a `MonthInput` only |
| Q-6 presenting | browser print | a "Baixar PDF" button calling a generated file (new API) in place of the print layout | the print, plus a "Baixar planilha" button (slice 4) |
| Q-7 who sees it | `finance_report:read`; suppliers with `title:read` | a new permission "Relatório de gastos" in the matrix (6.10), the menu follows it | owner only: no permission line, menu only for owners |
| Q-8 group total | one company | a third view "Grupo" (both companies, for members of both) — a new design, against Q-PF15 | — |
| Q-9 a period not ended | the same days: comparisons cut to the same number of days, "Comparado até o mesmo dia: {data}.", comparisons named by their dates | the whole earlier periods: no sentence, no cut; the comparisons keep their names ("setembro de 2026"); the `info` alert gains a second sentence "A comparação usa os períodos anteriores inteiros, por isso pode mostrar menos gasto do que haverá no fim." | — |

## Open points

1. **The API:** settled by ADR 0020 @ e62c1ea8 (one new endpoint). The screen follows its names.
2. **Drill-down of "Pago":** settled (ADR 0020 Decision 3): the extrato by category, with the note "Permutas não aparecem no extrato: R$ {valor}." when the row has offsets.
3. **A period not yet ended:** the user's Q-9, designed on (a); (b) is in "If the answer changes".
4. **Date range limit:** 366 days, settled (ADR 0020).
5. **Offsets (AC-4):** settled: counted as paid, with the "permuta" line under the total.
6. **AC-11 wording (PO, ADR 0020 P-2):** manual lançamentos go to "Sem favorecido"; there is no typed-name row. The screen already follows it.
