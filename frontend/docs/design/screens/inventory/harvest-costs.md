# Custos da safra

**Route:** `/estoque/safras/{id}/custos` · **Layout:** App · **Users:** the owner or manager (what did this harvest cost), the farm manager (checks what was used) · **Permission to open:** owner or `harvest:read`

Rules: `backend/crates/inventory/docs/stock-balances.md` (Average cost), `backend/crates/inventory/docs/products-and-harvests.md` (Harvests, Harvest usecases: costs). Patterns: `design-system.md` 3.5 (Detail), 6.1, 6.6, 7.1, 7.2, 8.

## Purpose

Show what a harvest spent on supplies: for each product that is not grain (fuel, fertilizer, seed, defensivos, parts), how much was used in the harvest and what it cost, and the total. The numbers come from the exits and losses that said "usado na safra", minus their reversals, at the average cost each item had when it left the stock.

It is a reading page. The way to feed it is `movement-form.md` (an exit or a loss with "Usado na safra"), which this page links to.

**On a farm** the exits of the applications in the talhões (`screens/farming/application-form.md`) are counted here too, at the cost they left with, and an application that is canceled returns its products and leaves the total. The page does not tell which talhão used what: that is `screens/farming/harvest-comparison.md`, reached by the link "Ver o custo por talhão" (farm, owner or `field_cost:read`).

## Layout

```
+------------------------------------------------------------------------------+
| Safras / Soja 2025/26 / Custos                                               |
|                                                                              |
| Custos da safra Soja 2025/26                          [ Registrar uso ]      |
| 01/09/2025 a 30/04/2026                                                      |
|                                                                              |
| Total gasto em insumos                                                       |
| R$ 18.320,00                                                                 |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Produto               Quantidade usada                       Custo       | |
| |--------------------------------------------------------------------------| |
| | Diesel S10                      1.200 L                 R$ 7.320,00      | |
| | Ureia 46%                       5.000 kg               R$ 11.000,00      | |
| |--------------------------------------------------------------------------| |
| | Total                                                   R$ 18.320,00      | |
| +--------------------------------------------------------------------------+ |
| Saídas e perdas marcadas como usadas nesta safra, menos os estornos. O custo |
| de cada uma é o custo médio do produto na hora em que saiu do estoque.       |
|                                                                              |
| Ver o custo por talhão      (only on a farm, with field_cost:read)           |
+------------------------------------------------------------------------------+
```

On a farm the note under the table adds "As aplicações nos talhões entram aqui; as canceladas não." The link "Ver o custo por talhão" is a `link` `Button` under the note; on a phone it is full width at 44 px.

`max-w-3xl`. The total is shown twice on purpose: large above the table (what the manager asks) and as the table's last row (what the sums are). Both come from the API's total, not from adding the rows on the screen.

Phone (360 px): the total as a large figure, then list rows: the product as a link, the quantity and the cost on the next line, the total as the last row.

## Components

`PageHeader` with `Breadcrumb`, `Table` (not `DataTable`: it has no paging, no filters, and a total row), `Money`, `Quantity`, `Button`, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | `product_name` as a link to `/estoque/movimentos?produto={product_id}&usada_na_safra={harvest id}` (with `movement:read`; plain text otherwise); below it, in `text-muted-foreground`, "Categoria · Tipo" from `category` and `subcategory`. `product_name` is `null` only if the product's data is gone; the cell then reads "Produto removido" | left | `product_id`, `product_name`, `category`, `subcategory` |
| Quantidade usada | `Quantity` in the item's `unit` (`kilogram`, `liter`, or `unit`) | right, `tabular-nums` | `quantity` (integer in grams, milliliters, or units), `unit` |
| Custo | `Money` | right, `tabular-nums` | `cost` (cents) |
| Total (last row) | `Money` | right | the response's `total` (cents) |

The order is the API's. A cost shown as zero is "R$ 0,00" (a product entered with no cost).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the harvest (for the title and the period) and its costs | `GET /harvests/{id}` (`inventory_harvest_get`) and `GET /harvests/{id}/costs` (`inventory_harvest_costs`) → `{ data: { harvest_id, items: [{ product_id, product_name, category, subcategory, unit, quantity, cost }], total } }`, items ordered by product name; both need `harvest:read`, and a 404 `not_found` on either is the "Not found" state |
| Registrar uso (`stock_entry_exit:create`) | goes to `/estoque/movimentos/novo?tipo=exit&usada_na_safra={id}`, with the kind "Saída" and the harvest already chosen | none |
| A product's name | opens the movements that used that product in this harvest | none |
| Ver o custo por talhão (farm, owner or `field_cost:read`) | goes to `/lavoura/comparacao?safra={id}` | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title, then a skeleton for the total and 4 rows |
| Loaded | as in the layout |
| Empty (no supplies used) | `Empty` with icon `Receipt`, title "Nenhum insumo usado nesta safra", text "Quando você registrar uma saída ou uma perda de insumo dizendo que foi usado nesta safra, o custo aparece aqui.", button "Registrar uso" (only with `stock_entry_exit:create`). On a farm, where defensivo and fertilizante leave only by an application, the text is "Quando você registrar uma aplicação no talhão, ou uma saída ou perda de outro insumo dizendo que foi usado nesta safra, o custo aparece aqui." and, with `field_application:create`, `field:read` and `product:read` (what its form needs), the button is "Registrar aplicação" (`outline`, `/lavoura/aplicacoes/nova`); "Registrar uso" stays in the header |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para safras" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |

## Responsive

360 px as above; "Registrar uso" goes under the title, full width, as the page's one primary button.

## Accessibility

- `h1` "Custos da safra {nome}" (the `<title>` is "Custos da safra {nome} · {APP_NAME}"); the table has a hidden `caption` "Insumos usados na safra {nome}"; the total row is the table's `tfoot`, so it is announced as a total.
- The figure above the table is text with a label ("Total gasto em insumos"), not an image. Quantities carry their unit in the same text.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-18** (`GET /harvests/{id}/costs` includes the exits of the applications, so a farm sees them here). Derived from `HarvestCostsUseCase`: for each product outside grain, the quantity and cost used in the harvest (exits and losses with that `used_in_harvest_id`, minus their reversals), and the total; owner or `harvest:read`.

## Open points

- The shape of the costs response is confirmed in `openapi.json` (`HarvestCostsData`): each item carries the product's name, category, sub-item, and unit (Q15, answered), and the total is the API's own.
- Only the cost of supplies is here. The harvest's contracts, their prices, and the margin of linked contracts are in `finance` (`screens/finance/contracts.md`, reached from the harvests list with "Ver contratos"); the position per harvest (bought, sold, uncovered, in stock) is backlog #21 and is not designed.
