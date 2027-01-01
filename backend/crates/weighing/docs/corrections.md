# weighing: correcting a ticket

## Correcting a ticket

A user corrects a ticket the scale sent wrong (a weight, a time, a plate, the producer or product code the operator picked, whether it is a pesagem avulsa) with `UpdateTicketUseCase` (`PATCH /tickets/{id}`, with only the fields that change).

- Owner or `ticket:update`, and only a user: an integration key gets `UseCaseError::Forbidden`. The scale changes a ticket only by resending it (see Import in `docs/scales-and-import.md`), which records a correction without a user, "Corrigido pela balança". A removed ticket is `NotFound`.
- Every correction needs a `reason` ("Motivo da correção") and adds a `TicketCorrection` to the ticket, with who, when, the reason, and the fields changed (a resend by the scale that changes it adds one without a user). A ticket with corrections shows the "Corrigido" mark: `get` returns them, and `list` returns `corrected` (true with at least one that is not a transport fill-in, `source` `scale_transport`) and filters by it. The values before and after stay in the audit. A request that changes nothing is `DomainError::Rule` with code `ticket_unchanged`.
- Never change: `scale_id`, `external_id`, `sent_fingerprint` (`last_sent_fingerprint` changes only on the scale's resend), and the stock fields (`stock_status` to `alerted_at`), which only Stock (`docs/stock.md`) changes.
- **Fields that don't move the stock**, in any status: `scale_code`, `first_weighing_at`, `tractor_plate`, `trailer_plates`, and the `Carrier`, `Driver`, and `GrainMerchant` participants. A change that leaves every alias and discount weight as it is (the same alias sent again, a discount's `name`, `measured_value`, or `discount_percentage` alone) is accepted in any status as a correction that doesn't move the stock. User decision 2026-12-03: a change of the driver, the carrier, or a plate, by a person or by the scale's resend, only updates the ticket, even when an NF-e, a contract, or any other record is linked to it: it never reverses, reposts, or goes to the review of changes at the scale, except, since BAL-32 (2026-12-29), a plate a person corrected by hand on a ticket never posted, whose change by the scale waits for "Aceitar" (on a posted one accepting would reverse the stock, so it still enters by itself) (see Tickets deleted at the scale in `docs/scales-and-import.md`, which also holds, decided not built, how the scale's changes of the fields that move the stock are applied or reviewed, and the field-by-field history).
- **Fields that move the stock**, only while the ticket isn't in the stock (`Skipped`, `AwaitingLinks`, `Rejected`, or `Reverted`): `direction`, `tare_weight_kg`, `gross_weight_kg`, `second_weighing_at`, `third_party`, and, only when the alias changes, the `product` and the `Producer` and `Customer` participants. `discounts` move it only when a discount's alias or `weight_kg` changes (the stock takes the final weight, see Stock in `docs/stock.md`). Otherwise it is `DomainError::Rule` with code `ticket_in_stock` ("Desfaça o lançamento do ticket no estoque antes de corrigir este campo."), and the user `revert`s the ticket first.
- The product and each participant change by choosing another alias of the ticket's scale (of the same partner type, for a participant), or are removed (`null`); the ticket takes the alias's current name. An alias of another scale is `NotFound`. Aliases are still created only by the scale. `discounts` is sent whole: the new list, each with a discount alias of the ticket's scale.
- After the change, every invariant of `register` holds (weights, times, one participant per type, discounts not above the net weight).
- After a change to a field that moves the stock:
  - a ticket marked `third_party` becomes `Skipped`, and `stock_rejection` is cleared;
  - any other `Skipped` or `AwaitingLinks` ticket goes through `register`'s check again: `Skipped`, `Requested` (publishing `TicketStockRequested` in the same transaction), or `AwaitingLinks`. So unmarking `third_party` sends the ticket to the stock like a new one;
  - an entry whose note has a purchase of supplies in the stock isn't sent there: 422 `ticket_note_has_purchase`, or held when the scale resends (`docs/stock.md`);
  - any other `Rejected` or `Reverted` ticket keeps its status, and the user sends it to the stock with `repost`.
- So a posted ticket is fixed with `revert`, then `update` once it is `Reverted`, then `repost`; `finance` undoes what the old movement created and follows the new one.
- **A gross weight of 60.000 kg or more** (#117) typed in a scale ticket needs `weight_confirmed: true` (422 `weight_confirmation_required` on `gross_weight_kg` without it), as on a manual ticket; a correction that leaves the gross weight alone is never asked. The confirmation of a person counts as the check of the weight (see Ticket in `docs/tickets.md`); one sent through the assistant leaves the ticket waiting. Above 100.000 kg the new weight is `invalid` ("O peso bruto não pode passar de 100.000 kg."), confirmed or not; a ticket already above it takes every other correction.
- **A manual ticket** (#132, built) is corrected under the same rules, except that its product and participants are chosen from the company's registries, `third_party` cannot be marked, and its gross weight has the 60 t / 100 t limits: see Correcting in `docs/manual-tickets.md`.
- One `ActionPerformed` (`weighing.ticket.update`), with the whole ticket before and after (the fields above, with its product, participants, discounts, and corrections, and `weight_check`: who confirmed the weight it has, when and which, `null` without one), the participants' names, the plates, and the corrections' reasons in `personal_fields` (`/participants/0/name`, `/tractor_plate`, `/trailer_plates/0`, `/corrections/0/reason`...), and the partners linked to its participants' aliases, before and after, in `subject_ids` (see `docs/integration.md`).

## TicketCorrection

A user's correction of a ticket. Exists only inside a `Ticket`; never changed or removed.

| Field | Type | Rules |
|---|---|---|
| corrected_at | `DateTime<Utc>` | set in `new` |
| user_id | `Option<Uuid>` | the user who corrected it; none for the scale's resend, whose reason is "Corrigido pela balança" |
| reason | `String` | required, 3 to 10.000 characters after trimming (`DomainError::Invalid` with field `reason`)|
| fields | `Vec<String>` | the names of the fields it changed (e.g., `gross_weight_kg`, `participants.producer`) |
| source | `CorrectionSource` | `user`, `scale` ("Corrigido pela balança"), `scale_transport` (a scale resend whose only changes fill empty transport fields, driver, carrier or plates: reason "Transporte completado pela balança", no "Corrigido" mark, ADR 0008 §R10), `scale_redo` (the automatic redo of a change at the scale); rows written before B3 read `user` or `scale` from `user_id` |
| changes | `Option<Vec<FieldChange>>` | each field before and after (ADR 0008 §R7); a participant is stored as its alias only (no copy of the name), plates as text; `None` for rows written before B3 |

## Routes

- `PATCH /tickets/{id}` takes `reason` and only the fields that change: `scale_code`, `direction`, the weights, the weighing times, `tractor_plate` (`null` or blank clears it), `trailer_plates` (the whole list), `product` (an alias id, or `null`), `participants` (an object keyed by role, `producer`, `customer`, `carrier`, `driver`, `grain_merchant`, each an alias id or `null`), `discounts` (the whole list, each `alias_id`, `measured_value`, `discount_percentage`, and `weight_kg` with up to 3 decimal places, as in the import), and `third_party`. A discount kept from the ticket keeps its name; a new one takes its alias's name.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `ticket_unchanged` | 422 | A correção não altera nenhum campo do ticket. | ticket `update` that changes nothing |
| `ticket_in_stock` | 422 | Desfaça o lançamento do ticket no estoque antes de corrigir este campo. | ticket `update` that changes a field that moves the stock (see above) while `Requested`, `Posted`, or `ReversalRequested` |

## Tables

| Table | Description |
|---|---|
| `weighing.ticket_corrections` | the corrections of each ticket; primary key `(ticket_id, corrected_at)`; `fields` is a non-empty `TEXT[]`; `user_id` is `NULL` for the scale's resend; `source` and `changes` (JSONB) nullable, `NULL` on rows written before B3 |
