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

> **Proposed, not built (ADR 0013, `docs/adr/0013-negative-producer-balance.md` at the repository root):** a producer's outbound ticket is no longer `Rejected` with `insufficient_stock` for grain; it is `Posted` and keeps the balance it left below zero (`ticket_stock.negative_balance_grams`, `negative_balance_harvest_id`; API `stock_negative_balance`). The tickets refused that way before the release are flagged `repost_due` by the migration and reposted once, oldest first, by `RepostDueTicketsUseCase` (`System`). Own-stock refusals stay (sobra técnica).

## Alerts

Every scale has a responsible member (`responsible_user_id`), who is told when a ticket waits for a link. `AWAITING_ALERT_MODE` (`hourly`, the default, or `immediate`; see ADR 0009) chooses the mechanism; the router takes it as `AwaitingAlertMode`.

**`immediate`** (spec `docs/product/features/immediate-awaiting-alert.md`):

- **When it is decided.** In `register`, in the import's transaction, when the ticket's `stock_status` **becomes** `AwaitingLinks` (a new ticket, or the scale's resend that moves it there) and it has no row in `weighing.ticket_alerts`. Never for a correction (`PATCH /tickets/{id}`), `repost`, a job, a `Skipped` ticket, or a ticket that was already waiting. The missing codes are the unlinked product alias (`missing_product`) and the `Producer` participant's alias that is neither linked nor `own_stock` (`missing_producer`, with `code` `None` for a ticket without a `Producer`).
- **Where it goes.** Under the `X-Scale-Catch-Up` header (integration key): held, reason `catch_up`. Else between 22:00 and 06:00 in `America/Sao_Paulo`: held, `night`, due the next 06:00. Else, with 20 `immediate` rows of the scale settled in the last 60 minutes: held, `ceiling`, due at the start of the next hour. Else: row `sent`, reason `immediate`, and `TicketAwaitingLinkDetected` published in the same transaction. The ceiling does not depend on the header: a catch-up row never counts as `immediate` and never goes alone.
- **Catch-up due time.** The held `catch_up` rows of one `(scale_id, catch_up_id)` share `due_at` = the latest row's arrival + 10 minutes, capped at the first row's arrival + 2 hours; a row arriving after the batch is due starts a new batch. Two catch-up summaries of one scale are at least 10 minutes apart: when one would go sooner after the last (the newest `settled_at` of a `sent` `catch_up` row of the scale), its rows' `due_at` moves to that last + 10 minutes and they join the next one, so a client that changes the id per ticket cannot send one summary a minute. The lookup reads only the last 10 minutes through the partial index `ticket_alerts_catch_up_sent_idx` (`scale_id, settled_at DESC` where `reason = 'catch_up' AND status = 'sent'`), built `CONCURRENTLY` in a no-transaction migration (`20261031120000`) without `lock_timeout`, which cannot share its file. After that migration runs, `SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;` must return nothing; if it lists `weighing.ticket_alerts_catch_up_sent_idx`, the build failed halfway and `IF NOT EXISTS` will keep skipping it: run `DROP INDEX CONCURRENTLY weighing.ticket_alerts_catch_up_sent_idx;` and run the migration again (restart `app`).
- **The job.** Every minute `app` runs `dispatch_awaiting_alerts` (`DispatchAwaitingAlertsUseCase`, `System`). Per scale, in one transaction and locking the due `held` rows with `FOR UPDATE SKIP LOCKED` (two instances never send twice): rows whose ticket left `AwaitingLinks`, was removed, or has all its links now (a Lenha ticket marked "não vai ao estoque" is `Skipped`) become `dropped`; in the quiet hours the `catch_up` and `ceiling` rows move to 06:00; otherwise the `catch_up` rows of the scale due together go as one `TicketsAwaitingLinkSummarized` (`catch_up`, whatever their ids, so a client that changes the id cannot multiply messages), the `ceiling` rows of one hour as one summary (`ceiling`), and at 06:00 the morning group (night rows and the ones moved) goes as one summary (`night`) when it has more than 3 rows, else as one `TicketAwaitingLinkDetected` (`held: true`) per night row, the moved `catch_up` and `ceiling` rows still going in a summary. Rows become `sent`, with one `ActionPerformed` (`weighing.ticket_alert.dispatch`) per group.
- A `ceiling` summary carries `ceiling_window_start`, the start of the hour its first ticket was held in (its earliest `created_at` truncated to the hour, so a summary the night postpones to 06:00 still names the evening hour), which the message shows as the time since when the tickets wait (with the date when that is not the day it is sent).
- **The ceiling is per scale.** It counts each scale's `immediate` messages apart, and each message goes to every recipient: when the responsible has no proven phone and the message goes to the owners, each owner can receive up to 20 single messages an hour **per scale** (a company with three scales, up to 60), plus the summaries.
- **Going back to `hourly`.** Keep `APP_URL` set: `notification` registers the subscribers of both events only with it, and a `TicketAwaitingLinkDetected` (the producer's name and code) or `TicketsAwaitingLinkSummarized` already in the outbox without a subscriber waits there, not delivered and not cleared, until it comes back.
- A summary holds counts only: distinct product codes (at most 10 listed, with names, plus the total) and the number of distinct producer codes present; a ticket without a producer code is not counted as a missing code. The producer's name and code are never written in a log, an audit record, `weighing.ticket_alerts`, or a summary.

**`hourly`** (until the release after `immediate` is on): `register` writes no alert row and every hour `app` runs `AlertAwaitingTicketsUseCase`. It takes the tickets not removed that are in `AwaitingLinks` more than 24 hours after they arrived (`created_at`) and weren't alerted in the last 24 hours (`alerted_at`), groups them by scale, and for each scale publishes one `TicketsAwaitingStockDetected`. In the same transaction, it sets `alerted_at` on those tickets, with one `ActionPerformed` per scale.

- `notification` sends the messages by WhatsApp: to the responsible, if they are still a member of the company, or else to the company's owners.
- These jobs and `RequestTicketStockUseCase` read tickets of every company, the only reads in this module not filtered by one company. They act on each ticket with `Actor::system(None, ticket_company_id)`.

## Routes

- `POST /tickets/{id}/repost` takes `{ harvest_id }`: a harvest of the company, `null` to let `inventory` pick it, or absent (`{}`) to keep the ticket's choice. `POST /tickets/{id}/revert` has no body.
- `RequestTicketStockUseCase`, `AlertAwaitingTicketsUseCase`, and `DispatchAwaitingAlertsUseCase` run through `request_ticket_stock(pool, request_id)`, `alert_awaiting_tickets(pool, request_id)`, and `dispatch_awaiting_alerts(pool, request_id)`, which `app` schedules every minute, every hour (`hourly` mode), and every minute (`immediate` mode).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `ticket_not_repostable` | 422 | Só um ticket recusado pelo estoque ou com o lançamento desfeito pode ser relançado. | `repost` of a ticket not `Rejected` or `Reverted` |
| `ticket_not_posted` | 422 | Só um ticket lançado no estoque pode ter o lançamento desfeito. | `revert` of a ticket not `Posted` |

## Tables

| Table | Description |
|---|---|
| `weighing.ticket_stock` | the stock state of each ticket, 1:1 (primary key `ticket_id`): `stock_status`, `stock_movement_id`, `stock_rejection`, `harvest_id`, `stock_weight_grams` (`BIGINT`, nullable, no backfill: the quantity of the last `TicketStockRequested`, set from the final-weight release on), and `alerted_at`, with `CHECK` constraints tying the movement and the rejection to the status; a partial index on the tickets in `awaiting_links`, for the jobs |
| `weighing.ticket_alerts` | the alert of each ticket that entered `AwaitingLinks` in `immediate` mode, 1:1 (primary key `ticket_id`, `ON DELETE CASCADE`): `company_id`, `scale_id`, `status` (`held`, `sent`, `dropped`), `reason` (`immediate`, `catch_up`, `night`, `ceiling`), `catch_up_id` (only for `catch_up`), `due_at` (null exactly for `immediate`; kept as history), `created_at`, `settled_at` (null only while `held`), with `CHECK`s for each rule; partial indexes on the held rows by `due_at` and on the `immediate` rows by `(scale_id, settled_at)`. No names, codes, or weights |
