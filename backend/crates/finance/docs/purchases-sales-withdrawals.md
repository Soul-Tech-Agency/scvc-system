# Purchases, sales, and withdrawals

A grain merchant's feature on the screens: see `docs/company-kinds.md`.

## The stock and the money

`finance` follows every stock movement through `inventory`'s `MovementRegistered` event. **The rules are in `docs/stock-and-pricing.md` (in this module): read it when working on purchases, sales, contracts, or fixations.** In short:

- A producer's grain is just his balance in `inventory`, never split by ticket: he can sell or withdraw up to what he has.
- A `Purchase` (the company buying a producer's grain) is registered here, in one step, with its price (the last lousa posted plus an adicional, a typed price, or the producer's purchase contract), the taxes withheld from it (such as the Funrural; see `docs/withholdings.md`), and, optionally, the installments of its payable, which is the net value. A fixation of a purchase contract a fixar is such a purchase: the grain becomes the company's when the producer fixes. `inventory` then moves the grain from the producer to the company's own stock with a `Purchase` transfer; if the producer no longer has it, the purchase is canceled.
- An exit from a producer's balance is a `Withdrawal`: he takes his own grain and pays the drying and cleaning fee per saca (`drying_cleaning_fee_per_sack`), a receivable.
- An exit from the company's own stock is a `Sale` to the movement's buyer: priced by a typed price (the buyer's) or by the buyer's sale contract, it generates the receivable (for a sale contract a fixar, one receivable per fixation).
- A transfer with purpose `Sale` (from the company's own stock to a producer) is also a `Sale`, to that producer: the grain he buys when he wants to withdraw more than he has, at the price typed with the movement or, without one, the last lousa posted (`BoardPrice`) plus `withdrawal_markup_per_sack` (EST-15, 2026-12-29).
- A transfer with purpose `Correction` is neither a purchase nor a sale: it only fixes whose grain it is.
- A reversal (of a ticket's movement, or of a `Purchase` or `Sale` transfer) cancels the withdrawal, sale, or purchase it undoes and removes its title.
- A purchase or sale without all its prices waits (`Pending`) and generates its title once the prices arrive.

## Entities

### Purchase

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| producer_id | `Uuid` | a partner of the company (`PartnerDirectory`) |
| product_id | `Uuid` | a `Grain` product of the company |
| quantity | `i64` | grams; greater than 0 |
| purchased_on | `NaiveDate` | not in the future; the day of `purchased_at` when there is one |
| purchased_at | `Option<DateTime<Utc>>` | the moment it was agreed (ADR 0057): not in the future, and of `purchased_on` in Brasília; never changes; `None` = time unknown, as in every purchase registered before it existed |
| harvest_id | `Option<Uuid>` | the `inventory` harvest the grain comes from; `None` = sem safra |
| spot_price | `Option<SpotPrice>` | the lousa entry it used (`board_price_id`, with its price copied into `board_price`) and the adicional (`premium`, typed, 0 when there is none), in cents per saca; not together with `contract_id` |
| contract_id | `Option<Uuid>` | a purchase contract of the producer for this product and this purchase's harvest (see Contract in `docs/contracts.md`); not together with a spot price |
| items | `Vec<PurchaseItem>` | one item once priced: `quantity`, `price_per_sack` (`None` while unpriced), `board_price_id` (the lousa entry, when the price came from the lousa: a spot price or a `ToBeFixed` contract), and `value` |
| producer_note | `Option<ProducerNote>` | whether it has the producer's note: `WithNote` (already here), `NoteToCome`, or `WithoutNote`, which holds no withholding; `None` = not answered, as in every purchase registered before the question existed or by a company with no active tax (see The producer's note in `docs/withholdings.md`) |
| withholdings | `Vec<PurchaseWithholding>` | the taxes withheld from it, each with its name and rate copied and its amount once priced (see `docs/withholdings.md`); the gross value is the items' value, and the net value, the gross minus the amounts |
| status | `CommercialStatus` | `Pending`, `Priced`, `Canceled`, or `Reverted`; once `Priced`, it has a payable (a title with this purchase as origin) for its net value |
| stock_movement_id | `Option<Uuid>` | the `Purchase` transfer that moved the grain, recorded when its `MovementRegistered` arrives; `None` until then |
| rejection_code | `Option<String>` | the code of the `PurchaseRejected` that canceled it, if any |

### Sale

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| movement_id | `Uuid` | the exit from the company's own stock |
| movement_kind | `MovementKind` | `Exit` (an exit from the company's own stock) or `Transfer` (a `Sale` transfer to a producer) |
| ticket_id | `Option<Uuid>` | the ticket, when the movement came from one |
| buyer_id | `Option<Uuid>` | starts as the movement's `counterparty_id`; can be set while `Pending` |
| product_id | `Uuid` | |
| quantity | `i64` | grams |
| sold_on | `NaiveDate` | the date of the movement's `occurred_at` |
| occurred_at | `DateTime<Utc>` | the movement's `occurred_at`, the moment whose lousa prices a sale to a producer |
| harvest_id | `Option<Uuid>` | the `inventory` harvest of the grain, from the movement; `None` = sem safra |
| price_per_sack | `Option<i64>` | a typed price (the buyer's); not together with `contract_id` |
| contract_id | `Option<Uuid>` | a sale contract of the buyer for this product and this sale's harvest (see Contract in `docs/contracts.md`) |
| items | `Vec<SaleItem>` | the priced portions: `quantity`, `price_per_sack` (`None` while unpriced), `fixation_id`, `board_price_id` (the lousa entry, for a sale to a producer priced at the lousa), and `value` |
| status | `CommercialStatus` | `Pending`, `Priced`, `Canceled`, or `Reverted`; once `Priced`, it has a receivable (a title with this sale as origin), except a sale of a `ToBeFixed` contract, whose value is in the receivables of the fixations that priced it |

### Withdrawal

A producer taking his own grain out of the warehouse. He pays only the drying and cleaning fee.

> **To change (user, 2026-11-27, not built, backlog #98):** the fee becomes variable by grain condition: a table per company and safra by moisture and impurity ranges (versioned, never retroactive, edited with its own permission); the rate is locked at each receipt from the measured moisture and impurity (a per-ticket override needs its own permission and a reason, audited), and the withdrawal is charged with the rates locked at receipt. Grain sold to the cerealista pays no fee. It replaces the hand-edited `fee_per_sack` below and the single `drying_cleaning_fee_per_sack`. Spec: `docs/product/features/drying-cleaning-fee-table.md` (at the repository root). Until built, the rules below stay.
>
> **The fee table's details (user, 2026-11-27, Phase 0 review, Q-F1 to Q-F7; 2026-12-03, Q-F8 to Q-F11, the warning):**
>
> | Item | Rule |
> |---|---|
> | Shape (Q-F1 (b)) | two scales summed: a drying rate per saca by moisture range plus a cleaning rate per saca by impurity range; a receipt's rate = its drying rate + its cleaning rate (rejected: one grid of moisture × impurity) |
> | No measured value (Q-F2 (b)) | a receipt whose ticket brought no measured value gets no rate: it waits as "sem taxa definida" until a member with `drying_fee_override:update` sets it (rejected: the lowest range's rate) |
> | Only one value measured (Q-F8 (a), 2026-12-03) | moisture measured and impurity missing, or the opposite: the **whole** receipt waits as "sem taxa definida", as Q-F2; no part of the rate is locked, and a missing measurement is never read as dry or clean (rejected: lock the measured scale's rate and leave only the missing one waiting) |
> | Receipts a withdrawal or sale consumes (Q-F3 (a)) | the oldest receipts first within each safra (FIFO by receipt; the safras' order is the outbound FIFO by safra, backlog #99, `crates/inventory/docs/tickets-and-purchases.md`); a sale to the cerealista consumes receipts the same way, so they are never charged later (rejected: the average rate of the remaining receipts) |
> | A withdrawal that consumes a receipt "sem taxa definida" (Q-F9 (a), 2026-12-03) | only the **fee charge** waits: the withdrawal is created `Pending` (no fee, no receivable) and is priced with the locked rates once every receipt it consumed has a rate. The **physical withdrawal is never blocked**: the outbound ticket, its stock movement and the producer's balance go through as today; nothing in `weighing` or `inventory` waits for the rate (rejected: price at once with 0 for that part) |
> | Grain without a receipt rate (Q-F4) | sacas withdrawn beyond the producer's receipts (a negative balance, sold to him at the lousa plus the markup) pay no fee; grain received before the table existed is charged at the company's current `drying_cleaning_fee_per_sack` |
> | Service contracts (#84, Q-F5, Q-F11 (a), 2026-12-03) | a ticket linked to a service contract is billed only by its statement (medição), never by the table; the withdrawal-fee waiver covers the measured quantity (W1, 2026-12-01), and the excess sacas pay the rates locked on the receipts they consume, as any withdrawal (rejected: the flat `drying_cleaning_fee_per_sack`) |
> | A sócio's withdrawal (#123, Q-F10 (a), 2026-12-03) | a sócio's withdrawal keeps fee 0 and is never `Pending`, also when a receipt it consumes has no rate (Sócios fee-free below comes first); his receipts are consumed in the FIFO order like a sale's, so they are never charged later (rejected: the table charges him) |
> | A safra without a table (Q-F6 (a)) | its receipts wait as "sem taxa definida" (as Q-F2), and the table screen warns while a safra in progress has no table, with the text approved by the user 2026-12-03: "A safra {safra} está em andamento e não tem tabela de taxa. Os recebimentos ficam sem taxa definida até a tabela ser cadastrada." and a button or link "Cadastrar tabela de taxas" that opens the new table for that safra (rejected: the previous safra's table) |
> | Withdrawals already registered (Q-F7) | keep their fee and receivable; the table applies from its first version on |
> | Permissions | `drying_fee_table:update` (edit the table) and `drying_fee_override:update` (a receipt's rate, with a mandatory reason, audited); code names approved 2026-11-27 |

**Undoing an operation with money (user, 2026-12-29).** A purchase, an input purchase, a sale or a withdrawal whose account has a live payment, receipt or other baixa can't be undone, and neither can one whose installment is marked to be paid back. The baixa is reversed first; only then do the grain and the account go back, as for an unpaid one. A paid broker commission and a paid Funrural guide do not block the undoing (decided by the user): an unpaid commission is undone, a paid one stays paid and becomes the broker's debit proposal; a paid guide never changes, and the difference is shown. The refusal is `title_has_settlements` and says what to reverse and on which account. The barter of a sale still goes back with it, by itself. A sale priced by fixations is refused only when what would be left of the fixation's receivable is less than what was received. The rule is `usecases/undo_check.rs`, exported as `check_undo`; the stock asks it before it writes, and `hold_undo` closes the instant between the two: at the end of the stock's transaction it locks the accounts at the versions the check read, without waiting, and gives them a new version, so of a payment and an undoing at the same instant only one is saved and the other answers 409 (`docs/integration.md`). A payment started after the stock moved and before the finance reads its event still leaves the operation `Reverted`, with the payment kept. The proof that the money came back is not built.

**Sócios fee-free** (#123, policy decided by the user 2026-12-01 18:20, rules 2026-12-02; spec `docs/product/features/shareholder-withdrawals-fee-free.md`; ADR 0039): **a shareholder's withdrawal has no fee, with no setting (user, 2026-12-29; replaces the switch of 2026-12-02).** Whoever has `withdrawal:update` adds or removes the fee on one withdrawal. A withdrawal whose producer is in `shareholder_ids` **when it is created** is created `Priced` with `fee_per_sack` 0, no receivable, and `fee_exemption` = `Shareholder`, also when Settings has no fee (never `Pending`), and before the service-contract waiver, which it never consumes (no waiver allocation). Adding or removing a sócio never recalculates an existing withdrawal; withdrawals registered before stay as they are (no backfill). A fee typed by hand afterwards (`withdrawal update`) is allowed and audited; the mark stays as history. The withdrawals list filter `shareholder_with_fee=true` (read-only) lists the withdrawals neither `Canceled` nor `Reverted` (Q-26 (b), user 2026-12-02 16:02) of current sócios with a fee value above 0, for the office; `fee_exemption=shareholder` lists the marked ones. Both are typed query values: anything else answers 400 `bad_request`. `get`/`list` answer `fee_exemption` (`shareholder` or `null`); "fee set by hand" is derived (the mark and `fee_per_sack` > 0), not stored. `retiradas.csv` ends with "Isenção da taxa" (`Sócio` or empty).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| movement_id | `Uuid` | the exit from the producer's balance |
| ticket_id | `Option<Uuid>` | the ticket, when the movement came from one |
| producer_id | `Uuid` | |
| product_id | `Uuid` | |
| quantity | `i64` | grams |
| withdrawn_on | `NaiveDate` | the date of the movement's `occurred_at` |
| harvest_id | `Option<Uuid>` | the `inventory` harvest of the grain, from the movement; `None` = sem safra |
| charge | `Option<WithdrawalCharge>` | the fee, once there is one: `fee_per_sack` (cents; starts as `drying_cleaning_fee_per_sack` from Settings, 0 when fully waived, and can be changed while the receivable has no settlement, e.g., to leave out the grain he bought to withdraw) and `value` (the value of `charged_quantity` at that fee; when a load leaves several harvests, one withdrawal each, the later ones take what is left of the value of the whole load at the same fee, so together they charge what a single withdrawal would, ADR 0055) |
| waiver_allocations | `Vec<WithdrawalWaiverAllocation>` | the service contracts that waived part of it, in FIFO order, each with its quantity (W1, #84, decided 2026-12-01: Q-W2 one withdrawal, fee only on the excess; Q-W7 spill-over to the next contract); written once at creation, never changed; empty on every other withdrawal, those created before it included. See Withdrawal fee waiver and WithdrawalWaiverAllocation in `docs/service-contracts.md` (the shared allocation pattern, ADR 0037, D0) and Applying a movement, step 4, in `docs/stock-and-pricing.md` |
| waived_by_service_contract_id | `Option<Uuid>` | mirror of the allocation at position 1 (the first covering contract); `None` without allocations; kept as history even if the fee is changed later |
| fee_exemption | `Option<FeeExemption>` | `Shareholder` when created fee-free as a sócio's (#123, see Sócios fee-free above); `None` otherwise, existing rows included; never changes |
| waived_quantity | `i64` | mirror of the allocations' sum, grams; 0 without allocations |
| charged_quantity | derived | `quantity − waived_quantity`, never stored; answered by `get`/`list` and in `retiradas.csv` |
| status | `CommercialStatus` | `Pending` (no fee yet), `Priced`, `Canceled`, or `Reverted`; once `Priced` with a value above 0, it has a receivable from the producer (a title with this withdrawal as origin). A fully waived withdrawal is `Priced` with fee 0 and no title |

## Allocations of a sale

**Decided by the user, 2026-12-01; built in part.** Backlog #121, spec `docs/product/features/sale-allocations.md`, design `docs/adr/0037-sale-allocations.md` (both at the repository root; schema, migration, title and commission origins there). Built: the table, the backfill and the dual write (B1: every path that sets `contract_id` writes one allocation of the whole quantity), and the reads (B2, below). Not built: the split itself (`PUT /sales/{id}/allocations`, B4), the per-allocation titles and commissions (B3), the locks per note (B5a); until then every active allocation takes the whole sale.

- **Reads (B2):** every figure of a sale contract reads the active allocations (`ended_at IS NULL`) of sales not `Canceled`, never `sales.contract_id`: `delivered` from the allocations' quantity, the priced quantity, average price, and `unpriced_delivered` from their items (`sale_items.allocation_id`), in the contract's totals and figures, `GET /finance/reports/contracts-totals`, the harvest position, and the receiving capacity; `contract_in_use` and `contract_buyer_in_use`; `GET /sales?contract_id=` (a sale with an active allocation to it), the deliveries of a contract (brokerage), the sales awaiting a fixation (an unpriced item of its allocation to the contract), and the transfer sales awaiting the lousa (no active allocation); `find_sales` for `fiscal` (installments of the sale's `sale` and `sale_allocation` titles plus its shares of fixation receivables; `contract_buyer_ids` = the buyers accepted by every allocated contract; `version`, the sale's, which changes on every write of its allocations, since they are saved only with the sale row). A sale with one whole allocation gives the same figures as before.
- **Answer (B2):** a sale carries `allocations` (in `position` order: `id`, `contract_id`, `contract_number`, `contract_partner_name`, `contract_pricing`, `contract_price_per_sack` (the `Fixed` price, `null` a fixar), `contract_status` (`open` or `closed`), `over_contract` (the contract's `delivered` passes its quantity, "Acima do contrato"; ADR 0041 §6b), `quantity`, `position`, `value` (`null` until every gram of the share is priced), `unpriced_quantity`, the `title_*` of its receivable, and `commission`, `null` without `commission:read`) and `unallocated_quantity`. The flat `contract_*` fields are filled only when one allocation takes the whole quantity, `null` otherwise. The whole allocation shows the receivable and the commission stored under it or under the sale. The audit's sale JSON carries the active `allocations` (`id`, `contract_id`, `quantity`, `position`).

- **What:** a sale is split across 0 to 20 sale contracts, each a `SaleAllocation` (contract, quantity in grams > 0), child of the `Sale` aggregate in `finance.sale_allocations`, never deleted, only ended (`replaced` or `corrected`). One active allocation per contract. The sum never exceeds the sale's quantity (`allocation_exceeds_sale`); the rest is `unallocated_quantity`, derived.
- **Checks per line:** today's allocation checks (`contract_mismatch`, `contract_harvest_mismatch`, `contract_closed`, the buyer by `Contract::is_buyer`). A line above the contract's remaining quantity is saved only after the user confirms a warning, and the contract shows "Acima do contrato". A sale to a producer (a `Transfer` priced at the lousa) is never allocated (`invalid`).
- **Set as a whole:** `PUT /sales/{id}/allocations` replaces the active list atomically under the sale's `version`; owner or `sale:update`. The contract screen's "Dividir ticket" edits an existing sale's list, never creates a sale. The screens type kg, with the sacas beside.
- **Pricing and titles:** each allocation is priced by its contract (`Fixed`: its price; `ToBeFixed`: that contract's fixations, oldest first). An allocation to a `Fixed` contract has its own receivable, due by that contract's modality (see Titles in `docs/stock-and-pricing.md`), described `Venda de {produto} em {dd/mm/aaaa} · contrato {número}`. The unallocated remainder has no receivable until allocated or priced by hand ("venda avulsa": one item and a receivable due on `sold_on`). The sale is `Priced` only when every gram has a price; until then no NF-e.
- **Commission, barter:** one commission per allocation (see Commissions in `docs/brokerage.md`); a barter offset runs on the allocation's receivable to that contract only.
- **Contract figures:** `delivered` and `unpriced_delivered` sum the active allocations of sales not `Canceled` (see Contract in `docs/contracts.md`).
- **Changes:** with no settlement or offset on a receivable the sale feeds and no authorized NF-e, the list changes freely; titles and commissions are redone, audited. Otherwise the request carries a reason (`sale_allocation_locked` without it); a touched receivable with a settlement is refused (`title_has_settlements`) until the estorno; for a `ToBeFixed` allocation, a settlement on the fixation receivable its items feed refuses the change only when that receivable would fall below what was already settled on it (#121 Q-9 (b), decided 2026-12-01 17:40; the ticket reversal's rule, step 5 of `docs/stock-and-pricing.md`); with an authorized NF-e only a change that keeps the sale's total value (`sale_invoiced_value_change`) and the set of installments `(due date, amount)` of its receivables (`sale_invoiced_terms_change`, Q-10 (a), decided 2026-12-01 17:40) is accepted. A commission whose brokerage payable has a settlement is never moved (`title_has_settlements`).
- **NF-e:** one note per ticket (per sale) for now, revisitable after the accountant; its recipient must be a buyer of every contract the sale is allocated to.
- **Migration:** every sale with `contract_id` becomes one allocation of its whole quantity, no figure changing. `sales.contract_id` stays as a mirror written from the allocations, read by no rule; dropping it needs the user's explicit approval.

### Value objects

- `CommercialStatus`: `Pending`, `Priced`, `Canceled`, or `Reverted`. Stored as `pending` / `priced` / `canceled` / `reverted`.

## Usecases

### Purchase and Sale

| Usecase | Who can | Rules |
|---|---|---|
| purchase register | owner or `purchase:create` | `RegisterPurchaseUseCase`; see Registering a purchase in `docs/stock-and-pricing.md`; with an `Idempotency-Key`, the same request again answers the purchase it saved (see Routes) |
| purchase get / list | owner or `purchase:read` | filters: `producer_id`, `product_id`, `harvest_id`, status, a period |
| purchase update | owner or `purchase:update` | sets the spot price (the lousa entry, by default the last one, and the adicional or a typed price) or allocates the purchase to an open purchase contract of the producer for the product and the purchase's harvest, which prices it and generates its payable; only while `Pending` (`purchase_not_pending`), so a priced purchase's spot price or contract never changes; a request with neither changes nothing, and one with both is `invalid` on `contract`. It also sets the taxes withheld (`withholding_tax_ids`) and the answer about the producer's note (`producer_note`), while `Pending` or, once `Priced`, while its payable has no settlement (see Withholding on a purchase in `docs/withholdings.md`) |
| sale get / list | owner or `sale:read` | filters: `buyer_id`, `product_id`, `harvest_id`, status, a period |
| sale update | owner or `sale:update` | sets the buyer, the typed price, or the sale contract (of the sale's harvest); only while `Pending` (`sale_not_pending`). With a typed price and a buyer it takes `due_on` for the receivable, not before the sale's date (`invalid`, `due_on`); without it, the sale's date. A contract keeps its own date (user, 2026-12-29) |
| sale cancel | owner or `sale:update` | `CancelSaleUseCase`: a `Pending` sale that isn't a sale (an exit for another reason) becomes `Canceled` |
| withdrawal get / list | owner or `withdrawal:read` | filters: `producer_id`, `product_id`, `harvest_id`, status, a period; each withdrawal carries `waived_quantity`, `charged_quantity`, `waiver_allocations: [{ service_contract_id, number, quantity }]`, and `waived_by_service_contract: { id, number }` or `null` (position 1) (#84, not built; ADR 0034 D13.6), read from `finance`'s own table, a removed contract included (history); `[]` and `null` when the caller lacks `service_contract:read` (on an assistant connection too, which follows the member's permissions since #84 Q-4 was answered: the rules of purchase and sale contracts), while the fee of 0 and the status still show; always `null` for a farm; `retiradas.csv` keeps only the id |
| withdrawal update | owner or `withdrawal:update` | sets `fee_per_sack` (on `charged_quantity`; `waived_quantity` never changes); then values the withdrawal and creates or updates its receivable, only while it has no settlement (`title_has_settlements`) |
| withdrawal cancel | owner or `withdrawal:update` | `CancelWithdrawalUseCase`: a withdrawal that shouldn't be charged becomes `Canceled`, and its receivable is removed, if it has no settlement |
| apply_movement | `System` only | `ApplyMovementUseCase`, called by the `MovementRegistered` subscriber (see `docs/stock-and-pricing.md`) |

Sales and withdrawals are never created through the API: they follow the stock. Purchases, sales, and withdrawals are never removed or purged: a mistake is undone by reversing their movement in `inventory`.

## Routes

- `POST /purchases` takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again, with no other payable, withheld tax, commission or `PurchaseRegistered`, so the grain moves once. `negative_balances` is always `[]` on it. A caller with `purchase:read` gets the purchase and its payable as they are now. Without it, the payable's fields and `stock_movement_id` are `null`, the competence is the one of the register, and a purchase whose price or taxes withheld are no longer the ones of the request answers `idempotency_key_reused`. A purchase canceled or reversed since answers `idempotency_record_removed`.
- A purchase or sale carries its contract as `contract_id`, `contract_number`, `contract_kind`, `contract_partner_name`, `contract_quantity`, `contract_pricing`, `contract_price_per_sack`, `contract_premium`, and `contract_payment_modality`; a purchase, sale, withdrawal, input purchase, or freight carries its generated title as `title_id`, `title_description`, `title_amount`, `title_status` (`open`, `partial`, or `settled`), `title_overdue`, `title_next_due_on`, `title_installments_count`, and `title_has_settlements`, all `null` when it has none. A purchase also carries `stock_movement_id` and `rejection_code`; its spot price and each item carry the lousa entry's price and `effective_at`. A sale's items carry their fixation's `fixed_on` and its receivable. A purchase carries its withholdings and values (see Routes in `docs/withholdings.md`), and a purchase or sale its `commission`, only for a caller with `commission:read` (see Routes in `docs/brokerage.md`).
- `GET /purchases` takes `contract_id`; `GET /sales` takes `contract_id`, `ticket_id`, and `movement_id`; `GET /withdrawals` takes `ticket_id` and `movement_id`. Their `from` and `to` are dates on `purchased_on`, `sold_on`, or `withdrawn_on`. `GET /freights` filters `from` and `to` by the registration date in Brasília time. `GET /board-prices` takes `from` and `to` (moments, on `effective_at`), `in_effect_at` (a moment: for each product, the entry in effect then), and `in_effect_on` (a date: the entries in effect at some moment of that date in Brasília time, the one in effect when the day starts and those that took effect during it, the ones a purchase of that date may name). Lists of purchases, sales, withdrawals, and input purchases are ordered by their date, then `created_at DESC, id DESC`; settlements by `settled_on`, then `created_at DESC, id DESC`; fixations by `fixed_on`, then `created_at DESC, id DESC`; contracts, links, and freights by `created_at DESC, id DESC`.
- `POST /purchases` takes `spot_price: { board_price_id, premium }` (both optional: the last entry posted and no premium) or `contract: { contract_id, board_price_id }` (`board_price_id` only for a contract a fixar), and optional `installments` (`due_on`, `amount`). It also takes `purchased_at` (optional, RFC 3339 with an offset), which every purchase answers, `null` when unknown; `compras.csv` ends with "Hora da compra" (HH:MM in Brasília, empty when unknown), "Nota do produtor" ("Com nota", "Nota ainda vai chegar", "Sem nota", empty when not answered) and "Motivo do imposto tirado". `POST` and `PATCH` take `producer_note` (`with_note`, `without_note`, or `null`), which every purchase answers. `PATCH /purchases/{id}` takes the same `spot_price` or `contract`, never `purchased_at` (400). `PATCH /sales/{id}` takes `buyer_id`, `price_per_sack`, or `contract_id`. `PATCH /withdrawals/{id}` takes `fee_per_sack`. `POST /input-purchases` takes `items` (`product_id`, `quantity`, `cost`) and either `installments` or `paid_from: { account_id, settled_on }`. `POST /freights` takes `payment: { method, rate, measure, due_on }`, where `measure` is a decimal string with up to 3 places.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `negative_balance_unconfirmed` | 422 | O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo. | purchase `register` above the producer's balance (`StockDirectory`) without `confirm_negative_balance: true` in the body; with it the purchase registers, the producer's balance may go negative (ADR 0013), and the answer's `negative_balances` (`product_id`, `owner_id`, `harvest_id`, `quantity` < 0 in grams, `null` in the answer unless the caller has `stock_balance:read`; empty when none) and the audit carry the expected balance |
| `installments_total_mismatch` | 422 | O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos). / O total das parcelas deve ser igual ao total dos itens. | purchase `register` or `update`, or input purchase `register`, whose installments don't add up (a purchase's, to its net value) |
| `purchase_not_pending` | 422 | Esta compra já tem preço ou foi cancelada. | purchase `update` of a purchase not `Pending` |
| `sale_not_pending` | 422 | Esta venda já tem preço ou foi cancelada. | sale `update` or `cancel` of a sale not `Pending` |
| `allocation_over_contract` (purchase) | 422 | Esta compra passa a quantidade do contrato {número} em {kg} kg ({sc} sc). Confirme para lançar assim. | purchase `register`, or `update` with `contract`, when the contract's delivered plus the quantity passes its quantity, without `confirm_over_contract: true` (V7, user 2026-12-29). Confirmed, the whole quantity is at the contract's price; never a final refusal. Without `contract:read` the excess is not said; a contract by value asks nothing. The assistant sets the flag only with the line of its preview |
| `allocation_exceeds_sale` | 422 | A soma das alocações passa do peso do ticket. | allocations above the sale's quantity (Allocations, not built) |
| `sale_allocation_locked` | 422 | Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo. | changing an allocation with a settled receivable or an authorized NF-e without a reason (Allocations, not built) |
| `sale_invoiced_terms_change` | 422 | A nota desta venda já foi autorizada: as parcelas não podem mudar. Cancele a nota ou faça a correção fiscal antes. | a correction of a sale with an authorized NF-e that keeps the total but changes the installments (due date, amount) of its receivables (Allocations, not built) |
| `sale_invoiced_value_change` | 422 | A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor. | a correction that changes the total of a sale with an authorized NF-e (Allocations, not built) |
| `withdrawal_undone` | 422 | Esta retirada foi cancelada ou desfeita. | withdrawal `update` or `cancel` of a canceled or reverted withdrawal |

## Tables

| Table | Description |
|---|---|
| `finance.purchases` | purchases; with `purchased_at` (nullable, `NULL` = time unknown, never filled for old rows), `producer_note` (nullable, `NULL` = not answered, never filled for old rows), `version`, `stock_movement_id`, and `rejection_code` (only on a canceled or reverted purchase) |
| `finance.purchase_spot_prices` | the spot price of each purchase that has one, 1:1 (primary key `purchase_id`): `board_price_id`, the copied `board_price`, and `premium` |
| `finance.purchase_items` | the items of each purchase |
| `finance.sales` | sales; with `version`, `movement_kind`, and `occurred_at`; unique `(company_id, movement_id)`; `grain_debt_action_id` (nullable; set only on a grain-debt charge's sale, ADR 0046 R5.5, migrations `20261216130000`, `20261216130100` with the partial index `sales_grain_debt_action_id_idx`) |
| `finance.sale_items` | the items of each sale; `allocation_id` (nullable, foreign key `(allocation_id, sale_id)` → `finance.sale_allocations (id, sale_id)`): the allocation the item prices, `NULL` for the remainder's items |
| `finance.sale_allocations` | a sale's shares by sale contract (ADR 0037 D0/D1): `quantity` in grams, `position`, `created_at`/`created_by`, `ended_at`/`ended_by`/`end_reason` (`replaced`, `corrected`), `correction_note`; never deleted, only ended (a company purge deletes them, after the items and offsets, before the sales); composite foreign keys `(sale_id, company_id)` → `finance.sales` and `(contract_id, company_id)` → `finance.contracts`; unique `(id, sale_id)`, one active share per `(sale_id, contract_id)` and per `(sale_id, position)`; indexes on `contract_id` (active) and `(company_id, sale_id)`; the deferred guard trigger `sale_allocations_within_sale` (the active sum never above the sale's quantity); exported as `financeiro/alocacoes_das_vendas.csv` with every row, ended ones included, and counted in the company purge's audit (`sale_allocations`); `itens_das_vendas.csv` ends with "Id da alocação" |
| `finance.sale_allocation_legacy_links` | the `sale` receivables and commissions that were already the money of a whole allocation (ADR 0037 R2 §8.1): `allocation_id`, `sale_id`, and `title_id` or `commission_id`, never both; one link per receivable and per commission, each of origin `sale` of that same sale and company (trigger). Insert-only (deleted only by the company purge, before the titles, commissions and allocations). **Empty: nothing writes it yet**; the reads still use the rule `Sale::holds_legacy_money`; exported as `financeiro/vinculos_legados_alocacoes_das_vendas.csv` |
| `finance.sale_allocation_money` (view) | the money of each allocation: its `sale_allocation` titles (not removed) and commissions (not canceled), and the linked legacy ones, with `reversed`; a reader of what is owed filters `NOT reversed`. No code reads it yet: until the links are written it doesn't show the legacy money |
| `finance.offsets` | a barter's offsets (see Barter in `docs/contracts.md`); `allocation_id` (foreign key `(allocation_id, sale_id)` → `finance.sale_allocations`), and the composite foreign key `offsets_sale_company_fkey` `(sale_id, company_id)` → `finance.sales (id, company_id)` (#121 B2, migration `20261211120000`, added `NOT VALID` after a `DO` block that refuses an offset naming another company's sale ("empresa divergente"), then validated by migration `20261211120100`; a row with `sale_id` `NULL` is not checked) |
| `finance.withdrawals` | withdrawals; with `version`; unique `(company_id, movement_id)` |
| `finance.withdrawal_charges` | the fee of each withdrawal that has one, 1:1 (primary key `withdrawal_id`) |

**A sale far from the lousa (CVR-17).** The screen warns beyond 10% and asks to confirm; the server refuses nothing. The percentage is our choice until the user names one. The sale's audit records the due date of the receivable it generated.

## Free purchase price (user, 2026-12-29)

- The lousa is only a default: with no entry named, the reference is the last lousa of the product, also for a purchase of an earlier date (CVR-05, CVR-06). The last one is also accepted when named; any other named entry must have been in effect at the purchase's moment, as before.
- `price_per_sack` on register and "Definir preço", with `spot_price` (without `premium`) or a contract to be fixed: any price above zero. No lousa at all is not a refusal. A fixed-price contract refuses it.
- At or above the lousa a spot purchase keeps `purchase_spot_prices`; below it, and for a typed contract price, the lousa compared with is kept in `purchase_lousa_references`, and the responses and the export show the difference (negative below). Only new writes store it.
- Requiring `price:negotiate` for a different price is written (`check_negotiation`) and off until CVR-04 is answered.
- Sale of grain to a producer (CVR-24, CVR-25): without a typed price it takes the last lousa posted plus the markup, also when the movement is backdated; it waits only when the product never had a lousa. A priced sale's price still changes on the sale while its receivable has no settlement. Sales already waiting are not repriced by this rule.
