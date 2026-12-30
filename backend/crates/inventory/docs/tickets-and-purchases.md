# Tickets and purchases

The movements other modules ask for: `weighing`'s tickets, `finance`'s grain purchases, input purchases, and harvest closings' sobra técnica, and `farming`'s field applications. Their events are in `docs/integration.md`.

## Tickets

`weighing` asks for the entry or exit of each ticket with `TicketStockRequested`, and for its reversal with `TicketStockReversalRequested` (payloads in Events in `docs/integration.md`). The subscribers call these usecases with `Actor::system(event.request_id, company_id)`.

`PostTicketStockUseCase`:
1. It checks, in this order, and at the first failure answers `TicketStockRejected` with the code: `quantity_grams` is positive (`invalid`); the product exists in the company and isn't removed (`product_not_found`); it is measured in kilograms (`product_unit_not_kilogram`); the owner exists in the company, checked with `PartnerDirectory` (`owner_not_found`); for a `Grain` product, the event's `harvest_id`, when set, is a harvest of the company of the product's crop, not removed (`harvest_not_found`). Also, in a Farm, an `Exit` of the company's own stock of an `agrochemical` or `fertilizer` product without `counterparty_id` is `application_required` (see Errors in `docs/movements.md`); the ticket stays in `weighing`, refused with that code.
2. Otherwise, it registers the `Entry` or `Exit` (origin `Ticket(ticket_id)`; `occurred_at` = the event's, or now if that is in the future; for an `Exit`, `counterparty_id` = the event's; one line with the product, the owner, `quantity_grams` with the kind's sign, and, for a `Grain` product, the event's `harvest_id` or else those Harvests (in `docs/products-and-harvests.md`) gives) and answers `TicketStockPosted` with the movement's id, in the same transaction. An `Exit` of a partner's balance (any product) never hits `insufficient_stock`: it is posted even below zero, and `TicketStockPosted.negative_balance` carries `{ harvest_id, quantity }` (the balance after it, in grams) when it ended below zero (`null` otherwise). Any other `Exit` (the company's own stock, which is the sobra técnica) that hits `insufficient_stock` (see Concurrency in `docs/integration.md`) is not written, and it answers `TicketStockRejected` with that code.
   - **Harvest of an outbound `Grain` ticket without `harvest_id`: the oldest first (user, 2026-12-29; backlog #99, ADR 0055).** It takes the owner's balance sem safra first, then the harvests of the product's crop started on or before the ticket's date, the oldest first, passing over balances of zero or less. It registers one `Exit` of one line per harvest, all in one transaction and with the same `created_at`, and answers one `TicketStockPosted` with the last exit's movement and negative balance; its `harvest_id` is `null` when there is more than one exit. What no balance covers goes to the most recent started harvest (sem safra when none started), below zero; for the company's own stock it is `insufficient_stock`. A covered portion never leaves its balance below zero: when the balance was taken meanwhile, the ticket is split again, up to three times, and then the event fails and is delivered again. Example: 50 sc sem safra, 300 sc in the old harvest and 600 sc in the new one; a load of 500 sc takes 50, 300 and 150. Spec: `docs/product/features/outbound-fifo-by-harvest.md` (at the repository root).
   - **A harvest picked by hand always wins:** an event with `harvest_id` is posted whole in it, never split.
   - **A split ticket posted again keeps its harvests (ADR 0055 D6).** When the event names no harvest and the ticket's last posting was split, for the same product and owner, the new exits use only those harvests, in the same order: a smaller load takes less from the last ones, a heavier one leaves the excess on the last one. When one of them was removed since, or the company's own stock in them isn't enough, the ticket is split as a new one.
   - Tickets posted before 2026-12-29 are not recalculated. `OutboundHarvest::MostRecent` (`subscribers_with`) is the order from before (ADR 0013 D2), kept only to turn back.

`ReverseTicketStockUseCase`:
1. It checks that the movement is an `Entry` or `Exit` with origin `Ticket` of that ticket in the company, and answers `TicketStockReversalRejected` with `movement_not_found` otherwise.
2. If that movement was already reversed, it answers `TicketStockReversed` with that reversal's id and does nothing else.
3. It checks that the movement's product isn't removed, and answers `TicketStockReversalRejected` with `product_not_found` otherwise. A reversal that can't be built from the stored lines answers `invalid`.
4. Otherwise, it registers the `Reversal` (origin `Reversal(movement_id)`; `occurred_at` = now) and answers `TicketStockReversed` with the reversal's id, in the same transaction. When the ticket was posted as several exits (ADR 0055), every exit of that posting not yet reversed (same ticket, kind, and `created_at`) is reversed with it, or none is; the answer carries the reversal of the movement asked for. Reversing an `Entry` takes the quantity back out of the owner's balance: if it hits `insufficient_stock`, nothing is written, and it answers `TicketStockReversalRejected` with that code.

An answer without a movement changes no data: it writes only the inbox entry and the event, with `outbox::enqueue_events` and no `ActionPerformed`. `weighing` records the result on the ticket.

## Purchases

A grain purchase is registered in `finance`, with its price and payment, which publishes `PurchaseRegistered`. `RegisterPurchaseTransferUseCase` carries it out: a `Transfer` with purpose `Purchase`, origin `Purchase(purchase_id)`, and the event's `occurred_at`, whose lines take the event's `quantity` from `(producer_id, harvest_id)` and add it to the company's own stock in the same harvest.

- It checks, in this order, and at the first failure answers `PurchaseRejected` with the code: the `quantity` is positive (`invalid`); the product exists in the company and isn't removed (`product_not_found`); the producer exists in the company (`owner_not_found`, `PartnerDirectory`); the harvest, when set, exists and is of the product's crop (`harvest_not_found`). A purchase beyond the producer's balance leaves it negative, for any product this side accepts (see Negative balances in `docs/stock-balances.md`); `finance` only buys grain today (`product_not_grain`) and asks the user to confirm it before. An answer without a movement writes only the inbox entry and the event, with `outbox::enqueue_events`, as for tickets.
- A purchase registered by mistake is undone by reversing its transfer (see Reversing a movement in `docs/transfers-and-reversals.md`).

## Input purchases

`finance` registers purchases of supplies and publishes `InputPurchaseRegistered` (see Events in `docs/integration.md`). `RegisterInputPurchaseEntriesUseCase` registers one `Entry` per item, with origin `InputPurchase(input_purchase_id)`, the event's `occurred_at`, and one line in the company's own stock (`owner_id` is `None`) with the item's `quantity` and `cost`, which already has its share of the purchase's freight, all in one transaction. The purchase already happened, so it registers them even if a product was removed since, but not if it was purged (see Concurrency in `docs/integration.md`). An item whose `quantity` isn't positive or whose `cost` is negative fails the event with a fixed error ("Um item da compra de insumos tem quantidade ou custo inválido."), registering nothing: there is no rejection event for input purchases, so the event is retried until it fails for good, to be investigated.

A purchase typed wrong is undone by reversing any of its entries (see Reversing a movement in `docs/transfers-and-reversals.md`): all of its entries are reversed together, or none if the stock no longer has them all (`insufficient_stock`). `finance` then cancels the purchase.

## A harvest's sobra técnica

The sobra técnica is the grain that went out beyond what the ledger held: exits of the company's own stock the stock refused for lack of balance, because the company's own stock is never negative (only a partner's balance may be; see Negative balances in `docs/stock-balances.md`). `finance` finds it when the owner closes the harvest (see `crates/finance/docs/harvest-position.md`) and publishes `HarvestClosed`. `RegisterHarvestSurplusUseCase` (`Actor::system(event.request_id, company_id)`):

1. If the closing already has adjustments, it answers `HarvestSurplusRecorded` with them and writes nothing else.
2. It checks, in this order, and at the first failure answers `HarvestSurplusRejected` with the code: no quantity is negative (`invalid`); each product with a quantity above 0 exists in the company, isn't removed, and is `Grain` (`product_not_found`); the harvest exists in the company, isn't removed, and is of each product's crop (`harvest_not_found`).
3. Otherwise, it registers one `Adjustment` increase per product with a quantity above 0, all in one transaction: origin `HarvestClosing(closing_id)`; `occurred_at` = the event's; the reason "Sobra técnica do fechamento da safra {safra}"; one line in the company's own stock (`owner_id` `None`) in the harvest, with the quantity. It answers `HarvestSurplusRecorded` with each product's movement and the event's `ticket_ids`, in the same transaction; with no quantity above 0, it registers nothing and answers the same, with no movement. A quantity past the largest `BIGINT` answers `HarvestSurplusRejected` with `invalid`, writing nothing.

- Each adjustment publishes its `MovementRegistered`, which `finance` ignores (an `Adjustment`; see Applying a movement in `crates/finance/docs/stock-and-pricing.md`). `weighing` then reposts the refused tickets in the harvest, and their exits take the sobra out as sales, like any ticket.
- An answer without a movement changes no data: it writes only the inbox entry and the event, as for tickets.
- A closing's adjustment isn't reversible: `POST /movements/{id}/reverse` answers `movement_not_reversible` (see Reversing a movement in `docs/transfers-and-reversals.md`). A wrong sobra is fixed with a manual adjustment.

## Field applications

A farm's application (`farming`, see `crates/farming/docs/applications.md`) takes its products out of the company's own stock: `farming` asks with `FieldApplicationStockRequested` and undoes it with `FieldApplicationReversalRequested` (payloads in Events in `docs/integration.md`). The subscribers call these usecases with `Actor::system(event.request_id, company_id)`.

`PostFieldApplicationStockUseCase`:
1. If the application already has exits not reversed, it answers `FieldApplicationStockPosted` with them and writes nothing else.
2. It checks, in this order, and at the first failure answers `FieldApplicationStockRejected` with the code (and the item's `product_id`, when the code is about one): every quantity is positive (`invalid`); each product exists in the company and isn't removed (`product_not_found`); it is outside `Grain` (`product_is_grain`); the event's `harvest_id` is a harvest of the company, not removed (`harvest_not_found`).
3. Otherwise, it registers one `Exit` per item, all in one transaction: origin `FieldApplication(application_id)`; `occurred_at` = the event's, or now if that is in the future; `used_in_harvest_id` = the event's `harvest_id`; one line in the company's own stock (`owner_id` and `harvest_id` `None`) with the item's quantity, negative, and the cost the average gives it (see Average cost in `docs/stock-balances.md`). It answers `FieldApplicationStockPosted` with each item's `product_id`, `movement_id`, and `cost`, in the same transaction. If any item hits `insufficient_stock` (see Concurrency in `docs/integration.md`), nothing is written, and it answers `FieldApplicationStockRejected` with that code and the item's product.

`ReverseFieldApplicationStockUseCase`:
1. It finds the application's `Exit`s (origin `FieldApplication(application_id)`) in the company; with none, it answers `FieldApplicationReversalRejected` with `movement_not_found`.
2. If all of them were already reversed, it answers `FieldApplicationStockReversed` and does nothing else.
3. Otherwise, it registers one `Reversal` per exit not yet reversed (origin `Reversal(movement_id)`, `occurred_at` = now), all in one transaction, each putting back the quantity and the cost its exit took; a product removed since still gets its stock back, as any reversal does. It answers `FieldApplicationStockReversed`. A reversal it can't build, or one past the largest `BIGINT`, answers `FieldApplicationReversalRejected` with `invalid`, writing nothing.

- Each exit and reversal publishes its `MovementRegistered`, which `finance` ignores (a product outside `Grain`, in the company's own stock, with no input purchase).
- The exits count in their harvest's costs (`GET /harvests/{id}/costs`), as any exit with that `used_in_harvest_id`.
- An answer without a movement changes no data: it writes only the inbox entry and the event, as for tickets.
- An application's exits are undone only through `farming`: `POST /movements/{id}/reverse` answers `movement_not_reversible` for them (see Reversing a movement in `docs/transfers-and-reversals.md`).
