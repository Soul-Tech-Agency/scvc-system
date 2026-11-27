# Outbound tickets take the oldest harvest first (FIFO por safra)

**Status:** specified; the rule is decided (user, 2026-11-27, B13), blocked by Q-H1 to Q-H4 and the Architect (it replaces ADR 0013 D2) · **Backlog:** #99 · **Modules:** `inventory` (the harvest of an exit, several lines per ticket), `weighing` (no harvest chosen on an outbound ticket), `finance` (a withdrawal or sale over several harvests), frontend (the ticket's harvest picker removed for outbound) · **Company kinds:** all

Rules today: [inventory, Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock), ADR 0013 D2.

## Problem

Today an outbound ticket takes the most recent harvest where the owner has enough, and a user may choose a harvest. The user wants the oldest grain to leave first, always, with no choice on the ticket.

## Decided (user, 2026-11-27)

- An outbound ticket always deducts from the owner's oldest harvest first; when it runs out, it continues with the next one.
- No manual harvest selection on an outbound ticket.

## Acceptance criteria (draft)

- **AC-1** Given João has 100 sacas in soja 2024/25 and 300 in 2025/26, when an outbound ticket of 250 sacas is posted, then 100 leave 2024/25 and 150 leave 2025/26.
- **AC-2** Given an outbound ticket, then the ticket's screens and `repost` offer no harvest choice.
- **AC-3** Given the movement left two harvests, then `finance` records the withdrawal (or sale) per harvest, so each harvest's position stays right.

## Open questions

- **Q-H1 Where sem safra stands.** (a) first (the oldest, unknown origin); (b) last. Recommendation: (a).
- **Q-H2 A partner's ticket larger than all his harvests** (the balance goes negative, ADR 0013). Where does the remainder go? Recommendation: the most recent started harvest, as the current rule (e).
- **Q-H3 The company's own stock.** The same FIFO; and the sobra técnica's repost at a harvest closing keeps naming the closed harvest. Recommendation: both.
- **Q-H4 Existing tickets.** Recommendation: tickets already posted keep their harvest; the rule applies to tickets posted after the release, reposts included.
