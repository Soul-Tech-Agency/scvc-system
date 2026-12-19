# Posição da safra

**Route:** `/comercial/posicao-da-safra` (the harvest in `?safra={id}`) · **Layout:** App · **Users:** the owner or manager (what did we buy and sell this harvest, at what prices, what is uncovered, whose grain is in the silo), the grain buyer and the financial clerk (check the unpriced operations); read-only for everyone, the only action is "Fechar safra" · **Permission to open:** owner or `finance_report:read`; the list of owners needs `stock_balance:read`; "Fechar safra" needs `harvest_closing:create`; the harvest picker needs `harvest:read` · **Company kinds:** grain merchant; a farm has the read-only version, `harvest-position-farm.md` (same route)

Rules: `backend/crates/finance/docs/harvest-position.md` (The position, Usecases, Routes), `backend/crates/finance/docs/board-price-and-settings.md` (Settings: the sócios), `backend/crates/finance/docs/contracts.md` (Contract: `delivered`), `docs/product/features/harvest-position.md` (#21, slices 1 and 2) and `docs/product/features/harvest-close.md` (the closing mark, AC-15 of the position). Contract: `GET /finance/reports/harvest-position`; the operation id follows the module's pattern (`finance_harvest_position_get`) and is confirmed when the backend is built. Patterns: `design-system.md` 3.5, 6.2, 6.6, 6.7, 6.8, 6.9, 6.12, 7.1, 7.2, 8, 9; 6.24 (harvest figures, `HarvestProductFigures`, detailed below).

## Purpose

The owners follow each harvest in a spreadsheet: how much was bought and sold, at what average prices, the gain per saca, how much of what was sold is still uncovered, and whose grain is in the silo. This page puts those figures together, live, for one harvest at a time. One job: **read the harvest's result and say what is missing**; the way to change any number is the purchases, sales, contracts, and the stock (each figure links to its list).

The page is built to be read in the order the owners ask:

1. How much did we buy and sell, and what is the gain per saca? (the result)
2. Is what I sold covered? (the coverage)
3. Whose grain is in the silo? (the owners, slice 2)

Opening the page writes nothing. When the harvest has a closing (#32), the page still shows the live figures and says that the closing exists, with the way to it (AC-15).

## Layout

Desktop, the harvest of the feature's example (Soja 2025/26, one product, not closed):

```
+------------------------------------------------------------------------------+
| Posição da safra                                         [ Fechar safra ]    |
| O que a companhia comprou e vendeu na safra, a que preço e de quem é o grão  |
| no silo. Os números são de agora.                                            |
|                                                                              |
| [ Safra: Soja 2025/26 v ]                       Atualizado às 14:32 [Atualizar]|
|                                                                              |
| Soja                                                                         |
| +--------------------------------------------------------------------------+ |
| |                          Quantidade              Preço médio             | |
| | Comprado                 4.000,00 sc             R$ 115,50 / sc          | |
| |                          240.000 kg                                      | |
| | Vendido                  3.000,00 sc             R$ 120,00 / sc          | |
| |                          180.000 kg                                      | |
| |--------------------------------------------------------------------------| |
| | Ganho por saca                                   R$ 4,50 / sc            | |
| | Resultado bruto          R$ 13.500,00                                    | |
| | Calculado sobre 3.000,00 sc: o grão que a companhia comprou e vendeu.    | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Cobertura das vendas                                                         |
| +--------------------------------------------------------------------------+ |
| | A entregar em contratos de venda                          2.000,00 sc    | |
| | Estoque da companhia na safra                             1.000,00 sc    | |
| | A receber em contratos de compra                            500,00 sc    | |
| |--------------------------------------------------------------------------| |
| | [Faltam 500,00 sc para cobrir as vendas]   2.000,00 − (1.000,00 + 500,00)| |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| De quem é o grão no silo                                                     |
| +--------------------------------------------------------------------------+ |
| | Da casa                                                                  | |
| |   Estoque da companhia                                  1.000,00 sc      | |
| |   Marco Antonio Martins Ramos                          20.210,00 sc      | |
| |   Carlos Ribeiro da Silva Neto                         15.351,00 sc      | |
| |   Total da casa                                        36.561,00 sc      | |
| | Terceiros                                                                | |
| |   João da Silva                                           800,00 sc      | |
| |   Pedro                                                 1.200,00 sc      | |
| |   Total de terceiros                                    2.000,00 sc      | |
| |--------------------------------------------------------------------------| |
| | Total no silo                                          38.561,00 sc      | |
| +--------------------------------------------------------------------------+ |
| Da casa: a companhia e os sócios. Mudar os sócios                            |
|                                                                              |
| Os preços são brutos: antes do Funrural e sem frete, secagem nem comissões.  |
| O resultado usa as médias exatas, por isso pode diferir em centavos da conta |
| feita com as médias mostradas.                                               |
+------------------------------------------------------------------------------+
```

`max-w-3xl` (the tables are narrow; the page reads like the sheet). The primary button is the page's only one and shows only when the harvest has a product to keep, is not closed, and the member holds `harvest_closing:create`.

Same harvest, closed and with unpriced operations (what changes):

```
| Posição da safra                                                             |
| [ Safra: Soja 2025/26 v ]                       Atualizado às 14:32 [Atualizar]|
|                                                                              |
| (i) Safra fechada em 30/04/2026  [Parcial]                                   |
|     Os números desta página são de agora. O fechamento guarda os de          |
|     30/04/2026.                                      [ Ver o fechamento ]    |
|                                                                              |
| Soja                                                                         |
| | Comprado                 4.200,00 sc             R$ 115,50 / sc          | |
| |   (!) 200,00 sc sem preço, fora da média   Ver compras sem preço          | |
| | Vendido                  3.300,00 sc             R$ 120,00 / sc          | |
| |   (!) 300,00 sc sem preço, fora da média   Ver vendas sem preço           | |
```

Harvest with two products (AC-10): a summary row opens the page, then one block per product, in the API's order (by name):

```
| Total da safra                                                               |
| Comprado 7.000,00 sc   ·   Vendido 5.500,00 sc   ·   No silo 61.220,00 sc    |
|                                                                              |
| Soja convencional                                                            |
| ...                                                                          |
| Soja transgênica                                                             |
| ...                                                                          |
```

The summary row exists only with two or more products (with one, the block says the same thing). "No silo" is left out when the member cannot see the owners.

Phone (360 px): the title, the picker, "Atualizado às 14:32" with "Atualizar" at 44 px, and "Fechar safra" full width (the page's one primary button) come first. Each table becomes blocks of labelled pairs: "Comprado" as a heading with "4.000,00 sc" and "240.000 kg" on two lines, "Preço médio R$ 115,50 / sc" under them, the unpriced line below in its own row with the link at 44 px; "Ganho por saca" and "Resultado bruto" as the last pairs; the coverage as three pairs and the status line under them (the status badge on its own line, the formula under it); the owners as a list: the group as a heading, one row per owner (name left, quantity right), the group total in `font-medium`.

## Components

`PageHeader`, `FilterBar` (`HarvestSelect` in its required mode, below), `Button`, `Alert`, `Badge` (6.9), `Table` (not `DataTable`: no paging and total rows), `Money`, `Quantity` (sacas first, kilos under, 7.2), `LabeledValue`, `Empty`, `Skeleton`, `Spinner`, `RequirePermission`, `HarvestProductFigures` (local to `features/finance`, 6.24), `OwnersBalances` (local; the owners table, 6.24).

**`HarvestSelect`, required mode** (the rule is in 6.12). Here a harvest is required (the API takes `harvest_id` and refuses a request without it), so the picker has **no "Todas as safras" option**. It lists the company's harvests of every crop, newest first (the API's order, `starts_on DESC`); each option shows the name and the period, as in 6.12. The page opens on the first one (the latest harvest) and writes it to the URL with `replace`, so the address always names the harvest being read and Back does not return to a page without one. A harvest that the URL names and the registry does not find is dropped and the default applies (as Q106 does for the lists).

**`HarvestProductFigures` (pattern 6.24, local to `features/finance`).** One product's figures of a harvest, in three groups, always in this order: the result, the coverage, and (optional) the owners. It is used by this page (live), by the closing form (the preview) and by the closing page (kept): the same words and the same layout in the three places, so the owner learns to read it once. Props: the product's figures, `mode` (`live`, `preview`, `kept`), whether the owners are shown, and whether the links to the lists are shown (`live` and `preview` only: in `kept` the numbers are a picture of a past day, and a link to a list of today would contradict them).

## The result (first group)

A `Table` with a hidden caption "Resultado de {produto} na safra {safra}". The first column is the label, the other two are numbers.

| Row | Quantidade | Preço médio | API field |
|---|---|---|---|
| Comprado | `Quantity` in sc, kilos under it | `Money` with `per="sc"`, or the text "sem compras com preço" | `bought`, `average_purchase_price` |
| (note under Comprado) | "{x} sc sem preço, fora da média" with the icon `AlertCircle` in `text-warning` and, in `live` and `preview`, the link "Ver compras sem preço"; absent when `bought_unpriced` is 0 | | `bought_unpriced` |
| Vendido | the same | `Money` with `per="sc"`, or "sem vendas com preço" | `sold`, `average_sale_price` |
| (note under Vendido) | "{x} sc sem preço, fora da média", link "Ver vendas sem preço" | | `sold_unpriced` |
| Ganho por saca | | `Money` with `per="sc"` and the minus sign when negative, or "sem vendas com preço" / "sem compras com preço" | `gain_per_sack` |
| Resultado bruto (bold, the largest figure of the block) | `Money`, or the same text as the gain | | `gross_result` |

- **The texts of a missing figure follow AC-8 and are by cause, never "—":** when `average_sale_price` is `null`, the sale price, the gain, and the result say "sem vendas com preço"; when `average_purchase_price` is `null`, the purchase price, the gain, and the result say "sem compras com preço"; with both missing, the purchase column says "sem compras com preço" and the sale column "sem vendas com preço", and the gain and the result say "sem preço de compra e de venda". A farm that sells its own grain (sales and no purchase) therefore sees its sold figures and the three texts, and nothing looks broken.
- **A loss** (AC-11): the gain and the result are written with the minus sign ("−R$ 5,50 / sc", "−R$ 5.500,00") in `text-destructive`, and the result row adds the badge `Prejuízo` (`destructive`, `TrendingDown`), so the sign is not the only signal.
- **The line under the result** (`text-sm text-muted-foreground`): "Calculado sobre {x} sc: o grão que a companhia comprou e vendeu." where {x} is the smaller of the two priced quantities (bought minus its unpriced, sold minus its unpriced), shown only when the result exists. It is display only: the figure above it is the API's.
- **A result too large** for the browser to keep exact (the API answers `null` for a result that does not fit) reads "Valor muito grande" (7.12).
- **"Sem preço" is shown apart** (the grain trader's story): the quantity counts in "Comprado" and "Vendido" and is named under it, and the averages leave it out. The link goes to the list already filtered: `/comercial/compras?safra={id}&produto={product_id}&situacao=pending&periodo=todos` (owner or `purchase:read`) and `/comercial/vendas?safra={id}&produto={product_id}&situacao=pending&periodo=todos` (owner or `sale:read`); without the permission the note has no link. The page `/comercial/compras` is "Compras" with two tabs, "Grão (produtores)" first and "Pedidos de compra"; these links open the first one, which is the default, so they carry no tab parameter.

## The coverage (second group)

A `Table` with a hidden caption "Cobertura das vendas de {produto}", then the status line.

| Row | Content | API field |
|---|---|---|
| A entregar em contratos de venda | `Quantity` in sc | `to_deliver` |
| Estoque da companhia na safra | `Quantity` in sc | `company_stock` |
| A receber em contratos de compra | `Quantity` in sc | `to_receive` |

The status line is the only place where `uncovered` is read, and it shows a badge, the sentence, and the sum in `text-muted-foreground`:

| `uncovered` | Badge | Sentence | The sum |
|---|---|---|---|
| above 0 | `warning`, `TriangleAlert` | "Faltam {x} sc para cobrir as vendas" | "{a entregar} − ({estoque} + {a receber}) = {x} sc" |
| below 0 | `info`, `Info` | "{x} sc sem destino" ({x} without the sign) | the same sum, which gives "−{x} sc" with the minus sign |
| 0 | `success`, `CheckCircle2` | "Coberto" | the same sum |

The sum is written so the owner can check it against his own sheet; it uses the API's three figures and the API's `uncovered`, never recomputed (the screen shows the sum as text of the figures it received). In `live` and `preview` the labels "A entregar em contratos de venda" and "A receber em contratos de compra" are links to the open contracts (`/comercial/contratos?tipo=sale&situacao=open&safra={id}&produto={product_id}` and `tipo=purchase`; owner or `contract:read`), and "Estoque da companhia na safra" to the balance (`/estoque/saldos?produto={product_id}&dono=companhia&safra={id}`; owner or `stock_balance:read`).

## The owners (third group, slice 2)

`OwnersBalances`: a `Table` with the hidden caption "De quem é o grão de {produto} no silo", grouped by `group`.

| Part | Content | API field |
|---|---|---|
| Heading row "Da casa" | a row-group header; below the table a line explains it (see below) | `group` = `house` |
| One row per owner | the owner's name, `Quantity` in sc with the kilos in parentheses (a single line cell, 7.2); "Estoque da companhia" for `owner_id` `null`; "Parceiro removido" in `text-muted-foreground` when the id is set and the name `null` | `owners[].owner_name`, `owner_id`, `quantity` |
| "Total da casa" (`font-medium`) | the sum of the group | `house_total` |
| Heading row "Terceiros" | | `group` = `third_party` |
| "Total de terceiros" | | `third_party_total` |
| "Total no silo" (bold, last row) | | `silo_total` |

- **The company's negative stock (#145, AC-16; N26 approved 2026-12-18; N25 redrafted 2026-12-19 to the owner's choice at the closing):** the company's own row stays in "Da casa" with its negative quantity ("−406,90 sc (−24.414,13 kg)", `text-destructive`, minus sign U+2212, hidden word "negativo:"); "Total da casa" is the net (the sócios' positive balances minus 406,90 sc); the company is **never** moved to "Devendo", which keeps only producers and sócios who owe, so "Total devendo" ignores it. "Total no silo" stays the net sum. When the company's row is below zero, a line under the table, in `text-muted-foreground` and with icon `TriangleAlert`, says N26 (PROPOSED; no mention of "Devendo", a group this page does not have): "O estoque da companhia está negativo: «Da casa» já desconta esse grão." (the line "Da casa: a companhia e os sócios." stays above it). Under "Cobertura das vendas", when `company_stock` is below zero, the line N25 (the first two sentences approved 2026-12-18; the third proposed by the PO and decided as Q-14 (a), 2026-12-19): "O estoque da companhia está negativo: saiu mais grão do que o estoque tinha. A conta acima já desconta isso. No fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada." Modes: `live` (this page): the whole text. `preview` (the closing form): the first two sentences only, because the choice is on the same screen, a few lines below (the PO allowed dropping the last sentence). `kept` (the stored closing page): **not drawn**; the negative did not necessarily become sobra (it did only on "Sobra técnica"), so the product's own block on `harvest-closing.md` says what was chosen (N33, N41). The position page is the cerealista's only (a farm's position, `harvest-position-farm.md`, has no company stock row), so N25 has no farm variant. The row "Estoque da companhia na safra" shows "−406,90 sc" with the same sign and hidden word; the sum reads "2.000,00 − (−406,90 + 500,00) = 1.906,90 sc" with the API's own figures, "Faltam 1.906,90 sc para cobrir as vendas" (never recomputed). Receiving capacity does not change. Before #145 neither line existed (the company never below zero). A farm's position page (`harvest-position-farm.md`) does not show the company's stock row, so it changes nothing; a farm's negative stock is seen in Saldos only (a farm has no closing; Q-7 (negco)).
- **Owners who owe (#72):** a third group "Devendo" with "Total devendo", and a net "Total no silo": see `inventory/negative-balance.md`, section 5.
- The order is the API's: the house first, the company first inside it, then by name. A group with no owner is left out with its total.
- **Under the table:** "Da casa: a companhia e os sócios." and, for an owner of the company, the link "Mudar os sócios" (`/financeiro/configuracoes#socios`). The sócios are a setting (`Settings.shareholder_ids`), so this line is where the person learns why Marco is "da casa" and João is "terceiros". When `house` has only the company's own balance and the member is an owner, the line adds "Nenhum sócio informado." with the same link, because a harvest whose sócios were never told shows their grain as third parties' (the settings are empty for every company until the owner fills them).
- **Without `stock_balance:read`** (AC-13) the group is absent (the API sends `owners` and the three totals as `null`), and in its place a single line in `text-muted-foreground`: "Quem tem grão no silo aparece para quem pode ver os saldos do estoque." The summary row of two products leaves "No silo" out. "Estoque da companhia na safra", which finance reads by itself, stays.
- Each owner's name is a link to `/estoque/saldos?produto={product_id}&dono={owner_id}&safra={id}` (`dono=companhia` for the company) in `live` and `preview`, with `stock_balance:read`.

## Contratos de sócios (shareholder-contracts AC-26 to AC-29)

A section of its own **after everything of the company's**, including the price notes at the bottom of the page. It is separated by a `Separator` and starts with its `h2` "Contratos de sócios". It is not part of `HarvestProductFigures`, so the closing form and the closing page do not get it.

```
| ---------------------------------------------------------------------------- |
| Contratos de sócios                                                          |
| Estes contratos são dos sócios e não entram nas vendas nem no resultado da   |
| empresa.                                                                     |
|                                                                              |
| Soja                                                                         |
| +--------------------------------------------------------------------------+ |
| | Contrato                    Contratado   Entregue    A entregar  Preço   | |
| | [Contrato de sócio] 004/2026  5.000,00 sc  1.200,00 sc  3.800,00 sc  R$ 121,00 / sc | |
| | Marco para Trading Y                                                     | |
| | [Contrato de sócio] 006/2026  1.000,00 sc  0,00 sc     —            R$ 119,50 / sc | |
| | Carlos para Trading Z  [Encerrado]                                       | |
| |--------------------------------------------------------------------------| |
| | Total de Soja               6.000,00 sc  1.200,00 sc  3.800,00 sc        | |
| +--------------------------------------------------------------------------+ |
```

- **Who sees it** (AC-27): the owner, or a member with `partner_contract:read` as well as the page's own permission. For anyone else the section is **absent**: no heading, no count, no line. The API sends `partner_contracts: null` then (ADR 0019 Decision 5).
- **The sentence under the heading** (AC-28, exact): "Estes contratos são dos sócios e não entram nas vendas nem no resultado da empresa."
- **One table per product,** in the API's order, captioned "Contratos de sócios de {produto} na safra {safra}" (hidden). Each product is an `h3`.
  - **Rows:** one per partner contract of the harvest, open and closed. The first column has the badge **Contrato de sócio** and the number (a link to the contract), then "{sócio} para {comprador}". A closed contract adds **Encerrado**, and its "A entregar" reads "—" with `title` "Encerrado: não entra no total a entregar.", because the total sums open contracts only, as the company's figure does.
  - **Figures:** "Contratado", "Entregue", "A entregar" in sc, and "Preço" per saca. When `delivered` is above `quantity`, "A entregar" reads "0,00 sc" with the badge **Entregue acima** (`title` "Entregue acima do contrato: {n} sc.", {n} = `delivered` − `quantity`; this answer has no `over_delivered`).
  - **The total row** "Total de {produto}" has the three quantities only, from the API's `totals` ("Contratado" and "Entregue" sum every contract; "A entregar" sums the open ones).
  - **No R$ total, no result, no margin** (AC-26). The company's figures above do not change, and nothing here is added to them (AC-20, AC-28).
- **Delivered** counts under the contract's harvest, even for a load posted in another harvest (AC-11). The owners group above keeps showing the sócio's balance as the stock has it (AC-21), so the two can differ, and that is expected.
- **None in the harvest** (with the permission): the heading, the sentence, and the line "Nenhum contrato de sócio nesta safra." in `text-muted-foreground`.
- **States:**
  - **Loading:** the section's skeleton is drawn only once the response says the member may see it, so it never flashes for others.
  - **Errors:** they are the page's.
- **Phone:** each contract is a block with the badge and the number, the names, then "Contratado", "Entregue", "A entregar" and "Preço" as pairs. The total is the last block, in `font-medium`.
- **Export and print** (AC-29): the page has no export today. A print or export added later follows the same visibility.
- **Data** (ADR 0019 Decision 5, `build/arch-partner-contracts` @ 7b30a0a8): `partner_contracts` inline on the same `GET /finance/reports/harvest-position`, no separate call: per product `{ product_id, product_name, contracts: [ { id, number, label, status, seller_id, seller_name, buyer_id, buyer_name, quantity, delivered, to_deliver, price_per_sack } ], totals: { quantity, delivered, to_deliver } }`, products by name and contracts by number; `[]` means the member may see the section and the harvest has none; `null` means the section is absent. The badge text is `label`.

## Filters

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Safra | "Safra: Soja 2025/26" | `HarvestSelect`, required mode; default the latest harvest | `safra` (the id) | `harvest_id` (required) |

Changing the harvest reads the position again and keeps nothing else (there is nothing else to keep). A polite status says "Posição de {safra} carregada." when the new harvest arrives.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page; change the harvest; Atualizar | reads the position. There is no polling: the position is read when the page opens, when the harvest changes, when the window regains focus (as everywhere), and when the person presses "Atualizar". The line "Atualizado às 14:32" is the time of the last read, in Brasília time | `GET /finance/reports/harvest-position?harvest_id=` → `{ harvest_id, harvest_name, closing, products, totals }`; `closing` is `{ id, closed_at, partial }` or `null`; each product has the figures of the tables above and, when the member may see them, `owners`, `house_total`, `third_party_total`, `silo_total`; quantities in grams, prices and money in cents. Owner or `finance_report:read` |
| Fechar safra | goes to the closing form for this harvest. Visible only when `closing` is `null`, the position has at least one product, and the member is an owner or holds `harvest_closing:create` | none; navigates to `/comercial/fechamentos-de-safra/novo?safra={id}` |
| Ver o fechamento | goes to the closing's page | none; navigates to `/comercial/fechamentos-de-safra/{closing.id}` |
| The links of the figures | open the purchases, sales, contracts, and balances already filtered | none |
| Mudar os sócios (owner) | goes to the settings, at the section of the sócios | none; navigates to `/financeiro/configuracoes#socios` |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the picker; skeleton of one block (a table of 4 rows, the coverage of 3 rows, the owners of 5 rows) |
| Loading, again (another harvest, "Atualizar") | the old blocks at `opacity-60`, `aria-busy`; the button shows `Spinner` and "Atualizando…" |
| Loaded | as in the layout |
| Closed harvest | `Alert` `info` under the picker: title "Safra fechada em 30/04/2026", the sentence "Os números desta página são de agora. O fechamento guarda os de 30/04/2026.", the badge `Parcial` beside the title when `closing.partial`, and the `outline` button "Ver o fechamento". "Fechar safra" is absent |
| Harvest closed and reopened before (slice 2) | `closing` is `null` (the position knows only the closing in force), and "Fechar safra" is back. Under the picker, a line in `text-muted-foreground`: "Esta safra já foi fechada e reaberta antes." with the link "Ver o histórico de fechamentos" (to the latest closing, which lists the others). The line shows when `GET /harvest-closings?harvest_id=&per_page=1` has a total above 0; the call is made only by a member with `finance_report:read` and a failure hides the line |
| Empty, the harvest has nothing | `Empty` with icon `ChartNoAxesCombined`, title "Nada nesta safra ainda", text "Quando você registrar compras, vendas ou contratos desta safra, ou guardar grão nela, a posição aparece aqui.", buttons "Registrar compra" (owner or `purchase:create`, goes to `/comercial/compras/nova`) and "Ver contratos" (owner or `contract:read`). "Fechar safra" is absent |
| Empty, the company has no harvest | `Empty` with icon `Sprout`, title "Nenhuma safra cadastrada", text "A posição é de uma safra. Cadastre a safra para começar.", button "Cadastrar safra" (owner or `harvest:create`, goes to `/estoque/safras/nova`) |
| Without `harvest:read` | the picker is replaced by "Você não tem permissão para ver as safras." When the URL names a harvest the page still loads it (the response carries `harvest_name`); without `safra` the page shows only that line |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| 404 `not_found` (the harvest was removed or is another company's) | `Not found` state (6.7) adapted: title "Safra não encontrada", text "Ela pode ter sido removida. Escolha outra safra.", button "Escolher outra safra" (drops `safra` from the URL, so the default applies) |
| No permission | `ForbiddenState` |
| Only part of the data (no `stock_balance:read`) | as described under the owners |
| Network failure on "Atualizar" | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the old blocks stay |
| Success | none: the page reads |

## Responsive

360 px as above. From 768 px the result table has its three columns; the owners table keeps two (name and quantity). The sticky header of a table is not used (the tables are short). Nothing scrolls sideways at 320 px.

## Accessibility

- `h1` "Posição da safra"; each product is an `h2`; the groups are `h3` ("Resultado", visually hidden, "Cobertura das vendas", "De quem é o grão no silo"); `<title>` "Posição da safra · {APP_NAME}".
- Real tables with hidden captions and `th scope`; the owners table uses row-group headers (`th scope="rowgroup"` for "Da casa" and "Terceiros"), and the totals are rows with `th scope="row"`.
- Every quantity carries "sc" (with `abbr`/`title` "saca de 60 kg" the first time) and every price "R$" and "/ sc". Negative values use "−" (U+2212), so a loss is a word and a sign, never color only. The coverage state is a badge with an icon and a word.
- "Atualizado às 14:32" is plain text; the harvest change and the "Atualizar" result are announced politely once ("Posição de Soja 2025/26 carregada."), never on every focus refetch.
- The unpriced note has an icon, text, and a link whose name says where it goes ("Ver compras sem preço").
- The "Fechar safra" button, when it shows, is the one `default` button; the focus returns to the "Safra" picker after a change of harvest.

## Acceptance criteria covered

From `docs/product/features/harvest-position.md`:

| AC | Where |
|---|---|
| AC-1, AC-2 (bought, sold, averages, gain, result) | the result group |
| AC-3 (the unpriced quantities apart, averages unchanged) | the notes under Comprado and Vendido, with the links |
| AC-4, AC-5, AC-9 (canceled, reverted, withheld, other harvests never count) | no interface: the API's rule; the page shows its figures |
| AC-6, AC-7 (to deliver, to receive, company stock, uncovered, "Faltam", "sem destino", "Coberto") | the coverage group |
| AC-8 (no priced sale or purchase) | the texts "sem vendas com preço" and "sem compras com preço" |
| AC-10 (two products, the harvest's totals) | one block per product and the summary row |
| AC-11 (a loss) | the minus sign and the badge `Prejuízo` |
| AC-12 (slice 2: Da casa, Terceiros, Total no silo) | the owners group |
| AC-13 (without `stock_balance:read`) | the line that replaces the owners |
| AC-14 (403, 404, `harvest_id` required) | `ForbiddenState`, the not-found state, and the required picker |
| AC-15 (a closed harvest) | the closed-harvest `Alert` and "Ver o fechamento" |
| AC-16 (reading writes nothing) | the page has no write call |

**Contratos de sócios** (AC-26 to AC-29 of `docs/product/features/shareholder-contracts.md`): the section above.

## Open points

- The rounding note at the bottom of the page ("o resultado usa as médias exatas…") is shown always, because the owners compare the page with a sheet that multiplies the rounded averages; if the owners find it noisy it can move into a tooltip-free `Collapsible` ("Como o resultado é calculado").
- A page that lists the closed harvests (`GET /harvest-closings`) is not designed: the position and its "Ver o fechamento" reach the closing of a harvest, and the closing page lists that harvest's other closings from slice 2. It can be added later as a section of the closing's route family.
- The operation id is confirmed when the backend is built; the response names (`products`, `totals`, `closing`) follow the module's doc.
- The grain trader's "unpriced" links assume the purchases and sales lists keep `situacao=pending` (they do today, `purchases.md`, `sales.md`).
