# Stock and pricing

How `finance` follows the stock and prices purchases and sales. The entities are in this module's `CLAUDE.md`.

## A producer's grain is one balance

A producer's grain of a product is just his balance in `inventory`, not split by ticket: what matters is how much he has, and `inventory` doesn't let him sell or withdraw more than that. The tickets stay in `weighing` as history.

## Registering a purchase

The company buys a producer's grain in one step, with `RegisterPurchaseUseCase` (`POST /purchases`):

- The request has the producer, the product (a `Grain` product, checked with `ProductCatalog`), the harvest the grain comes from (a harvest of the company of the product's crop, checked with `HarvestCatalog`, or none for grain sem safra), the quantity, the date (not in the future), and the price: a spot price (`board_price` and `premium`), an open purchase contract of the producer for the product, or neither, to price it later with `purchase update`. It may also have the payable's installments.
- It checks with `StockDirectory` that the producer has that quantity in that harvest (`DomainError::Rule` with code `insufficient_stock`).
- In one transaction, it saves the `Purchase`, prices it (see Pricing), generates the payable once it is priced (see Titles), and publishes `PurchaseRegistered`. `inventory` then moves the grain with a `Purchase` transfer.
- The installments can be given only when the purchase is priced at once (a spot price or a `Fixed` contract), and their total must equal the purchase's value (`DomainError::Rule` with code `installments_total_mismatch`). Without them, the payable has one installment, as in Titles. With a `ToBeFixed` contract, the payable comes when the fixations price the purchase, and its installments can then be changed with title `update`.
- If `inventory` can't move the grain (e.g., the producer no longer has it), it answers `PurchaseRejected`: the purchase becomes `Canceled` and its payable is removed, or, if the payable already has settlements, both stay, marked `Reverted`.

## Applying a movement

`ApplyMovementUseCase` handles each `MovementRegistered`, whose payload has `movement_id`, `company_id`, `product_id`, `category`, `kind`, `transfer_purpose`, `counterparty_id`, `source_ticket_id`, `input_purchase_id`, `purchase_id`, `reverses_id`, `occurred_at`, and `changes`: each balance the movement changed, with `company_id`, `product_id`, `owner_id`, `harvest_id`, and the signed `delta` in grams.

1. Movements whose `category` isn't `grain` are ignored, except the `Reversal` of an input purchase's entry (with `input_purchase_id`), which cancels that input purchase (see Input purchases in this module's `CLAUDE.md`); the reversals of its other entries change nothing more. The category comes in the event, so a product removed before the event arrives doesn't change the result.
2. A `Transfer` with purpose `Purchase` carries out a `Purchase` already registered here (its `purchase_id`; see Registering a purchase), and changes nothing.
3. A sale, priced as soon as it is created:
   - an `Exit` whose change is on the company's own stock: a `Sale` with `buyer_id` = `counterparty_id`;
   - a `Transfer` with purpose `Sale` (a negative change on the company's own stock and a positive one on a producer): a `Sale` to that producer, such as the grain he buys to withdraw more than he has.
4. An `Exit` whose change is on a producer's balance is a withdrawal: it creates the `Withdrawal` with `fee_per_sack` = `drying_cleaning_fee_per_sack` (Settings) and values it (see Titles); without a fee set, it waits as `Pending`.
5. A `Reversal` of a purchase's (found by the event's `purchase_id`), a sale's, or a withdrawal's movement cancels it (`Canceled`) and removes its title (the payable or the receivable). If the title already has settlements, both stay, and it becomes `Reverted`, for the user to settle by hand. If the purchase, sale, or withdrawal doesn't exist yet (its event wasn't applied), the usecase writes nothing and returns an error, and the outbox delivers the event again later.
6. Any other movement (an `Entry`, an `Adjustment`, a `Loss`, a `Transfer` with purpose `Correction`, a transfer between companies, the `Reversal` of an `Entry`) changes nothing in `finance`.

Each sale or withdrawal keeps the `harvest_id` of its change; a purchase has its own, from its registration. Everything one movement causes is written in one transaction, with the inbox entry and an `ActionPerformed` for each sale or withdrawal created and each purchase, sale, or withdrawal canceled.

## Pricing

A **purchase** gets its price per saca from:
- its spot price: `board_price + premium` (the lousa plus the adicional, typed on it); or
- the producer's purchase contract it is allocated to: with `Fixed`, the contract's price; with `ToBeFixed`, the contract's fixations.

A **sale** gets its price per saca from:
- its typed `price_per_sack`; or
- its sale contract: `Fixed`, or the fixations, the same way; or
- for a sale to a producer from a `Transfer` without a typed price or a contract: the lousa of `sold_on` (`BoardPrice`) plus `withdrawal_markup_per_sack` (`Settings`). Without a lousa for that day, it waits for one.

### Items

A purchase or sale is split into items, each with a quantity and a price:
- with a spot or typed price: one item at that price;
- with a `Fixed` contract: one item at the contract's price;
- with a `ToBeFixed` contract: items that take quantity from the contract's fixations, oldest `fixed_on` first, each at its fixation's price; what no fixation covers stays as one unpriced item.

A fixation's free quantity is its quantity minus what items of purchases and sales not canceled took from it. A purchase becomes `Priced` when every item has a price, and its payable is generated (see Titles). A sale also needs a buyer: when it has a buyer and every item has a price, it becomes `Priced`, and its receivable is generated.

### Later

A `Pending` purchase or sale is priced again, in the same transaction as the change that helps it, when:
- the user sets its spot price or contract (`purchase update`), or its buyer, price, or contract (`sale update`);
- a fixation is registered on a contract it uses: the new fixation's quantity goes to the unpriced items of that contract, oldest purchase or sale first;
- the lousa of its day is registered (`board price register`), for a sale to a producer that waits for it.

## Titles

The title a purchase generates (a payable to the producer), a sale generates (a receivable from the buyer), or a withdrawal generates (a receivable from the producer):
- has the installments given when the purchase was registered, if any (see Registering a purchase); otherwise, one installment per due date: the purchase or sale date for spot and typed prices, that date plus the contract's `payment_term_days` for contract prices, and the withdrawal date for a withdrawal; numbered in due date order;
- is described in pt-BR, as `Compra de {product} em {dd/mm/aaaa}`, `Venda de {product} em {dd/mm/aaaa}`, or `Taxa de secagem e limpeza de {product} em {dd/mm/aaaa}`;
- gets the system category (`GrainPurchase`, `GrainSale`, or `DryingCleaningFee`);
- has the purchase, sale, or withdrawal as its origin (`TitleOrigin`), and is saved in the same transaction that values the purchase, sale, or withdrawal. A withdrawal valued at 0 generates no title.

## Example

Producer João delivers two tickets of corn, 18,000 kg (300 sacas) each, so his balance is 36,000 kg (600 sacas). Then the company registers a purchase of 21,600 kg (360 sacas) of his corn, at the lousa of R$ 59,00 plus an adicional of R$ 2,00, to be paid in two installments, at 30 and 60 days:

| Sacas | Price | Value |
|---|---|---|
| 360 | R$ 61,00 | R$ 21.960,00 (`2_196_000` cents) |

The payable to João is R$ 21.960,00, in two installments of R$ 10.980,00. `inventory` moves the 360 sacas to the company's own stock with a `Purchase` transfer, and João's balance keeps 14,400 kg (240 sacas). Which ticket the 360 sacas came from doesn't matter.
