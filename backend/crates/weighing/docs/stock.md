# weighing: stock and alerts

## Stock

Every ticket with a product and a final weight above 0, except a pesagem avulsa (`third_party`), moves the stock in `inventory`: an inbound ticket is an entry and an outbound ticket an exit. `weighing` asks for it with the `TicketStockRequested` event, and `inventory` answers with `TicketStockPosted` or `TicketStockRejected`.

**The stock takes the final weight** ("líquido total": the net weight minus the scale's discounts), exact to the gram: a delivery of 34.300 kg net with 857,5 kg of discounts adds 33.442.500 g. The rule holds in both directions, but an exit has no discounts ("na saída não existe desconto"), so it takes its net weight. Before this rule (the feature "Stock by the final weight", `docs/product/features/stock-final-weight.md` at the repository root), the stock took the net weight. Every `TicketStockRequested` published since takes the final weight, from `register`, `request_stock`, or `repost`, so a ticket requested before keeps its movement at the net weight until it is reverted and reposted; an event already waiting in the outbox keeps the quantity it carries. The ticket keeps the weight it sent (`stock_weight_grams`, answered as `stock_weight_kg`), `null` for one sent before.

| `TicketStockRequested` field | Value |
|---|---|
| `kind` | `Entry` for `Inbound`, `Exit` for `Outbound` |
| `product_id` | the `inventory` product linked to the ticket's product alias |
| `owner_id` | the partner linked to the ticket's `Producer` participant, or `None` (the company's own stock) when that alias is `own_stock` |
| `counterparty_id` | for an `Outbound` ticket, the partner linked to its `Customer` participant, if any: the buyer, for `finance`; `None` otherwise |
| `harvest_id` | the ticket's `harvest_id`, if a user chose one; otherwise `None`, and `inventory` picks the harvest by the ticket's date |
| `quantity_grams` | the final weight in grams: `net_weight_kg × 1000` minus the discounts' grams; the same weight is kept in `stock_weight_grams` |
| `occurred_at` | `second_weighing_at` |

The owner is always the producer: the scale always sends a `Producer` participant, in both directions. A ticket's links are complete when its product alias is linked to a product and its `Producer` participant's alias is linked to a partner or is `own_stock`. A ticket without a `Producer` participant never completes: it waits in `AwaitingLinks`, with alerts, until someone removes it.

