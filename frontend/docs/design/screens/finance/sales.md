# Vendas

**Route:** `/comercial/vendas` · **Layout:** App · **Users:** the grain buyer and the office clerk (price the sales that wait, check what was sold), the owner or manager (what was sold, to whom, at what price); read-only for anyone with only `sale:read` · **Permission to open:** owner or `sale:read`; the actions need `sale:update` and `movement:create` (estorno) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Sale, Purchase and Sale usecases, The stock and the money), `backend/crates/finance/docs/stock-and-pricing.md` (Applying a movement, Pricing, Items, Later, Titles). Contract: `src/infra/http/sale.rs` (`finance_sale_*`). Patterns: `design-system.md` 6.1, 6.2, 6.9 (finance), 6.16 (attention strip), 7.1, 7.2, 7.4, 8.

## Purpose

A sale is never typed. It is born from the stock: every exit of grain from the company's own stock (a scale ticket going out, in a grain merchant; an exit registered by hand, with or without a buyer) and every sale transfer to a producer (the grain he buys to withdraw more than he has) becomes a sale here, with the buyer the stock named. A sale to a producer is priced at once (the lousa in effect plus the acréscimo da retirada). Any other sale waits for a price: a price typed by the buyer, the price of a sale contract, or the prices of the contract's fixations.

