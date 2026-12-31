# Harvest position and closing

The company's trading result of one harvest (what it bought from producers and what it sold, at what average prices) and the harvest's stock per owner, computed when asked; and the closing ("Fechar safra"), which keeps them as they were at that moment, with the sobra técnica.

## The position

**The grain merchant has no screen for it since 2026-12-24** (user, improvement round item 2; the farm keeps its own Posição da safra, which reads other routes): the route stays for the assistants and the integration keys. The closing is reached from Estoque > Safras.

`HarvestPositionUseCase`, `GET /finance/reports/harvest-position?harvest_id=` (`harvest_id` required): owner or `finance_report:read`. The harvest is one of the company's, not removed (`HarvestCatalog`; `not_found` otherwise). It answers one block per `Grain` product with a purchase, a sale, or a contract of the harvest, or a balance in it, and the harvest's totals. Nothing is stored.

What counts:
- **Purchases and sales:** those of the harvest (`harvest_id`) and the product that aren't `Canceled` or `Reverted`. Sales are both kinds: an exit from the company's own stock, and a `Sale` transfer to a producer (grain he buys to withdraw). An exit from a producer's balance (also a sócio's, see Settings in `docs/board-price-and-settings.md`) is a `Withdrawal`, never a sale.
- **Prices:** the items with a price of those purchases and sales, whatever their status, weighted by quantity: a price per saca is `Σ value × 60_000 / Σ quantity`. Gross: before the taxes withheld from the producer, and without freight, drying fees, commissions, or the cost of the payment terms, as the contracts' margin (see ContractLink in `docs/contracts.md`).
- **Contracts:** those of the harvest and the product that are open (no `closed_at`) and not removed, with their `delivered` as in Contract (`docs/contracts.md`), so the remainder is the contracts screen's.
- Purchases, sales, and contracts of another harvest or sem safra never count.

