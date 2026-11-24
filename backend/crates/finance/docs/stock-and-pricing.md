# Stock and pricing

How `finance` follows the stock and prices purchases and sales. The entities are in this module's `CLAUDE.md`.

## A producer's grain is one balance

A producer's grain of a product is just his balance in `inventory`, not split by ticket: what matters is how much he has. `inventory` doesn't let him sell the company more than that (see Registering a purchase), but he may withdraw more, and his balance goes negative: grain he owes, settled by his next deliveries (decided 2026-11-23, #32; see Stock and owners in `crates/inventory/CLAUDE.md`). The tickets stay in `weighing` as history.

## Registering a purchase

The company buys a producer's grain in one step, with `RegisterPurchaseUseCase` (`POST /purchases`):

- The request has the producer, the product (a `Grain` product, checked with `ProductCatalog`), the harvest the grain comes from (a harvest of the company of the product's crop, checked with `HarvestCatalog`, or none for grain sem safra), the quantity, the date (not in the future), and the price, one of:
  - a spot price ("pela lousa do dia"): the lousa entry in effect on that date (see BoardPrice in this module's `CLAUDE.md`; the request may name another entry in effect on that date) and the adicional, typed;
  - an open purchase contract of the producer for the product and the purchase's harvest (see Contract): with `Fixed`, the contract's price; with `ToBeFixed` and `PartialFixations`, no price: the purchase is a delivery, `Pending`, and the grain becomes the company's now; the contract's fixations price it later (see Items; decided 2026-11-22, #29 F1); with `ToBeFixed` and `PerPurchase` (a contract created before #29), the lousa in effect, chosen the same way, plus the contract's `premium`: this is how a producer fixes part of such a contract, and the grain becomes the company's then;
  - neither, to price it later with `purchase update`.
- It may also have the payable's installments.
- A delivery under a `PartialFixations` contract is the company's grain from then on: the company may sell it before it is fixed, and the producer gets it back only by reversing the purchase's transfer in `inventory` (decided 2026-11-22, #29 F8).
- It checks with `StockDirectory` that the producer has that quantity in that harvest (`DomainError::Rule` with code `insufficient_stock`); a negative balance has none. A purchase never takes a balance negative (decided 2026-11-23, #32 N5).
- In one transaction, it saves the `Purchase`, prices it (see Pricing), generates the payable once it is priced (see Titles), and publishes `PurchaseRegistered`. `inventory` then moves the grain with a `Purchase` transfer.
- The installments can be given only when the purchase is priced at once (a spot price or a contract), and their total must equal the purchase's value (`DomainError::Rule` with code `installments_total_mismatch`). Without them, the payable is as in Titles.
- If `inventory` can't move the grain (e.g., the producer no longer has it), it answers `PurchaseRejected`: the purchase becomes `Canceled` and its payable is removed, or, if the payable already has settlements, both stay, marked `Reverted`.

## Applying a movement

`ApplyMovementUseCase` handles each `MovementRegistered`, whose payload has `movement_id`, `company_id`, `product_id`, `category`, `kind`, `transfer_purpose`, `counterparty_id`, `source_ticket_id`, `input_purchase_id`, `purchase_id`, `reverses_id`, `occurred_at`, and `changes`: each balance the movement changed, with `company_id`, `product_id`, `owner_id`, `harvest_id`, and the signed `delta` in grams.

1. Movements whose `category` isn't `grain` are ignored, except the `Reversal` of an input purchase's entry (with `input_purchase_id`), which cancels that input purchase (see Input purchases in this module's `CLAUDE.md`); the reversals of its other entries change nothing more. The category comes in the event, so a product removed before the event arrives doesn't change the result.
2. A `Transfer` with purpose `Purchase` carries out a `Purchase` already registered here (its `purchase_id`; see Registering a purchase), and changes nothing.
3. A sale, priced as soon as it is created:
   - an `Exit` whose change is on the company's own stock: a `Sale` with `buyer_id` = `counterparty_id`;
   - a `Transfer` with purpose `Sale` (a negative change on the company's own stock and a positive one on a producer): a `Sale` to that producer: grain he agrees to buy instead of owing it (optional since #32 N7).
4. An `Exit` whose change is on a producer's balance is a withdrawal, also when it takes his balance below 0 (#32): it creates one `Withdrawal` for the whole quantity, never a sale for the part above his balance (N7), with `fee_per_sack` = `drying_cleaning_fee_per_sack` (Settings) and values it (see Titles); without a fee set, it waits as `Pending`. Exception (decided 2026-11-24, #56 S7): when the producer is the client of a service contract not removed with `waives_withdrawal_fee` on, for the movement's product, whose period (`delivery_from` to `delivery_until`) contains the withdrawal's date, the withdrawal is created with `fee_per_sack` 0, `Priced`, no title, and `waived_by_service_contract_id` set to that contract (the oldest one, if several match); it doesn't wait for the Settings fee.
5. A `Reversal` of a purchase's (found by the event's `purchase_id`), a sale's, or a withdrawal's movement cancels it (`Canceled`) and removes its title (the payable or the receivable). A purchase of a `PartialFixations` contract with no item priced has no title, and is only canceled; one with an item priced by a fixation, in whole or in part, becomes `Reverted` and nothing else changes: its fixations and their payables stay as they are, and the user removes the fixation (fixation remove) and registers it again (decided 2026-11-22, #29 G1; rejected: keeping the fixations ahead of delivery; taking the items' values off the fixations' payables, from the last installment back); what follows is finance Pending 1 (G5–G7). A sale priced by fixations has no title of its own: its items' values come off the receivables of their fixations, and their quantities are free again on those fixations. If a title already has settlements, or a fixation's receivable would fall below what was settled on it, the title stays as it is and the purchase, sale, or withdrawal becomes `Reverted`, for the user to settle by hand. If the purchase, sale, or withdrawal doesn't exist yet (its event wasn't applied), the usecase writes nothing and returns an error, and the outbox delivers the event again later.
6. Any other movement (an `Entry`, an `Adjustment`, a `Loss`, a `Transfer` with purpose `Correction`, a transfer between companies, the `Reversal` of an `Entry`) changes nothing in `finance`.

Each sale or withdrawal keeps the `harvest_id` of its change; a purchase has its own, from its registration. Everything one movement causes is written in one transaction, with the inbox entry and an `ActionPerformed` for each sale or withdrawal created and each purchase, sale, or withdrawal canceled.

## Pricing

A **purchase** gets its price per saca when it is registered or updated, from:
- its spot price: the lousa entry's price plus the typed `premium`; or
- the producer's purchase contract it is allocated to: with `Fixed`, the contract's price; with `ToBeFixed` and `PerPurchase`, the lousa entry in effect plus the contract's `premium`; with `ToBeFixed` and `PartialFixations`, the contract's fixations, each at the lousa entry in effect at the fixation plus the contract's `premium`, never typed.

A **sale** gets its price per saca from:
- its typed `price_per_sack`, the buyer's; or
- its sale contract: with `Fixed`, the contract's price; with `ToBeFixed`, the contract's fixations, whose prices are the buyer's, typed; or
- for a sale to a producer from a `Transfer` without a typed price or a contract: the lousa in effect at the movement's `occurred_at` (`BoardPrice`) plus `withdrawal_markup_per_sack` (`Settings`). Without a lousa in effect then, it waits for one.

A price that came from the lousa keeps its entry (`board_price_id`) and a copy of the entry's price: a later entry never changes it.

### Items

A purchase has one item, at its price, except under a `ToBeFixed` purchase contract with `PartialFixations`: there, a fixation takes the contract's unpriced purchase quantity, oldest purchase first, each portion an item at the fixation's price with its `fixation_id`; what no fixation priced yet stays as one unpriced item. A fixation never exceeds the contract's delivered and unfixed quantity (`fixation_exceeds_delivered`), so all of it is priced when it is registered.

A sale is split into items, each with a quantity and a price:
- with a typed price, a `Fixed` contract, or the lousa: one item at that price;
- with a `ToBeFixed` sale contract: items that take quantity from the contract's fixations, oldest `fixed_on` first, each at its fixation's price; what no fixation covers stays as one unpriced item.

A fixation's free quantity is its quantity minus what items of sales not canceled took from it. A purchase becomes `Priced` when every item has a price, and its payable is generated (see Titles), or, under a `PartialFixations` contract, its items' values are in their fixations' payables. A sale also needs a buyer: when it has a buyer and every item has a price, it becomes `Priced`, and its receivable is generated, or, for a `ToBeFixed` contract, its items' values join their fixations' receivables.

### Later

A `Pending` purchase or sale is priced again, in the same transaction as the change that helps it, when:
- the user sets its spot price or contract (`purchase update`), or its buyer, price, or contract (`sale update`);
- a fixation is registered on its sale contract: the new fixation's quantity goes to the unpriced items of that contract, oldest sale first, and the fixation's receivable is generated with their value;
- a fixation is registered on its `PartialFixations` purchase contract: its quantity goes to the unpriced quantity of that contract's purchases, oldest purchase first, and the fixation's payable is generated with their value. Removing such a fixation (only while its payable has no settlement) unprices those items again, its purchases go back to `Pending`, and its payable is removed;
- a lousa entry in effect at its moment is registered, for a sale to a producer that waits for one.

## Titles

The title a purchase or a fixation of a purchase contract generates (a payable to the producer), a sale or a fixation of a sale contract generates (a receivable from the buyer), or a withdrawal generates (a receivable from the producer) is due by how it was priced and, under a contract, by the contract's payment modality. "Its date" is the purchase's `purchased_on`, the sale's `sold_on`, or the fixation's `fixed_on`.

| Priced by | The title | Due |
|---|---|---|
| A spot price or a typed price, no contract | one per purchase or sale | its date |
| A contract `Term` (a prazo) | one per purchase or sale; one per fixation for a `ToBeFixed` sale contract or a `PartialFixations` purchase contract | the contract's `payment_due_on` when set, otherwise its date plus `payment_term_days`; never before its date |
| A contract `OnFixation` (por fixação) | one per fixation of a sale contract or of a `PartialFixations` purchase contract; one per purchase of a `PerPurchase` purchase contract (each one is a fixation of it) | its date plus `payment_term_days` |
| A contract `OnDelivery` (sobre rodas) | one per purchase or sale; one per fixation for a `ToBeFixed` sale contract or a `PartialFixations` purchase contract | its date |
| The lousa plus the markup, a sale to a producer | one per sale | its date |
| A withdrawal's fee | one per withdrawal | the withdrawal's date |
| A service statement (`ServiceStatement`) | one per confirmed statement with a total above 0 | the service contract's `payment_due_on` when set, otherwise `issued_on` plus `payment_term_days`; `issued_on` for `OnDelivery` |

- A purchase registered with installments keeps them instead (see Registering a purchase).
- A fixation's receivable has one installment, for the value of the sale items it prices; when a later sale takes quantity from the fixation, the installment grows by that item's value, in the same transaction.
- A purchase contract's fixation generates one payable (decided 2026-11-22, #29 F3 and F10), for the value of the purchase items it prices: with the installments typed in the fixation (their total must equal that value, `installments_total_mismatch`), or else one installment due as in the table, counted from the fixation's `fixed_on`.
- Installments are numbered in due date order.
- Titles are described in pt-BR, as `Compra de {product} em {dd/mm/aaaa}`, `Venda de {product} em {dd/mm/aaaa}`, `Fixação de {product} em {dd/mm/aaaa}`, `Taxa de secagem e limpeza de {product} em {dd/mm/aaaa}`, or `Prestação de serviço de {product} em {dd/mm/aaaa}`.
- They get the system category (`GrainPurchase` for a purchase or a purchase contract's fixation, `GrainSale` for a sale or a sale contract's fixation, `DryingCleaningFee` for a withdrawal); a service statement's title takes the category the user chose on the statement (see ServiceStatement in this module's `CLAUDE.md`).
- They have the purchase, sale, fixation, or withdrawal as their origin (`TitleOrigin`), and are saved in the same transaction that values it. A withdrawal, a purchase, or a sale valued at 0 (R$ 0,00 after rounding) is `Priced` and generates no title (confirmed for purchases and sales 2026-11-22, board question 39).

## Examples

**A spot purchase.** Producer João delivers two tickets of corn, 18,000 kg (300 sacas) each, so his balance is 36,000 kg (600 sacas). Then the company registers a purchase of 21,600 kg (360 sacas) of his corn, at the lousa in effect, R$ 59,00, plus an adicional of R$ 2,00, to be paid in two installments, at 30 and 60 days:

| Sacas | Price | Value |
|---|---|---|
| 360 | R$ 61,00 | R$ 21.960,00 (`2_196_000` cents) |

The payable to João is R$ 21.960,00, in two installments of R$ 10.980,00. `inventory` moves the 360 sacas to the company's own stock with a `Purchase` transfer, and João's balance keeps 14,400 kg (240 sacas). Which ticket the 360 sacas came from doesn't matter.

**Partial fixations of a purchase contract a fixar.** Producer Ana has a purchase contract of 500 sacas of Soja 2025/26, `ToBeFixed` with an adicional of R$ 1,00, `OnFixation` with 0 days, `PartialFixations`. On 02/03/2026 she delivers 300 sacas and on 05/03/2026 100 sacas; the clerk registers each delivery as a purchase under the contract, without a price (`Pending`), and `inventory` moves the grain to the company's own stock each time: the contract has 400 sacas delivered, 0 fixed, 400 to fix. On 10/03/2026 the lousa is R$ 120,00 from 08:00; at 11:00 she fixes 350 sacas at R$ 121,00 (the lousa plus the adicional): the fixation prices the 300 sacas of 02/03 (`Priced`, R$ 36.300,00) and 50 of the 100 of 05/03 (still `Pending`, with 50 sacas unpriced, R$ 6.050,00 priced), and its payable is R$ 42.350,00, due on 10/03/2026. The contract has 400 delivered, 350 fixed, 50 to fix, at an average of R$ 121,00; a fixation of 100 sacas now is refused (`fixation_exceeds_delivered`).

**A fixation of a purchase contract a fixar created before #29 (`PerPurchase`).** Producer Ana has a purchase contract of 500 sacas of Soja 2025/26, `ToBeFixed` with an adicional of R$ 1,00, `OnFixation` with 0 days, and 800 sacas of that harvest in her balance. On 10/03/2026 the lousa is R$ 120,00 from 08:00 and R$ 121,50 from 14:00. At 11:00 she calls to fix 200 sacas, and the clerk registers it then: a purchase of 200 sacas at R$ 121,00 (the 08:00 entry plus the adicional), R$ 24.200,00, due on 10/03/2026. Registered at 15:00 instead, the clerk names the 08:00 entry. The contract now has 200 sacas delivered and fixed, and Ana's balance keeps 600 sacas.
