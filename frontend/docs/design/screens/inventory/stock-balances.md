# Saldos

**Route:** `/estoque/saldos` · **Layout:** App · **Users:** the owner or manager (how much there is, whose it is, what it is worth), the office clerk, the farm manager (checks what is left before using it); read-only for everyone · **Permission to open:** owner or `stock_balance:read`

Rules: `backend/crates/inventory/CLAUDE.md` (Stock and owners, StockBalance, Harvests, Average cost, StockBalance usecases). Patterns: `design-system.md` 6.1, 6.2, 6.6, 6.12, 7.1, 7.2, 8.

## Purpose

Show the stock as it is now: for each product, whose it is (the company's own or a partner's, for grain stored for a producer) and, for grain, which harvest, with the quantity. For products that are not grain, also what the stock is worth and the average cost.

It is the home of the Estoque group, because "how much do I have?" is the question people ask first. Balances are only read here: they change by movements (`movements.md`, `movement-form.md`), never by editing a number.

## Layout

```
+------------------------------------------------------------------------------+
| Saldos                                                                       |
| 41 saldos                                                                    |
|                                                                              |
| [ Produto: Todos v ] [ Dono: Todos v ] [ Safra: Todas v ]                    |
| [ Categoria: Todas v ] [ Tipo: Todos v ]   Limpar filtros                    |
| +--------------------------------------------------------------------------+ |
| | Produto        Dono                  Safra         Quantidade   Valor   Custo médio [..] |
| |--------------------------------------------------------------------------| |
| | Soja           João da Silva         Soja 2025/26    12.500 kg     —       —      [..] |
| |                                                    (208,33 sc)                       | |
| | Soja           Estoque da companhia  Sem safra        3.000 kg     —       —      [..] |
| |                                                      (50,00 sc)                      | |
| | Diesel S10     Estoque da companhia  —                3.000 L  R$ 18.300,00  R$ 6,10 / L [..] |
| | Ureia 46%      Estoque da companhia  —                    0 kg  R$ 0,00      —      [..] |
| +--------------------------------------------------------------------------+ |
| 1–20 de 41       Linhas por página [20 v]         < Anterior 1 2 3 Próxima > |
+------------------------------------------------------------------------------+
```

Phone (360 px): the filters in a "Filtros" sheet (five of them); list rows: the product as a link, "Dono · Safra" below in `text-muted-foreground`, the quantity (and the sacas under it) on the right, and for products that are not grain a last line "Valor R$ 18.300,00 · Custo médio R$ 6,10 / L".

## Components

