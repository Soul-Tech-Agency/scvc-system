# Outbound tickets take the oldest harvest first (FIFO por safra)

**Status:** ready from the product side (rules decided: B13 of 2026-11-27, superseded where they overlap by R5 of the user directive of 2026-11-26; Q-H1, Q-H3, Q-H5 decided by the user 2026-11-27, Phase 0 review); needs the Architect (it replaces ADR 0013 D2); Phase 3 of the directive (features frozen until Phases 0–2) · **Backlog:** #99 · **Modules:** `inventory` (the harvest of an exit, one line per harvest), `weighing` (no harvest chosen on an outbound ticket, except a correction), `finance` (a withdrawal or sale over several harvests), frontend (the ticket's harvest picker removed for outbound, kept in the correction) · **Company kinds:** all

Rules: [inventory, Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock), [weighing, permissions](../../../backend/crates/weighing/CLAUDE.md) (`ticket:update`), ADR 0013 D2.

## Problem

Today an outbound ticket takes the most recent harvest where the owner has enough, and a user may choose a harvest. The user wants the oldest grain to leave first, automatically.

## Decided

- An outbound ticket consumes the owner's grain sem safra first, then the oldest harvest with a balance; when one is not enough, the exit is split into one movement line per harvest (R5; Q-H1 (a), 2026-11-27).
- When every harvest is used up, the negative balance goes to the current harvest (the most recent started one) (R5).
- The company's own stock follows the same FIFO; the sobra técnica's repost at a harvest closing keeps naming the closed harvest (Q-H3, 2026-11-27).
- The manual harvest choice is removed from outbound tickets; it stays only in a correction, with the existing ticket-correction permission (`ticket:update`) and a reason that is mandatory when the harvest changes, audited (R5; Q-H5 (a), 2026-11-27; rejected: a new permission).
- Reposting existing tickets under this rule: a dry run first, applied only on the user's "pode aplicar".

## User stories

- As the scale clerk, I want an outbound ticket to take the oldest grain automatically, so that I never pick a harvest by hand.
- As the office, I want a harvest corrected only with a reason, so that every change of a ticket's harvest can be explained later.

## Acceptance criteria

- **AC-1** Given João has 100 sacas in soja 2024/25 and 300 in 2025/26, when an outbound ticket of 250 sacas is posted, then the movement has two lines: 100 from 2024/25 and 150 from 2025/26. ([inventory, Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets))
- **AC-2** Given João has 100 sacas in 2024/25 and 50 in 2025/26 (the current harvest), when an outbound ticket of 200 sacas is posted, then 100 leave 2024/25, 50 leave 2025/26, and the remaining 50 leave 2025/26 too, leaving it at −50. ([inventory, Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets))
- **AC-3** Given João has 30 sacas sem safra and 100 in 2024/25, when an outbound ticket of 50 sacas is posted, then 30 leave sem safra and 20 leave 2024/25. (Q-H1)
- **AC-4** Given the company's own stock has 40 sacas in 2024/25 and 200 in 2025/26, when an own-stock outbound ticket of 100 sacas is posted, then 40 leave 2024/25 and 60 leave 2025/26; beyond the whole own balance it is refused with `insufficient_stock`, as today (the sobra técnica). (Q-H3)
- **AC-5** Given a harvest closing of 2024/25 records a sobra, when `weighing` reposts the sobra's tickets, then they are posted in 2024/25 (the closed harvest), not by FIFO. (Q-H3; [finance, The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica))
- **AC-6** Given an outbound ticket, then its screens and `repost` offer no harvest choice. Given a member with `ticket:update`, when he corrects the ticket's harvest with a reason, then it is applied and audited with the reason; without the reason: 422 `invalid` on `reason`; without the permission: 403 `forbidden`. (Q-H5; [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock))
- **AC-7** Given the movement left two harvests, then `finance` records the withdrawal (or sale) per harvest, so each harvest's position stays right.
- **AC-8** Given tickets posted before the release, then none changes until a dry-run list was shown to the user and he said "pode aplicar".

## Out of scope

- Inbound tickets (they keep the harvest the ticket's date gives).
- The receipts' order inside a harvest for the drying and cleaning fee (#98, Q-F3).

## Open questions

None.

## Resolved

- **Q-H1** (where sem safra stands): first (user, 2026-11-27, (a)).
- **Q-H2** (remainder when every harvest runs out): the current, most recent started harvest (R5).
- **Q-H3** (the company's own stock): the same FIFO, and the sobra técnica repost keeps naming the closed harvest (user, 2026-11-27).
- **Q-H4** (existing tickets): they keep their harvest unless reposted after a dry run and "pode aplicar" (directive).
- **Q-H5** (the correction's permission): the existing ticket correction permission, reason mandatory when the harvest changes (user, 2026-11-27, (a)).
