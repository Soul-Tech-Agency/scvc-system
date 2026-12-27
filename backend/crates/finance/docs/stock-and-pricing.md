# Stock and pricing

How `finance` follows the stock and prices purchases and sales. The entities are in this module's topic files: `docs/purchases-sales-withdrawals.md`, `docs/contracts.md`, `docs/board-price-and-settings.md`, and `docs/input-purchases.md`.

## A producer's grain is one balance

A producer's grain of a product is just his balance in `inventory`, not split by ticket: what matters is how much he has, and `inventory` doesn't let him sell or withdraw more than that. The tickets stay in `weighing` as history.

## Registering a purchase

The company buys a producer's grain in one step, with `RegisterPurchaseUseCase` (`POST /purchases`):

- The request has the producer, the product (a `Grain` product, checked with `ProductCatalog`), the harvest the grain comes from (a harvest of the company of the product's crop, checked with `HarvestCatalog`, or none for grain sem safra), the quantity, the date (not in the future), and the price, one of:
  - a spot price ("pela lousa do dia"): the lousa entry in effect on that date (see BoardPrice in `docs/board-price-and-settings.md`; the request may name another entry in effect on that date) and the adicional, typed;
  - an open purchase contract of the producer for the product and the purchase's harvest (see Contract in `docs/contracts.md`): with `Fixed`, the contract's price; with `ToBeFixed`, the lousa in effect, chosen the same way, plus the contract's `premium`. This is how a producer fixes part of a contract a fixar: he chooses the moment, and the grain becomes the company's then;
  - neither, to price it later with `purchase update`.
- **A price different from the lousa (user directive 2026-11-26, Phase 3, not built, backlog #97; it replaces the answers B14 and B15 of 2026-11-27):** on a spot purchase, on the fixação of a purchase contract a fixar, and on a harvest closing's sobra (see Its value in `docs/harvest-position.md`), the lousa price in effect is prefilled (for a harvest closing, the lousa of the closing date). A price above or below it needs one permission, "Negociar preço" (`price:negotiate`, code name approved by the user 2026-11-27, Phase 0 review; the seller's role; the owner always has it), with no approval per case; without it, 403 `forbidden`. A negative adicional follows this rule. The reason is optional (a free note). Every such record stores the day's lousa price, the price used, and the difference, and is audited; reports show it as "acima da lousa" or "abaixo da lousa". Decided by the user 2026-11-27 (Phase 0 review, PRICE-A (a) and PRICE-B (a)): on the fixação of a purchase contract a fixar the prefilled price is the lousa in effect plus the contract's agreed `premium`, and only a price different from lousa + `premium` needs `price:negotiate`; a sale contract's fixação does not follow this rule (its price is the buyer's). Spec: `docs/product/features/lousa-suggested-price.md` (at the repository root).
- **A backdated purchase (user, 2026-11-27, not built, backlog #96):** a purchase takes the business moment it was made (a date and a time, `purchased_at`, not in the future), not only a date; its default lousa entry is the one in effect at that moment, for a spot price and a `ToBeFixed` contract alike (today: the entry in effect at the end of the date). Purchases registered before keep their date, have no time, and never change their price. The details (the field's name, what the screen asks, the time zone of Brasília) are for the Architect and the designer. Spec: `docs/product/features/backdated-purchase-moment.md` (at the repository root).
- It may also have the taxes withheld (`withholding_tax_ids`; without them, the producer's, see Withholding on a purchase in `docs/withholdings.md`) and the payable's installments.
- It reads the producer's balance of that harvest with `StockDirectory`. Below the quantity, the purchase would leave the balance negative (ADR 0013): without `confirm_negative_balance: true` in the request it is refused (`DomainError::Rule` with code `negative_balance_unconfirmed`, "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo."); with it, it registers, the answer's `negative_balances` carries the balance expected after the purchase (`product_id`, `owner_id`, `harvest_id`, `quantity` < 0 in grams; `quantity` is `null` in the answer unless the caller has `stock_balance:read`), and so does the `finance.purchase.register` audit `after` (always with the quantity). The check is advisory (a ticket may land in between; no limit).
- In one transaction, it saves the `Purchase`, prices it (see Pricing) and computes its withholdings, generates the payable once it is priced (see Titles) and the broker's commission when it is allocated to a contract with a broker (see `docs/brokerage.md`), and publishes `PurchaseRegistered`. `inventory` then moves the grain with a `Purchase` transfer.
- The installments can be given only when the purchase is priced at once (a spot price or a contract), and their total must equal the purchase's net value, its value minus the taxes withheld (`DomainError::Rule` with code `installments_total_mismatch`). Without them, the payable is as in Titles.
- If `inventory` can't move the grain, it answers `PurchaseRejected` (for a producer's grain it no longer happens for lack of stock, since the `Purchase` transfer may take the balance below zero; a `PurchaseRejected` that arrives anyway, as the ones already stored with `insufficient_stock`, is handled as before): the purchase becomes `Canceled` and its payable is removed, or, if the payable already has settlements, both stay, marked `Reverted`. The purchase keeps the answer's code as its `rejection_code`. Its withholdings follow it (see Undoing in `docs/withholdings.md`), and its commission is undone (see Commissions in `docs/brokerage.md`).

> **Built (ADR 0013, finance side):** the purchase `register` confirmation above; the harvest position's `owners` (and so the closing's stored `owners`, kept as history) include negative balances (`quantity != 0`), `house_total` and `third_party_total` sum only the positive ones, `owing_total` sums the negatives (zero or less; also in the report `totals` and the closing's products and totals), and `silo_total` is net (`house + third party + owing`). The receiving capacity still ignores negative balances. The `inventory` side is built too: `find_grain_balances` returns `quantity <> 0`, and the `Purchase` transfer may take the producer's balance below zero (see Negative balances in `crates/inventory/docs/stock-balances.md`).

## Applying a movement

`ApplyMovementUseCase` handles each `MovementRegistered`, whose payload has `movement_id`, `company_id`, `product_id`, `category`, `kind`, `transfer_purpose`, `counterparty_id`, `source_ticket_id`, `input_purchase_id`, `purchase_id`, `reverses_id`, `occurred_at`, and `changes`: each balance the movement changed, with `company_id`, `product_id`, `owner_id`, `harvest_id`, and the signed `delta` in grams.

1. Movements whose `category` isn't `grain` are ignored, except the `Reversal` of an input purchase's entry (with `input_purchase_id`), which cancels that input purchase (see Input purchases in `docs/input-purchases.md`); the reversals of its other entries change nothing more. The category comes in the event, so a product removed before the event arrives doesn't change the result.
2. A `Transfer` with purpose `Purchase` carries out a `Purchase` already registered here (its `purchase_id`; see Registering a purchase): it records the movement on the purchase (`stock_movement_id`) and changes nothing else.
3. A sale:
   - an `Exit` whose change is on the company's own stock: a `Sale` with `buyer_id` = `counterparty_id`, created `Pending` and unpriced; it is priced later, when the user sets its price or its sale contract (see Later);
   - a `Transfer` with purpose `Sale` (a negative change on the company's own stock and a positive one on a producer): a `Sale` to that producer, such as the grain he buys to withdraw more than he has, priced as soon as it is created by the lousa in effect at `occurred_at` plus `withdrawal_markup_per_sack`; without a lousa in effect then, it waits as `Pending` for one (see Later). **A grain-debt charge** (#127, ADR 0046 D3, R2.7, R5.5; slice G3a): when the event carries `grain_debt_action_id` **and** `origin` equals `ORIGIN_GRAIN_DEBT` (`"grain_debt"`) and a `price_per_sack`, the sale is priced at that typed price with no markup and no lousa, `Priced` at once, its receivable = the quantity at that price, due on the event's `due_on` when it carries one, otherwise the sale's date; the sale stores the action in `grain_debt_action_id`. A `price_per_sack` on any other movement is ignored (logged as a broken contract) and the lousa rule applies. A grain-debt action (its `grain_debt_action_id` and the origin `grain_debt`) without a `price_per_sack` above 0 is a broken contract: refused with the rule `grain_debt_charge_price_missing`, logged by `movement_id` only, nothing written (no lousa fallback). A charge whose value (quantity × price, half up to the cent) is below 1 cent is refused the same way with `grain_debt_charge_value_too_small`.
4. An `Exit` whose change is on a producer's balance is a withdrawal: it creates the `Withdrawal` with `fee_per_sack` = `drying_cleaning_fee_per_sack` (Settings) and values it (see Titles); without a fee set, it waits as `Pending`. First exception (#123, decided 2026-12-02; ADR 0039): a sócio's withdrawal while `shareholder_withdrawals_fee_free` is on is fee-free, see Sócios fee-free in `docs/purchases-sales-withdrawals.md`; the service-contract waiver below is then not read. Exception (W1, #84, decided 2026-12-01; replaces S7 and #84 Q-6): when the producer is the client of service contracts not removed (open or closed) of the withdrawal's product (any harvest), whose window covers the withdrawal's date (`delivery_from` to `delivery_until` + 30 days, inclusive), the withdrawal is waived up to their remaining (the final weight of their linked `Posted` tickets minus what their withdrawals not canceled or reverted already took), oldest contract first, spilling into the next (one `WithdrawalWaiverAllocation` per contract), still one withdrawal: `waived_quantity` the sum, `charged_quantity` the rest. Fully waived: `fee_per_sack` 0, `Priced`, no title, also without the Settings fee. Partly waived: the Settings fee, valued on `charged_quantity` only, `Pending` without a fee as any withdrawal. See Withdrawal fee waiver in `docs/service-contracts.md`; ADR 0034 D15.
5. A `Reversal` of a purchase's (found by the event's `purchase_id`), a sale's, or a withdrawal's movement cancels it (`Canceled`) and removes its title (the payable or the receivable). A sale priced by fixations has no title of its own: its items' values come off the receivables of their fixations, and their quantities are free again on those fixations. If a title already has settlements, or a fixation's receivable would fall below what was settled on it, the title stays as it is and the purchase, sale, or withdrawal becomes `Reverted`, for the user to settle by hand. A canceled or reverted purchase's withholdings follow it (see Undoing in `docs/withholdings.md`), and its or the sale's commission is undone (see Commissions in `docs/brokerage.md`). If the purchase, sale, or withdrawal doesn't exist yet (its event wasn't applied), the usecase writes nothing and returns an error, and the outbox delivers the event again later. **A grain-debt charge's sale is never undone here** (ADR 0046 R5.5, fail closed): the use case writes nothing and returns `grain_debt_charge_reversal_unavailable` (logged with the sale's id), and its receivable is never removed; the charge's reversal arrives with the account reversal (R2, ADR 0046 R5.2, slice G3b). The `Reversal` of a `DebtWaived` or `Correction` transfer (`reverses_transfer_purpose`, R5.1) changes nothing and is never retried.
6. Any other movement (an `Entry`, an `Adjustment`, a `Loss`, a `Transfer` with purpose `Correction` or `DebtWaived`, a transfer between companies, the `Reversal` of an `Entry`) changes nothing in `finance`, except (W1, Q-W9 and Q-W11, decided 2026-12-01): an `Entry` or the `Reversal` of an `Entry` whose `source_ticket_id` is a ticket linked to a service contract levels that contract's waiver shortfall charges in the same transaction (a correction down creates a `Pending` charge on the part left uncovered, one up cancels or reduces unapproved ones; see WaiverShortfallCharge in `docs/service-contracts.md`; a ticket reverted or removed is a correction down to 0, Q-W13, decided 2026-12-01 17:40).

Each sale or withdrawal keeps the `harvest_id` of its change; a purchase has its own, from its registration. Everything one movement causes is written in one transaction, with the inbox entry and an `ActionPerformed` for each sale or withdrawal created and each purchase, sale, or withdrawal canceled.

## Pricing

A **purchase** gets its price per saca when it is registered or updated, from:
- its spot price: the lousa entry's price plus the typed `premium`; or
- the producer's purchase contract it is allocated to: with `Fixed`, the contract's price; with `ToBeFixed`, the lousa entry in effect plus the contract's `premium`.

A **sale** gets its price per saca from:
- its typed `price_per_sack`, the buyer's; or
- its sale contract: with `Fixed`, the contract's price; with `ToBeFixed`, the contract's fixations, whose prices are the buyer's, typed; or
- for a sale to a producer from a `Transfer` without a typed price or a contract: the lousa in effect at the movement's `occurred_at` (`BoardPrice`) plus `withdrawal_markup_per_sack` (`Settings`). Without a lousa in effect then, it waits for one.

A price that came from the lousa keeps its entry (`board_price_id`) and a copy of the entry's price: a later entry never changes it.

### Items

A purchase has one item, at its price. A sale is split into items, each with a quantity and a price:
- with a typed price, a `Fixed` contract, or the lousa: one item at that price;
- with a `ToBeFixed` sale contract: items that take quantity from the contract's fixations, oldest `fixed_on` first, each at its fixation's price; what no fixation covers stays as one unpriced item.

A fixation's free quantity is its quantity minus what items of sales not canceled took from it. A purchase becomes `Priced` when its item has a price, its withholdings' amounts are computed, and its payable is generated (see Titles). A delivery's `Percentage` commission is valued when it becomes `Priced` (see Commissions in `docs/brokerage.md`). A sale also needs a buyer: when it has a buyer and every item has a price, it becomes `Priced`, and its receivable is generated, or, for a `ToBeFixed` contract, its items' values join their fixations' receivables.

### Later

A `Pending` purchase or sale is priced again, in the same transaction as the change that helps it, when:
- the user sets its spot price or contract (`purchase update`), or its buyer, price, or contract (`sale update`);
- a fixation is registered on its sale contract: the new fixation's quantity goes to the unpriced items of that contract, oldest sale first, and the fixation's receivable is generated with their value;
- a lousa entry in effect at its moment is registered, for a sale to a producer that waits for one.

## Titles

The title a purchase generates (a payable to the producer, of the purchase's net value: its value minus the taxes withheld), a sale or a fixation of a sale contract generates (a receivable from the buyer), or a withdrawal generates (a receivable from the producer) is due by how it was priced and, under a contract, by the contract's payment modality. A brokerage's payable to the broker is due on the date agreed with him (see The payable in `docs/brokerage.md`); a withheld tax's payable to the government, one per tax and month, on the tax's day of the next month (see The payable to the government in `docs/withholdings.md`). "Its date" is the purchase's `purchased_on`, the sale's `sold_on`, or the fixation's `fixed_on`.

| Priced by | The title | Due |
|---|---|---|
| A spot price or a typed price, no contract | one per purchase or sale | its date |
| A contract `Term` (a prazo) | one per purchase or sale; one per fixation for a `ToBeFixed` sale contract | the contract's `payment_due_on` when set, otherwise its date plus `payment_term_days`; never before its date |
| A contract `OnFixation` (por fixação) | one per purchase (each one is a fixation of the purchase contract); one per fixation of a sale contract | its date plus `payment_term_days` |
| A sale's allocation to a `Fixed` contract (#121, not built; see Allocations of a sale in `docs/purchases-sales-withdrawals.md`) | one per allocation; the unallocated remainder priced by hand, one per sale | by the allocation's contract, as the rows below; the remainder, its date |
| A contract `OnDelivery` (sobre rodas) | one per purchase or sale; one per fixation for a `ToBeFixed` sale contract | its date |
| The lousa plus the markup, a sale to a producer | one per sale | its date |
| A withdrawal's fee | one per withdrawal with a value above 0 (on its `charged_quantity`) | the withdrawal's date |
| A waiver shortfall charge approved (`docs/service-contracts.md`, WaiverShortfallCharge) | one per charge with a value above 0 | the approval's date |
| A service statement (`docs/service-contracts.md`) | one per statement with a total above 0 | the service contract's `Term` (`payment_due_on`, or `issued_on` plus `payment_term_days`, never before `issued_on`) or `OnDelivery` (`issued_on`) |

- A purchase registered with installments keeps them instead (see Registering a purchase).
- A fixation's receivable has one installment, for the value of the sale items it prices; when a later sale takes quantity from the fixation, the installment grows by that item's value, in the same transaction.
- Installments are numbered in due date order.
- Titles are described in pt-BR, as `Compra de {product} em {dd/mm/aaaa}`, `Venda de {product} em {dd/mm/aaaa}`, `Fixação de {product} em {dd/mm/aaaa}`, `Taxa de secagem e limpeza de {product} em {dd/mm/aaaa}`, `Comissão de corretagem: contrato de {compra|venda} de {product} ({harvest})`, `{tax} retido em {mm/aaaa}`, or `Prestação de serviço de {product} em {dd/mm/aaaa}` (a service statement, in the income category the user chose on it, not a system one).
- They get the system category (`GrainPurchase` for a purchase, `GrainSale` for a sale or a fixation, `DryingCleaningFee` for a withdrawal or an approved waiver shortfall charge, `BrokerCommission` for a brokerage, `WithheldTax` for a month of a withheld tax).
- They have the purchase, sale, fixation, withdrawal, brokerage, or month of a withheld tax as their origin (`TitleOrigin`), and are saved in the same transaction that values it. A withdrawal valued at 0 generates no title.

## Examples

**A spot purchase.** Producer João delivers two tickets of corn, 18,000 kg (300 sacas) each, so his balance is 36,000 kg (600 sacas). Then the company registers a purchase of 21,600 kg (360 sacas) of his corn, at the lousa in effect, R$ 59,00, plus an adicional of R$ 2,00, to be paid in two installments, at 30 and 60 days:

| Sacas | Price | Value |
|---|---|---|
| 360 | R$ 61,00 | R$ 21.960,00 (`2_196_000` cents) |

The payable to João is R$ 21.960,00, in two installments of R$ 10.980,00. `inventory` moves the 360 sacas to the company's own stock with a `Purchase` transfer, and João's balance keeps 14,400 kg (240 sacas). Which ticket the 360 sacas came from doesn't matter.

**A purchase with the Funrural withheld.** The tax `Funrural`, 1,63%, is withheld by default, due on day 20, payable to the Receita Federal, and producer Pedro has no setting of his own. A purchase on 10/03/2026 of 30.000 kg (500 sacas) of his soybean at R$ 60,00: gross R$ 30.000,00, Funrural R$ 489,00, payable to Pedro R$ 29.511,00; the R$ 489,00 join the payable `Funrural retido em 03/2026` to the Receita Federal, due on 20/04/2026 (the tax's day 20), which grows with every other purchase of March. For producer Luiz, who contributes on his payroll and has the Funrural set as not withheld, the same purchase has no withholding and a payable of R$ 30.000,00.

**A fixation of a purchase contract a fixar.** Producer Ana has a purchase contract of 500 sacas of Soja 2025/26, `ToBeFixed` with an adicional of R$ 1,00, `OnFixation` with 0 days, and 800 sacas of that harvest in her balance. On 10/03/2026 the lousa is R$ 120,00 from 08:00 and R$ 121,50 from 14:00. At 11:00 she calls to fix 200 sacas, and the clerk registers it then: a purchase of 200 sacas at R$ 121,00 (the 08:00 entry plus the adicional), R$ 24.200,00, due on 10/03/2026. Registered at 15:00 instead, the clerk names the 08:00 entry. The contract now has 200 sacas delivered and fixed, and Ana's balance keeps 600 sacas.
