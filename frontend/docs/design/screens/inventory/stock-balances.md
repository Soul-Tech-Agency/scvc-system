# Saldos

**Route:** `/estoque/saldos` · **Layout:** App · **Users:** the owner or manager (how much there is, whose it is, what it is worth), the office clerk, the farm manager (checks what is left before using it); read-only for everyone · **Permission to open:** owner or `stock_balance:read`

Rules: `backend/crates/inventory/CLAUDE.md` (Stock and owners), `backend/crates/inventory/docs/stock-balances.md` (StockBalance, Average cost, StockBalance usecases), `backend/crates/inventory/docs/products-and-harvests.md` (Harvests). Patterns: `design-system.md` 6.1, 6.2, 6.6, 6.12, 7.1, 7.2, 8.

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
| [ Categoria: Todas v ] [ Tipo: Todos v ] [o-] Mostrar saldos zerados  Limpar filtros |
| +--------------------------------------------------------------------------+ |
| | Produto        Dono                  Safra         Quantidade   Valor   Custo médio [..] |
| |--------------------------------------------------------------------------| |
| | Soja           João da Silva         Soja 2025/26    208,33 sc     —       —      [..] |
| |                                                    12.500 kg                         | |
| | Soja           Estoque da companhia  Sem safra         50,00 sc     —       —      [..] |
| |                                                      3.000 kg                        | |
| | Milho          Estoque da companhia  Milho safrinha  −406,90 sc     —       —      [..] |
| |                [Saldo negativo]                    −24.414,13 kg                     | |
| | Diesel S10     Estoque da companhia  —                3.000 L  R$ 18.300,00  R$ 6,10 / L [..] |
| | Ureia 46%      Estoque da companhia  —                    0 kg  R$ 0,00      —      [..] |   (only with the switch on)
| +--------------------------------------------------------------------------+ |
| 1–20 de 41       Linhas por página [20 v]         < Anterior 1 2 3 Próxima > |
+------------------------------------------------------------------------------+
```

Phone (360 px): the filters in a "Filtros" sheet (six of them, the switch included); list rows: the product as a link, "Dono · Safra" below in `text-muted-foreground`, the quantity on the right (for grain, the sacas, and the kilos under them), and for products that are not grain a last line "Valor R$ 18.300,00 · Custo médio R$ 6,10 / L".

## Components

`PageHeader`, `FilterBar` (`ProductCombobox`, `PartnerCombobox`, `HarvestSelect`, two comboboxes, a `Switch` with its label, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Quantity`, `Money`, `DropdownMenu`, `Tooltip`, `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Produto | the trigger shows "Produto: Todos" | `ProductCombobox` (6.12) with a first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Dono | "Dono: Todos" | `PartnerCombobox` with the first options "Todos os donos" and "Estoque da companhia" | `dono` (a partner's id, or `companhia`) | `owner_id`, or `company_stock=true` for "Estoque da companhia" (never both: the API answers 422 `invalid`; Q17) |
| Safra | "Safra: Todas" | `HarvestSelect` with the first option "Todas as safras" and the last "Sem safra" (all harvests, of any crop) | `safra` (a harvest's id, or `sem-safra`) | `harvest_id`, or `without_harvest=true` for "Sem safra" (never both; Q17) |
| Mostrar saldos zerados | a `Switch` with the label "Mostrar saldos zerados", off | on shows the balances that reached zero; off hides them. It applies at once, as a filter does (5.1) | `zerados` (`true`) | `include_zero=true` (Q19) |
| Categoria | "Categoria: Todas" | the 14 categories (`product-form.md`), with the first option "Todas as categorias"; searchable ("Buscar categoria", texts in 6.12) | `categoria` | `category` |
| Tipo | "Tipo: Todos" | the sub-items of the chosen category, with the first option "Todos os tipos"; searchable ("Buscar tipo"); disabled until a category is chosen, with the line "Escolha uma categoria." beside it | `tipo` | `subcategory` |

**Negative balances (#72, any product of a partner since 2026-11-15; #145, the company's own grain stock since 2026-12-17):** the "Estoque da companhia" row of a grain product below zero shows the negative quantity ("−406,90 sc", "−24.414,13 kg" under it) and the same "Saldo negativo" badge; `negative=true` lists it and `negative=true&company_stock=true` lists only it. The notice text and the empty text change for the mix of owners (`negative-balance.md`, section 7, N19 and N20; N19's closing sentence is for a cerealista only, a farm's notice ends after «Aumentar o saldo») and a negative company row has no "Registrar transferência" (N21, approved as designed; the badge stays "Saldo negativo"). The list shows balances below zero with a "Saldo negativo" badge, a warning notice above the filters with the company-wide count and the button "Ver saldos negativos", and the switch "Só saldos negativos" (`negativo=sim`, API `negative=true`) in the main filter row; with it on, "Mostrar saldos zerados" is disabled. After "Ver saldos negativos" the focus goes to that switch (to the "Filtros" button on a phone). The row action "Registrar transferência" is designed and not built. See `negative-balance.md`, section 2.

No default filter. Choosing a product clears nothing else. Changing the category clears "Tipo". Every change goes back to page 1. "Dono" and "Safra" each send one parameter or the other, never both (Q17): "Estoque da companhia" sends `company_stock=true` and no `owner_id`; "Sem safra" sends `without_harvest=true` and no `harvest_id`.

The order is the API's: by product name, then owner and harvest. The API hides the balances that reached zero (Q19); with the switch on they come, with the quantity in `text-muted-foreground` and written ("0,00 sc", "0 kg" under it for grain), and the helper under the title says "Saldos zerados aparecem em cinza." The switch sits inline in the filter bar on desktop (inside the "Filtros" sheet on a phone), so a person who looks for a product that "disappeared" finds the reason.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | `product_name` as a link to `/estoque/movimentos?produto={product_id}&dono=…&safra=…` (the movements of that balance, with `dono=companhia` for a null owner and `safra=sem-safra` for grain without a harvest; plain text without `movement:read`); below it, in `text-muted-foreground`, "Categoria · Tipo" from `category` and `subcategory` | left | `product_id`, `product_name`, `category`, `subcategory` |
| Dono | `owner_name`; "Estoque da companhia" when `owner_id` is `null` (the company's own stock); "Parceiro removido" when `owner_id` is set and `owner_name` is `null` | left | `owner_id`, `owner_name` |
| Safra | for grain, `harvest_name` or "Sem safra" when `harvest_id` is `null`; for other products "—" (their balances have no harvest) | left | `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in the product's `unit` (`kilogram` is "kg", `liter` "L", `unit` "un"): for grain, **the sacas on top and the kilos below, on every row, the company's and the partners' alike** (user, 2026-12-19): "208,33 sc" with "12.500 kg" under it, in `text-muted-foreground` (the saca has the `title` "saca de 60 kg" on its first appearance); "3.000 L"; "40 un" (a product that is not grain keeps its unit only). Negative: "−406,90 sc" over "−24.414,13 kg", both in `text-destructive`, with the hidden word "negativo:" before the first. Zero: "0,00 sc" over "0 kg" | right, `tabular-nums` | `quantity` (integer in grams, milliliters, or units) |
| Valor | `Money` for a product that is not grain; "—" for grain (the API sends 0) | right, `tabular-nums` | `value` (cents) |
| Custo médio | `Money` per unit ("R$ 6,10 / L", "R$ 2,35 / kg", "R$ 12,40 / un") for a product that is not grain with a quantity above zero; "—" otherwise | right, `tabular-nums` | `average_cost` (cents per kilogram, liter, or unit, rounded half up by the API; `null` for grain and for an empty balance) |
| (Ações) | `MoreHorizontal` menu | right | — |

