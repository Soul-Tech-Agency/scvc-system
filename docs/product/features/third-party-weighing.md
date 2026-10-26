# Third-party weighing (pesagem avulsa)

**Status:** ready · **Modules:** `weighing` (and the scale automation, outside this repository) · **Company kinds:** `GrainMerchant`

Rules: [weighing, Import](../../../backend/crates/weighing/docs/scales-and-import.md#import), [Stock](../../../backend/crates/weighing/docs/stock.md#stock), [Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket).

## Problem

A cerealista also weighs trucks that have nothing to do with its warehouse: a neighbor's load, a truck checking its weight before a trip. These tickets must never move the stock, but today every ticket with a product and a net weight above 0 does. The user decided: "Não pode mexer no estoque", and "A pesagem avulsa vai ser enviada essa informação, mas seria interessante se eu pudesse alterar isso no sistema manualmente também".

## How it works

- The scale automation sends `third_party: true` on an avulsa ticket; absent means `false`.
- A third-party ticket is always `Skipped`: no stock request, no alerts.
- A user with `ticket:update` can mark or unmark it, as a correction of a field that moves the stock:
  - **Marking** a ticket in the stock (`Requested`, `Posted`, `ReversalRequested`) is refused with `ticket_in_stock`: the user reverts it first; once `Reverted`, marking it makes it `Skipped`. Marking a `Skipped`, `AwaitingLinks`, or `Rejected` ticket makes it `Skipped` at once.
  - **Unmarking** puts the ticket through the stock check of a new ticket: `Skipped` (no product or net weight 0), `Requested`, or `AwaitingLinks`.

## User stories

- As a scale operator, I want avulsa weighings to stay out of the stock, so that a third party's truck never becomes a producer's grain.
- As an office clerk, I want to mark or unmark a ticket as avulsa by hand, so that I can fix the scale's mistake.
- As an owner, I want to list the avulsa tickets, so that I know how much third-party weighing the scale does.

## Acceptance criteria

- **AC-1** Given the automation sends a ticket with `third_party: true`, a product, and a net weight above 0, then the ticket is `Skipped` and no `TicketStockRequested` is published ([Stock](../../../backend/crates/weighing/docs/stock.md#stock)).
- **AC-2** Given a ticket sent without `third_party`, then it is `false`, and the ticket goes to the stock as before.
- **AC-3** Given a `Posted` ticket, when a user marks it avulsa, then 422 `ticket_in_stock` ([Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket)).
- **AC-4** Given a `Reverted` or `Rejected` ticket, when a user marks it avulsa, then it becomes `Skipped` and `stock_rejection` is cleared.
- **AC-5** Given an avulsa ticket with a linked product and producer, when a user unmarks it, then it becomes `Requested` in the same request; without the links, `AwaitingLinks`.
- **AC-6** Given an avulsa ticket waiting more than 24 hours, then no alert goes out ([Alerts](../../../backend/crates/weighing/docs/stock.md#alerts)).
- **AC-7** The ticket list filters by `third_party`.
- **AC-8** (changed by [stock-final-weight, slice 2](stock-final-weight.md#slice-2-the-scales-resend-updates-the-ticket)) A resend with `third_party` changed updates the ticket like any other change ("Corrigido pela balança"), and the ticket goes to the stock check or becomes `Skipped` as AC-4 and AC-5 say; in the stock, 409 `ticket_in_stock`.
- **AC-9** Marking and unmarking are audited as `weighing.ticket.update`, before and after.

## Out of scope

- Reading the avulsa flag from each scale software: the automation's job.

## Decisions

- Marking a ticket that is in the stock needs `revert` first.
- No charge: the company doesn't charge for a pesagem avulsa ("Não, nunca houve pesagem avulsa"), so it generates nothing in `finance`.
- Marking or unmarking is a correction: it needs a reason and leaves the "Corrigido" mark ([ticket correction](ticket-correction.md)).
