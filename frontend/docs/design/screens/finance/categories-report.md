# Categories and the report by category (categorias e relatório)

## Purpose, users, route

- **Purpose:** the categories (setores) that classify payables, receivables, and manual transactions, and the report that shows, per category and period, what was due and what was actually paid or received.
- **Users:** the owner (report, monthly), the office clerk (keeps the categories).
- **Routes:** `/financeiro/categorias` (list), `/financeiro/relatorio` (report). Assumed, A2. Menu: Financeiro > Categorias e relatório (one item, two tabs), visible with `category:read` or `finance_report:read`; each tab only with its permission. Both company kinds.
- **API:** `GET /categories?page&per_page&kind` (ordered `kind, name`; the first read creates the system categories and the suggestions), `POST /categories` (`name`, `kind`), `GET/PATCH /categories/{id}` (`name`), `DELETE /categories/{id}`; `GET /finance/reports/categories?from&to` (dates, inclusive).
- `CategoryData`: `id`, `name`, `kind` (`expense`, `income`), `system_key` (`grain_purchase`, `grain_sale`, `freight`, `drying_cleaning_fee`, or null), `created_at`, `deleted_at`. `CategoryTotalsData`: `category`, `due`, `done` (cents).

## Categories `/financeiro/categorias`

```
Categorias e relatório
[ Categorias | Relatório ]                                   [+ Nova categoria]
[ Despesas | Receitas ]                                       (segmented, = kind)
+------------------------------------------------------------------+
| Nome                         Uso                           [..]  |
| Compra de grão  [Sistema]    Compras de grão                     |
| Frete           [Sistema]    Fretes pagos pela empresa           |
| Combustível                                                      |
| Energia                                                          |
+------------------------------------------------------------------+
```

- A short list: `per_page=100`, no pagination while `total` ≤ 100. Segmented control Despesas / Receitas (URL `kind`; default Despesas).
- **Columns:** Nome, a `Badge` outline "Sistema" (`Lock` icon) for `system_key` categories with the use in a muted line ("Compras de grão", "Vendas de grão", "Fretes pagos pela empresa", "Taxa de secagem e limpeza das retiradas"), row actions.
- **Row actions:** "Renomear" (`category:update`), "Ver contas" (`/financeiro/titulos?category_id=`), "Ver no relatório", "Excluir" (`category:delete`; hidden for system categories).
- **Form** (`ResponsiveDialog`, 24rem): Tipo (`RadioGroup` Despesa / Receita; default the segment; read-only with lock on rename), Nome (`Input`; "Informe o nome."). Toasts "Categoria cadastrada.", "Categoria renomeada.", "Categoria excluída." Rename of a system category shows the help "O sistema continua usando esta categoria nas contas que gera."
- Excluir: `ConfirmDialog` "Excluir a categoria {nome}?" / "Só é possível excluir uma categoria sem contas nem lançamentos." / "Cancelar", "Excluir".

## Report `/financeiro/relatorio`

```
Relatório por categoria                        [De 01/11/2026] [Até 30/11/2026]  [Este mês v]
+---------------------------------------------------------------------------------+
| Despesas                     Previsto (R$)     Realizado (R$)    Diferença (R$) |
| Compra de grão               180.000,00        150.200,00        29.800,00      |
| Combustível                  12.700,00         12.700,00         0,00           |
| Energia                      1.240,00          1.252,40          -12,40         |
| Total de despesas            193.940,00        164.152,40                       |
|---------------------------------------------------------------------------------|
| Receitas                                                                        |
| Venda de grão                250.000,00        198.000,00        52.000,00      |
| Taxa de secagem e limpeza    3.600,00          3.240,00          360,00         |
| Total de receitas            253.600,00        201.240,00                       |
|---------------------------------------------------------------------------------|
| Resultado (receitas - despesas)  59.660,00     37.087,60                        |
+---------------------------------------------------------------------------------+
[bar chart: Previsto x Realizado by category, top 8 + "Outras", Despesas and Receitas]
```

- **Period** (URL `from`/`to`, date mode, inclusive; presets Este mês, Mês passado, Este ano; default **Este mês**). Both required for the report: the presets always set both.
- **Columns:** Categoria, Previsto (R$) (`due`: installments due in the period), Realizado (R$) (`done`: what was settled in the period, with interest minus discount, plus manual transactions), Diferença (Previsto − Realizado, signed text). Help under the title: "Previsto: parcelas que vencem no período. Realizado: o que foi pago ou recebido no período, com juros e descontos, mais os lançamentos manuais." (from the module doc).
- Grouped by kind (from `category.kind`), each with a subtotal; the last row "Resultado (receitas − despesas)" computed on the client from the API's per-category figures (the whole report comes in one response, so the sums are complete).
- Categories with both values 0 are hidden behind a toggle "Mostrar categorias sem valores" (off).
- Row click: "Ver contas" of that category with the due period (`/financeiro/titulos?category_id=&due_from=&due_to=`).
- **Chart** (shadcn `Chart`, Recharts, after the table, never instead of it): horizontal grouped bars Previsto vs Realizado per category, Despesas and Receitas in two small charts; colors from the chart tokens; values in the tooltip as `Money`; the table is the accessible equivalent (`aria-hidden` on the chart's SVG with a caption "Os mesmos valores estão na tabela acima.").
- **Export:** none in v1 (not in the API).

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` `name`, `kind`; report `from`, `to` | under the field |
| 422 `name_in_use` | under Nome |
| 422 `system_category` | toast (the action is hidden; race only) |
| 422 `category_in_use` | toast + action "Ver contas" |
| 404, 403 | toast |

## States

| State | Text |
|---|---|
| Loading | list skeleton; report: table skeleton and a chart-shaped skeleton |
| Categories empty | not expected (seeded on first read); if empty: "Nenhuma categoria" / "Nova categoria" |
| Report with nothing in the period | `Empty` icon `ChartBar`, "Nada no período", "Nenhuma conta venceu e nada foi pago ou recebido entre {De} e {Até}.", "Ver mês passado" |
| Error | `ErrorState` |
| No permission | per tab: "Você não tem acesso ao relatório." / "Você não tem acesso às categorias."; both missing: the no-permission page |

## Responsive and accessibility

- 360 px: report as cards per category (name; Previsto, Realizado in two lines), subtotals and Resultado in sticky summary cards; chart below, full width, scrolling inside if needed.
- Table with `<tbody>` per kind and `<th scope="rowgroup">` "Despesas" / "Receitas"; totals in `<tfoot>`.
- Chart colors meet 3:1 against the background; series distinguished by pattern or label, not color alone (legend text + values in the table).

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` Category and report: name unique; kind fixed; system categories renamed but never removed; remove only unused; seeded on first read; report per category with `due` and `done` for a period.

## Questions

None new; Q26 does not apply (the report is complete in one response).