**Average cost** is the value divided by the quantity, per kilogram, liter, or unit, and comes ready from the API: the screen does not compute or convert it. The column header "Custo médio" has a `Tooltip` and a line under the table: "Custo médio: o valor do estoque dividido pela quantidade. Vale para o que não é grão; os preços dos grãos ficam no financeiro." In "Valor" and "Custo médio", a grain row shows "—" with the hidden text "não se aplica a grãos".

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Ver movimentos | owner or `movement:read` | goes to `/estoque/movimentos?produto=…&dono=…&safra=…` |
| Registrar movimento | owner or `movement:create` | goes to `/estoque/movimentos/novo?produto=…&dono=…&safra=…`, with the product, the owner, and the harvest already chosen |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; page | changes the URL, then the query | `GET /stock-balances?page=&per_page=&product_id=&owner_id=&company_stock=&harvest_id=&without_harvest=&category=&subcategory=&include_zero=` (`inventory_stock_balance_list`) → `{ data, meta }`. A 422 `invalid` (a category or sub-item the API does not know, or `owner_id` with `company_stock`, `harvest_id` with `without_harvest`) is a toast; the controls make the second kind impossible |
| Limpar filtros | clears every filter and the switch, goes to page 1 | same list call |

The page has no primary button: registering a movement is in the Movimentos area, and each row offers it.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no stock yet | `Empty` with icon `Boxes`, title "Nenhum saldo ainda", text "O estoque aparece aqui depois do primeiro movimento: uma entrada, um ticket ou uma compra.", button "Registrar movimento" (only with `movement:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum saldo corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros". With the switch off, the text adds "Saldos zerados não aparecem; ligue \"Mostrar saldos zerados\" para vê-los." |
| Error | `Alert` destructive with the API's message and "Tentar de novo". The negative-balance notice is a separate request: it still shows above the filters if its count came, and it shows nothing (no error of its own) if only the count failed (`negative-balance.md`, section 2) |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os produtos." (and the same for partners and harvests); the other filters keep working |

## Responsive

360 px as above. From 768 px the table shows all columns; between 768 and 1023 px "Valor" and "Custo médio" are replaced by one column, "Valor e custo médio", right-aligned, with the value on top and the average cost under it (each keeps its "—" and its hidden text for grain). The merged header is plain text, without the tooltip of "Custo médio": the line under the table says the same, and it is always shown. From 1024 px the two columns are separate again.

## Accessibility

- Table `caption` "Saldos de estoque"; the numeric columns are right-aligned `td`s with the unit in the same text; "—" has the hidden text "não informado" or "não se aplica a grãos".
- The row menu button is named "Ações de {produto}, {dono}, {safra}": the three parts of the row, separated by commas ("Ações de Soja, João da Silva, Soja 2025/26"; "Ações de Soja, Estoque da companhia, Sem safra"). A product that is not grain has no harvest, so the name has two parts ("Ações de Diesel S10, Estoque da companhia"). Two rows of the same product are therefore never given the same name.
- The kilos line is part of the same cell, read after the sacas ("208,33 sacas, 12.500 quilos"); `sc` has an `abbr`/`title` "saca de 60 kg" the first time it appears.
- A zero balance is also written ("0,00 sc", "0 kg"), so gray is never the only signal.
- The result count is announced politely after a filter changes.

## Acceptance criteria covered

None (no feature spec). Derived: `list` shows each balance with its value and average cost and filters by `product_id`, `owner_id`, `harvest_id`, and the product's `category` and `subcategory`; grain is kept per harvest (and "sem safra") and is not valued here; only a partner's balance (any product, #72) and the company's own grain balance (#145) can be negative, never the company's other products (`negative-balance.md`); a negative balance of a product that is not grain has the value R$ 0,00 and no average cost.

## Open points

- Names and the unit come with each balance, and the filters for the company's own stock, "sem safra", and zero balances exist (Q15, Q17, Q19 were answered by the API; `design-system.md`, 14.1).
- A total per product (for example "Soja: 25.000 kg, 12.500 kg do João e 12.500 kg da companhia") is the question a merchant asks most, and the paginated list can not answer it by itself. It needs a summary route in the API (for example by product, owner, or harvest); not designed until the backend offers one.