`PageHeader`, `FilterBar` (`ProductCombobox`, `PartnerCombobox`, `HarvestSelect`, two comboboxes, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Quantity`, `Money`, `DropdownMenu`, `Tooltip`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Produto | the trigger shows "Produto: Todos" | `ProductCombobox` (6.12) with a first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Dono | "Dono: Todos" | `PartnerCombobox` with the first options "Todos os donos" and "Estoque da companhia" | `dono` (a partner's id, or `companhia`) | `owner_id`; "Estoque da companhia" needs support in the API (Q17) |
| Safra | "Safra: Todas" | `HarvestSelect` with the first option "Todas as safras" and the last "Sem safra" (all harvests, of any crop) | `safra` (a harvest's id, or `sem-safra`) | `harvest_id`; "Sem safra" needs Q17 |
| Categoria | "Categoria: Todas" | the 14 categories (`product-form.md`) | `categoria` | `category` |
| Tipo | "Tipo: Todos" | the sub-items of the chosen category; disabled until a category is chosen | `tipo` | `subcategory` |

No default filter. Choosing a product clears nothing else. Changing the category clears "Tipo". Every change goes back to page 1. The options "Estoque da companhia" and "Sem safra" are hidden until the API accepts them (Q17).

The order is the API's. Balances that reached zero stay in the table (Q19): until the API hides them, they are shown with the quantity in `text-muted-foreground`, and the helper under the title says "Saldos zerados aparecem em cinza."

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the product's name as a link to `/estoque/movimentos?produto={id}&dono=…&safra=…` (the movements of that balance; plain text without `movement:read`); below it, in `text-muted-foreground`, "Categoria · Tipo" | left | the product |
| Dono | the partner's name; "Estoque da companhia" for the company's own | left | `owner_id` |
| Safra | for grain, the harvest's name or "Sem safra"; for other products "—" | left | `harvest_id` |
| Quantidade | `Quantity` in the product's unit: for grain "12.500 kg" with "208,33 sc" under it (the saca has the `title` "saca de 60 kg" on its first appearance); "3.000 L"; "40 un" | right, `tabular-nums` | `quantity` |
| Valor | `Money` for a product that is not grain; "—" for grain | right, `tabular-nums` | `value` |
| Custo médio | `Money` per unit ("R$ 6,10 / L", "R$ 2,35 / kg", "R$ 12,40 / un") for a product that is not grain with a quantity above zero; "—" otherwise | right, `tabular-nums` | the average cost |
| (Ações) | `MoreHorizontal` menu | right | — |

**Average cost** is the value divided by the quantity, per kilogram, liter, or unit. If the API sends it per smallest unit (per gram, per milliliter), the screen converts it with integer math and rounds half up for display only. The column header "Custo médio" has a `Tooltip` and a line under the table: "Custo médio: o valor do estoque dividido pela quantidade. Vale para o que não é grão; os preços dos grãos ficam no financeiro." In "Valor" and "Custo médio", a grain row shows "—" with the hidden text "não se aplica a grãos".

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Ver movimentos | owner or `movement:read` | goes to `/estoque/movimentos?produto=…&dono=…&safra=…` |
| Registrar movimento | owner or `movement:create` | goes to `/estoque/movimentos/novo?produto=…&dono=…&safra=…`, with the product, the owner, and the harvest already chosen |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; page | changes the URL, then the query | `GET /stock-balances?page=&per_page=&product_id=&owner_id=&harvest_id=&category=&subcategory=` (inventory, stock balance list; the route follows the API's standard and must be confirmed in `openapi.json`) |
| Limpar filtros | clears all five filters, goes to page 1 | same list call |

The page has no primary button: registering a movement is in the Movimentos area, and each row offers it.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no stock yet | `Empty` with icon `Boxes`, title "Nenhum saldo ainda", text "O estoque aparece aqui depois do primeiro movimento: uma entrada, um ticket ou uma compra.", button "Registrar movimento" (only with `movement:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum saldo corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os produtos." (and the same for partners and harvests); the other filters keep working |

## Responsive

360 px as above. From 768 px the table shows all columns; between 768 and 1023 px "Valor" and "Custo médio" share one cell (value on top, average cost under it).

## Accessibility

- Table `caption` "Saldos de estoque"; the numeric columns are right-aligned `td`s with the unit in the same text; "—" has the hidden text "não informado" or "não se aplica a grãos".
- The sacas line is part of the same cell, read after the kilos ("12.500 quilos, 208,33 sacas"); `sc` has an `abbr`/`title` "saca de 60 kg" the first time it appears.
- A zero balance is also written ("0 kg"), so gray is never the only signal.
- The result count is announced politely after a filter changes.

## Acceptance criteria covered

None (no feature spec). Derived: `list` shows each balance with its value and average cost and filters by `product_id`, `owner_id`, `harvest_id`, and the product's `category` and `subcategory`; grain is kept per harvest (and "sem safra") and is not valued here; a balance is never negative.

## Open points

- Names and the unit of the product must come with each balance (Q15), or the screen can not show a quantity.
- Filters for the company's own stock and for "sem safra" (Q17) and hiding zero balances (Q19).
- A total per product (for example "Soja: 25.000 kg, 12.500 kg do João e 12.500 kg da companhia") is the question a merchant asks most, and the paginated list can not answer it by itself. It needs a summary route in the API (for example by product, owner, or harvest); not designed until the backend offers one.
