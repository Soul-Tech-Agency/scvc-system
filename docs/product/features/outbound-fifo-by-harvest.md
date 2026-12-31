# Outbound tickets take the oldest harvest first (FIFO por safra)

**Status:** the order and the split turned on for new exits (user, 2026-12-29; ADR 0055 D5 and D6: AC-1 to AC-5, AC-7 to AC-9 in the backend); the screen of AC-1 built; AC-6 built, server and screen (2026-12-31). Before: ready from the product side (rules decided: B13 of 2026-11-27, superseded where they overlap by R5 of the user directive of 2026-11-26; Q-H1, Q-H3, Q-H5 decided by the user 2026-11-27, Phase 0 review); ported to main 2026-12-03 from `agent/po-rules`, to be on main before the fee table (#98) starts (user, 2026-12-03); needs the Architect (it replaces ADR 0013 D2); Phase 3 of the directive · **Backlog:** #99 · **Modules:** `inventory` (the harvest of an exit, one line per harvest), `weighing` (a reason for a harvest a person picks for an exit), `finance` (a withdrawal or sale over several harvests; the fee table's receipts order, #98), frontend (the reason in "Relançar") · **Company kinds:** all

Rules: [inventory, Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock), [weighing, permissions](../../../backend/crates/weighing/CLAUDE.md) (`ticket:update`), [finance, Withdrawal, the fee table's details](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal) (Q-F3), ADR 0013 D2.

## Problem

Today an outbound ticket takes the most recent harvest where the owner has enough, and a user may choose a harvest. The user wants the oldest grain to leave first, automatically.

## Decided

- An outbound ticket consumes the owner's grain sem safra first, then the oldest harvest with a balance; when one is not enough, the exit is split into one movement line per harvest (R5; Q-H1 (a), 2026-11-27).
- When every harvest is used up, the negative balance goes to the current harvest (the most recent started one) (R5).
- The company's own stock follows the same FIFO; the sobra técnica's repost at a harvest closing keeps naming the closed harvest (Q-H3, 2026-11-27).
- The harvest of an exit is changed by hand only in "Relançar", with the existing ticket-correction permission (`ticket:update`) and a reason that is mandatory when the harvest changes, audited (R5; Q-H5 (a), 2026-11-27; rejected: a new permission). The choice stays on the screen: the exit prefers the oldest harvest and a person may change it (user, 2026-12-29, BAL-25).
- Reposting existing tickets under this rule: a dry run first, applied only on the user's "pode aplicar".
- The system's own reposts keep a pinned harvest, never FIFO: the sobra técnica's (Q-H3) and the automatic redo of a ticket changed at the scale, which keeps the original lines' harvests (user, 2026-12-03, answer 4; ADR 0008 §R2, §R11).
- The same harvest order is the order in which the drying and cleaning fee table consumes a producer's receipts (#98, Q-F3 (a)).

## User stories

- As the scale clerk, I want an outbound ticket to take the oldest grain automatically, so that I never pick a harvest by hand.
- As the office, I want a harvest corrected only with a reason, so that every change of a ticket's harvest can be explained later.

## Acceptance criteria

- **AC-1** Given João has 100 sacas in soja 2024/25 and 300 in 2025/26, when an outbound ticket of 250 sacas is posted, then it makes two movements of one line each, 100 from 2024/25 and 150 from 2025/26. Reversing the ticket undoes both or none, and its screen shows both, with the harvest and the weight of each. ([inventory, Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets))
- **AC-2** Given João has 100 sacas in 2024/25 and 50 in 2025/26 (the current harvest), when an outbound ticket of 200 sacas is posted, then it makes two movements of one line each: 100 leave 2024/25 and 100 leave 2025/26 (its 50 and the 50 that no harvest covers), leaving it at −50. ([inventory, Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets))
- **AC-3** Given João has 30 sacas sem safra and 100 in 2024/25, when an outbound ticket of 50 sacas is posted, then 30 leave sem safra and 20 leave 2024/25, in two movements of one line each. (Q-H1)
- **AC-4** Given the company's own stock has 40 sacas in 2024/25 and 200 in 2025/26, when an own-stock outbound ticket of 100 sacas is posted, then 40 leave 2024/25 and 60 leave 2025/26, in two movements of one line each; beyond the whole own balance the rest leaves the most recent harvest, below zero (EST-10; user, 2026-12-30; refused before). (Q-H3)
- **AC-5** Given a harvest closing of 2024/25 records a sobra, when `weighing` reposts the sobra's tickets, then they are posted in 2024/25 (the closed harvest), not by FIFO. (Q-H3; [finance, The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica))
- **AC-6** Given an outbound ticket refused or undone, when a member with `ticket:update` relaunches it in another harvest with a reason, then the whole load leaves that harvest and the history keeps the harvest and the reason; without the reason: 422 `invalid` on `reason`; without the permission: 403 `forbidden`. The harvest the ticket already has and "Deixar o estoque escolher" ask for none, and the system's own reposts pin a harvest without one (the sobra técnica's, AC-5; the redo, AC-9). (Q-H5; BAL-25; [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock))
- **AC-7** Given the movement left two harvests, then `finance` records the withdrawal (or sale) per harvest, so each harvest's position stays right.
- **AC-8** Given tickets posted before the release, then none changes until a dry-run list was shown to the user and he said "pode aplicar". The list and the order are [old-exits-harvest](old-exits-harvest.md) (#175).
- **AC-9** Given an outbound ticket posted by FIFO in 2024/25 and 2025/26, when it is changed at the scale and the system redoes it automatically (revert, apply, repost; ADR 0008 Delta 1), then the new movement takes the original lines' harvests, not a new FIFO run. (User, 2026-12-03, answer 4; ADR 0008 §R2, §R11; [ticket-correction](ticket-correction.md) AC-26)

## Out of scope

- Inbound tickets (they keep the harvest the ticket's date gives).
- The receipts' order inside a harvest for the drying and cleaning fee (#98, Q-F3: the spec of the fee table).

## Open questions

None for the user on the harvest order. [ADR 0055](../../adr/0055-outbound-oldest-harvest-first.md) answers the points below: one `Exit` of one line per harvest (AC-1 to AC-4), and the redo in its slice 2. A truck whose own grain leaves two harvests has one fiscal note.

For the Architect (found when porting to main, 2026-12-03):

- The automatic redo of a ticket changed at the scale (ADR 0008 Delta 1, §R2 "Safra is pinned" and §R11; ticket-correction AC-26; user, 2026-12-03, answer 4) **keeps the original lines' harvests**: it never re-runs FIFO (AC-9). Only the technical part is open: today the pin is one `posted_harvest_id`, while an outbound ticket under FIFO can have several harvest lines; how the redo pins several lines (and what it does when the corrected quantity differs from the original) is for the Architect.
- `stock_negative_balance` on a ticket carries one `harvest_id`; with several lines only the current harvest can end negative (AC-2), so one stays enough; to confirm.
- #121 (a sale allocated across several contracts) and #123 (sócio withdrawals fee-free) are decided after this spec; a sale or withdrawal per harvest (AC-7) must keep their allocations and marks per line.

## Resolved

- **Q-H1** (where sem safra stands): first (user, 2026-11-27, (a)).
- **Q-H2** (remainder when every harvest runs out): the current, most recent started harvest (R5).
- **Q-H3** (the company's own stock): the same FIFO, and the sobra técnica repost keeps naming the closed harvest (user, 2026-11-27).
- **Q-H4** (existing tickets): they keep their harvest unless reposted after a dry run and "pode aplicar" (directive).
- **Q-H5** (the correction's permission): the existing ticket correction permission, reason mandatory when the harvest changes (user, 2026-11-27, (a)).
