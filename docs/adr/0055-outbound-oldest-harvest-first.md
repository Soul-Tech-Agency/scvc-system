# ADR 0055: An outbound ticket takes the oldest harvest first

**Status:** accepted by the Maestro (2026-12-26). Slice 1 (`inventory`) is built and turned off; slice 2 turns it on.
**Backlog:** #99. **Spec:** [outbound-fifo-by-harvest](../product/features/outbound-fifo-by-harvest.md). **Replaces, once on:** [ADR 0013](0013-negative-producer-balance.md) D2. **Related:** [ADR 0008](0008-ticket-removed-at-scale.md) (§R2, §R11: a pinned harvest), [inventory, Tickets](../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets), [inventory, Concurrency](../../backend/crates/inventory/docs/integration.md#concurrency), [finance, Withdrawal](../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal).

## Context

- An outbound grain ticket makes one `Exit` with one line, in one harvest. The spec takes the owner's grain sem safra first, then the oldest harvest with a balance, and splits the ticket when one is not enough.
- The ledger accepts one or two lines per movement (`CHECK (line IN (1, 2))`), and an `Exit` has exactly one.
- `finance` makes one withdrawal or one sale per movement (`UNIQUE (company_id, movement_id)`), from the movement's first line that takes grain out.
- `weighing` keeps one `movement_id` and one `posted_harvest_id` per ticket. Its automatic redo of a ticket changed at the scale names that harvest in the new request.

## D1. One exit per harvest

A ticket over several harvests makes one `Exit` of one line per harvest, all with origin `Ticket(ticket_id)`, in one transaction, with one `TicketStockPosted`. Each publishes its `MovementRegistered`, so `finance` records a withdrawal or a sale per harvest (AC-7) with no change. Input purchases and field applications already work this way.

| Rejected | Why |
|---|---|
| one `Exit` with a line per harvest | widens a `CHECK` of the ledger and a rule of every movement, and needs `finance` to take several lines per movement, with new keys on sales and withdrawals, before the first ticket is split |
| one request per harvest, from `weighing` | `weighing` would read balances and race with the stock |

`TicketStockPosted` keeps its shape. `movement_id`, `harvest_id` and `negative_balance` are those of the last exit, the newest harvest, the only one that can end below zero (AC-2).

## D2. The exits of one posting are undone together

They share `created_at`, which tells them from the ticket's other postings (a ticket can be posted, reversed and posted again). `TicketStockReversalRequested` names one of them; the module reverses it and every other exit of the same posting not yet reversed, in one transaction, with one `TicketStockReversed`. A ticket with one movement behaves as before.

## D3. The split

- The order is sem safra, then the harvests of the product's crop started on or before the ticket's date, by `starts_on` and then id. A balance of zero or less is passed over.
- What no balance covers goes to the most recent started harvest, in the same exit as that harvest's own portion; to sem safra when no harvest has started. For the company's own stock it is `insufficient_stock` and nothing is written.
- A covered portion may never leave its balance below zero, even for a partner. When another movement took the balance between the read and the write, nothing is written, the balances are read again and the ticket is split again, up to three times. Past them the event fails and the outbox delivers it again.
- A harvest named in the request is kept whole, with no split: the sobra técnica's repost (AC-5) and a correction.
- Inbound tickets and products outside `Grain` do not change.
- The balances of all the exits are locked in the ledger's one order (see Concurrency), so a split does not deadlock with a transfer.

## D4. No migration, no stored movement changes

The rule applies to the tickets posted after it is turned on. Reposting earlier ones is a separate step, after a dry run and the user's "pode aplicar" (AC-8).

## D5. Built and turned off

`inventory::subscribers` keeps ADR 0013 D2 (`OutboundHarvest::MostRecent`). `inventory::subscribers_with(.., OutboundHarvest::OldestFirst)` turns the rule on. It stays off until slice 2, because the automatic redo of a split ticket has to keep its harvests (AC-9).

## Slice 2 (proposed)

1. **The redo keeps the harvests.** `TicketStockRequested` gains an optional flag, `false` when absent, that `weighing` sets on its automatic redo instead of naming one harvest. `inventory` then reads the ticket's last reversed posting from the ledger and gives the new exits its harvests, in its order. A smaller quantity takes less from the last ones; a larger one puts the excess on the last. `weighing` needs no column and no migration. How a harvest that was removed meanwhile is treated is decided with the slice.
2. **The harvest is no longer chosen** on an outbound ticket's screens and in the user's repost; a correction asks for `ticket:update` and a reason (AC-6).
3. **The ticket's screen** shows all its movements (`GET /movements?origin=ticket&origin_id=`), not one.
4. `app` calls `subscribers_with(.., OldestFirst)`.

## Consequences

- A producer's withdrawal over two harvests is two withdrawals, and the drying and cleaning fee is computed on each: its rounding can differ by one cent from a single one. Slice 2 makes the fees add up to what a single withdrawal charges, before the rule is on.
- A truck of the company's own grain over two harvests is two sales. `fiscal` issues one note per sale today, so one truck would ask for two notes. One note covers both sales, before the rule is on for the company's own stock: the Maestro's reading of the user's decision of 2026-12-01, one NF-e per ticket ([ADR 0037](0037-sale-allocations.md) D10). The user is told before it is turned on.
- The receipts' order of the fee table (#98) is the order of D3.
- The allocations of #121 and the marks of #123 stay on each sale or withdrawal, one per harvest.
