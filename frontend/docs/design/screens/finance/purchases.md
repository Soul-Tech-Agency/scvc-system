# Compras de grão

**Route:** `/comercial/compras` · **Layout:** App · **Users:** the grain buyer and the office clerk (registers and checks purchases, prices the ones that wait), the owner or manager (what was bought, at what price); read-only for anyone with only `purchase:read` · **Permission to open:** owner or `purchase:read`; the actions need `purchase:create`, `purchase:update`, and `movement:create` (estorno) · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Purchase, Purchase and Sale usecases), `backend/crates/finance/docs/board-price-and-settings.md` (BoardPrice), `backend/crates/finance/docs/stock-and-pricing.md` (A producer's grain is one balance, Registering a purchase, Pricing, Titles). Contract: `src/infra/http/purchase.rs` (`finance_purchase_*`). Patterns: `design-system.md` 6.1, 6.2, 6.9 (finance), 6.16 (attention strip), 7.1, 7.2, 7.4, 8.

## Purpose

The company buys grain that a producer already has in the warehouse. The purchase is registered in one step, with its price and, if the buyer wants, the parcelas of the conta a pagar; the grain then passes from the producer's balance to the company's own stock. The list shows every purchase with the producer, the product and harvest, the quantity, the price and where it came from (the lousa of the day or a contract), the value, and where it stands.

This list is the **first tab of "Compras"** (the second is "Pedidos de compra", `screens/procurement/purchase-requests.md`): both are drawn with a `SectionNav` under the page header, and this one is the highlighted tab, the main business (see "The tabs of Compras" in that spec). The nav is drawn only when the member may read both lists.

A purchase is never edited after it is priced and is never removed. A mistake is undone in the stock (`purchase.md`, "Como corrigir"). A purchase without a price waits (**Sem preço**) until someone defines it.

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Compras de grão                                                           [ + Registrar compra ]     |
| 23 compras                                                                                           |
| O grão que a companhia compra do produtor passa do saldo dele para o estoque da companhia, com o     |
| preço e a conta a pagar.                                                                             |
|                                                                                                      |
| (wheat) Grão (produtores)    (list) Pedidos de compra                                                |
| ========================                                                                             |
|                                                                                                      |
| (!) Compras que precisam de você                                                                     |
|     2 compras estão sem preço e ainda não geraram conta a pagar.               [ Ver compras ]       |
|                                                                                                      |
| [ Período: Últimos 30 dias v ] [ Produtor: Todos v ] [ Produto: Todos v ]                            |
| [ Safra: Todas v ] [ Situação: Todas v ]                                          Limpar filtros     |
| +--------------------------------------------------------------------------------------------------+ |
| | Compra                     Produto · Safra        Quantidade        Preço              Valor   Situação [..] | |
| |--------------------------------------------------------------------------------------------------| |
| | Ana                        Soja · Soja 2025/26    200,00 sc         R$ 121,00 / sc  R$ 24.200,00 [Precificada] | |
| | 10/03/2026                                        (12.000 kg)       Lousa R$ 120,00 + R$ 1,00 (contrato)    | |
| | João da Silva              Milho · Milho 2025     360,00 sc         R$ 61,00 / sc   R$ 21.960,00 [Precificada] | |
| | 09/03/2026                                        (21.600 kg)       Lousa R$ 59,00 + R$ 2,00                 | |
| | Marco                      Soja · Sem safra       100,00 sc         —               —            [Sem preço] | |
| | 08/03/2026                                        (6.000 kg)                                                  | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–20 de 23      Linhas por página [20 v]                          < Anterior 1 2 Próxima >           |
+------------------------------------------------------------------------------------------------------+
```

The first column has two lines: the producer's name as the link to the purchase, and the date below in `text-muted-foreground`. "Quantidade" has the sacas with the kilos under them (7.2, finance). "Preço" has the price per saca and, under it, where it came from: "Lousa R$ 120,00 + R$ 1,00" (the entry's price and the adicional), "Contrato 004/2026" (a fixed price; "Contrato de {parceiro}" when the contract has no number), or "Lousa R$ 120,00 + R$ 1,00 (contrato)" (a fixation of a contract a fixar); "—" while the purchase has no price.

Phone (360 px): the period and the situation inline; the other three filters inside a "Filtros" sheet. Each purchase is a list item:

```
+--------------------------------+
| Ana                          [..]|
| 10/03/2026                      |
| Soja · Soja 2025/26             |
| 200,00 sc (12.000 kg)           |
| R$ 121,00 / sc · R$ 24.200,00   |
| [Precificada]                   |
+--------------------------------+
```

## Components

`PageHeader`, `SectionNav` (the tabs of Compras), `FilterBar` (`PeriodFilter` with "Todo o período", `PartnerCombobox`, `ProductCombobox` for grain, `HarvestSelect`, `Select`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `Alert` (the attention strip, 6.16), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Quantity`, `Money`, `DateTime`, `DropdownMenu`, `ReverseMovementDialog` (`components/shared`), `Dialog` (the price, `purchase.md`), `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## The attention strip

Between the header and the filters (6.16), title "Compras que precisam de você", one line:

| Line | Shown when | Text | Button |
|---|---|---|---|
| Without price | the count is above 0 and the list is not already filtered to Sem preço | "{n} compras estão sem preço e ainda não geraram conta a pagar." ("1 compra está sem preço e ainda não gerou conta a pagar.") | "Ver compras" (sets `situacao=pending` and `periodo=todos`). **A part "A fixar" is not counted here** (it waits on the producer by design): the count is `status=pending&awaiting_fixation=false` |
| To fix (#130) | the count of parts "A fixar" is above 0 and the list is not already filtered to them | `info`: "{n} partes estão esperando a fixação do produtor." ("1 parte está esperando a fixação do produtor.") | "Ver partes" (sets `a_fixar=1` and `periodo=todos`) |

The count is `GET /purchases?status=pending&per_page=1` (reads `meta.total`).

## Filters

The default view is the last 30 days, newest `purchased_on` first, 20 per page (the API's order: `purchased_on`, `created_at DESC`, then `id DESC`).

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 30 dias" | the presets of 6.2 plus "Todo o período"; default Últimos 30 dias; on `purchased_on` | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included), not times |
| Produtor | "Produtor: Todos" | `PartnerCombobox`, first option "Todos os produtores" | `produtor` (the id) | `producer_id` |
| Produto | "Produto: Todos" | `ProductCombobox` limited to grain, first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Safra | "Safra: Todas" | `HarvestSelect` with "Todas as safras" first. There is **no "Sem safra" option**: this list takes `harvest_id` only (unlike the stock lists, Q17), so a purchase without a harvest is found by clearing the filter; Q76 asks for `without_harvest` | `safra` (an id) | `harvest_id` |
| Situação | "Situação: Todas" | Todas; Sem preço (`pending`); Precificadas (`priced`); Canceladas (`canceled`); Desfeitas (`reverted`) | `situacao` | `status` |
| (chip) Um contrato | "Só deste contrato: {número}" ("{parceiro}" when it has no number: the short form of `contract.md`, "How a contract is named") with an `X`, when opened from a contract | none | `contrato` (the id) | `contract_id` |
| (chip) Um ticket (#130) | "Só deste ticket: {código}" with an `X`, when opened from a ticket; no period (as the contract chip). Its name comes from the ticket query, never from the rows | none | `ticket` (the id) | `ticket_id` |
| A fixar (#130) | in "Mais filtros" (6.26): `Checkbox` "Só partes a fixar"; its chip "A fixar"; empty text "Nenhuma parte está esperando fixação." | off | `a_fixar=1` | `awaiting_fixation=true` (API need, below) |

A change in any filter goes back to page 1. "Limpar filtros" clears them and the chip and puts the period back to Últimos 30 dias. A page opened with `contrato` has no period. The chip is one button, named "Só deste contrato: {número} (remover filtro)" (Q90).

**A filter whose id the screen does not find** (an old link, a record removed): the list is still filtered by that id, and the closed control says so instead of "Todos": "Produtor: Parceiro não encontrado" or "Produto: Produto não encontrado" (shown only after the registry answers that the record does not exist, and only to a member who may read partners or products). The list then shows "Nada encontrado" with its "Limpar filtros", and "Limpar filtros" removes the id. An unknown `safra` is dropped from the URL without a message (Q106).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Compra | the producer's name as a link to `/comercial/compras/{id}` ("Produtor removido" when `producer_name` is `null`); below it `purchased_on` | left | `producer_name`, `purchased_on` |
| Produto · Safra | the product's name ("Produto removido" when `product_name` is `null`), then the harvest's name, "Sem safra" (`harvest_id` is `null`), or "Safra removida" (`harvest_id` is set and `harvest_name` is `null`) | left | `product_name`, `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos under it | right, `tabular-nums` | `quantity` |
| Preço | `Money` with `per="sc"`; below it the source in `text-muted-foreground`; "—" without a price. The source is read from the response: a spot price (`spot_price` present) is "Lousa {spot_price.board_price} + {spot_price.premium}"; a contract with a fixed price (`contract_pricing` is `fixed`) is "Contrato {contract_number}" ("Contrato de {contract_partner_name}" when `contract_number` is `null`); a contract a fixar is "Lousa {items[0].board_price} + {contract_premium} (contrato)" | right, `tabular-nums` | `items[0].price_per_sack`, `spot_price`, `contract_*` |
| Valor | `Money`: the gross value of the purchase; when taxes were withheld, a second line in `text-muted-foreground`, "A pagar R$ 29.511,00" (the net value the producer is paid) | right, `tabular-nums` | `value`, `net_value`, `withheld_value` (the second line only when `withheld_value` is above 0) |
| Ticket (#130 AC-7) | "Ticket {código}" as a link to `/balanca/tickets/{ticket_id}` (with `ticket:read`; plain text without it), or "Sem ticket" in `text-muted-foreground` (a purchase taken from the producer's balance, valid as always); the mark **Ticket estornado** (`warning`) with the line "Ticket estornado na balança: confira as compras deste ticket." when `ticket_alert` is set. From 1280 px; below that, a line under the date | left | `ticket_id`, `ticket_scale_code`, `ticket_alert` |
| Nota (#130 AC-10, `split-note-basis.md`) | `NoteCover` (6.28.6): "NF {número} · por sacas", "NF {número} · por ticket" or "Sem nota"; "—" for a Cancelada purchase. From 1280 px; below that, a line under the ticket | left | `note` |
| Situação | the badge of 6.9 (Sem preço, **A fixar** (`awaiting_fixation`: a part of a split on a contract a fixar, waiting for its fixação, no price and no conta a pagar), Precificada, Cancelada, Desfeita) | left | `status`, `awaiting_fixation` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

The menu button is named "Ações da compra de {produtor}".

| Item | Visible when | What it does |
|---|---|---|
| Ver compra | always | goes to `/comercial/compras/{id}` |
| Definir preço | owner or `purchase:update`, and the status is Sem preço (**not** a part "A fixar") | opens the dialog of `purchase.md` |
| Registrar fixação (#130) | owner or `purchase:update`, and the purchase is "A fixar" | opens `purchase-fixation-dialog.md` |
| Ver ticket (#130) | owner or `ticket:read`, and the purchase has a ticket | goes to `/balanca/tickets/{ticket_id}` |
| Ligar a um ticket / Desligar do ticket (#130 AC-8) | owner or `purchase:update`; the purchase is not Cancelada; "Ligar" when it has no ticket, "Desligar" when it has one | the dialogs of `purchase.md` |
| Ver conta a pagar | owner or `title:read`, and the purchase has one (`title_id` is not `null`) | goes to `/financeiro/contas-a-pagar/{title_id}` |
| Ver movimento | owner or `movement:read`, and the purchase has a movement (`stock_movement_id` is not `null`) | goes to `/estoque/movimentos/{stock_movement_id}` |
| Estornar compra | owner or `movement:create`, and the status is Precificada or Sem preço and the purchase has a movement | opens the `ReverseMovementDialog` (kind "purchase") of the purchase's movement |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=purchase&registro={id}` |

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar compra (`purchase:create`) | goes to `/comercial/compras/nova` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /purchases?page=&per_page=&producer_id=&product_id=&harvest_id=&status=&from=&to=&contract_id=&ticket_id=&awaiting_fixation=` (`finance_purchase_list`) |
| The attention strip | one count | `GET /purchases?status=pending&per_page=1` |
| Estornar compra | the stock's estorno | `POST /movements/{id}/reverse` (inventory, reverse movement; `movement.md`) |
| Limpar filtros | as above | same list call |

After a row action the list and the count are fetched again.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone). The strip's place stays empty until its count arrives |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (the default filters) | `Empty` with icon `ShoppingCart`, title "Nenhuma compra neste período", text "A compra de grão passa o grão do saldo do produtor para o estoque da companhia, com o preço e a conta a pagar. Escolha um período maior para ver mais.", buttons "Mudar o período" and (only with `purchase:create`) "Registrar compra" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma compra corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Error in the strip's count | the strip is not drawn; the list works |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os parceiros." (or "os produtos", "as safras"); the other filters keep working |
| Success of a row action | the toast of that action and the refreshed list |

## Responsive

360 px as above; the primary button "Registrar compra" goes under the title, full width. From 768 px the table shows its columns; between 768 and 1023 px "Quantidade" and "Valor" share one cell, and "Produto · Safra" goes under the producer's name.

## Accessibility

- Table `caption` "Lista de compras de grão"; the first column is the link; the situation is a word in a badge with an icon.
- Quantities carry their unit in the same text; `sc` has an `abbr`/`title` "saca de 60 kg" the first time it appears.
- The result count is announced politely after a filter changes; the strip is `role="status"`.

## Acceptance criteria covered

None directly (the list). The ACs about purchases are in `purchase-form.md` and `purchase.md`. Derived: `list` filters by `producer_id`, `product_id`, `harvest_id`, status, and a period; a purchase is never removed.

## Open points

- **#130 API needs:** the list takes `ticket_id` and `awaiting_fixation` (true/false) and every purchase answers `ticket_id`, `ticket_scale_code`, `ticket_alert`, `awaiting_fixation`, `fixed_on`, and `note` (ADR 0041 PS2 lists the first, third and fourth; the filter `awaiting_fixation` and the strip's second count are **not** in the ADR). Without the filter, the strip's second line is not drawn and the "Sem preço" count would include the parts "A fixar", which the PO should know (Q-5 of the report).
- Answered by the API as built: names, the contract summary, the conta, and the movement are flat fields of each purchase (Q34), `stock_movement_id` and `rejection_code` exist (Q37), and `contract_id` is a filter (Q36). The list gives **no total** (no `meta.totals`): a sum of `value` for the filter is not shown (Q35).
- A purchase with a canceled status can have been refused by the stock; the cause is shown on its page (`purchase.md`).
- The "Sem safra" filter is not offered by the API (Q76).
