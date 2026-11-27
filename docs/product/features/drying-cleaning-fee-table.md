# Drying and cleaning fee by grain condition (tabela de taxa de secagem e limpeza)

**Status:** specified; the rules are decided (user, 2026-11-27, B10; confirmed as R6 of the user directive of 2026-11-26; Q-F1 to Q-F7 and the permission names decided by the user 2026-11-27, Phase 0 review); Q-F8 and Q-F9 open; needs the Architect and the designer; Phase 3 (features frozen until Phases 0–2). R6 also keeps the `drying` module (the removal decisions of 2026-10-28/29 and 2026-11-14 are revoked) and asks the Architect to define how the dryer log and drying cost relate to the fee, so the cerealista sees the drying margin · **Backlog:** #98 · **Modules:** `finance` (the table, the rate locked per receipt, the withdrawal's charge), `weighing` (the measured moisture and impurity; an impurity mark on discount codes like the moisture mark), `inventory` (the receipts' order), `drying` (its cost comparison reads the fee), `app`, frontend · **Company kinds:** `GrainMerchant` only

Rules: [finance, Withdrawal, the fee table's details](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal), [finance, Settings](../../../backend/crates/finance/docs/board-price-and-settings.md), [finance, permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions), [weighing, DiscountAlias and its moisture mark](../../../backend/crates/weighing/docs/linking.md), [finance, service contracts](../../../backend/crates/finance/docs/service-contracts.md) (#84), [inventory, Tickets (FIFO by safra)](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets), [inventory, Pending 1 (storage fee)](../../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined).

## Problem

| Who | Problem |
|---|---|
| The cerealista's office | The fee is one number per company (`drying_cleaning_fee_per_sack`), changed by hand on each withdrawal, while the real price depends on how wet and dirty the grain arrived. |
| The owner | Nobody can tell later which rate a load deserved; a rate changed by hand leaves no reason. |

## Decided (user, 2026-11-27)

| Rule | Decision |
|---|---|
| The table | per company and per safra; two scales summed: a drying rate per saca by moisture range plus a cleaning rate per saca by impurity range (Q-F1 (b)) |
| Who edits it | `drying_fee_table:update` (the owner always has it) |
| Changes | versioned, never retroactive: a new version applies only to receipts after it |
| When the rate is set | at receipt: from the moisture and impurity measured on the inbound ticket, the rates of the table version in force are locked on that receipt |
| No measured value, or a safra without a table | the receipt waits as "sem taxa definida" until someone with the override permission sets it; the table screen warns when a safra in progress has no table (Q-F2 (b), Q-F6 (a)) |
| Override | per receipt, `drying_fee_override:update`, mandatory reason, audited |
| When it is charged | at the withdrawal, using the rates locked at receipt; the receipts are consumed oldest first within each safra (Q-F3 (a)), the safras in the outbound FIFO order (#99) |
| Grain sold to the cerealista | pays no fee (intentional); it consumes receipts like a withdrawal |
| Grain without a receipt rate (Q-F4) | sacas beyond the producer's receipts pay no fee; grain received before the table is charged at the current `drying_cleaning_fee_per_sack` |
| Service contracts (Q-F5) | a ticket linked to a service contract is billed only by its statement; "Isenta taxa de retirada" keeps the withdrawal fee at 0 |
| Existing withdrawals (Q-F7) | keep their fee and receivable |
| What it replaces | the hand-edited `fee_per_sack` of a withdrawal and the single `drying_cleaning_fee_per_sack` (kept only for grain received before the table) |

## User stories

- As an owner, I want to set each safra's fee table by moisture and impurity, so that each load pays for the drying and cleaning it really needed.
- As the office, I want the rate set automatically when the grain arrives, so that I don't price each withdrawal by hand.
- As an owner, I want any change of a load's rate to need a permission and a reason, so that I can trust the charges.
- As the office, I want to see the receipts without a rate, so that none leaves the warehouse uncharged by mistake.

## Acceptance criteria

All rules: [finance, Withdrawal, the fee table's details](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal).

- **AC-1** Given a member with `drying_fee_table:update`, when he saves safra 2026/27's table for soja (moisture ranges with a drying rate, impurity ranges with a cleaning rate), then a new version exists from that moment, audited; without the permission: 403 `forbidden`. (Q-F1)
- **AC-2** Given a table version v1, and v2 saved on 10/03, when a ticket received on 09/03 is withdrawn on 15/03, then its rate is v1's (never retroactive).
- **AC-3** Given the table has drying R$ 3,00 for 17,1% to 19,0% moisture and cleaning R$ 0,80 for 1,1% to 2,0% impurity, when João's inbound ticket with 18,0% moisture and 2,0% impurity is posted to the stock, then R$ 3,80 per saca (R$ 3,00 + R$ 0,80) is locked on that receipt and shown on the ticket. (Q-F1 (b))
- **AC-4** Given an inbound ticket whose scale sent no moisture and no impurity, when it is posted, then the receipt has no rate and appears in the list "Sem taxa definida"; given a member with `drying_fee_override:update`, when he sets its rate with a reason, then it leaves the list, audited. (Q-F2 (b))
- **AC-5** Given safra 2026/27 has no table, when a ticket of that safra is received, then the receipt waits in "Sem taxa definida", and the table screen shows "A safra {safra} está em andamento e não tem tabela de taxa. Os recebimentos ficam sem taxa definida até a tabela ser cadastrada." (Q-F6 (a); text proposed, open to the user's veto)
- **AC-6** Given a member with `drying_fee_override:update`, when he changes a receipt's rate with a reason, then the rate changes, the audit has the old and new rates and the reason; without the reason: 422 `invalid` on `reason`; without the permission: 403 `forbidden`.
- **AC-7** Given João has receipts in 2025/26 of 60 sacas on 05/03 at R$ 3,80 and 80 sacas on 20/03 at R$ 2,50, when he withdraws 100 sacas of 2025/26, then the fee is 60 × R$ 3,80 + 40 × R$ 2,50 = R$ 328,00, with no hand edit of `fee_per_sack`, and 40 sacas of the 20/03 receipt remain. (Q-F3 (a))
- **AC-8** Given the same receipts, when João sells 70 sacas to the cerealista (a purchase), then those sacas pay no fee, the 05/03 receipt and 10 sacas of the 20/03 receipt are consumed, and a later withdrawal of 70 sacas is charged 70 × R$ 2,50. (B10, Q-F3)
- **AC-9** Given João has 50 sacas of receipts and withdraws 80 (his balance goes to −30, the 30 sold to him at the lousa plus the markup), then only the 50 sacas pay the fee. (Q-F4)
- **AC-10** Given grain João delivered before the company's first table version, when he withdraws it, then it is charged at the company's `drying_cleaning_fee_per_sack` in effect at the withdrawal. (Q-F4)
- **AC-11** Given a ticket linked to a service contract (#84), then the table does not charge it (billed by the statement); given a contract with "Isenta taxa de retirada", then the withdrawal's fee is 0, as today. (Q-F5)
- **AC-12** Given withdrawals registered before the release, then their fee and receivable do not change. (Q-F7)

## Out of scope

- The storage fee and the technical loss on third parties' grain (deferred together, inventory Pending 1).
- A fee charged at receipt.
- How the `drying` module's cost relates to the fee (the Architect, R6).

## Open questions

- **Q-F8 Only one of the two values measured** (moisture sent, impurity missing, or the opposite). (a) the receipt waits "sem taxa definida" as a whole, as Q-F2 (b); (b) the measured scale's rate is locked and only the missing one waits. Recommendation: (a): one rate per receipt, one list, and a missing measurement is never read as clean or dry.
- **Q-F9 A withdrawal that consumes a receipt still "sem taxa definida".** (a) the withdrawal stays `Pending` (no fee yet, as today's withdrawal without a fee) until every consumed receipt has a rate, then it is priced; (b) it is priced at once with 0 for that part. Recommendation: (a): no load leaves uncharged, and the `Pending` state already exists.

## Resolved

Q-F1 (b), Q-F2 (b), Q-F3 (a), Q-F4 (PO recommendation), Q-F5 (PO recommendation), Q-F6 (a), Q-F7 (keep): user, 2026-11-27, Phase 0 review; see Decided.

## Notes for the Architect

- The receipts' order (Q-F3) needs a per-receipt remaining quantity (or a derivation from the movements), which is also the base the storage fee will need (inventory Pending 1).
- `drying`'s cost comparison reads `drying_cleaning_fee_per_sack`: with variable rates it needs the average rate charged in the period.
- An impurity mark on `weighing`'s discount codes, beside the moisture mark.
