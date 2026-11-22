# Stock balances (saldos)

## Purpose, users, route

- **Purpose:** how much of each product the company holds now, per owner and, for grain, per harvest; for products outside grain, also the stock's value and average cost. The first stock screen most users open.
- **Users:** the owner (stock and value), the office clerk (whose grain is in the warehouse), the scale operator on a tablet (checks a producer's balance), the farm manager on the phone (how much diesel is left).
- **Route:** `/estoque/saldos` (assumed, A2). Menu: Estoque > Saldos, owner or `stock_balance:read`. Both company kinds. First item of the Estoque group.
- **API:** `GET /stock-balances?page&per_page&product_id&owner_id&harvest_id&category&subcategory&negative`.
- `negative=true` lists only balances below 0 (#32, AC-11). Without it, negative balances are listed with the others; the API hides only quantity 0.
- `StockBalanceData`: `product_id`, `owner_id` (null = Estoque próprio), `harvest_id` (null = Sem safra for grain; always null otherwise), `quantity` (grams, milliliters, or units; **negative only for grain**, #32: a negative grain balance is grain the owner owes), `value` (cents; 0 for grain), `average_cost` (cents per kg, L, or unit, nullable; provisional per board question 12: half up, display only).
- Names come from `useEntityNames` (14.1). The unit comes from the product.

## Layout

```
Saldos                                       [Registrar movimento]
+---------------------------------------------------------------------------+
| [Categoria v] [Tipo v] [Produto v] [Dono v] [Safra v] [ ] Saldos negativos [Limpar filtros] |
+---------------------------------------------------------------------------+
| Produto      Dono              Safra          Quantidade        Valor (R$)     Custo médio     [..]|
| Soja         Estoque próprio   Soja 2025/26   1.250.000 kg      –              –                    |
|                                               20.833,33 sc                                         |
| Soja         João da Silva     Soja 2025/26   48.250 kg         –              –                    |
|                                               804,17 sc                                            |
| Soja         Pedro Alves       Soja 2025/26   -12.000 kg  (red)  –          –                    |
|                                               -200,00 sc                                           |
| Diesel S10   Estoque próprio   –              1.800 L           R$ 10.980,00   R$ 6,10/L            |
| Ureia 46%    Estoque próprio   –              12.000 kg         R$ 33.600,00   R$ 2,80/kg           |
+---------------------------------------------------------------------------+
| 1-20 de 86                         [20 v] por página       [<] 1 2 3 [>]   |
+---------------------------------------------------------------------------+
```

- **Columns:** Produto (link to `/estoque/movimentos?product_id=&owner_id=&harvest_id=`, the balance's history), Dono, Safra (grain; `–` otherwise), Quantidade (`.num`, product unit; grain shows kg first and sacas as a muted second line, per Q4's default), Valor (R$) (`Money`; `–` for grain with `aria-label` "Não se aplica: grãos são valorizados no financeiro"), Custo médio (`Money` + "/kg", "/L", "/un"; `–` for grain or when `average_cost` is null), row actions.
- Header help under the title (`text-sm muted`): "Grãos não têm valor aqui: os preços ficam no financeiro." shown only when the page has grain and other products together (once per session is enough; plain text, not a banner).
- **Negative balances** (grain only, #32): the quantity shows the minus sign and `text-destructive`, as negative money (design system 5.9), in kg and in the sacas line (`-12.000 kg`, `-200,00 sc`); the sign is the signal, color only reinforces it. The row also carries the badge `Saldo negativo` (`destructive` outline, icon `TrendingDown`) after the product name, so the state is not only a sign in a number. Help in the row's tooltip and `sr-only`: "Grão que o dono ainda deve ao estoque." They stay in the list by default, in the API's order, never hidden or moved to a separate list (N9).
- **Zero balances** are shown as the API returns them ("0 kg"), muted. Whether they should be hidden is a user question (board question 21); no client-side hiding, because the list is paginated by the API.
- **Order:** the API's.
- **Filters** (URL, names as the API):
  - `category`: `Select` with the 14 categories (`products.md` table). Changing it clears `subcategory` and `product_id`.
  - `subcategory`: `Combobox` of the chosen category's sub-items (label "Cultura" for Grãos/Sementes, "Tipo" otherwise); disabled without a category ("Escolha uma categoria primeiro.").
  - `product_id`: `EntityCombobox` products (filtered by the chosen category on the client side of the combobox query: `GET /products?category=&subcategory=`).
  - `owner_id`: `EntityCombobox` partners. "Estoque próprio" only filter: gap Q23 (same as movements).
  - `harvest_id`: `EntityCombobox` harvests; shown when no category is chosen, or it is Grãos.
  - `negative`: `Switch` "Saldos negativos" (off by default; on sends `negative=true`; URL `?negativos=1`). It sits with the other filters and shows as a chip "Saldos negativos" when on. It composes with the others (e.g., Dono, Produto); with a non-grain category chosen it is disabled with the help "Só grãos podem ficar negativos." (the list would always be empty).  - No default filter: the current state has no period.
- **Totals:** a footer "Total da página" only when the page holds a single product (product filter set): quantity in its unit (grain also sacas; a net sum, so negative balances lower it, with the minus sign) and, outside grain, the value. Never summed across pages (5.1). A "Total do filtro" needs the API (Q26).
- **Row actions** (`DropdownMenu`, "Ações do saldo de {produto} de {dono}"): "Ver movimentos" (same as the link), "Registrar movimento" (owner or `movement:create`: `/estoque/movimentos/novo?product_id=&owner_id=&harvest_id=`), "Transferir" (same, with `tipo=transfer`).
- **Primary action** in the header: "Registrar movimento" (owner or `movement:create`), `outline` on this screen because the screen is a report; on `base` an icon+text button in the header.
- **`base`:** cards: product (title), owner · harvest (muted), quantity `text-lg` right-aligned with sacas under it for grain, value and average cost in a muted line outside grain.
- **`md`** (tablet, first class): Produto, Dono, Safra, Quantidade; Valor and Custo médio hidden below `lg` and shown in the card of the row's expanded view ("Ver valor" disclosure button per row, 44 px).
- **Keyboard:** `j`/`k`, Enter opens the history; `n` goes to "Registrar movimento".

## States

| State | Text |
|---|---|
| Loading | table skeleton, 8 rows; cards on `base` |
| Empty, never had | `Empty` icon `Warehouse`, "Nenhum saldo ainda", "O saldo aparece quando você registra uma entrada ou quando um ticket ou uma compra entra no estoque.", button "Registrar entrada" (owner or `movement:create`; opens the form with `tipo=entry`). If the company has no product yet (`GET /products?per_page=1` total 0): text "Cadastre um produto para começar a controlar o estoque." and button "Cadastrar produto". |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Empty, only "Saldos negativos" set | "Nenhum saldo negativo" / "Nenhum produtor está devendo grão." / "Limpar filtros" (a good-news state, `Empty` icon `CircleCheck`; when other filters are also set, the generic text above) |
| Error | `ErrorState`, "Tentar de novo" |
| No permission | "Você não tem acesso a esta tela" |
| Names that fail to load | "Não encontrado" muted (e.g., a purged partner still holding a balance, board question 25) |

## Responsive and accessibility

- Designed and tested at 360x640, 768x1024, 1024x768.
- Table caption "Saldos em estoque". Quantities with units read in words (`sr-only` "48.250 quilos, 804,17 sacas"; negative: "menos 12.000 quilos, menos 200 sacas, saldo negativo"). "Custo médio" header has a `Tooltip` and `sr-only` text: "Valor do estoque dividido pela quantidade."
- The muted zero row keeps 4.5:1 contrast (`muted-foreground` is tested).
- No hover-only content: the expanded row on `md` is a button.

## Acceptance criteria covered

Follows `crates/inventory/CLAUDE.md`: balances per company, product, owner, and harvest (grain); never negative outside grain, negative allowed for grain (#32); value and average cost only outside grain; filters `product_id`, `owner_id`, `harvest_id`, `category`, `subcategory`, `negative`.

From [negative-grain-balance](../../../../../docs/product/features/negative-grain-balance.md): AC-11 (negatives listed by default, `negative=true` filter, "Saldos negativos"), AC-12 (the net sums that the dashboard shows, see `screens/home/dashboard.md`), AC-4 (an entry on a negative balance simply adds to it). US-2 and US-4.

## Questions

Q4 (sacas primary), Q19 (names by ids), Q23 (filter own stock), Q26 (totals per filter), board questions 12 (average cost unit) and 21 (hide zero balances).
