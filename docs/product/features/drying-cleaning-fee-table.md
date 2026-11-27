# Drying and cleaning fee by grain condition (tabela de taxa de secagem e limpeza)

**Status:** specified; the rules are decided (user, 2026-11-27, B10; confirmed as R6 of the user directive of 2026-11-26, Phase 3, features frozen until Phases 0–2), blocked by Q-F1 to Q-F7 and the Architect. R6 also keeps the `drying` module (the removal decisions of 2026-10-28/29 and 2026-11-14 are revoked) and asks the Architect to define how the dryer log and drying cost relate to the fee, so the cerealista sees the drying margin · **Backlog:** #98 · **Modules:** `finance` (the table, the rate locked per receipt, the withdrawal's charge), `weighing` (the measured moisture and impurity; an impurity mark on discount codes like the moisture mark), `inventory` (the receipts' order, if Q-F3 (a)), `drying` (its cost comparison reads the fee), `app`, frontend · **Company kinds:** `GrainMerchant` only

Rules today: [finance, Withdrawal](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal), [finance, Settings](../../../backend/crates/finance/docs/board-price-and-settings.md), [weighing, DiscountAlias and its moisture mark](../../../backend/crates/weighing/docs/linking.md), [finance, service contracts](../../../backend/crates/finance/docs/service-contracts.md) (#84), [inventory, Pending 1 (storage fee)](../../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined).

## Problem

| Who | Problem |
|---|---|
| The cerealista's office | The fee is one number per company (`drying_cleaning_fee_per_sack`), changed by hand on each withdrawal, while the real price depends on how wet and dirty the grain arrived. |
| The owner | Nobody can tell later which rate a load deserved; a rate changed by hand leaves no reason. |

## Decided (user, 2026-11-27)

| Rule | Decision |
|---|---|
| The table | configurable per company and per safra, by moisture range and impurity range, each with a rate per saca |
| Who edits it | only with a specific permission (proposed name `drying_fee_table:update`; the owner always has it) |
| Changes | versioned, never retroactive: a new version applies only to receipts after it |
| When the rate is set | at receipt: from the moisture and impurity measured on the inbound ticket, the rate of the table version in force is locked on that receipt |
| Override | per ticket, with a specific permission (proposed `drying_fee_override:update`) and a mandatory reason, audited |
| When it is charged | at the withdrawal, using the rates locked at receipt |
| Grain sold to the cerealista | pays no fee (intentional) |
| What it replaces | the hand-edited `fee_per_sack` of a withdrawal and the single `drying_cleaning_fee_per_sack` |

## User stories

- As an owner, I want to set each safra's fee table by moisture and impurity, so that each load pays for the drying and cleaning it really needed.
- As the office, I want the rate set automatically when the grain arrives, so that I don't price each withdrawal by hand.
- As an owner, I want any change of a load's rate to need a permission and a reason, so that I can trust the charges.

## Acceptance criteria (draft, final after Q-F1 to Q-F7)

- **AC-1** Given a member with `drying_fee_table:update`, when he saves safra 2026/27's table for soja (ranges of moisture and impurity, each with a rate), then a new version exists from that moment, audited; without the permission: 403 `forbidden`.
- **AC-2** Given a table version v1, and v2 saved on 10/03, when a ticket received on 09/03 is withdrawn on 15/03, then its rate is v1's (never retroactive).
- **AC-3** Given an inbound ticket of producer João with 18,0% moisture and 2,0% impurity, when it is posted to the stock, then the rate of the range containing those values (per Q-F1) is locked on that receipt, shown on the ticket.
- **AC-4** Given a member with `drying_fee_override:update`, when he changes a receipt's rate with a reason, then the rate changes, the audit has the old and new rates and the reason; without the reason: 422 `invalid` on `reason`; without the permission: 403 `forbidden`.
- **AC-5** Given João withdraws 100 sacas, then the withdrawal's fee is the sum of the sacas taken from each receipt times its locked rate (receipts consumed per Q-F3), with no hand edit of `fee_per_sack`.
- **AC-6** Given João sells 50 sacas to the cerealista (a purchase), then those sacas pay no fee, and the receipts they consume (per Q-F3) are no longer charged at a later withdrawal.
- **AC-7** Given a ticket linked to a service contract (#84), then the table does not charge it (Q-F5).

## Out of scope

- The storage fee and the technical loss on third parties' grain (deferred together, inventory Pending 1).
- A fee charged at receipt.

## Open questions

- **Q-F1 Shape of the table.** (a) one grid: each row a moisture range and an impurity range together, with one rate; (b) two scales summed: drying by moisture range plus cleaning by impurity range. Recommendation: (b): it is how cerealistas usually quote "secagem + limpeza", and it needs far fewer rows.
- **Q-F2 A ticket without a measured value** (no moisture or impurity sent by the scale). (a) the lowest range's rate; (b) no rate: the receipt waits in a list "sem taxa definida" until someone with the override permission sets it. Recommendation: (b): a missing measurement is not a dry, clean load.
- **Q-F3 Which receipts a withdrawal or sale consumes,** since a producer's balance is not split by ticket today. (a) the oldest receipts first within each safra (FIFO by receipt, matching #99's FIFO by safra); (b) the average rate of the producer's remaining receipts in that safra. Recommendation: (a): each saca keeps the rate of the load it came from, and a sale consumes the oldest receipts like a withdrawal.
- **Q-F4 Grain without a receipt rate.** Sacas withdrawn beyond the producer's receipts (a negative balance, bought at the lousa plus the markup) and grain received before the table existed. Recommendation: no fee on the part beyond the receipts (it is a sale anyway); grain received before the table uses the company's current `drying_cleaning_fee_per_sack`, so nothing already in the warehouse becomes free.
- **Q-F5 Service contracts (#84).** Recommendation: a ticket linked to a service contract is billed only by its statement (medição), never by the table; a contract with "Isenta taxa de retirada" keeps the withdrawal fee at 0, as today.
- **Q-F6 A safra without a table.** (a) the receipt waits "sem taxa definida" as in Q-F2 (b); (b) the previous safra's table applies. Recommendation: (a), with a warning on the table screen when a safra in progress has none.
- **Q-F7 Withdrawals already registered.** Recommendation: they keep their fee and receivable; the table applies from its first version on.

## Notes for the Architect

- The receipts' order (Q-F3) needs a per-receipt remaining quantity (or a derivation from the movements), which is also the base the storage fee will need (inventory Pending 1).
- `drying`'s cost comparison reads `drying_cleaning_fee_per_sack`: with variable rates it needs the average rate charged in the period.
- An impurity mark on `weighing`'s discount codes, beside the moisture mark.
