# Drying and cleaning fee by grain condition (tabela de taxa de secagem e limpeza)

**Status:** specified; the rules are decided (user, 2026-11-27, B10; confirmed as R6 of the user directive of 2026-11-26; Q-F1 to Q-F7 and the permission names decided by the user 2026-11-27, Phase 0 review; Q-F8 to Q-F11 and the AC-5 warning decided by the user 2026-12-03; Q-F8 (a), Q-F9 (a) and the AC-5 text confirmed again 2026-12-14, group H); no open question; the outbound FIFO by safra (#99) enters main before this is built (user, 2026-12-03); needs the Architect and the designer; Phase 3 (features frozen until Phases 0–2). R6 also keeps the `drying` module (the removal decisions of 2026-10-28/29 and 2026-11-14 are revoked) and asks the Architect to define how the dryer log and drying cost relate to the fee, so the cerealista sees the drying margin · **Backlog:** #98 · **Modules:** `finance` (the table, the rate locked per receipt, the withdrawal's charge), `weighing` (the measured moisture and impurity; an impurity mark on discount codes like the moisture mark), `inventory` (the receipts' order), `drying` (its cost comparison reads the fee), `app`, frontend · **Company kinds:** `GrainMerchant` only

Rules: [finance, Withdrawal, the fee table's details](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal), [finance, Settings](../../../backend/crates/finance/docs/board-price-and-settings.md), [finance, permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions), [weighing, DiscountAlias and its moisture mark](../../../backend/crates/weighing/docs/linking.md), [weighing, a change at the scale recomputes the receipt's fee](../../../backend/crates/weighing/docs/scales-and-import.md), [finance, service contracts](../../../backend/crates/finance/docs/service-contracts.md) (#84), [finance, sócios fee-free](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal) (#123), [inventory, Tickets (FIFO by safra)](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets) (#99, [outbound-fifo-by-harvest](outbound-fifo-by-harvest.md)), [inventory, Pending 1 (storage fee)](../../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined).

## Problem

| Who | Problem |
|---|---|
| The cerealista's office | The fee is one number per company (`drying_cleaning_fee_per_sack`), changed by hand on each withdrawal, while the real price depends on how wet and dirty the grain arrived. |
| The owner | Nobody can tell later which rate a load deserved; a rate changed by hand leaves no reason. |

## Decided (user, 2026-11-27 and 2026-12-03)

| Rule | Decision |
|---|---|
| The table | per company and per safra; two scales summed: a drying rate per saca by moisture range plus a cleaning rate per saca by impurity range (Q-F1 (b)) |
| Who edits it | `drying_fee_table:update` (the owner always has it) |
| Changes | versioned, never retroactive: a new version applies only to receipts after it |
| When the rate is set | at receipt: from the moisture and impurity measured on the inbound ticket, the rates of the table version in force are locked on that receipt |
| No measured value, or a safra without a table | the receipt waits as "sem taxa definida" until someone with the override permission sets it; the table screen warns when a safra in progress has no table (Q-F2 (b), Q-F6 (a)) |
| Only one of the two values measured | the whole receipt waits as "sem taxa definida" (Q-F8 (a), 2026-12-03) |
| Override | per receipt, `drying_fee_override:update`, mandatory reason, audited |
| When it is charged | at the withdrawal, using the rates locked at receipt; the receipts are consumed oldest first within each safra (Q-F3 (a)), the safras in the outbound FIFO order (#99) |
| A withdrawal consuming a receipt without a rate | only the fee charge waits: the withdrawal stays `Pending` until every consumed receipt has a rate, then it is priced; the physical withdrawal, the ticket and the stock are never blocked (Q-F9 (a) with the user's change, 2026-12-03) |
| Grain sold to the cerealista | pays no fee (intentional); it consumes receipts like a withdrawal |
| Grain without a receipt rate (Q-F4) | sacas beyond the producer's receipts pay no fee; grain received before the table is charged at the current `drying_cleaning_fee_per_sack` |
| Service contracts (Q-F5, Q-F11) | a ticket linked to a service contract is billed only by its statement; the withdrawal-fee waiver covers the measured quantity (#84 W1, 2026-12-01), and the excess sacas pay the rates locked on the receipts they consume, as any withdrawal (Q-F11 (a), 2026-12-03) |
| A sócio's withdrawal (#123, Q-F10) | while Settings `shareholder_withdrawals_fee_free` is on, a sócio's withdrawal keeps fee 0 and is never `Pending`, also when a receipt it consumes has no rate; his receipts are still consumed in the FIFO order, like a sale (Q-F10 (a), 2026-12-03) |
| Existing withdrawals (Q-F7) | keep their fee and receivable |
| What it replaces | the hand-edited `fee_per_sack` of a withdrawal and the single `drying_cleaning_fee_per_sack` (kept only for grain received before the table) |

## User stories

- As an owner, I want to set each safra's fee table by moisture and impurity, so that each load pays for the drying and cleaning it really needed.
- As the office, I want the rate set automatically when the grain arrives, so that I don't price each withdrawal by hand.
- As an owner, I want any change of a load's rate to need a permission and a reason, so that I can trust the charges.
- As the office, I want to see the receipts without a rate, so that none leaves the warehouse uncharged by mistake.
- As the scale operator, I want the truck to leave even when a receipt has no rate yet, so that a missing rate never stops the yard.

## Acceptance criteria

All rules: [finance, Withdrawal, the fee table's details](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal).

- **AC-1** Given a member with `drying_fee_table:update`, when he saves safra 2026/27's table for soja (moisture ranges with a drying rate, impurity ranges with a cleaning rate), then a new version exists from that moment, audited; without the permission: 403 `forbidden`. (Q-F1)
- **AC-2** Given a table version v1, and v2 saved on 10/03, when a ticket received on 09/03 is withdrawn on 15/03, then its rate is v1's (never retroactive).
- **AC-3** Given the table has drying R$ 3,00 for 17,1% to 19,0% moisture and cleaning R$ 0,80 for 1,1% to 2,0% impurity, when João's inbound ticket with 18,0% moisture and 2,0% impurity is posted to the stock, then R$ 3,80 per saca (R$ 3,00 + R$ 0,80) is locked on that receipt and shown on the ticket. (Q-F1 (b))
- **AC-4** Given an inbound ticket whose scale sent no moisture and no impurity, when it is posted, then the receipt has no rate and appears in the list "Sem taxa definida"; given a member with `drying_fee_override:update`, when he sets its rate with a reason, then it leaves the list, audited. (Q-F2 (b))
- **AC-4a** Given the table of AC-3, when João's inbound ticket arrives with 18,0% moisture and no impurity value (or with 2,0% impurity and no moisture value), then no rate is locked on that receipt, not even the measured scale's R$ 3,00 (or R$ 0,80), and the receipt appears in "Sem taxa definida" like AC-4. (Q-F8 (a), 2026-12-03)
- **AC-5** Given safra 2026/27 is in progress and has no table, when a ticket of that safra is received, then the receipt waits in "Sem taxa definida"; and when a member opens the table screen, then it shows "A safra 2026/27 está em andamento e não tem tabela de taxa. Os recebimentos ficam sem taxa definida até a tabela ser cadastrada." with a button or link "Cadastrar tabela de taxas" that opens a new table for that safra (shown to whoever has `drying_fee_table:update`; the designer decides how the others see it). (Q-F6 (a); text and button approved by the user 2026-12-03; text confirmed 2026-12-14, with `{safra}` the safra's name)
- **AC-6** Given a member with `drying_fee_override:update`, when he changes a receipt's rate with a reason, then the rate changes, the audit has the old and new rates and the reason; without the reason: 422 `invalid` on `reason`; without the permission: 403 `forbidden`.
- **AC-7** Given João has receipts in 2025/26 of 60 sacas on 05/03 at R$ 3,80 and 80 sacas on 20/03 at R$ 2,50, when he withdraws 100 sacas of 2025/26, then the fee is 60 × R$ 3,80 + 40 × R$ 2,50 = R$ 328,00, with no hand edit of `fee_per_sack`, and 40 sacas of the 20/03 receipt remain. (Q-F3 (a))
- **AC-7a** Given João has receipts in 2025/26 of 60 sacas on 05/03 at R$ 3,80 and 80 sacas on 20/03 "sem taxa definida", when his outbound ticket of 100 sacas is posted, then the truck's ticket is posted to the stock and João's balance goes down by 100 sacas as today (nothing in the scale or the stock waits), the withdrawal is registered `Pending` with no fee and no receivable, and it shows the receipts still without a rate; when a member with `drying_fee_override:update` sets R$ 2,50 on the 20/03 receipt with a reason, then the withdrawal is priced at 60 × R$ 3,80 + 40 × R$ 2,50 = R$ 328,00 and its receivable is created. (Q-F9 (a) with the user's change, 2026-12-03)
- **AC-8** Given the same receipts as AC-7, when João sells 70 sacas to the cerealista (a purchase), then those sacas pay no fee, the 05/03 receipt and 10 sacas of the 20/03 receipt are consumed, and a later withdrawal of 70 sacas is charged 70 × R$ 2,50. (B10, Q-F3)
- **AC-9** Given João has 50 sacas of receipts and withdraws 80 (his balance goes to −30, the 30 sold to him at the lousa plus the markup), then only the 50 sacas pay the fee. (Q-F4)
- **AC-10** Given grain João delivered before the company's first table version, when he withdraws it, then it is charged at the company's `drying_cleaning_fee_per_sack` in effect at the withdrawal. (Q-F4)
- **AC-11** Given a ticket linked to a service contract (#84), then the table does not charge it (billed by the statement). Given João's service contract waives 60 sacas (its measured quantity) and his receipts of AC-7, when he withdraws 100 sacas, then 60 sacas are waived and the 40 excess sacas pay the rates locked on the receipts they consume in the FIFO order (the waiver decides how many sacas are free, the receipts decide the rate), never the flat `drying_cleaning_fee_per_sack` except for grain received before the table (AC-10). (Q-F5, Q-F11 (a), 2026-12-03)
- **AC-11a** Given Pedro is a sócio in Settings and `shareholder_withdrawals_fee_free` is on, when he withdraws 100 sacas consuming receipts with rates and receipts "sem taxa definida", then the withdrawal is `Priced` with fee 0 and no receivable, never `Pending`, and the receipts it consumed leave the FIFO like a sale's, so they are never charged later. (Q-F10 (a), 2026-12-03; #123)
- **AC-12** Given withdrawals registered before the release, then their fee and receivable do not change. (Q-F7)

## Out of scope

- The storage fee and the technical loss on third parties' grain (deferred together, inventory Pending 1).
- A fee charged at receipt.
- How the `drying` module's cost relates to the fee (the Architect, R6).
- Blocking a truck, a ticket or a stock movement because of a missing rate (Q-F9, user 2026-12-03).

## Open questions

None for the user. For the Architect: which receipts the waived sacas of AC-11 consume (the oldest first, as the rest of the withdrawal, is the PO's reading of Q-F3).

## Resolved

Q-F1 (b), Q-F2 (b), Q-F3 (a), Q-F4 (PO recommendation), Q-F5 (PO recommendation), Q-F6 (a), Q-F7 (keep): user, 2026-11-27, Phase 0 review. Q-F8 (a); Q-F9 (a) with the change that only the fee charge waits and the physical withdrawal and the ticket are never blocked; the AC-5 warning text with the button "Cadastrar tabela de taxas"; Q-F10 (a) a sócio's withdrawal keeps fee 0 and is never `Pending` (rejected: the table charges him); Q-F11 (a) the excess sacas over the measured quantity pay the rates locked on the receipts consumed (rejected: the flat `drying_cleaning_fee_per_sack`): user, 2026-12-03. Q-F8 (a), Q-F9 (a) and the AC-5 text "A safra {safra} está em andamento e não tem tabela de taxa. Os recebimentos ficam sem taxa definida até a tabela ser cadastrada." confirmed again by the user 2026-12-14 (group H, the stale board items), nothing changed. See Decided.

## Notes for the Architect

- The receipts' order (Q-F3) needs a per-receipt remaining quantity (or a derivation from the movements), which is also the base the storage fee will need (inventory Pending 1).
- `drying`'s cost comparison reads `drying_cleaning_fee_per_sack`: with variable rates it needs the average rate charged in the period.
- An impurity mark on `weighing`'s discount codes, beside the moisture mark.
- Q-F9: a `Pending` withdrawal must be priced when the last receipt it consumed gets its rate (an override, or a table saved for a safra that had none if the rate is then set); ADR 0008 Delta 1 already treats a receipt consumed only by a `Pending` withdrawal as not linked. Today's `Pending` (no fee in Settings) is priced by hand; this one needs a trigger.
- ADR 0008 (lines on #98) still says Q-F8 and Q-F9 are open; the text there matches the decisions (Q-F8 (a): "sem taxa definida" as a whole; Q-F9 (a)).
