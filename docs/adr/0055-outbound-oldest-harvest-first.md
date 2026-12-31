# ADR 0055: An outbound ticket takes the oldest harvest first

**Status:** accepted by the Maestro (2026-12-26). Turned on for new exits by the user's decision of 2026-12-29 ("Precisa estar ligado"), with D6.
**Backlog:** #99. **Spec:** [outbound-fifo-by-harvest](../product/features/outbound-fifo-by-harvest.md). **Replaces:** [ADR 0013](0013-negative-producer-balance.md) D2. **Related:** [ADR 0008](0008-ticket-removed-at-scale.md) (§R2, §R11: a pinned harvest), [inventory, Tickets](../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets), [inventory, Concurrency](../../backend/crates/inventory/docs/integration.md#concurrency), [finance, Withdrawal](../../backend/crates/finance/docs/purchases-sales-withdrawals.md#withdrawal).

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

`TicketStockPosted` keeps its shape. `movement_id` and `negative_balance` are those of the last exit, the newest harvest, the only one that can end below zero (AC-2). `harvest_id` is `null` when there is more than one exit (D6).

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

The rule applies to the tickets posted after it is turned on. Reposting earlier ones is a separate step, after a dry run and the user's "pode aplicar" (AC-8). The dry run is a list inside the system, `GET /movements/old-exits` ([old-exits-harvest](../product/features/old-exits-harvest.md), #175).

## D5. Turned on (user, 2026-12-29)

`inventory::subscribers` uses `OutboundHarvest::OldestFirst`. It applies to the exits posted from then on; nothing already posted is recalculated. The user confirmed the oldest first and that a harvest may be picked by hand, so a harvest named in the request always wins. He expects loads sem safra to be rare; the recorded order (sem safra first) stays. `subscribers_with(.., OutboundHarvest::MostRecent)` is the way back to ADR 0013 D2. Once `finance` charges the withdrawal fee on `covered_quantity`, that way back charges less from who has grain in two harvests: the load leaves one of them only, and what it lacks there counts as not covered.

## D6. A split ticket posted again keeps its harvests (AC-9)

`weighing` keeps one `posted_harvest_id`. With the last exit's harvest in it, accepting a change made at the scale would post the whole ticket in that one harvest. So:

- `TicketStockPosted.harvest_id` of a split ticket is `null`, and `weighing` reposts it naming no harvest, with no change of its own.
- For a request that names no harvest, `inventory` reads the ticket's last posting. When it was split, for the same product and owner, the new exits use only its harvests, in the order of D3. A smaller quantity takes less from the last ones; a larger one leaves the excess on the last.
- When one of those harvests was removed since, or the company's own stock in them does not cover the ticket, it is split as a new one, instead of being refused.
- A ticket posted in one exit, sem safra, names no harvest either and is split as a new one: sem safra first again, then the oldest harvest. It is not held there, so a ticket posted before its harvest was registered can still enter it.

| Who asks for the stock again | Harvest it names | Result |
|---|---|---|
| a change at the scale, accepted or applied | the one picked by hand; else the harvest posted; `null` when split | kept |
| the ticket that came back to the scale, and the rollout job | the one picked by hand, else none | kept when picked or split; else the oldest first |
| the closing's repost of refused loads | the closed harvest | kept whole (AC-5) |
| a person's repost | what he picks, else none | his choice; none on a split ticket keeps its harvests |

This replaces the optional flag first proposed for the event: a flag would need `weighing` and `shared_kernel`, and this needs neither.

## Not built

1. The ticket's screen shows one movement, not all (`GET /movements?origin=ticket&origin_id=`).
2. One fiscal note for the two sales of a truck of own grain split over two harvests (see Consequences).
3. A correction of the harvest with a mandatory reason (AC-6). The user's answer of 2026-12-29 keeps the harvest changeable by hand, so removing the choice from the screens needs his word.

## Consequences

- A producer's withdrawal over two harvests is two withdrawals, and the drying and cleaning fee is computed on each: the later ones take what is left of the value of the whole load at the same fee, so together they charge what a single withdrawal would, to the cent (built; withdrawals already charged keep their value). Undoing the charge of one of them never changes the others.
- A truck of the company's own grain over two harvests is two sales. `fiscal` issues one note per sale today, so one truck would ask for two notes. One note covering both sales is the Maestro's reading of the user's decision of 2026-12-01, one NF-e per ticket ([ADR 0037](0037-sale-allocations.md) D10); it is not built, and the user is told before the release.
- The receipts' order of the fee table (#98) is the order of D3.
- The allocations of #121 and the marks of #123 stay on each sale or withdrawal, one per harvest.
