# Purchase contract a fixar with partial fixations

**Status:** decided (F1–F15 on 2026-11-22, block J, and G1–G4 on 2026-11-22, block L, all with the recommended options; follow-up questions G5–G7 of G1 open; screen texts pending `ux-ui-designer`) · **Modules:** `finance` (contracts, fixations, purchases, titles, margin); `inventory` (the `Purchase` transfer, unchanged); `fiscal` (the producer's note, F9, pending there) · **Company kinds:** `Farm`, `GrainMerchant` · **Changes:** [contract-payment-modalities](contract-payment-modalities.md) (#10, decided), for contracts created from this feature on

Rules: [finance, Contract](../../../backend/crates/finance/CLAUDE.md#contract), [Fixation](../../../backend/crates/finance/CLAUDE.md#fixation), [ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink), [Purchase](../../../backend/crates/finance/CLAUDE.md#purchase), [usecases](../../../backend/crates/finance/CLAUDE.md#contract-fixation-and-contractlink), [Tables](../../../backend/crates/finance/CLAUDE.md#tables), [Pending 1](../../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined), [Stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) (Registering a purchase, Applying a movement, Pricing, Items, Later, Titles, Examples), [inventory, Purchases](../../../backend/crates/inventory/CLAUDE.md#purchases), [Reversing a movement](../../../backend/crates/inventory/CLAUDE.md#reversing-a-movement), [fiscal, Pending 7](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined), [branches](branches.md) (#28).

## Problem

The user confirmed (2026-11-22) that a grain merchant buys from producers under a purchase contract "a fixar" fixed in parts: the producer delivers, and fixes the price of part of the grain at a time, when he chooses. Each partial fixation is priced and paid on its own.

Before this feature (#10), a `ToBeFixed` purchase contract had no fixations: each purchase under it was priced when registered (the lousa in effect plus the contract's adicional), and the grain stayed in the producer's balance until then. Now the grain becomes the company's on delivery, and fixations price the deliveries, as on the sale side. Contracts that existed before keep the old rule.

## Decisions

| # | Decision (user, 2026-11-22, block J) | Rejected | Where |
|---|---|---|---|
| F1 | The grain becomes the company's on delivery: each delivery is a `Pending` purchase under the contract, the grain enters the company's own stock, and fixations price the deliveries, oldest first | ownership at each fixation (the #10 rule); a per-contract choice | Contract `purchase_fixation_rule`; Stock and pricing, Registering a purchase, Items |
| F2 | A fixation's price is the lousa in effect at that moment plus the contract's adicional, never typed | a typed, negotiated price; an editable default | Fixation `price_per_sack` |
| F3 | One payable per fixation; its installments may be typed in the fixation | one payable per purchase; one per contract | Fixation; Stock and pricing, Titles |
| F4 | A fixation can't exceed the delivered and unfixed quantity | fixing ahead of delivery | Fixation `quantity` (`fixation_exceeds_delivered`) |
| F5 | The contract has a fixation deadline; past it, an employee fixes the rest at the day's lousa, by hand; the system lists the overdue contracts | no deadline; automatic fixation by a job; grain back to the producer's balance | Contract `fixation_deadline`, contract list `fixation_overdue`; details G3, G4 |
| F6 | A fixation can be undone while its payable has no settlement | a counter-fixation only | fixation remove |
| F7 | A contract can be canceled (closed) only with no delivered grain unfixed | grain back to the producer automatically | contract close (`contract_has_unfixed_grain`) |
| F8 | The company may sell unfixed grain (it owns it); the producer gets unfixed grain back only by reversing the purchase | | Stock and pricing, Registering a purchase |
| F9 | The producer's note for grain a fixar is defined later with the accountant; it doesn't block `finance` | | fiscal Pending 7 (renumbered from 8 in block L) |
| F10 | Payment terms as in sales, counted from each fixation | | Stock and pricing, Titles |
| F11 | Contracts that existed before keep the old rule; no migration rewrites them; a new column tells them apart (`purchase_fixation_rule`, default `per_purchase` for existing rows) | converting them | Contract, Tables |
| F12 | Each fixation names one of the producer's establishments: default the contract's, else his main one | | Fixation; #28 |
| F13 | The contract's price for the margin is the average of its fixations, weighted by quantity; partial while the linked quantity isn't all fixed | | ContractLink |
| F14 | Only deliveries of the contract's harvest count toward it | | Contract (`contract_harvest_mismatch`) |
| F15 | Screen texts come from `ux-ui-designer`, now that F1–F5 are decided | | below, Screen texts |

| # | Decision (user, 2026-11-22, block L) | Rejected | Where |
|---|---|---|---|
| G1 | Reversing a delivery with an item priced by a fixation makes the purchase `Reverted` and changes nothing else (no payable changes on its own); the user removes the fixation (F6) and registers it again | keeping the fixations ahead of delivery, later deliveries priced by the free quantity; taking the items' values off the fixations' payables, from the last installment back | Stock and pricing, Applying a movement step 5; follow-ups G5–G7 below |
| G2 | A `Pending` purchase with an item priced by a fixation can't be changed by `purchase update`; the fixation is removed first | | purchase update (`purchase_has_fixation`) |
| G3 | `fixation_deadline` is required on a new contract a fixar, never before `delivery_from`, and changed by `contract update`, like the delivery period | optional (no deadline); not before `delivery_until`; free | Contract `fixation_deadline`; contract update |
| G4 | A fixation past the deadline is the day's lousa plus the adicional: one fixation rule | the lousa alone | Fixation `price_per_sack` |

Interpretations confirmed (block L): F7 is the contract close rule; `purchase_fixation_rule` is set at registration and never changes; the average fixed price is weighted by quantity, on the sale side too ([Contract](../../../backend/crates/finance/CLAUDE.md#contract), [ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink)).

## User stories

- **US-1** As a grain buyer, I want to register a purchase contract a fixar with a producer (product, harvest, quantity, adicional, payment modality, fixation deadline), so that his deliveries are bought under it and priced later, in parts.
- **US-2** As a receiving clerk, I want to register each delivery under the contract without a price, so that the grain is the company's and can be traded at once.
- **US-3** As a grain buyer, I want to register a partial fixation when the producer calls to fix, so that that part is priced at the lousa of the moment plus the adicional, and the rest stays to fix.
- **US-4** As a financial clerk, I want each fixation to generate its payable to the producer, due by the contract's payment modality or in the installments agreed, so that the cash flow is right.
- **US-5** As an owner or buyer, I want each contract to show what was delivered, fixed, and still to fix, with the average fixed price, and the contracts past their fixation deadline, so that I know my price exposure with each producer.
- **US-6** As a buyer, I want to undo a fixation registered by mistake while nothing was paid, so that the producer's position is right.
- **US-7** As an owner, I want the margin of my linked contracts to use the purchase fixations' prices, so that I see the margin of what is already fixed.
- **US-8** As a user of a system already in production, I want contracts registered before this feature to keep working as they were agreed.

## Acceptance criteria

Screen texts are pending the designer (F15); error codes are final.

### Contract (US-1, US-5, US-8)

- **AC-1** Given a purchase contract with `ToBeFixed` pricing registered after this feature, then it has `purchase_fixation_rule` `PartialFixations` and a `fixation_deadline`, required and not before `delivery_from` (else 422 `invalid` on `fixation_deadline`, text pending the designer; G3); its harvest, adicional, payment modality, and delivery period follow [Contract](../../../backend/crates/finance/CLAUDE.md#contract).
- **AC-2** Given a purchase contract that existed before this feature, then it reads `PerPurchase`: each purchase under it is priced at registration at the lousa plus the adicional, the grain stays the producer's until then, and a fixation on it is 422 `fixation_not_allowed`; its row and its purchases are not changed by any migration ([finance, Tables](../../../backend/crates/finance/CLAUDE.md#tables); F11).
- **AC-3** Given a `PartialFixations` contract `get` or `list`, then it shows `delivered` (purchases not canceled allocated to it), `fixed` (the sum of its fixations), `to_fix` (delivered minus fixed), and the average fixed price (weighted by quantity).
- **AC-4** Given contracts past their `fixation_deadline` with `to_fix` above 0, when a user lists contracts with `fixation_overdue=true`, then exactly those are listed; no job fixes them (F5).
- **AC-5** Given a `PartialFixations` contract with `to_fix` above 0, when a user closes it, then 422 `contract_has_unfixed_grain`; with `to_fix` 0, it is closed (F7).
- **AC-5a** Given a `PartialFixations` contract, when a user with `contract:update` changes its `fixation_deadline` to a date not before `delivery_from`, then it is saved; to a date before it, or a `delivery_from` after the deadline, then 422 `invalid` on `fixation_deadline` (G3; [usecases](../../../backend/crates/finance/CLAUDE.md#contract-fixation-and-contractlink)).

### Delivery (US-2; F1, F8, F14)

- **AC-6** Given an open `PartialFixations` contract, when the clerk registers a purchase under it (`POST /purchases` with the contract), then the purchase is saved `Pending`, with no payable, and `PurchaseRegistered` is published; `inventory` moves the grain to the company's own stock with a `Purchase` transfer, or answers `PurchaseRejected` (`insufficient_stock`, ...) and the purchase is canceled, as today ([inventory, Purchases](../../../backend/crates/inventory/CLAUDE.md#purchases)).
- **AC-7** Given a delivery of another harvest than the contract's, then 422 `contract_harvest_mismatch`.
- **AC-8** Given grain delivered under the contract and not fixed, then the company can sell it like any grain in its own stock; the producer gets it back only by reversing the purchase's transfer in `inventory`.
- **AC-8a** Given a delivery with an item priced by a fixation, in whole or in part, when its transfer is reversed in `inventory`, then the purchase becomes `Reverted`, and its fixations and their payables don't change; the user removes the fixation and registers it again (G1; [Stock and pricing, Applying a movement](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement); what `delivered` and fixation remove do then: G5–G7).
- **AC-8b** Given a `Pending` delivery with an item priced by a fixation, when a user changes or undoes its contract or sets a spot price (`purchase update`), then 422 `purchase_has_fixation` (text pending the designer), and nothing changes (G2; [Purchase and Sale](../../../backend/crates/finance/CLAUDE.md#purchase-and-sale)).

### Fixation (US-3, US-4, US-6; F2, F3, F4, F6, F10, F12)

- **AC-9** Given an open `PartialFixations` contract with `to_fix` of 400 sacas, when a user with `fixation:create` registers a fixation of 350 sacas on a date not in the future, then its price is the lousa entry in effect (chosen as for a purchase's date) plus the contract's adicional, never typed; it keeps the lousa entry; and it prices the contract's `Pending` purchases, oldest first, in one transaction with its payable and its `ActionPerformed` ([Stock and pricing, Items](../../../backend/crates/finance/docs/stock-and-pricing.md#items), Examples).
- **AC-10** Given a fixation above `to_fix`, then 422 `fixation_exceeds_delivered`, and nothing is saved.
- **AC-11** Given a fixation with installments whose total differs from its value, then 422 `installments_total_mismatch`; without installments, its payable has one installment due by the contract's modality counted from the fixation: `OnFixation`, `fixed_on` plus `payment_term_days`; `Term`, `payment_due_on` (never before `fixed_on`) or `fixed_on` plus `payment_term_days`; `OnDelivery`, `fixed_on` ([Stock and pricing, Titles](../../../backend/crates/finance/docs/stock-and-pricing.md#titles)).
- **AC-12** Given a fixation, then its payable goes to the producer, described "Fixação de {produto} em {dd/mm/aaaa}", with category `GrainPurchase` and the fixation as origin.
- **AC-13** Given no lousa entry in effect for the product at the fixation's date, then 422 `board_price_missing`; a lousa entry used by a fixation can't be removed (`board_price_in_use`).
- **AC-14** Given a closed or removed contract, or a `PerPurchase` one, then a fixation is refused.
- **AC-15** Given a fixation whose payable has no settlement, when a user with `fixation:delete` removes it, then the purchase items it priced are unpriced again (their purchases back to `Pending`), its payable is removed, and `to_fix` grows by its quantity; with a settlement, 422 `title_has_settlements`.
- **AC-16** Given the producer has several CNPJs (#28), then each fixation names one of his establishments, default the contract's, else his main one, and its payable names it (built with the #28 slice).
- **AC-17** Given the contract's past deadline, when an employee registers a fixation of the rest, then it is an ordinary fixation (AC-9 to AC-12) at the lousa of that day plus the contract's adicional (G4).

### Margin, audit, export (US-7)

- **AC-18** Given a `PartialFixations` purchase contract linked to a sale contract, then its price for the margin is the average price of its fixations, weighted by quantity, and the margin is marked partial while part of the linked quantity isn't fixed; with no fixation, no margin ([ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink)).
- **AC-19** Registering or removing a fixation records one `ActionPerformed` (`finance.fixation.register` / `.remove`), with the producer in `subject_ids`.
- **AC-20** The company's data export keeps purchase fixations in `fixacoes.csv`, next to sale fixations (only adds rows and columns).

## Changes to the module docs (written 2026-11-22)

- **finance, CLAUDE.md:** glossary; The stock and the money; Contract (`purchase_fixation_rule`, `fixation_deadline`, pricing, computed `fixed`, `to_fix`, `fixation_overdue`); Fixation (purchase contracts, price, `board_price_id`, payable, establishment, harvest); ContractLink (margin); Purchase (items with `fixation_id`, status); value objects (`PurchaseFixationRule`); rule error codes (texts pending the designer); usecases (contract list, close, fixation register and remove, purchase register, board price remove); export; tables and the F11 migration; pricing serialization; Pending 1 replaced by the follow-ups G1–G4.
- **finance, Stock and pricing:** Registering a purchase, Applying a movement step 5, Pricing, Items, Later, Titles, and a new example (the #10 example of Ana kept, as the `PerPurchase` rule).
- **inventory:** one line in Purchases (nothing changes there).
- **weighing:** nothing: tickets post to the producer's balance, and the clerk registers the delivery as a purchase.
- **fiscal:** Pending 7 (F9; numbered 8 until block L), the purchase-side mirror of Pending 3, which stays.
- **#10 spec:** its purchase-fixation decisions and AC-4, AC-8, AC-10 hold only for `PerPurchase` contracts.
- **Dashboard #27:** contracts and fixations are out of its data; nothing changes.
- **Block L (written 2026-11-22):** finance CLAUDE.md, Contract (`fixation_deadline`, G3; the average fixed price on both sides), Fixation (`price_per_sack` past the deadline, G4), ContractLink (sale side weighted), Rule error texts, usecases (contract list, update, close; purchase update, G2), Tables (no `CHECK` on `fixation_deadline`), Pending 1 replaced by G5–G7; Stock and pricing, Applying a movement step 5 (G1).

## Screen texts (F15)

Pending `ux-ui-designer`: the contract's figures ("A fixar" and the others), the overdue list, the fixation form (with the lousa and the adicional shown, not typed), and the texts of `fixation_exceeds_delivered`, `contract_has_unfixed_grain`, `purchase_has_fixation` (G2), and the two `invalid` messages of `fixation_deadline` (missing; before the delivery start; G3); the user approves them before they go into the finance doc.

## Out of scope

- Fixations ahead of the contract on the exchange (B3, CBOT), hedging, and price triggers ("fixar quando a lousa chegar a X").
- Storage fees on grain waiting to be fixed (inventory Pending 1, planned separately).
- The producer's note itself (fiscal Pending 7).
- Converting contracts created before this feature (F11).

## Open questions (follow-ups of G1, finance Pending 1)

Example for all three: Ana delivers 300 sacas (purchase A) and 100 (purchase B); a fixation of 350 prices all of A and 50 of B. B's transfer is reversed: B becomes `Reverted` (G1).

1. **G5. Does a `Reverted` purchase count as delivered?** `delivered` is today "the purchases not canceled", so B still counts.
   - (a) It counts: the contract keeps showing 400 delivered and 50 to fix, although only 300 are in stock; after the fixation is removed, `to_fix` is 400 and a new fixation of 400 would have only 300 sacas `Pending` to price.
   - (b) It doesn't (only `Pending` and `Priced` purchases count): the contract shows 300 delivered and 350 fixed, 50 fixed beyond the delivered, until the fixation is removed; the close (F7) is refused while fixed differs from delivered.
   - **Recommended: (b)**: the figures match the stock and F4 holds again once the fixation is redone; it needs the "fixed beyond the delivered" figure on the screen and the close refusal (a new code, text by the designer).
2. **G6. Removing the fixation that priced a `Reverted` purchase.** Fixation remove today sends the purchases it priced back to `Pending`.
   - (a) A's items are unpriced and A goes back to `Pending`; B's items are unpriced and B stays `Reverted`, never priced again.
   - (b) Fixation remove is refused while it priced a `Reverted` purchase.
   - **Recommended: (a)**: it is the path G1 decided (remove, then register again, here 300 sacas).
3. **G7. The fixation's payable already has a settlement.** Fixation remove refuses it (`title_has_settlements`, "O título já tem baixas. Estorne-as antes.").
   - (a) The user reverses the settlements (estorno da baixa), removes the fixation, registers it again, and settles the new payable: existing usecases only, but the payment record moves to the new payable by hand.
   - (b) The fixation and its payable stay; the purchase stays `Reverted`, and the user settles the difference by hand with a manual title, as for a sale's reversal with settlements: no estorno, but the contract keeps 50 sacas fixed beyond the delivered for good.
   - **Recommended: (a)**: nothing new to build, and the contract's figures end right; every step is an audited user action.

## Reopening proposals (rules review of 2026-11-23, awaiting decision)

- **B2.6 (backlog #38):** a typed fixation price as an exception, with a specific permission and a required reason, the lousa plus the premium still the default. It reopens F2 and G4; they stand until the user reopens them.
- **B2.4 (backlog #36):** a fixation registered for a past date would take the lousa of the deal's time, not the end of that date.
- **B2.5 (backlog #37):** a negative premium on a purchase contract a fixar, with a permission.

Options and impact in [decisoes-para-o-luan](../decisoes-para-o-luan.md). The producer's note a fixar (F9, fiscal Pending 7) is in [perguntas-para-o-contador](../perguntas-para-o-contador.md), 7.5.
