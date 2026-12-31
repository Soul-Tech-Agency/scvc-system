# Compras de insumos

**Route:** `/financeiro/compras-de-insumos` · **Layout:** App · **Users:** the office clerk (registers the supplier's nota), the owner or manager (what was bought and what it cost); read-only for anyone with only `input_purchase:read` · **Permission to open:** owner or `input_purchase:read`; the actions need `input_purchase:create` and `movement:create` (estorno) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/input-purchases.md` (Input purchases, InputPurchase, InputPurchase usecases), `backend/crates/inventory/docs/tickets-and-purchases.md` (Input purchases), `backend/crates/inventory/docs/stock-balances.md` (Average cost), `backend/crates/inventory/docs/transfers-and-reversals.md` (Reversing a movement). Contract: `src/infra/http/input_purchase.rs` (`finance_input_purchase_*`). Patterns: `design-system.md` 6.1, 6.2, 6.9 (finance), 7.1, 7.2, 7.4, 8.

Who has `input_receipt:create` and not `input_purchase:read` sees the list without values: [input-purchase-receive.md](input-purchase-receive.md).

## Purpose

A purchase of supplies (diesel, fertilizer, seeds, parts) from a supplier, usually typed from the supplier's nota fiscal: the supplier, the items with their quantities and total costs, and how it is paid. In one step it enters the stock, with the cost that updates the average cost of each item, and it makes the conta a pagar to the supplier.

The list shows the purchases, newest first, with the nota, the items in short, the total, and the situation. A purchase of supplies is not edited or removed: a mistake is undone in the stock (`input-purchase.md`).

## Layout

```
+------------------------------------------------------------------------------+
| Compras de insumos                         [ + Registrar compra de insumos ] |
| 12 compras                                                                   |
| Diesel, adubo, sementes e peças que a companhia compra. Cada compra entra no |
| estoque com o custo e gera a conta a pagar ao fornecedor.                    |
|                                                                              |
| [ Período: Últimos 30 dias v ] [ Fornecedor: Todos v ] [ Produto: Todos v ]  |
| [ Situação: Todas v ]                                       Limpar filtros   |
| +--------------------------------------------------------------------------+ |
| | Compra                     Itens                       Total     Situação [..] | |
| |--------------------------------------------------------------------------| |
| | Posto Boa Estrada          Diesel S10                 R$ 12.000,00 [Registrada] [..] | |
| | 14/10/2026 · NF 123456                                                   | |
| | Agro Sul                   Ureia 46% e mais 1 item    R$ 22.000,00 [Registrada] [..] | |
| | 12/10/2026 · sem nota                                                    | |
| +--------------------------------------------------------------------------+ |
| 1–12 de 12                                                                   |
+------------------------------------------------------------------------------+
```

The first column has two lines: the supplier's name as the link to the purchase, and below it the date and "NF {número}" or "sem nota" in `text-muted-foreground`. "Itens" shows the first item's name and "e mais {n} itens" when there are more ("e mais 1 item" for one more; the full list is on the page).

Phone (360 px): the period and the situation inline; the other two filters inside a "Filtros" sheet. Each purchase is a list item: the supplier as the link and the badge at the top, the date and the nota below, the items, and the total last.

## Components

`PageHeader`, `FilterBar` (`PeriodFilter` with "Todo o período", `PartnerCombobox`, `ProductCombobox`, `Select`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Money`, `DateTime`, `DropdownMenu`, `ReverseMovementDialog` (`components/shared`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the last 30 days, newest `purchased_on` first (the API's order: `purchased_on`, `created_at DESC`, then `id DESC`), 20 per page.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 30 dias" | the presets of 6.2 plus "Todo o período"; default Últimos 30 dias; on `purchased_on` | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included), not times |
| Fornecedor | "Fornecedor: Todos" | `PartnerCombobox`, first option "Todos os fornecedores" | `fornecedor` (the id) | `supplier_id` |
| Produto | "Produto: Todos" | `ProductCombobox`, first option "Todos os produtos"; the purchases that have an item of that product | `produto` (the id) | `product_id` |
| Situação | "Situação: Todas" | Todas; Registradas (`registered`); Canceladas (`canceled`); Desfeitas (`reverted`) | `situacao` | `status` |

A change in any filter goes back to page 1. "Limpar filtros" clears them and puts the period back to Últimos 30 dias.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Compra | the supplier's name as a link to `/financeiro/compras-de-insumos/{id}` ("Fornecedor removido" when `supplier_name` is `null`); below it the date and the nota ("NF {número}", or "sem nota" when `invoice_number` is `null`) | left | `supplier_name`, `purchased_on`, `invoice_number` |
| Itens | the first item's product name ("Produto removido" when `product_name` is `null`) and "e mais {n} itens" ("e mais 1 item") | left | `items[].product_name` |
| Total | `Money`, the sum of the items' costs | right, `tabular-nums` | `total` |
| Situação | the badge of 6.9 (Registrada, Cancelada, Desfeita) | left | `status` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

The menu button is named "Ações da compra de insumos de {fornecedor}".

| Item | Visible when | What it does |
|---|---|---|
| Ver compra | always | goes to `/financeiro/compras-de-insumos/{id}` |
| Ver conta a pagar | owner or `title:read` | goes to `/financeiro/contas-a-pagar/{title_id}` (a purchase of supplies always has one) |
| Ver movimentos | owner or `movement:read` | goes to `/estoque/movimentos?origem=input_purchase&origem_id={id}` |
| Estornar compra | owner or `movement:create`, and the status is Registrada | opens the `ReverseMovementDialog` (kind "input_purchase") on one of the purchase's entries; with `INPUT_PURCHASE_UNDO_ASKS_REASON`, also without an entry (`input-purchase.md`), and only with `movement:read` |
| Ver pedido | the purchase is the expense of a purchase request (`purchase_request_id` is not `null`) and the member is an owner or holds `purchase_request:read` | goes to `/comercial/compras/pedidos/{purchase_request_id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=input_purchase&registro={id}` |

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar compra de insumos (`input_purchase:create`) | goes to `/financeiro/compras-de-insumos/nova` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /input-purchases?page=&per_page=&supplier_id=&product_id=&status=&from=&to=` (`finance_input_purchase_list`; `product_id` finds the purchases with an item of that product) |
| Estornar compra | the stock's estorno of the purchase's entries | `POST /movements/{id}/reverse` (inventory) |
| Limpar filtros | as above | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (the default filters) | `Empty` with icon `PackagePlus`, title "Nenhuma compra de insumos neste período", text "Registre aqui o diesel, o adubo, as sementes e as peças que a companhia compra. Cada compra entra no estoque com o custo e gera a conta a pagar.", buttons "Mudar o período" and (only with `input_purchase:create`) "Registrar compra de insumos" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma compra corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os parceiros." (or "os produtos"); the other filters keep working |
| Success of a row action | the toast of that action and the refreshed list |

## Responsive

360 px as above; the primary button goes under the title, full width. From 768 px the table shows its columns; between 768 and 1023 px "Itens" goes under the supplier's name.

## Accessibility

- Table `caption` "Lista de compras de insumos"; the first column is the link; the situation is a word in a badge with an icon; "sem nota" is text.
- The result count is announced politely after a filter changes.

## Acceptance criteria covered

None (no feature spec). Derived from `InputPurchase`: `list` filters by `supplier_id`, `product_id`, status, and a period by `purchased_on`; a purchase is registered with at least one item and a total above zero; it has no `update`, `remove`, or `purge`.

## Open points

- Names (the supplier, the category, each item's product with its category, sub-item, and unit) and the `total` come with each purchase (Q34 answered). The list gives no total of the filter (Q35).
- The row action "Ver movimentos" lists the purchase's entries through the stock's `origin` filter, whose value is the API's (`input_purchase`), as `GET /movements` takes it.

## Delivery

Shown while `input_receipts_active` of `GET /finance/settings` is `true`, and also with it `false` or missing when the list brings a purchase that waited for its goods (`awaits_delivery`) or `entrega` is in the address (AC-57). Otherwise the list is the one above, with no request besides the settings. With the switch off, a waiting purchase outside the period is only noticed when the period brings it.

- **Situação:** under the badge of a purchase Registrada and not undone, its `delivery` as text: "Falta receber", "Recebida em parte", "Recebida", "Recebida com diferença" (with `TriangleAlert`, `aria-hidden`), "Não recebida"; `null` shows none. On the phone, below the items.
- **Filter "Entrega":** "Todas" · "Falta receber" (also brings "Recebida em parte"). URL `entrega=falta`; API `pending_delivery=true`.
- **"Falta receber em {n} compras"** ("em 1 compra"), a link under the count of the list, over every purchase of the company (`meta.total` of `pending_delivery=true&per_page=1`). It opens the list with that filter, "Todo o período" and no other filter, and the focus goes to the title. Hidden with none, with the filter on, while it loads, and when its read fails.
- **Texts** (only while the switch is `true`): "Diesel, adubo, sementes e peças que a companhia compra. Cada compra gera a conta a pagar ao fornecedor e entra no estoque na compra ou na chegada."; empty: "Registre aqui o diesel, o adubo, as sementes e as peças que a companhia compra. Cada compra gera a conta a pagar e entra no estoque na compra ou quando chegar."
