# Tickets and purchases

The movements other modules ask for: `weighing`'s tickets, and `finance`'s grain purchases and input purchases. Their events are in `docs/integration.md`.

## Tickets

`weighing` asks for the entry or exit of each ticket with `TicketStockRequested`, and for its reversal with `TicketStockReversalRequested` (payloads in Events in `docs/integration.md`). The subscribers call these usecases with `Actor::system(event.request_id, company_id)`.

`PostTicketStockUseCase`:
1. It checks, in this order, and at the first failure answers `TicketStockRejected` with the code: `quantity_grams` is positive (`invalid`); the product exists in the company and isn't removed (`product_not_found`); it is measured in kilograms (`product_unit_not_kilogram`); the owner exists in the company, checked with `PartnerDirectory` (`owner_not_found`); for a `Grain` product, the event's `harvest_id`, when set, is a harvest of the company of the product's crop, not removed (`harvest_not_found`).
2. Otherwise, it registers the `Entry` or `Exit` (origin `Ticket(ticket_id)`; `occurred_at` = the event's, or now if that is in the future; for an `Exit`, `counterparty_id` = the event's; one line with the product, the owner, `quantity_grams` with the kind's sign, and, for a `Grain` product, the event's `harvest_id` or else the one Harvests (in `docs/products-and-harvests.md`) gives) and answers `TicketStockPosted` with the movement's id, in the same transaction. If an `Exit` hits `insufficient_stock` (see Concurrency in `docs/integration.md`), the movement is not written, and it answers `TicketStockRejected` with that code.

`ReverseTicketStockUseCase`:
1. It checks that the movement is an `Entry` or `Exit` with origin `Ticket` of that ticket in the company, and answers `TicketStockReversalRejected` with `movement_not_found` otherwise.
2. If that movement was already reversed, it answers `TicketStockReversed` with that reversal's id and does nothing else.
3. It checks that the movement's product isn't removed, and answers `TicketStockReversalRejected` with `product_not_found` otherwise. A reversal that can't be built from the stored lines answers `invalid`.
4. Otherwise, it registers the `Reversal` (origin `Reversal(movement_id)`; `occurred_at` = now) and answers `TicketStockReversed` with the reversal's id, in the same transaction. Reversing an `Entry` takes the quantity back out of the owner's balance: if it hits `insufficient_stock`, nothing is written, and it answers `TicketStockReversalRejected` with that code.

An answer without a movement changes no data: it writes only the inbox entry and the event, with `outbox::enqueue_events` and no `ActionPerformed`. `weighing` records the result on the ticket.

## Purchases

A grain purchase is registered in `finance`, with its price and payment, which publishes `PurchaseRegistered`. `RegisterPurchaseTransferUseCase` carries it out: a `Transfer` with purpose `Purchase`, origin `Purchase(purchase_id)`, and the event's `occurred_at`, whose lines take the event's `quantity` from `(producer_id, harvest_id)` and add it to the company's own stock in the same harvest.

- It checks, in this order, and at the first failure answers `PurchaseRejected` with the code: the `quantity` is positive (`invalid`); the product exists in the company and isn't removed (`product_not_found`); the producer exists in the company (`owner_not_found`, `PartnerDirectory`); the harvest, when set, exists and is of the product's crop (`harvest_not_found`); the producer has the quantity (`insufficient_stock`). An answer without a movement writes only the inbox entry and the event, with `outbox::enqueue_events`, as for tickets.
- A purchase registered by mistake is undone by reversing its transfer (see Reversing a movement in `docs/transfers-and-reversals.md`).

## Input purchases

`finance` registers purchases of supplies and publishes `InputPurchaseRegistered` (see Events in `docs/integration.md`). `RegisterInputPurchaseEntriesUseCase` registers one `Entry` per item, with origin `InputPurchase(input_purchase_id)`, the event's `occurred_at`, and one line in the company's own stock (`owner_id` is `None`) with the item's `quantity` and `cost`, all in one transaction. The purchase already happened, so it registers them even if a product was removed since, but not if it was purged (see Concurrency in `docs/integration.md`). An item whose `quantity` isn't positive or whose `cost` is negative fails the event with a fixed error ("Um item da compra de insumos tem quantidade ou custo inválido."), registering nothing: there is no rejection event for input purchases, so the event is retried until it fails for good, to be investigated.

A purchase typed wrong is undone by reversing any of its entries (see Reversing a movement in `docs/transfers-and-reversals.md`): all of its entries are reversed together, or none if the stock no longer has them all (`insufficient_stock`). `finance` then cancels the purchase.
