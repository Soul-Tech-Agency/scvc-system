# Outbound tickets take the oldest harvest first (FIFO por safra)

**Status:** specified; the rule is decided (B13 of 2026-11-27, superseded where they overlap by R5 of the user directive of 2026-11-26), blocked by Q-H1 and Q-H3 and the Architect (it replaces ADR 0013 D2); Phase 3 of the directive (features frozen until Phases 0–2) · **Backlog:** #99 · **Modules:** `inventory` (the harvest of an exit, one line per harvest), `weighing` (no harvest chosen on an outbound ticket, except a correction), `finance` (a withdrawal or sale over several harvests), frontend (the ticket's harvest picker removed for outbound, kept in the correction) · **Company kinds:** all

Rules today: [inventory, Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock), ADR 0013 D2.

## Problem

Today an outbound ticket takes the most recent harvest where the owner has enough, and a user may choose a harvest. The user wants the oldest grain to leave first, automatically.

## Decided (user directive R5, 2026-11-26, which wins over B13 where they overlap)

- An outbound ticket consumes the owner's oldest harvest with a balance first; when one harvest is not enough, the exit is split into one movement line per harvest.
- When every harvest is used up, the negative balance goes to the current harvest (the most recent started one).
- The manual harvest choice is removed from outbound tickets; it stays only in a correction, which needs a permission and a mandatory reason (audited).
- Reposting existing tickets under this rule: a dry run first, applied only on the user's "pode aplicar".

## Acceptance criteria (draft)

- **AC-1** Given João has 100 sacas in soja 2024/25 and 300 in 2025/26, when an outbound ticket of 250 sacas is posted, then the movement has two lines: 100 from 2024/25 and 150 from 2025/26.
- **AC-2** Given João has 100 sacas in 2024/25 and 50 in 2025/26 (the current harvest), when an outbound ticket of 200 sacas is posted, then 100 leave 2024/25, 50 leave 2025/26, and the remaining 50 leave 2025/26 too, leaving it at −50.
- **AC-3** Given an outbound ticket, then its screens and `repost` offer no harvest choice; given a member with the correction permission, when he corrects the ticket's harvest with a reason, then it is applied and audited; without the reason: 422 `invalid` on `reason`; without the permission: 403 `forbidden`.
- **AC-4** Given the movement left two harvests, then `finance` records the withdrawal (or sale) per harvest, so each harvest's position stays right.
- **AC-5** Given tickets posted before the release, then none changes until a dry-run list was shown to the user and he said "pode aplicar".

## Open questions

- **Q-H1 Where sem safra stands.** (a) first (the oldest, unknown origin); (b) last. Recommendation: (a).
- **Q-H3 The company's own stock.** The same FIFO; and the sobra técnica's repost at a harvest closing keeps naming the closed harvest. Recommendation: both.
- **Q-H5 The correction's permission.** A new one (proposed `ticket_harvest:correct`) or the existing ticket correction's. Recommendation: the existing ticket correction permission, with the reason now mandatory for a harvest change.

## Resolved

- **Q-H2** (remainder when every harvest runs out): the current, most recent started harvest (R5).
- **Q-H4** (existing tickets): they keep their harvest unless reposted after a dry run and "pode aplicar" (directive).