So the list answers two questions, in this order: "Which sales are missing a price or a buyer?" and "What did we sell, to whom, for how much?" A sale without a price makes no conta a receber, which is why the page puts them first.

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Vendas                                                                                               |
| 31 vendas                                                                                            |
| Cada saída de grão do estoque da companhia vira uma venda aqui. A venda gera a conta a receber       |
| quando tem comprador e preço.                                                                        |
| Vendas   Retiradas da companhia                                                                      |
|                                                                                                      |
| (!) Vendas que precisam de você                                                                      |
|     4 vendas estão pendentes e ainda não geraram conta a receber.             [ Ver vendas ]         |
|                                                                                                      |
| [ Período: Últimos 30 dias v ] [ Comprador: Todos v ] [ Produto: Todos v ]                           |
| [ Safra: Todas v ] [ Situação: Todas v ]                                          Limpar filtros     |
| +--------------------------------------------------------------------------------------------------+ |
| | Venda                    Produto · Safra      Quantidade       Preço           Valor   Origem  Situação [..] | |
| |--------------------------------------------------------------------------------------------------| |
| | Empresa B                Soja · Soja 2025/26  600,00 sc        R$ 130,00 / sc  R$ 78.000,00 Ticket 48213 [Precificada] | |
| | 12/03/2026               (36.000 kg)                                                                       | |
| | Sem comprador            Milho · Milho 2025   450,00 sc        —               —       Ticket 48230 [Pendente]  | |
| | 11/03/2026               (27.000 kg)                                                                       | |
| | João da Silva            Soja · Soja 2025/26  100,00 sc        R$ 131,50 / sc R$ 13.150,00 Transferência [Precificada] | |
| | 10/03/2026               (6.000 kg)                                                                        | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–20 de 31       Linhas por página [20 v]                        < Anterior 1 2 Próxima >            |
+------------------------------------------------------------------------------------------------------+
```

The first column has two lines: the buyer's name as the link to the sale ("Sem comprador" in `text-muted-foreground` when the stock named none), and the date below. "Preço" is the price per saca when all the sold quantity has one price, "Vários preços" when the items have different ones (a contract a fixar), "Por fixação" with "{x} sc sem preço" under it while part waits for a fixation, and "—" when nothing is priced. "Valor" is the value of the priced part; a sale partly priced adds, under the value, "{x} sc sem preço". "Origem" says where the sale came from: "Ticket {código}" (a link to the ticket with `ticket:read`; a grain merchant only), "Transferência" (a sale to a producer), or "Saída manual".

Phone (360 px): the period and the situation inline; the other three filters inside a "Filtros" sheet. Each sale is a list item: the buyer as the link and the badge at the top, "Soja · Soja 2025/26" and the quantity below, the price and the value (no line while the sale has neither), the origin, and the contract last (no line where the table shows "—").

## Components

`PageHeader` (no primary button: a sale is never created here), `SectionNav` "Vendas · Retiradas da companhia" (the second tab is `company-withdrawals.md`), `FilterBar` (`PeriodFilter` with "Todo o período", `PartnerCombobox`, `ProductCombobox` for grain, `HarvestSelect`, `Select`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `Alert` (the strip, 6.16), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Quantity`, `Money`, `DateTime`, `DropdownMenu`, `Dialog` (the price, `sale.md`), `ConfirmDialog` (`simple`: cancelar venda of a transfer; an exit's is the `Dialog` of `sale.md`), `ReverseMovementDialog`, `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## The attention strip

Between the header and the filters (6.16), title "Vendas que precisam de você", one line:

| Line | Shown when | Text | Button |
|---|---|---|---|
| Pending | the count is above 0 and the list is filtered neither to Pendente nor to "Esperando você escolher o contrato" | "{n} vendas estão pendentes e ainda não geraram conta a receber." ("1 venda está pendente e ainda não gerou conta a receber.") | "Ver vendas" (sets `situacao=pending` and `periodo=todos`) |

The count is `GET /sales?status=pending&per_page=1` (reads `meta.total`).

## Filters

The default view is the last 30 days, newest `sold_on` first (the API's order: `sold_on`, `created_at DESC`, then `id DESC`), 20 per page.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 30 dias" | the presets of 6.2 plus "Todo o período"; default Últimos 30 dias; on `sold_on` | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included), not times |
| Comprador | "Comprador: Todos" | `PartnerCombobox`, first option "Todos os compradores" | `comprador` (the id) | `buyer_id` |
| Produto | "Produto: Todos" | `ProductCombobox` limited to grain, first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Safra | "Safra: Todas" | `HarvestSelect` with "Todas as safras" first. No "Sem safra" option: the list takes `harvest_id` only (Q76) | `safra` (an id) | `harvest_id` |
| Situação | "Situação: Todas" | Todas; Pendentes (`pending`; choosing it changes the period to "Todo o período", unless another one is chosen with it: what waits is usually old); Precificadas (`priced`); Canceladas (`canceled`); Desfeitas (`reverted`) | `situacao` | `status` |
| Peso fora de contrato (#121 AC-7, #159) | the last one of "Mais filtros" (6.26), as wide as two: "Peso fora de contrato: Todas as vendas" | Todas as vendas; **Esperando você escolher o contrato** (chip "Esperando escolha de contrato"): the loads of the bell's card "Cargas para escolher o contrato", without contract and without price, whose buyer has an open sale contract of that product and harvest. Only for the owner, or who has `sale:update` and `contract:read`, with the line `"Esperando você" são as cargas de cliente com contrato aberto, sem contrato e sem preço.` under the control; choosing it changes the period to "Todo o período", as Pendentes does. **Todas com peso fora de contrato** (chip "Com saldo não alocado"): the sales with `unallocated_quantity` above 0, not Canceladas (the API's rule). The other filters still apply | `escolher_contrato=1`; `nao_alocado=1`. With both, the first one is followed; without its permissions, it is ignored | `awaiting_contract=true`; `unallocated=true` |
| (chip) Um contrato | "Só deste contrato: {número}" ("{parceiro}" when it has no number: the short form of `contract.md`, "How a contract is named") with an `X`, when opened from a contract. It matches every sale with an active allocation to the contract (#121), so a split ticket shows in each of its contracts; the chip's name comes from the contract query (`GET /contracts/{id}`), never from the rows | none | `contrato` (the id) | `contract_id` |
| (chip) Um ticket | "Só deste ticket: {código}" with an `X`, when opened from a ticket | none | `ticket` (the id) | `ticket_id` |
| (chip) Um movimento | "Só deste movimento" with an `X`, when opened from a stock movement | none | `movimento` (the id) | `movement_id` |

A change in any filter goes back to page 1. "Limpar filtros" clears them and the chips and puts the period back to Últimos 30 dias. A page opened with `contrato`, `ticket`, or `movimento` has no period. Each chip is one button, named "{texto} (remover filtro)" ("Só deste contrato: 004/2026 (remover filtro)", Q90).

**A filter whose id the screen does not find** (an old link, a record removed): the list is still filtered by that id, and the closed control says so instead of "Todos": "Comprador: Parceiro não encontrado" or "Produto: Produto não encontrado" (shown only after the registry answers that the record does not exist, and only to a member who may read partners or products). The list then shows "Nada encontrado" with its "Limpar filtros", and "Limpar filtros" removes the id. An unknown `safra` is dropped from the URL without a message (Q106).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Venda | the buyer's name as a link to `/comercial/vendas/{id}`, or "Sem comprador" (`buyer_id` is `null`); a buyer the registry no longer finds (`buyer_id` set, `buyer_name` `null`) reads "Parceiro removido"; below it `sold_on` | left | `buyer_id`, `buyer_name`, `sold_on` |
| Produto · Safra | the product's name ("Produto removido" when `product_name` is `null`), then the harvest's name, "Sem safra" (`harvest_id` is `null`), or "Safra removida" (`harvest_id` is set and `harvest_name` is `null`) | left | `product_name`, `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos under it | right, `tabular-nums` | `quantity` |
| Preço | as described above: the price when every item has the same one; "Vários preços" when they differ; "Por fixação" with "{x} sc sem preço" under it while part waits; "—" when nothing is priced | right, `tabular-nums` | `price_per_sack`, `items[].price_per_sack`, `unpriced_quantity` |
| Valor | `Money` of the priced part; under it "{x} sc sem preço" when part waits (`unpriced_quantity` above 0) | right, `tabular-nums` | `value`, `unpriced_quantity` |
| Contrato (#121) | the sale's allocation status badge (approved 2026-12-01 17:40; the badges of `sale.md`, "Contratos"): **Alocada**, **Parcialmente alocada** (with "{x} sc fora de contrato" under it), or **Não alocada**, plus **Acima do contrato** when an allocation passed its contract; under the badge the contract numbers ("008/2026"; "007/2026 e 008/2026"; more than 2: "{n} contratos" with the numbers in the cell's `title` and hidden text; the partner's name for a contract without a number). "—" for a sale to a producer. With the filter "Esperando você escolher o contrato", the link **Escolher o contrato** under it (44 px high on phones; named "Escolher o contrato da venda de {data} para {comprador}"), to `/comercial/vendas/{id}/dividir`. From 1280 px; below that, the last line of the first column, left out where it would be only the "—" | left | `allocations[]`, `unallocated_quantity` |
| Origem | "Ticket {ticket_scale_code}" (a link, when `ticket_id` is set), "Transferência" (`movement_kind` is `transfer`), or "Saída manual" (`movement_kind` is `exit`, no ticket) | left | `ticket_id`, `ticket_scale_code`, `movement_kind` |
| Situação | the badge of 6.9 (Pendente, Precificada, Cancelada, Desfeita) | left | `status` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

The menu button is named "Ações da venda de {data} para {comprador}".

| Item | Visible when | What it does |
|---|---|---|
| Ver venda | always | goes to `/comercial/vendas/{id}` |
| Definir comprador e preço | owner or `sale:update`, and the status is Pendente | opens the dialog of `sale.md` |
| Dividir entre contratos (#121) | owner or `sale:update`, the status is Pendente or Precificada, and not a sale to a producer | goes to `/comercial/vendas/{id}/dividir` (`sale-split.md`) |
| Cancelar venda | owner or `sale:update`, and the status is Pendente; separated by a `Separator` | the dialog of `sale.md`, which asks what the grain left for when the sale came from an exit |
| Ver conta a receber | owner or `title:read`, and the sale has one (`title_id` is not `null`); a sale of a contract a fixar has none of its own (its value is in the fixations' contas), so it opens the sale's page, where they are listed | goes to `/financeiro/contas-a-receber/{title_id}` or to the sale |
| Ver ticket | owner or `ticket:read`, and the sale came from a ticket | goes to `/balanca/tickets/{id}` |
| Ver movimento | owner or `movement:read` | goes to `/estoque/movimentos/{movement_id}` |
| Estornar venda | owner or `movement:create`, and the sale came from a sale transfer (`movement_kind` is `transfer`), is Precificada and is not the charge of a grain debt | opens the `ReverseMovementDialog` (kind "sale") |
| Ver o histórico das dívidas | owner or `stock_balance:read`, and the sale is the charge of a grain debt (`grain_debt_charge`) | `/estoque/dividas-de-grao?aba=historico` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=sale&registro={id}` |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; page | changes the URL, then the query | `GET /sales?page=&per_page=&buyer_id=&product_id=&harvest_id=&status=&from=&to=&contract_id=&ticket_id=&movement_id=&unallocated=&awaiting_contract=` (`finance_sale_list`) |
| The attention strip | one count | `GET /sales?status=pending&per_page=1` |
| Definir comprador e preço, Cancelar venda | as in `sale.md` | `PATCH /sales/{id}`, `POST /sales/{id}/cancel` |
| Estornar venda | the stock's estorno | `POST /movements/{id}/reverse` |
| Limpar filtros | as above | same list call |

After a row action the list and the count are fetched again.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone). The strip's place stays empty until its count arrives |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (the default filters) | `Empty` with icon `BadgeDollarSign`, title "Nenhuma venda neste período", text "As vendas nascem sozinhas das saídas de grão do estoque da companhia: um ticket de saída da balança, uma saída manual ou uma venda a um produtor. Escolha um período maior para ver mais." (in a farm, which has no scale, without "um ticket de saída da balança"), buttons "Mudar o período" and (only with `movement:create`) "Registrar saída", which goes to `/estoque/movimentos/novo?tipo=exit` |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma venda corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Empty, "Esperando você escolher o contrato" with every period and no other filter | `Empty` with icon `CircleCheck`, title "Nenhuma carga esperando", text "Todas as cargas de clientes com contrato já têm contrato ou preço.", button "Limpar filtros". With a period or another filter, the filtered one, because it knows only of the loads in it |
| Empty, "Com saldo não alocado" | the filtered one with the text "Nenhuma carga de cliente tem peso fora de contrato no período e nos filtros escolhidos." (a load with a typed price is outside a contract too, and a sale to a producer is never in this list) |
| Empty, "Pendentes" | the same as the filtered one, with the text "Nenhuma venda está pendente no período e nos filtros escolhidos." |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Error in the strip's count | the strip is not drawn; the list works |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os parceiros." (or "os produtos", "as safras"); the other filters keep working |
| Success of a row action | the toast of that action and the refreshed list |

## Responsive

360 px as above. From 768 px the table shows its columns; between 768 and 1023 px "Quantidade" and "Valor" share one cell, "Origem" goes under the buyer's name, and "Preço" stays. The pager is the phone version on phones.

## Accessibility

- Table `caption` "Lista de vendas"; the first column is the link; the situation is a word in a badge with an icon; "Sem comprador" and "—" are text, with the hidden "não informado".
- Quantities carry their unit in the same text. The result count is announced politely after a filter changes; the strip is `role="status"`.

## Acceptance criteria covered

None directly (the list). Derived from `Sale`: a sale follows the stock's exit, with the buyer the movement named (it can be set while Pending); it is Priced when it has a buyer and every item has a price; sales are never created, removed, or edited after they are priced.

## Open points

- Answered by the API as built: flat names, the origin, and the items with each sale (Q34), and the filters `contract_id`, `ticket_id`, and `movement_id` (Q36). The list gives **no total** (no `meta.totals`): a sum of `value` is not shown (Q35). The "Sem safra" filter is not offered (Q76).
- The link back from a ticket's page (and from a stock movement's page) to its sale is now possible with `GET /sales?ticket_id=` and `?movement_id=`; adding it to `screens/weighing/ticket.md` and `screens/inventory/movement.md` is a change for those specs' owners, listed in the report of this pass.