| Figure | pt-BR | How |
|---|---|---|
| `bought` | Comprado | the purchases' quantity |
| `bought_unpriced` | Sem preço | of it, the items without a price (`Pending` purchases) |
| `average_purchase_price` | Preço médio de compra | the purchases' priced items; `null` without any |
| `sold` | Vendido | the sales' quantity |
| `sold_unpriced` | Sem preço | of it, the items without a price |
| `average_sale_price` | Preço médio de venda | the sales' priced items; `null` without any |
| `gain_per_sack` | Ganho por saca | `average_sale_price − average_purchase_price`; negative is a loss; `null` when either is `null` |
| `gross_result` | Resultado bruto | the smaller of the priced quantities bought and sold × `gain_per_sack`: only grain both bought and sold makes a result; `null` when the gain is `null` |
| `to_deliver` | A entregar em contratos de venda | over the open sale contracts of the harvest, `quantity − delivered` when positive, taken from `ContractRepository::aggregate` (see below) |
| `to_receive` | A receber em contratos de compra | the same over the open purchase contracts |
| `company_stock` | Estoque da companhia na safra | the company's own balance of the product in the harvest (`StockDirectory.quantity` with no owner) |
| `uncovered` | Descoberto | `to_deliver − (company_stock + to_receive)`: positive, "Faltam {x} sc para cobrir as vendas"; negative, "{x} sc sem destino"; 0, "Coberto" |
| `owners` | Saldos por dono | every balance of the product in the harvest other than 0 (`StockDirectory.grain_balances`; a producer's balance may be negative, ADR 0013), with `owner_id` (`null` for the company), `owner_name`, `quantity`, and `group`: `house` (the company and the sócios) or `third_party` |
| `house_total`, `third_party_total`, `owing_total`, `silo_total` | Da casa, Terceiros, Devendo, Total no silo | `house_total` and `third_party_total` sum the positive balances of their group, `owing_total` the partners' negative ones (zero or less); the company's own negative balance is discounted from `house_total` and is never owing (user, 2026-12-17; one rule, `is_owing`, for the position and the closing); and `silo_total` is net: their sum |

- A contract by value (#149, `docs/contracts.md`) adds nothing to `to_deliver`, `to_receive`, or `uncovered`; its loads count in `bought` and `sold` as any other. What is left of the open ones is apart, in reais, with the number of contracts (`to_deliver_by_value`, `to_receive_by_value`, each `{ contracts, value }` in cents).
- `to_deliver` and `to_receive` come from the contracts aggregate (`ContractRepository::aggregate`, the open groups of the harvest; ADR 0011, decision B), the same definition as `to_move` in `GET /finance/reports/contracts-totals` (see Contracts totals in `docs/contracts.md`): one remainder, not two. Over-delivered, closed, and removed contracts add nothing. An equivalence test keeps it equal to the former per-contract loop. `receiving_capacity` is not changed: it values by fixation, and is a candidate for the same aggregate later.
- The averages and the gain are computed exactly and answered rounded half up to the cent (a negative gain, half away from zero). The result is computed from the exact averages in `i128` and rounded only at the end, so it may differ by cents from the product of the rounded figures; a result too large for a `BIGINT` is `null`, as a contract's `margin_total`.
- `owners` and its three totals come only for the owner or a member who also has `stock_balance:read` (`inventory`'s permission to see balances); otherwise they are `null`, as a title's `partner_payment_account` depends on `partner_payment_account:read`.
- The harvest's `totals` are `bought` and `sold` over its products, and `owing_total` and `silo_total` when the owners come. The closing stores the negative balances in its `owners` as history, with the same totals.
- The position carries `closing` (`id`, `closed_at`, `partial`) when the harvest has one (see The closing), `null` otherwise: the live figures and the closed ones are shown apart.

**Example.** Soja 2025/26, product Soja: purchases of 1.000 sc at R$ 114,00 (fixations of João's purchase contract a fixar of 1.500 sc) and 3.000 sc at R$ 116,00; sales of 1.500 sc at R$ 119,00 and 1.500 sc under sale contract V1 (`Fixed`, 3.500 sc at R$ 121,00); balances: the company 1.000 sc, Magno 18.430 sc and Clovito 13.275 sc (sócios), João 800 sc, Pedro 1.200 sc. The position: bought 4.000 sc at R$ 115,50; sold 3.000 sc at R$ 120,00; gain R$ 4,50 per saca; gross result 3.000 × 4,50 = R$ 13.500,00; to deliver 2.000 sc, to receive 500 sc, uncovered 2.000 − (1.000 + 500) = 500 sc ("Faltam 500,00 sc para cobrir as vendas"); da casa 32.705 sc, terceiros 2.000 sc, total no silo 34.705 sc.

## The farm's harvest position

A farm sees a read-only harvest position (decided by the user, 2026-10-26; see `docs/company-kinds.md`): how much of a safra it produced and how much it already sold by contract. The position above (purchases, sales, balances per owner, sobra) and the closing stay a grain merchant's. It has no route of its own: the screen composes two existing reads of the farm's company, so nothing in the backend changes; the balance at the cerealista is a third read, `inventory`'s `GET /stock-balances/at-grain-merchants?harvest_id=` (see Balance at a linked cerealista in `crates/inventory/docs/stock-balances.md`, and `docs/adr/0002-company-links.md` at the repository root).

| Figure | pt-BR | From |
|---|---|---|
| produced | Produzido | the safra's colheitas by the peso final: the sum of the rows' `sacks` in `GET /farming/reports/harvest?harvest_id=`, one row per plantio (`crates/farming/docs/costs-and-yield.md`) |
| contracted | Vendido em contrato | the farm's sale contracts of the safra not removed (`GET /contracts?kind=sale&harvest_id=`): the sum of their `quantity` |
| fixed | Fixado | of them, `fixed` (a `Fixed` contract counts its whole quantity) |
| delivered | Entregue | of them, open and closed, the sum of `delivered` |
| to deliver | A entregar | of the open ones, the sum of `quantity − delivered`, when positive |
| closed rest | Encerrado sem entregar | of the closed ones, the sum of `quantity − delivered`, when positive; stays in contracted; shown only when it reads above 0,00 sacas |
| to sell | A vender | produced − contracted; below 0 shown as sold above the production |

**Delivered and to deliver (user, 2026-11-27, Phase 0 review, row P-057 answered NO; backlog #114):** the position separates "Entregue" from "A entregar", and a closed contract never inflates "Vendido em contrato" as still to deliver. The rejected provisional rule (Maestro, 2026-10-26: "Vendido em contrato" counts every sale contract not removed, closed ones included, summed over every page in the frontend) no longer stands. Decided by the user, 2026-12-27: "Entregue" is the contracts' `delivered`, the sales recorded on the farm's contracts (not the cerealista's tickets); "A entregar" sums `quantity − delivered`, when positive, of the open ones; a closed contract's undelivered part stays in "Vendido em contrato", is shown apart as "Encerrado sem entregar", and never returns by itself to "A vender". Spec: `docs/product/features/harvest-position-delivered.md` (at the repository root).

- **The balance at the cerealista** ("Saldo na cerealista", backlog #61, decided 2026-10-27): the farm's partner record's grain balance in each cerealista linked to the farm (see `crates/party/docs/company-links.md`), read only by a member of both companies; nothing of the cerealista's is written or shown besides it. Per linked cerealista: the partner's balance of the cerealista's grain products of the safra's crop, in the cerealista's harvests of the same crop whose dates overlap the safra's (and the same season when both have one), each shown by name, in sacas of 60 kg from the final weight, then the total of every cerealista; no matching harvest shows 0 and "Sem safra correspondente em {cerealista}.". The reader needs, in the cerealista, owner or `stock_balance:read`; without it the block reads "Para ver o saldo em {cerealista}, peça acesso ao dono." A barter contract counts its whole quantity in contracted. Spec: `docs/product/features/farm-balance-at-grain-merchant.md` (at the repository root).
- A farm member sees it with `field_cost:read` (or as owner) for the produced and `contract:read` for the contracts; one without either sees that block as unavailable.

## The sobra técnica

The grain that goes out beyond what the ledger held. The stock takes each delivery's final weight, after the scale's discounts (see Stock in `crates/weighing/docs/stock.md`), and those discounts take more than the grain really loses, so when the silo empties more grain leaves than the ledger has. An exit of the company's own stock beyond its balance is refused (`insufficient_stock`; a producer's grain balance may go negative, ADR 0013) and waits in `weighing` as `Rejected`: those loads are the sobra, already gone to their buyers. The company's own balance may already be below zero (a correction, an undone entry, or older data): that also counts, below.

- **Proposed at the closing, per product:** the company's own-stock outbound tickets refused for lack of balance (`TicketDirectory.refused_own_stock_exits`): not removed, not a pesagem avulsa, of the product, with the closed harvest chosen or no harvest, weighed from the start of the harvest's `starts_on` (Brasília, from `HarvestCatalog`) to the closing. The owner may leave any of them out (a load of the next harvest, a typing mistake); those stay refused. One refused for its closed month that may redo a ticket deleted at the scale, still in the stock and not reviewed, is not proposed, and the preview counts it in `tickets_in_review`, shown on the screen with a link: it stays refused in `weighing` until a person reviews the old one (`crates/weighing/docs/scale-removals.md`, A closed month). The preview also counts, in `tickets_awaiting_approval` (`TicketDirectory.manual_tickets_awaiting_approval`), the tickets typed by hand that wait for approval: the ones that chose the harvest, and the ones without a harvest, of its grains, weighed in the same period. The screen says it with a link, and nothing is blocked; who confirms isn't asked again. Before `weighing` turns `MANUAL_APPROVAL_ACTIVE` on, the count of the ones without a harvest must stop at the harvest's last day: one weighed later is approved by the harvest of its own day, without reopening this one, and the sentence of the screen would be wrong for it.
- **The sobra** = the tickets' quantities (their final weight) minus the company's own balance of the product in the harvest, when positive; 0 otherwise. Nothing is typed. An own balance below zero adds: that grain also went out beyond what there was, so it is one quantity and one choice per product, also with no refused load.
- **The choice, for every grain (user, 2026-12-30; replaces "soybean has no sobra" of 2026-12-29).** When the closing's own maths gives more than 0, whoever closes says, per product, what it is (`ClosingInput::beyond_stock`); nothing is preselected and without a choice the harvest doesn't close. **`technical_surplus`** ("Sobra técnica"), only the owner: it enters the result without money or grain coming in. The quantity becomes the sobra, at its price, and the included loads are posted again. **`missing_entry`** ("Cobrir com entrada"), anyone who may close: no sobra, no price asked (one sent is ignored), nothing recorded in the stock; the quantity is kept as `missing_quantity`, the included loads stay refused, none is posted, and a negative balance stays. The request carries the quantity whoever closes saw (`beyond_stock_quantity`, the loads left out not counted; absent, 0): when the server computes another one, because a load was refused or stopped being refused or the stock changed since the preview, nothing is saved, 422 on `products.<index>.beyond_stock`, and the screen shows the new figures and asks again. At 0 there is no choice: the included loads fit in the stock and are posted again. Each load not posted is kept in the closing only to name it, with `refused` `LacksEntry` (included, beyond the stock) or `LeftOut`: it stays refused and without a sale, isn't in `HarvestClosed`, isn't a commercial link of the ticket, doesn't depend on its month being open, and a closing after a reopening proposes it again. A product of the harvest's crop (`ProductCatalog.grains_of_crop`) with only refused loads, and no purchase, sale, open contract or balance, has its line in the closing too, with every figure 0. A manual ticket isn't accepted while the harvest is closed, so its way out is to reopen, record the entry and close again. Closings kept earlier are not touched.
- **Its value** = the sobra at the price per saca the owner types at the closing, starting with the lousa in effect then (to change, user directive 2026-11-26, #97: the lousa of the closing date is prefilled, and another price needs "Negociar preço"; see A price different from the lousa in `docs/stock-and-pricing.md`; spec `docs/product/features/lousa-suggested-price.md`, at the repository root); the money the company really gets comes from the sales of its tickets. **Never 0 (user, 2026-11-27, Phase 0 review, row P-053 answered NO; backlog #113, built in code, not verified):** a closing without a lousa in effect on the closing date never values the sobra at 0: the preview values no sobra, and answers `null` in `total_result` and `totals.total_result` while a product has grain beyond the stock, whose choice changes them, and the close requires the lousa of the closing date or a typed price above 0 for every product with a sobra (as `surplus_price_per_sack` already requires). The rejected provisional rule (night mode, 2026-10-25: "no price, value 0" in the preview) no longer stands. Spec: `docs/product/features/harvest-closing-surplus-price.md` (at the repository root).
- **In the stock:** the closing publishes `HarvestClosed` when it took tickets or has a sobra (one from a negative balance alone has no tickets). `inventory` records each product's sobra above 0 as an adjustment of the company's own stock in the harvest (see A harvest's sobra técnica in `crates/inventory/docs/tickets-and-purchases.md`) and answers `HarvestSurplusRecorded`, upon which `weighing` reposts the tickets in the closed harvest; they then become exits of the company's own stock and sales to their buyers, like any other (see Applying a movement in `docs/stock-and-pricing.md`). With `HarvestSurplusRejected`, the sobra is marked `Rejected` with the code, the tickets stay refused, and the owner records it by hand.
- An exit refused after the closing isn't in it; the owner records it by hand with an adjustment, or reopens the closing and closes again.
- **After a reopening**, the sobra stays: its adjustment and the sales of its tickets physically happened. A new closing of the harvest carries, per product, the sobra the reopened closings recorded (the sum of their own `surplus_quantity` and `surplus_value` whose `surplus_status` is `Recorded`), shown as "Sobra já lançada" and never recorded again; the proposal leaves out the tickets of those closings, and only loads refused since make a new sobra. The tickets of a reopened closing whose sobra was `Rejected` are proposed again.

## The closing

### HarvestClosing

What a harvest's position was when the owner closed it, kept and never recomputed.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| harvest_id | `Uuid` | a harvest of the company, not removed (`HarvestCatalog`); at most one closing not reopened per harvest (`harvest_already_closed`) |
| closed_at | `DateTime<Utc>` | the moment of the closing; may be before the harvest's `ends_on` (the screen asks to confirm) |
| closed_by | `Uuid` | the user who closed it |
| partial | `bool` | true when a product had purchases or sales without a price at the closing |
| reopened_at | `Option<DateTime<Utc>>` | set by `reopen`; a reopened closing stays as history |
| reopened_by | `Option<Uuid>` | the owner who reopened it |
| reopen_reason | `Option<String>` | why it was reopened, required by `reopen`: at least 10 characters after trimming (user, 2026-12-29), 500 being only a technical ceiling against abuse, not shown on the screen; reasons saved earlier with fewer stay readable (`DomainError::Invalid` with field `reason`), line breaks allowed |
| products | `Vec<ClosingProduct>` | one per product of the position: its figures as they were (`bought` to `uncovered`), the sobra carried from reopened closings (`carried_surplus_quantity`, `carried_surplus_value`, 0 for none), and its own new sobra: `surplus_quantity` (grams, 0 for none), `surplus_price_per_sack` (cents, greater than 0; only with a sobra), `surplus_value`, `surplus_status` (`Requested`, `Recorded`, or `Rejected`; `None` without a sobra), `surplus_movement_id` (the adjustment, once recorded), and `surplus_rejection_code`; and `missing_quantity` (grams beyond the stock left to cover with an entry, 0 when nothing went beyond it; `None` when they became a sobra, and for closings kept before it existed) |
| owners | `Vec<ClosingOwner>` | each owner's balance per product in the harvest, as before the sobra: `product_id`, `owner_id` (`None` = the company), `quantity`, and `group` (`house` or `third_party`, by the sócios at the closing) |
| tickets | `Vec<ClosingTicket>` | the sobra's tickets, copied at the closing: `ticket_id`, `product_id`, `quantity` (grams), `second_weighing_at`, `customer_id` (the buyer, if any), and `refused` (`LacksEntry` or `LeftOut`, `None` for a load posted again) |

Computed in `get` and `list`: `outdated` (below), `status` (`closed`, the closing in force, or `reopened` once `reopened_at` is set) and `total_result`, the products' `gross_result` plus their `carried_surplus_value` and `surplus_value` ("Resultado total"), over the parts that exist; in the preview it is `null` while a product has grain beyond the stock (see The sobra técnica). A kept closing always has the price of its sobra (a `CHECK`), so its figures are the ones saved. The carried sobra counts in the total of the closing in force because its sales enter "Vendido" but the gross result counts only the sacas both bought and sold: without it, the harvest's result in force would lose the sobra's value.

The closing refuses only what a person does by hand in four cases, until it is reopened: a purchase (`POST /purchases`, of any price or by contract, so the fixação of a purchase contract too; see Registering a purchase in `docs/stock-and-pricing.md`), a withdrawal of a partner's grain (EST-P6, user, 2026-12-29; `crates/inventory/docs/movements.md`, Closed harvests), the undoing of a movement typed by hand, and a manual ticket dated in the harvest. Everything else of a closed harvest is accepted as before: scale tickets, sales, contracts, the fixações of sale contracts, and the entries, losses, adjustments and corrections typed by hand; and the position keeps showing the live figures.

**An outdated closing** (FEC-P4, user, 2026-12-29: "Deixar entrar e mostrar o aviso de desatualizado"). A closing in force is `outdated` when a movement of its harvest was recorded in the stock after `closed_at`, by the moment it was recorded and not its date: a scale ticket, an entry, a loss, an adjustment, a correction, a sale by transfer, a reversal, of any owner. What the closing itself causes doesn't count: its sobra (origin `HarvestClosing`) and the tickets it posts again (`refused` `None`); undoing one of those counts. `get` and `list` ask the stock each time (`StockDirectory.harvests_moved_since`); nothing is stored, and the kept figures never change. A reopened closing is never `outdated`. It only follows the stock: a price fixed later or a new contract doesn't mark it. A purchase registered moments before the closing marks it when its transfer reaches the stock after `closed_at`, although the purchase is already in the figures.

**Reopening** a closing (the owner, to redo the figures, e.g., after a purchase registered late or a sale fixed after the closing) marks it reopened and changes nothing else: the sobra and its sales stay in the stock and in `finance`, the closing stays as history, and the harvest can be closed again (see The sobra técnica, After a reopening). A closing whose sobra is still `Requested` can't be reopened until the stock answers.

### Value objects

- `SurplusStatus`: `Requested`, `Recorded`, or `Rejected`. Stored as `requested` / `recorded` / `rejected`.
- `OwnerGroup`: `House` (the company and the sócios) or `ThirdParty`. Stored as `house` / `third_party`.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| position | owner or `finance_report:read` | see The position |
| closing preview | owner or `harvest_closing:create` | `GET /harvest-closings/preview?harvest_id=`: what a closing would keep now, with the proposed tickets and the lousa in effect per product; writes nothing; a harvest with a closing not reopened answers 422 `harvest_already_closed`, as the close would |
| close | owner or `harvest_closing:create`; a sobra, the owner only | `CloseHarvestUseCase`, `POST /harvest-closings`: computes the position and the sobra at that moment (see The sobra técnica), saves the closing, and publishes `HarvestClosed` when it took tickets or has a sobra, in one transaction |
| closing get / list | owner or `finance_report:read` | `GET /harvest-closings?harvest_id=` answers every closing of the harvest, the one in force and the reopened ones, newest first (`closed_at DESC, id DESC`); filters: `harvest_id`, `status` (`closed` or `reopened`) |
| reopen | owner only | `ReopenHarvestClosingUseCase`, `POST /harvest-closings/{id}/reopen` with `{ reason }`: sets `reopened_at`, `reopened_by`, and `reopen_reason`; refused when already reopened (`harvest_closing_reopened`) or while its sobra is `Requested` (`harvest_closing_surplus_pending`); no event, nothing in the stock |
| apply_surplus_result | `System` only | `ApplyHarvestSurplusResultUseCase`, called by the `HarvestSurplusRecorded` and `HarvestSurplusRejected` subscribers: `Requested` → `Recorded` with each product's movement, or → `Rejected` with the code; any other state ignores the answer |

## Routes

- `GET /finance/reports/harvest-position?harvest_id=` answers `{ harvest_id, harvest_name, closing, products, totals }`, `closing` being the harvest's closing in force (not reopened), `null` when there is none; each product with `product_id`, `product_name`, and the figures of The position; quantities in grams, prices and money in cents. Products are ordered by name; owners by group (`house` first, the company first), then by `owner_name`.
- `POST /harvest-closings` takes `harvest_id` and `products`: for each product with proposed tickets or grain beyond the stock, `product_id`, `beyond_stock` (`technical_surplus` or `missing_entry`), `beyond_stock_quantity`, `surplus_price_per_sack` (with a sobra), and `excluded_ticket_ids` (the proposed tickets left out). Grain beyond the stock without one of the two choices answers 422 `invalid` on `products.<index>.beyond_stock` (`products` when the product isn't in the body); `technical_surplus` from who isn't an owner, 403. A product with a sobra and no price above 0 answers 422 `invalid` on `products.<index>.surplus_price_per_sack`; an excluded id that isn't a proposed ticket, 422 `invalid` on `products.<index>.excluded_ticket_ids`. A product given twice answers 422 `invalid` on `products.<index>.product_id` (the repeated one), and more than 100 products, 422 `invalid` on `products`.
- A closing carries `status`, `outdated`, `harvest_name`, `harvest_starts_on`, `harvest_ends_on` (`HarvestCatalog`), each product's `product_name`, `carried_surplus_quantity`, and `carried_surplus_value`, each owner's `owner_name` (`PartnerDirectory.names`), each ticket's `ticket_scale_code` (`TicketDirectory`), `second_weighing_at`, and `customer_name` (`PartnerDirectory.names`, `null` without a buyer or when `party` no longer finds him), `closed_by_name`, `reopened_at`, `reopened_by_name`, `reopen_reason`, and `total_result`. The preview has the same shape, without `id`, `status`, `outdated`, `closed_at`, and the reopening, plus each product's lousa in effect (`board_price_id` and `price_per_sack`, both `null` without one); its tickets are those proposed, so the owner tells a load of the next harvest from the sobra by its date and buyer.
- `owners` and its totals come, in the preview, the close's answer, and a closing, only for the owner or a member who also has `stock_balance:read`, as in the position; the closing always keeps them.
- `harvest_closing:create` alone lets a member open the preview and close (both answer the figures they keep), but not see the position or the closings afterwards, which need `finance_report:read`: the screens hide the position and the closings' history from him. The two are meant to go together.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `harvest_already_closed` | 422 | A safra {safra} já foi fechada em {dd/mm/aaaa}. Reabra o fechamento para fechar de novo. | close of a harvest that has a closing not reopened |
| `harvest_closing_reopened` | 422 | Este fechamento já foi reaberto em {dd/mm/aaaa}. | reopen of a reopened closing |
| `harvest_closing_surplus_pending` | 422 | O estoque ainda está lançando a sobra deste fechamento. Tente de novo em instantes. | reopen while the closing's sobra is `Requested` |

A purchase and a closing of the same harvest at the same moment: the purchase is saved before the closing or refused with `harvest_closing_in_force` (see Concurrency in `docs/integration.md`).

Two closings of the same harvest at the same moment: one is saved, the other answers 409 `conflict` (the unique index). A reopen and a close at the same moment follow the closing's `version`.

## Tables

| Table | Description |
|---|---|
| `finance.harvest_closings` | closings, with `version`; `reopened_at`, `reopened_by`, and `reopen_reason` nullable, set together (a `CHECK`); one closing in force per harvest: unique `(company_id, harvest_id)` `WHERE reopened_at IS NULL` |
| `finance.harvest_closing_products` | each closing's figures per product and its sobra; primary key `(closing_id, product_id)` |
| `finance.harvest_closing_owners` | the balances per owner; unique `(closing_id, product_id, owner_id)` with `NULLS NOT DISTINCT` (the company's own stock is `NULL`) |
| `finance.harvest_closing_tickets` | the sobra's tickets, with `second_weighing_at` and `customer_id`; primary key `(closing_id, ticket_id)` |
| `finance.harvest_closing_refused_tickets` | the loads a closing only names, the same columns with `left_out`; primary key `(closing_id, ticket_id)`; apart so that a version that doesn't know them never reads them as posted, and `ON DELETE CASCADE` from the closing |