| `stock_status` | Meaning |
|---|---|
| `Skipped` | a pesagem avulsa (`third_party`), no product, a product code marked `no_stock` (see `docs/linking.md`), or a final weight of 0 (discounts equal to the net weight, or a net weight of 0): the ticket never goes to the stock |
| `AwaitingLinks` | links are missing (see Alerts) |
| `Requested` | `TicketStockRequested` was published; waiting for `inventory` |
| `Posted` | `inventory` recorded the movement, kept in `stock_movement_id` |
| `Rejected` | `inventory` refused it; `stock_rejection` has the code (`insufficient_stock`, `product_not_found`, `product_unit_not_kilogram`, `owner_not_found`, `harvest_not_found`, or `invalid` for a quantity that isn't positive); any other code is kept as it comes |
| `ReversalRequested` | `revert` published `TicketStockReversalRequested`; waiting for `inventory` |
| `Reverted` | `inventory` reversed the movement; the ticket no longer counts in the stock |

- `register` sets `Skipped`; or `Requested` when the links are complete, publishing the event in the same transaction; or `AwaitingLinks`.
- Linking an alias doesn't touch tickets. Every minute, `app` runs `RequestTicketStockUseCase`, which moves the tickets in `AwaitingLinks` whose links are now complete to `Requested`, oldest `second_weighing_at` first, each in its own transaction with its event and its `ActionPerformed`. So a link and a ticket that arrive at the same time never miss each other, and old tickets reach the stock in the order they were weighed.
- `repost` puts a `Rejected` or `Reverted` ticket through the same check again: `Requested`, with a new event, `AwaitingLinks`, or `Skipped` (a ticket corrected to have no product or a final weight of 0). It clears `stock_rejection`. It can also set the ticket's `harvest_id` (or clear it, so `inventory` picks the harvest): to move a posted ticket to another harvest, `revert` it, then `repost` it with that harvest. The frontend suggests the most recent harvest, and the user can pick an earlier one.
- `revert` undoes a `Posted` ticket: it becomes `ReversalRequested` and publishes `TicketStockReversalRequested` with its `stock_movement_id`. `inventory` answers `TicketStockReversed` (the ticket becomes `Reverted`, and `stock_movement_id` is cleared) or `TicketStockReversalRejected` (it goes back to `Posted`, with the code in `stock_rejection`: `insufficient_stock`, `product_not_found`, `movement_not_found`, or `invalid` for a reversal `inventory` can't build).
- A ticket posted with the wrong producer or product is fixed by correcting the alias link, then `revert`, then `repost`. What was sent is final until then: relinking an alias doesn't change the stock by itself.
- When the alias link is right but the ticket is wrong (the operator picked another code, or a weight or time is wrong), `revert` it, correct it (see `docs/corrections.md`), then `repost` it.
- Removed tickets never go to the stock: the jobs ignore them.
- A producer who wants to withdraw more than he has gets his outbound ticket `Rejected` with `insufficient_stock`. He buys the difference (a transfer with purpose `Sale` from the company's own stock to him, which `finance` turns into a sale at the lousa plus the withdrawal markup, R$ 10,00 per saca by default), and then the ticket is reposted.
- `inventory`'s answers change a ticket only in the status that waits for them (`Requested` or `ReversalRequested`); any other answer is ignored.
- **A harvest closing's sobra técnica.** An outbound ticket of the company's own stock beyond its balance is `Rejected` with `insufficient_stock`: the grain left beyond what the ledger held. When the owner closes the harvest, `finance` takes those tickets as the sobra técnica (see `crates/finance/docs/harvest-position.md`), and once `inventory` records it (`HarvestSurplusRecorded`), `RepostSurplusTicketsUseCase` (`System`) reposts each of the event's tickets that is still `Rejected` and not removed, with the event's `harvest_id`, as `repost` does, each with its event and its `ActionPerformed`, all in the subscriber's transaction. The others are left as they are.

## Alerts

Every scale has a responsible member (`responsible_user_id`), who is told when tickets wait too long to reach the stock.

- Every hour, `app` runs `AlertAwaitingTicketsUseCase`. It takes the tickets not removed that are in `AwaitingLinks` more than 24 hours after they arrived (`created_at`) and weren't alerted in the last 24 hours (`alerted_at`), groups them by scale, and for each scale publishes one `TicketsAwaitingStockDetected` with the scale, its responsible, and the number of tickets. In the same transaction, it sets `alerted_at` on those tickets, with one `ActionPerformed` per scale.
- So the responsible gets a message about 24 hours after a ticket gets stuck, and another one every 24 hours while it stays stuck.
- `notification` sends the message by WhatsApp: to the responsible, if they are still a member of the company, or else to the company's owners.
- This job and `RequestTicketStockUseCase` read tickets of every company, the only reads in this module not filtered by one company. They act on each ticket with `Actor::system(None, ticket_company_id)`.

## Routes

- `POST /tickets/{id}/repost` takes `{ harvest_id }`: a harvest of the company, `null` to let `inventory` pick it, or absent (`{}`) to keep the ticket's choice. `POST /tickets/{id}/revert` has no body.
- `RequestTicketStockUseCase` and `AlertAwaitingTicketsUseCase` run through `request_ticket_stock(pool, request_id)` and `alert_awaiting_tickets(pool, request_id)`, which `app` schedules every minute and every hour.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `ticket_not_repostable` | 422 | Só um ticket recusado pelo estoque ou com o lançamento desfeito pode ser relançado. | `repost` of a ticket not `Rejected` or `Reverted` |
| `ticket_not_posted` | 422 | Só um ticket lançado no estoque pode ter o lançamento desfeito. | `revert` of a ticket not `Posted` |

## Tables

| Table | Description |
|---|---|
| `weighing.ticket_stock` | the stock state of each ticket, 1:1 (primary key `ticket_id`): `stock_status`, `stock_movement_id`, `stock_rejection`, `harvest_id`, `stock_weight_grams` (`BIGINT`, nullable, no backfill: the quantity of the last `TicketStockRequested`, set from the final-weight release on), and `alerted_at`, with `CHECK` constraints tying the movement and the rejection to the status; a partial index on the tickets in `awaiting_links`, for the jobs |
