# Purchase contract a fixar with partial fixations

**Status:** specified (wanted by the user on 2026-11-22; open questions F1–F15, none decided) · **Modules:** `finance` (contracts, fixations, purchases, titles, margin); `inventory` (the `Purchase` transfer, unchanged under F1 (a)); `fiscal` (the producer's note, F9) · **Company kinds:** `Farm`, `GrainMerchant` · **Changes:** [contract-payment-modalities](contract-payment-modalities.md) (#10, decided)

Rules today: [finance, Contract](../../../backend/crates/finance/CLAUDE.md#contract), [Fixation](../../../backend/crates/finance/CLAUDE.md#fixation), [ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink), [Purchase](../../../backend/crates/finance/CLAUDE.md#purchase), [Stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) (Registering a purchase, Pricing, Titles, the examples), [inventory, Purchases](../../../backend/crates/inventory/CLAUDE.md#purchases), [Reversing a movement](../../../backend/crates/inventory/CLAUDE.md#reversing-a-movement), [fiscal, Keeping a note issued elsewhere](../../../backend/crates/fiscal/CLAUDE.md#keeping-a-note-issued-elsewhere), [branches](branches.md) (#28).

## Problem

The user confirmed (2026-11-22) that a grain merchant buys from producers under a purchase contract "a fixar" fixed in parts: the producer delivers, and fixes the price of part of the grain at a time, when he chooses. Each partial fixation is priced and paid on its own.

What #10 decided, and what this changes:
- Today a `ToBeFixed` purchase contract has **no fixations**: each purchase under it is priced when it is registered (the lousa in effect plus the contract's adicional, never typed), and the grain stays in the producer's balance until then ([Stock and pricing, Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase)). A fixation on a purchase contract is 422 `fixation_not_allowed` (#10 AC-10).
- Fixations, with their own records, free quantity, and one title each, exist only on `ToBeFixed` sale contracts ([finance, Fixation](../../../backend/crates/finance/CLAUDE.md#fixation)).
- The user now wants fixations on purchase contracts too. How far they mirror the sale side (above all, whether the delivered grain becomes the company's before it is priced) is F1.

## User stories

- **US-1** As a grain buyer, I want to register a purchase contract a fixar with a producer (product, harvest, quantity, adicional, payment modality), so that his deliveries are bought under it and priced later, in parts.
- **US-2** As a grain buyer, I want to register a partial fixation of the contract when the producer calls to fix (quantity, moment, price), so that that part is priced and paid, and the rest stays to fix.
- **US-3** As a financial clerk, I want each fixation to generate its payable to the producer, due by the contract's payment modality, so that the cash flow is right.
- **US-4** As an owner or buyer, I want each contract to show what was delivered, fixed, and still to fix, with the average fixed price, so that I know my price exposure with each producer.
- **US-5** As a buyer, I want to undo a fixation registered by mistake while nothing was paid, so that the producer's position is right.
- **US-6** As an owner, I want the margin of my linked contracts to use the purchase fixations' prices, so that I see the margin of what is already fixed.
- **US-7** As a user of a system already in production, I want contracts registered before this feature to keep working as they were agreed.

## Acceptance criteria

Written so they hold whichever way the questions go; where an answer changes them, the question is named. Texts in quotes are provisional.

### Contract (US-1, US-7)

- **AC-1** Given a purchase contract with `ToBeFixed` pricing, then it takes partial fixations (under F11, only a contract created after this feature, or of the kind F1 (c) names); its harvest, adicional, payment modality, and delivery period follow [Contract](../../../backend/crates/finance/CLAUDE.md#contract).
- **AC-2** Given a contract created before this feature, then it keeps today's rule (each purchase priced at registration) and takes no fixation ([backend, Rules change forward](../../../backend/CLAUDE.md#changing-what-is-already-in-production); F11).
- **AC-3** Given a contract `get` or `list`, then it shows `delivered` (purchases not canceled allocated to it), `fixed` (the sum of its fixations), "A fixar" (delivered minus fixed, or quantity minus fixed: F4), and the average fixed price.

### Fixation (US-2, US-5)

- **AC-4** Given an open purchase contract a fixar, when a user with `fixation:create` registers a fixation (quantity in grams, greater than 0; `fixed_on` not in the future; the price as F2 decides), then it is saved and prices grain of the contract (F1), in one transaction with its payable (AC-7) and its `ActionPerformed`.
- **AC-5** Given the contract's fixations would exceed what may be fixed (the delivered and unfixed quantity, or the contract's quantity: F4), then 422 `fixation_exceeds_contract`.
- **AC-6** Given a closed or removed contract, then a fixation is refused; what happens to the unfixed quantity when the delivery period ends or the contract is closed is F5.
- **AC-7** Given a fixation, then its payable to the producer is generated by F3, due by the contract's payment modality (F10), described "Fixação de {produto} em {dd/mm/aaaa}", with category `GrainPurchase` and the fixation as origin.
- **AC-8** Given a fixation whose payable has no settlement, when a user with `fixation:delete` removes it, then the grain it priced is unpriced again and its payable is removed (F6); with a settlement, 422 `title_has_settlements`.
- **AC-9** Given the producer has several CNPJs (#28), then each fixation names one of his establishments, as F12 decides, and its payable names it.

### Stock (F1, F8)

- **AC-10** Under F1 (a): given a delivery under the contract, when the clerk registers the purchase without a price (`purchase register` with the contract, as `Pending`), then `inventory` moves the grain to the company's own stock with a `Purchase` transfer, as today ([inventory, Purchases](../../../backend/crates/inventory/CLAUDE.md#purchases)); fixations later price the contract's pending purchases, oldest first, as a sale contract's fixations price its sales ([Stock and pricing, Items](../../../backend/crates/finance/docs/stock-and-pricing.md#items)).
- **AC-11** Under F1 (b): given a fixation, then it also registers the purchase of its quantity, and the grain moves then; if the producer no longer has it, the fixation is refused with `insufficient_stock` (as #10 AC-8).
- **AC-12** Given a reversal of a purchase transfer of the contract, then the purchase is canceled as today, and the quantity it took from fixations is free again on them; a payable with settlements stays, and the purchase becomes `Reverted` (as a sale priced by fixations, [Stock and pricing, Applying a movement](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement) step 5).

### Margin, audit, export (US-6)

- **AC-13** Given a purchase contract a fixar linked to a sale contract, then its price for the margin is the average price of its fixations, and the margin is marked partial while part of the linked quantity isn't fixed ([ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink); F13).
- **AC-14** Registering or removing a fixation records one `ActionPerformed` (`finance.fixation.register` / `.remove`), with the producer in `subject_ids`.
- **AC-15** The company's data export keeps purchase fixations in `fixacoes.csv`, next to sale fixations (only adds rows).

## Checked against the module docs

Rules that change once the questions are answered (none is changed now; [finance, Pending 1](../../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined) holds the change):

- **finance, Fixation:** `contract_id` only sale contracts, `fixation_not_allowed` on purchase contracts; "the buyer's price, typed"; "one receivable from the buyer".
- **finance, Contract:** `ToBeFixed` "a purchase contract's purchases take the lousa in effect when each one is registered, plus `premium`"; computed `fixed` "for a purchase contract, the same as `delivered`".
- **finance, ContractLink:** a `ToBeFixed` purchase contract's price for the margin is "the average price of its purchases".
- **finance, usecases:** fixation register "A purchase contract's fixation is a purchase register"; fixation remove "only while no sale item uses it"; contract update/remove "before any allocation or fixation".
- **finance, Stock and pricing:** The stock and the money ("A fixation of a purchase contract a fixar is such a purchase: the grain becomes the company's when the producer fixes"), Registering a purchase ("This is how a producer fixes part of a contract a fixar"), Items ("A purchase has one item"), Titles ("one per purchase (each one is a fixation of the purchase contract)"), and the example of producer Ana.
- **#10 spec:** Decisions "Purchase por fixação: the grain stays the producer's until he fixes; each fixation is a purchase at the lousa in effect at that moment, plus the contract's adicional, never typed"; Confirmed by the user "A purchase fixation is priced at the lousa in effect plus the contract's adicional, never typed"; AC-4, AC-8, AC-10. F2 may keep or change the price rule; F1 (a) changes when the grain becomes the company's.
- **inventory:** nothing changes under F1 (a) or (b): a delivery or a fixation still becomes a `Purchase` transfer from `finance`, refused with `PurchaseRejected` when the producer doesn't have the grain. Under F1 (a), delivered unfixed grain is the company's, so the producer can't withdraw it (F8).
- **weighing:** nothing changes: tickets post to the producer's balance.
- **fiscal:** the producer issues his own note, and `fiscal` keeps it linked to a purchase; when he issues it for grain a fixar (at delivery with an estimated value, at each fixation, or a complementary note) is F9, the purchase-side mirror of [fiscal, Pending 3](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).
- **party / #28:** a fixation names one of the producer's establishments (F12), as a sale fixation names the buyer's (#28 AC-13).
- **Dashboard #27:** contracts and fixations are out of its data (Out of scope there); nothing changes.

## Out of scope

- Fixations ahead of the contract on the exchange (B3, CBOT), hedging, and price triggers ("fixar quando a lousa chegar a X").
- Storage fees on grain waiting to be fixed (inventory Pending 1, planned separately).
- The producer's note itself: the producer issues it; only its link and warnings are here.

## Open questions (none decided)

1. **F1. When does the delivered grain become the company's?**
   - (a) At delivery: the clerk registers each delivery as a purchase under the contract without a price (a `Pending` purchase, which `purchase register` already allows); the grain moves to the company's own stock then; fixations price the pending purchases later, oldest first, as on the sale side.
   - (b) At each fixation, as today: the grain stays in the producer's balance, and each fixation also registers the purchase of its quantity.
   - (c) Either, chosen per contract ("entregue a fixar" or "depositado a fixar").
   - **Recommended: (a)**: it is what "compra a fixar" usually means (the merchant receives and can trade the grain, the producer keeps the price risk), it mirrors the sale contract a fixar already built, and it reuses `Pending` purchases; (b) is close to today's rule, with only a fixation record added.
2. **F2. Price of each partial fixation?**
   - (a) The lousa in effect at the fixation's moment plus the contract's adicional, never typed (today's confirmed rule, #10).
   - (b) A price negotiated with the producer, typed.
   - (c) The lousa plus the adicional by default, editable (with `fixation:update`, say, and a reason).
   - **Recommended: (a)**, unless the producers' fixations are negotiated: the user confirmed "never typed" for purchase fixations in #10; (b) or (c) if that changed.
3. **F3. Titles per fixation?**
   - (a) One payable per fixation, with one installment, or the installments typed at the fixation (their total must equal its value, as `installments_total_mismatch`).
   - (b) One payable per purchase, its value growing as fixations price it.
   - (c) One payable per contract, with an installment per fixation.
   - **Recommended: (a)**: it mirrors the sale fixation's receivable and the purchase's own installments, and the producer is paid per fixation.
4. **F4. May the producer fix more than he has delivered?**
   - (a) No: only up to the delivered and unfixed quantity.
   - (b) Yes, up to the contract's quantity; a fixation ahead of delivery prices later deliveries, and its payable grows with them (as the sale side, #10 AC-9).
   - **Recommended: (a)**: the merchant never owes for grain not received; under F1 (b) it is (a) by nature.
5. **F5. Unfixed grain at the end of the contract** (delivery period over, or the contract closed)?
   - (a) It stays to fix with no deadline; closing is refused while delivered grain is unfixed.
   - (b) The contract has a fixation deadline; at the deadline the clerk fixes the rest at the lousa of that day (the system lists the contracts past it), never automatically.
   - (c) At the deadline the system fixes the rest at the lousa automatically.
   - (d) The unfixed grain goes back to the producer's balance (a deposit again).
   - **Recommended: (b)**: a deadline is how such contracts are usually written; an automatic price (c) is a money decision taken by a job; (d) only works under F1 (a) with a reversal.
6. **F6. Undoing a fixation?**
   - (a) Remove it while its payable has no settlement: the grain it priced is unpriced again, its payable is removed.
   - (b) Never; a mistake is fixed by a counter-fixation.
   - **Recommended: (a)**, as a sale fixation today; under F1 (b), removing it also reverses its purchase's transfer, only while the company still has the grain.
7. **F7. Canceling the contract when the producer gives up before fixing?**
   - (a) Allowed only with nothing delivered and unfixed; delivered grain must be fixed first (or undone by reversing its purchases' transfers while the company still has the grain).
   - (b) The unfixed grain goes back to the producer's balance automatically.
   - **Recommended: (a)**: every stock change stays an audited movement the user asks for.
8. **F8. Withdrawals, sales, and transfers of grain waiting to be fixed?**
   - Under F1 (a): the grain is the company's: may the company sell it before it is fixed (recommended: yes, it is its grain), and may the producer take back unfixed grain (recommended: only by reversing its purchase, F7)?
   - Under F1 (b): the grain is the producer's: may he withdraw grain the contract still has to fix, so the contract can't be fully fixed (recommended: yes, with a warning showing the contract's unfixed quantity), or is it reserved?
9. **F9. The producer's note for grain a fixar?** At delivery with an estimated value, then a complementary note at each fixation; or one note per fixation; or one at the end. To define with the accountant; it decides whether a note links to a purchase or to a fixation, and what the #28 warning (AC-17) compares. Doesn't block the finance part.
10. **F10. Payment modalities on a purchase contract a fixar?** Recommended: as the sale side: `OnFixation`, `payment_term_days` after each fixation; `Term`, `payment_due_on` or `payment_term_days` after each fixation, never before it; `OnDelivery`, on the fixation's date.
11. **F11. Contracts a fixar created before this feature?**
   - (a) They keep today's rule; the new behavior is only for contracts created after.
   - (b) They are converted.
   - **Recommended: (a)**: rules change forward, and their purchases were priced as agreed. Whether today's mode stays available for new contracts is F1 (c).
12. **F12. The producer's CNPJ per fixation (#28)?** Recommended: each fixation chooses one of his establishments, default the contract's (if set), else the main one, as a sale fixation (#28 AC-13).
13. **F13. Margin?** Recommended: the purchase contract's price is the average of its fixations, partial while the linked quantity isn't all fixed (AC-13).
14. **F14. Harvest?** Recommended: as today, only deliveries of the contract's harvest are allocated to it (`contract_harvest_mismatch`), and fixations price only those.
15. **F15. Screen texts.** To write with `ux-ui-designer` once F1–F5 are decided.
