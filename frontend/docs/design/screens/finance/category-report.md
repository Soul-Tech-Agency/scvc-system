# Resumo por categoria

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/financeiro/categorias`. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/financeiro/resumo-por-categoria` · **Layout:** App · **Users:** the owner or manager (how much goes to each sector, how much comes from each), the financial clerk · **Permission to open:** owner or `finance_report:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/categories-and-report.md` (Category, Category and report usecases: report). Contract: `src/infra/http/category.rs`. Patterns: `design-system.md` 6.2, 6.6, 7.1, 8.

## Purpose

For a period, show each category with two numbers the owner asks about: what **falls due** in it (the parcelas of the contas with that category whose date is in the period) and what was **done** in it (what was paid or received in the period on those contas, with juros, multa, and desconto, plus the manual lançamentos of the category). Despesas and receitas are told apart, each with its total.

It is a reading page. The way to change the numbers is the contas, the baixas, and the lançamentos; the way to change the categories is `categories.md`.

## Layout

```
+------------------------------------------------------------------------------+
| Resumo por categoria                                                         |
| O que venceu e o que foi pago ou recebido em cada categoria.                 |
|                                                                              |
| [ Período: Este mês v ]                                                      |
|                                                                              |
| Despesas                                                                     |
| +--------------------------------------------------------------------------+ |
| | Categoria                       Vence no período     Pago no período     | |
| | Compra de grão                     R$ 43.920,00        R$ 21.960,00      | |
| | Combustível                         R$ 3.100,00         R$ 3.100,00      | |
| | Energia                             R$ 1.840,00                R$ 0,00   | |
| |--------------------------------------------------------------------------| |
| | Total das despesas                 R$ 48.860,00        R$ 25.060,00      | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Receitas                                                                     |
| +--------------------------------------------------------------------------+ |
| | Categoria                       Vence no período     Recebido no período | |
| | Venda de grão                     R$ 120.000,00       R$ 78.000,00       | |
| | Taxa de secagem e limpeza           R$ 2.400,00        R$ 2.400,00       | |
| |--------------------------------------------------------------------------| |
| | Total das receitas                R$ 122.400,00       R$ 80.400,00        | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Recebido menos pago no período: R$ 55.340,00                                 |
| Vence: o valor das parcelas com data no período. Pago ou recebido: o que     |
| entrou ou saiu das contas no período, com juros, multa e desconto, mais os   |
| lançamentos manuais.                                                         |
+------------------------------------------------------------------------------+
```

`max-w-3xl`. The two numbers answer two different questions and are never added together. The line "Recebido menos pago no período" is the difference of the two "done" totals (receitas minus despesas); it is plain arithmetic of the figures above and carries no accounting meaning, which the words say ("recebido menos pago"). It is hidden when both totals are zero.

Phone (360 px): the period button full width; each table becomes list rows: the category as the heading, then "Vence" and "Pago" (or "Recebido") as labelled pairs; the total as the last row of each section.

## Components

`PageHeader`, `PeriodFilter`, `Table` (not `DataTable`: it has no paging and has a total row), `Money`, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filter and columns

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Este mês" | the presets of 6.2 (Hoje, Ontem, Últimos 7 dias, Últimos 30 dias, Este mês, **Mês passado**, Personalizado); default Este mês | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`), both **required** by the API, so the screen always sends them (there is no "Todo o período" here) |

| Column | Content | Alignment | API field |
|---|---|---|---|
| Categoria | the name; "Do sistema" is not repeated here | left | `category_name` (and `category_id`) |
| Vence no período | `Money` | right, `tabular-nums` | `due` |
| Pago no período (receitas: Recebido no período) | `Money` | right, `tabular-nums` | `done` |
| Total (last row) | sums of the rows above, computed on the screen (the report returns every category, so the sum is the whole) | right | derived |

Categories with both numbers at zero stay in the list in `text-muted-foreground`, so the person sees that the category exists and had no movement. The order is the API's. Each row carries its `kind` (`expense` or `income`, and `system_key`), so the screen splits the rows into Despesas and Receitas by it.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page; change the period | changes the URL, then the query. The answer is `{ data: [{ category_id, category_name, kind, system_key, due, done }] }`, not paginated | `GET /finance/reports/categories?from=&to=` (`finance_category_report`; both dates required; a missing one is a 400) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the period button; two skeleton tables of 4 rows |
| Loading, again | tables at `opacity-60`, `aria-busy` |
| Empty (no category has a number) | `Empty` with icon `ChartColumn`, title "Nada neste período", text "Nenhuma conta venceu e nada foi pago ou recebido neste período. Escolha outro período.", button "Mudar o período" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |

## Responsive

360 px as above. From 768 px both tables have two number columns and fit without scrolling.

## Accessibility

- `h1` "Resumo por categoria"; the two sections are `h2` ("Despesas", "Receitas"); each table has a hidden `caption` ("Despesas por categoria no período") and the total row is the `tfoot`.
- Every money value carries "R$"; the explanation under the tables is text, not a tooltip.
- The result is announced politely after the period changes ("Resumo atualizado para Este mês").
- There is no chart: the two tables already answer the question with exact numbers. A chart can be added later with the `--chart-*` tokens and a label on every bar.

## Acceptance criteria covered

None (no feature spec). Derived from `CategoryReportUseCase`: for each category, `due` is the sum of the parcelas of its contas due in the period and `done` is what was settled in the period on its contas (`amount + interest − discount`) plus its manual lançamentos in the period; owner or `finance_report:read`.

## Open points

- The report row has the kind. The docs do not say whether a category with no number is returned; the screen works with both (it lists what comes back and shows the Empty state when every `due` and `done` is zero or the list is empty).
- A report by harvest or by partner is not in the module and is not designed.
