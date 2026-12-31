# weighing: scales and import

## Scale

A scale of the company. Each scale has its own automation and its own registrations, so ticket ids and codes can repeat between scales.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| kind | `ScaleKind` | `Scale` for every scale of the routes; `Manual` only for the company's hidden manual scale, which no scale route or flow ever finds (`kind`, see `docs/manual-tickets.md`) |
| name | `String` | required; unique within the company among scales not removed (e.g., "Balança da matriz") |
| responsible_user_id | `Uuid` | required; the member who receives the scale's alerts (see `docs/stock.md`); must be able to read the company's tickets, checked with `MembershipDirectory` for `ticket:read` (`DomainError::Rule` with code `invalid_responsible`) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`; a removed scale accepts no tickets |

## Import

Tickets are sent by a local automation running next to each scale, through this module's API.

- The automation authenticates with an integration key of the company that has `ticket:create` (see Authorization in `backend/docs/authorization.md`), and sends the `scale_id` of the scale it reads. It must be a scale of the company that isn't removed; otherwise `register` returns `NotFound`.
- It sends only finished tickets, with both weighings done.
- The API receives the gross and tare weights in whole kilograms. If the scale works in tons with decimals, the automation converts them.
- A discount's `weight_kg` comes with up to 3 decimal places (grams), as the scale computed it: a percentage of the net weight (2,5% of 34.300 kg = 857,5 kg). The automation sends it exactly, never rounded; a weight with more places, or negative, answers 422 `invalid` on `discounts.<index>.weight_kg`. A whole number is still accepted as before.
- The scale usually has two identifiers for a ticket: its internal id (`external_id`) and the code given to the producer (`scale_code`). Both are stored. If the scale has only one of them, the automation sends it in both fields.
- The automation sends `third_party` as `true` for a pesagem avulsa (a third party's truck the company weighs, which never moves the stock; see `docs/stock.md`); absent means `false`. A user can change it later (see `docs/corrections.md`). The company charges nothing for it: a pesagem avulsa generates nothing in `finance`.
- **Idempotency by the scale's event id** (user, 2026-10-26 and 2026-10-27; spec `docs/product/features/scale-resend-by-event.md` at the repository root): the automation sends a unique `event_id` on every send and the same one on every retry of that send. A request whose `event_id` the scale already applied returns the ticket as it is now and writes nothing (no correction, audit, stock request, or event); a refused send (409, 422) isn't kept as applied. A new `event_id` with changed data updates the ticket as the resend below does. Decided 2026-10-27: `event_id` is optional, text up to 200 characters, trimmed, with no control character (else 422 `invalid` on `event_id`), unique per scale (the same id on two scales are two events); a send without it follows the content rule below. The same id with other data answers 409 `event_id_reused` and changes nothing. A new event's data is compared with the scale's last sent version (`last_sent_fingerprint`) and the ticket now: equal to either, it answers 200 and changes no field, so a hand correction survives a scale repeating its last version; a new event equal to the ticket now but not to the last sent version becomes the scale's last sent version (only `last_sent_fingerprint` changes, no correction, audit, or stock request), so a later event with older data is applied; a new event equal only to the scale's first version is applied (the operator went back at the scale). Two requests with the same id at the same time: one applies, the other answers as a repeat. A removed ticket answers 409 `ticket_conflict` to any send; purging the ticket frees its event ids. The ids applied are kept per scale with their ticket, and are not exported.
- Resending is safe: if the scale already has a ticket with the same `external_id` and the data is identical to what the scale sent the first time (`sent_fingerprint`), to what it sent last (`last_sent_fingerprint`), or to the ticket's current data, `register` returns the existing ticket without an error and changes nothing (so a user's correction is not undone by the scale repeating a version it sent).
- **A resend with other data updates the ticket** (the user prefers to correct at the scale): when the data matches none of the above, `register` applies it as a correction made by the scale, with the same rules as `docs/corrections.md`: every invariant of `register` holds (else 422 `invalid`, nothing changes); the ticket gets a `TicketCorrection` without a user, with the reason "Corrigido pela balança" and the fields changed, so it shows "Corrigido"; `last_sent_fingerprint` becomes the resend's; and `third_party` follows the same rule. A user's earlier correction is never overridden by itself (BAL-33): on a ticket a person corrected, a change that moves the stock waits for "Aceitar". A field that moves the stock (see `docs/corrections.md`: another alias of the product or of a `Producer`/`Customer`, a discount's other alias or weight, or a weight, time, direction, or `third_party`) changes by itself only while the ticket was never posted (`Skipped`, `AwaitingLinks`, or `Rejected`), no person corrected it and no change is waiting, and `third_party` never does; a resend that changes only a name, `measured_value`, or percentage is applied even then, without moving the stock; otherwise 409 `ticket_in_stock` with `Retry-After: 300`, the fields that don't move the stock applied at once and the others held in a change episode for the system or a person (B3, see Tickets changed at the scale in `docs/scale-removals.md`). The stock then follows as after a correction (the check again for `Skipped` and `AwaitingLinks`; `Rejected` keeps its status for `repost`). The audit records `weighing.ticket.update` with the ticket before and after, by the integration key. An automatic undo, update, and repost of a ticket in the stock is a possible later idea, not a rule.
- **Only what the scale changed enters or waits** (BAL-33, BAL-51; `Ticket::news_of`), in any `stock_status` and with anything linked. These differences between the resend and the ticket are left out, and the rule above holds for the others:
  - the driver or the carrier, when a person chose it or took it off, whatever comes with it;
  - when the fingerprint says that only the driver or the carrier changed since the scale's last sent version (added, renamed, replaced or emptied): every other field. Nothing moves the stock or waits in "Para revisar", and the resend becomes the last sent version. While a change waits, the scale went back on it: only what a person corrected is left out, and a plate that version had filled in goes back;
  - when something else changed too: a field whose last correction is a person's and that comes as it was before that correction (`changes[].before`), unless the last sent version had already agreed with the ticket, or that value already waits. A correction without `changes` (rows older than B3) isn't recognized here;
  - a whole change refused with "Manter como está" that comes again.
  Weights, times and discounts that don't hold together without the ones left out come whole from the scale. A resend that only fills in an empty driver, carrier or plate gets the line "Transporte completado pela balança", without the "Corrigido" mark.
- `external_id` stays unique within the scale even among removed tickets, so a resend can't bring back a ticket someone removed: it gets the conflict. Purging the ticket frees the id.
- Only `scale_id`, `external_id`, `scale_code`, `direction`, the two weights, and the two weighing times are required. Everything else is optional, so a ticket is never rejected because the scale left a field blank:
  - a product, participant, or discount with a code but a blank name keeps its code, with no name (the screens show the code);
  - one with a name but a blank code is dropped, because it can't be linked; one with both blank is ignored;
  - a plate keeps only its letters and digits (see `Plate` in `docs/tickets.md`); one left empty is treated as absent.
- Dates and times come in ISO 8601 with the UTC offset (e.g., `2026-10-13T14:20:00-03:00`) and are stored as `TIMESTAMPTZ`.
- **Retroactive import:** tickets weighed before the company started using the system come through the same route. The automation sends them oldest first, and they move the stock like any other ticket (see `docs/stock.md`).

- **`X-Scale-Catch-Up` header** (ADR 0009): the scale app marks the sends of a catch-up on old tickets with `X-Scale-Catch-Up: <episode id>` (1 to 64 characters of `[A-Za-z0-9-]`; the app sends a lowercase hyphenated UUID). It is read only when the caller is an integration key (from a user's session it is ignored), any other value answers 400 `bad_request` and saves nothing, and it is never stored, never in the audit, and never in the answer. It is only a grouping hint for the alert of a ticket this request puts in `AwaitingLinks` (see `docs/stock.md`, Alerts): it never decides authorization, never changes or skips ticket data, and never lifts the ceiling of 20 messages per hour.

## Tickets deleted at the scale (decided 2026-12-03; B1, B2 and B3 built, see `docs/scale-removals.md`)

User decisions of 2026-12-03, which **reverse** those of 2026-10-29 (the system only showed an alert and changed nothing). Mechanism: `docs/adr/0008-ticket-removed-at-scale.md` at the repository root, **Delta 1**, approved by the user 2026-12-03 ~10:50 with four adjustments (below). Later the same day the user added the deletion reason and every change at the scale, and answered the 17 consolidated questions (`docs/delivery/decisions.md`). Spec: `docs/product/features/scale-app.md`, slice 3, AC-58 to AC-79 and AC-85 to AC-90, and slice 4 (transport data), AC-80 to AC-84; changed tickets: `docs/product/features/ticket-correction.md`, AC-16 to AC-30.

**Ended by the user on 2026-12-29** ("não quero mais que exista"): the automatic reversal, repost, change and pairing in the rows below. Everything detected waits in "Para revisar" for a person, with the ticket's links shown (BAL-36), and a remade ticket is neither linked nor suggested: only a person pairs it with the deleted one (BAL-41). The rows marked *(ended)* are history; what runs is in `docs/scale-removals.md`. One exception, kept from 2026-12-03: plate, driver and carrier are filled in on a posted ticket without review.

| Topic | Rule |
|---|---|
| Detection | the scale app reads the scale's change log every 10 s, rechecks the last 2 days every 30 s (changes only) and the last 30 days every 5 minutes, and once a day reconciles the system's list of the scale's tickets (any age) with the scale's and rescans every ticket for changes; a reconciliation that would report more than max(10, 5 %) absent reports none |
| The ticket | never erased and not removed: it gets the scale status "Excluído na balança", with when it was detected, the scale's delete time when known, and the origin |
| Stock *(automatic part ended)* | its movement is reversed (`revert`, see `docs/stock.md`) with date, time, and origin, **automatically only when nothing is linked** and the scale's automatic reversal is on |
| Automatic switch *(ended)* | off by default; the owner turns it on per scale; it applies only to what is detected after it was turned on |
| First load | the notices the scale app held since 2026-10-31, and the past tickets, all go to review |
| Daily cap *(ended)* | automatic reversals per scale in the last 24 hours ≤ min(20, max(3, ceil(10 % of the scale's daily average of tickets over the last 30 days))); beyond it, review and one message to the owners |
| Linked | NF-e issued (processing or authorized) for the ticket's sale; the ticket's sale with a contract, a fixation, or a title; its withdrawal with a fee title; a freight; a service contract link or statement item; a harvest closing that took it; a ticket of a closed safra; an entrada whose reversal `inventory` refuses below zero. Not linked: a sale or withdrawal without price, contract, or title (the reversal cancels it); the producer's purchases, contracts, fixations, or Funrural that left enough balance; the quality analysis, a receipt fee, the drying log, transfers. Linked: nothing is reversed, the ticket goes to review |
| Review | one review screen (deletions and changes), readable with `ticket:read`; a banner at the top of every screen, only for the owner and `ticket:update`, while it is not empty or a deletion has no reason. Deletion actions: "Aceitar" (reverses), "Manter como está", "Corrigir ticket"; the first two confirm only with a deletion reason; "Corrigir ticket" first runs "Manter como está" with its reason, then opens the correction. Change actions, with a reason too (user, 2026-12-29): "Aceitar" (reverted, then the server applies the stored changes and reposts with the pinned safra, ADR 0008 §R11), "Manter como está", "Corrigir ticket" (first "Manter como está", then the correction). An issued NF-e is never touched by a reversal |
| Deletion reason | required on every ticket "Excluído na balança"; without it "Motivo pendente". A fixed list: pesagem duplicada; produtor errado; produto errado; peso errado (refeito em outro ticket); caminhão desistiu ou cancelou; teste; outro (with a text). "Outro" needs a text of at least 10 characters. With "refeito em outro ticket" the new ticket may be given, and the two are linked. Anyone with `ticket:update` sets the reason and may change it later; every version stays in the history and the audit. The scale user who deleted is shown when the scale's log has it. Only tickets the system holds carry a reason: the deleted tickets the system holds start with "Motivo pendente" (deletions of tickets the system never received are not tracked) |
| Messages *(summary and cap ended)* | none goes out (user, 2026-12-29): the bell's card "Exclusões e alterações para revisar" shows a ticket that went to review to who decides it. Before: one WhatsApp per ticket to the scale's responsible, else the owners; automatic reversals in one daily summary to the scale's responsible; the owners only when the cap is exceeded |
| Not yet in the stock | a ticket deleted before reaching the stock never enters it: the jobs skip it, `repost` and corrections are refused until "Manter no sistema" (the review's "Corrigir ticket" runs it first) |
| Reappears *(automatic repost ended)* | reversed automatically → reposted automatically; reversed by a person → stays `Reverted` for a person |
| Remove, purge | a person's `remove` is today's soft remove (hidden from the list, history and audit kept); no ticket is purged alone |
| Every change at the scale *(automatic part ended)* | updates the ticket: product, discounts (moisture, impurity, others), weights, dates, plates, driver, carrier. Driver, carrier, plate: update only, in any stock status and with any link (no reversal, repost, or review). Weights and discounts: nothing linked → reversed, applied, and reposted automatically under the gates; linked → review. A date or time: automatic in the same safra, review in another safra or a closed month (a closed fiscal or accounting period, once such a closing exists; until then only another safra sends it to review). A discount's measured value or percentage changed alone (same kilograms) is applied without a reversal; only the fee may change. Producer, product, safra, buyer (`Customer`), entrada ↔ saída, pesagem avulsa ↔ com produtor (`third_party`, reason "O tipo da pesagem mudou (avulsa ↔ com produtor)."): always review. Each change goes into the history, field by field, with before, after, date, and time |
| Drying and cleaning fee | a moisture or impurity change recomputes the receipt's fee from the same fee-table version (#98); a per-ticket override stays. A fee already charged in a withdrawal's title (issued, settled or not) counts as linked: the change goes to review, and a person decides whether to adjust the title; the part of the receipt's grain not yet withdrawn takes the new rate. This holds for a measured-value-only change too |
| Transport fill-in | the scale app sends the driver and carrier (`Pessoas` via `MotoristaId`, `TransportadoraId`) as the existing participants, never a CPF; after the fix it resends imported tickets to fill transport in: transport fields only, the history line "Transporte completado pela balança", no correction and no "Corrigido" mark; what a person corrected stays (see Import) |
| Deleted and redone *(automatic part ended)* | the new ticket is linked to the old one: automatically on a strong match (setting the system-only reason code `redone`, shown as "Refeito no ticket {código}", not one a person picks; ADR 0008 §R10), suggested otherwise; the old ticket's links are re-attached by a person |
| Past tickets | a read-only comparison lists them first; nothing is reversed in production without the user's OK, and then all go to review |

## Tickets in progress (user, 2026-12-29, BAL-01; server and screen built; the scale app sends the list from the version that has "Open list" in `desktop/scale-app/docs/queue.md`)

A truck the scale has not finished, shown with what the scale knows so far. It lives in its own table, `weighing.open_tickets`, a mirror of the scale: never a `Ticket`, so it never reaches the stock, a total, an export, an alias or a link.

- `PUT /scales/{id}/open-tickets` `{ tickets }` (`weighing_open_ticket_report`, `ticket:create`): the scale's whole list now, at most 200. It takes the place of the last one in one transaction, so a ticket that ended or was deleted at the scale is left out, and `[]` empties it. An invalid value, a repeated `external_id` or a longer list is 422 and the last list stays. 404 for a scale of another company or removed.
- Each one has its `external_id` (the id `POST /tickets` will send) and `situation`: `weighing`, or `awaiting_final_weight` (weighed twice and held by the app until the final weight). `scale_code`, `direction`, the names, `tractor_plate`, the weights (0 is one not taken yet) and `first_weighing_at` are optional.
- `GET /open-tickets` (`weighing_open_ticket_list`, `ticket:read`; `scale_id`, `page`, `per_page`): the company's, the oldest first weighing first, each with `reported_at`, so a list the scale stopped updating is seen as old. `last_reported_at` is the latest report of the scales asked for (`scales.open_tickets_reported_at`, written by every report, an empty one included): null means none of them ever reported, which is not the same as an empty yard. A ticket already registered with the same scale and `external_id`, and a removed scale's, are left out.
- **How long the names and plates stay** (LGPD; 2 days is our default, to be confirmed by the user). Removing the scale erases its list in the same transaction. A list not reported for 2 days is not shown any more, and the daily job "Request keys" (`backend/app/docs/jobs.md`) erases it, so it is gone at most a day later. The scale's next report starts it again.
- **No key is tied to one scale.** Any user or integration key with `ticket:create` in the company can replace the list of any of its scales, as it can already send a ticket for any of them. The harm is limited to what is shown: the list decides nothing, and the scale's next report puts it right.
- A scale app that sends nothing changes nothing: its list is empty, `last_reported_at` is null, and the screen shows no block.
- No audit record and no event: it is rewritten at every report and nothing is decided on it.

## Usecases

### Scale

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `scale:create` | name unique within the company; see `responsible_user_id` in Scale |
| get / list | owner or `scale:read` | `list` is ordered by `name, id` |
| update | owner or `scale:update` | only the name and the responsible can change |
| remove | owner or `scale:delete` | the scale stops accepting tickets; its tickets and aliases stay |
| purge | owner only | only for a scale without tickets (`DomainError::Rule` with code `scale_has_tickets`); also deletes its aliases |

### Scale program (`GetScaleProgramUseCase`, ADR 0010)

The Windows installer of the scale app that the scales screen offers, read from the downloads host through the port `ScaleProgramSource` (built in `app` from `SCALE_APP_DOWNLOAD_BASE_URL`). Session only: owner or `scale:read`, and a user (an integration key is `403` even with `scale:read`, as ADR 0010 Decision 2 says "session only"); the same answer for every company, no state.

- The port answers `NotConfigured` (no address; the host is not called), `NotPublished` (the final answer for `<base>/latest/download/download.json` is 404: no published release yet), or the manifest's body (at most 16 KiB) with the base URL.
- The usecase validates the manifest (`ScaleProgramRelease`): `schema` 1, `version` `X.Y.Z`, `sha256` 64 lowercase hex, `file` ending in `-setup.exe` and equal to the last segment of `url`, and `url` = the base URL + `/download/scale-app-v<version>/<file>` (the asset of the version's tag, never `latest`; segments of letters, digits, `.`, `_`, `-`, `~`, no `.` or `..`, no query, fragment, or percent-encoding). Unknown fields are ignored. Anything else, and every failure of the host, is `UseCaseError::Gateway` with service `scale_program_host`: the reason is logged, never answered.

## Routes

- `GET /scale-program` (`weighing_scale_program_get`, session only; an integration key answers 403): 200 `{ "data": { "status": "not_configured" | "not_published" | "available", "version", "file", "url", "sha256" } }`, the four fields only with `available`; `Cache-Control: no-store`; 502 `gateway_error` when the host fails or the manifest is invalid.
- `POST /tickets` is the import (see Import): it answers 201 with the new ticket, 200 with the existing one when the resend is identical (or its `event_id` was already applied), or 200 with the updated ticket when the resend changed it. `event_id` is optional (see Import). `third_party`, the plates, the product, the participants (`partner_type`, `external_id`, `name`), and the discounts (`external_id`, `name`, `measured_value`, `discount_percentage`, `weight_kg`) may be absent or `null`, and so may each entry's `external_id` and `name` (see Import for blank codes, names, and plates); a product, participant, or discount without a name is answered with `name` `null`. `measured_value`, `discount_percentage`, and a discount's `weight_kg` come as numbers or strings.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `scale_name_in_use` | 409 | Já existe uma balança com este nome nesta companhia. | scale `register` or `update` with the name of another scale of the company, not removed |
| `invalid_responsible` | 422 | O responsável precisa ser membro da companhia e poder ver os tickets. | scale `register` or `update` with a responsible who isn't the owner or a member with `ticket:read` |
| `scale_has_tickets` | 422 | A balança tem tickets e não pode ser apagada de vez. Use Remover. | scale `purge` of a scale with tickets, removed or not |
| `ticket_in_stock` | 409 | Desfaça o lançamento do ticket no estoque antes de reenviá-lo. | a resend that changes a field that moves the stock (see `docs/corrections.md`) while the ticket is `Requested`, `Posted`, or `ReversalRequested`, was ever posted, was corrected by hand, has a change waiting, or when it marks or unmarks "pesagem avulsa" (see Detection in `docs/scale-removals.md`); answered with `Retry-After: 300` after the change is held |
| `event_id_reused` | 409 | Este evento da balança já foi recebido com outros dados. | a send with an `event_id` the scale already applied, with other data |
| `ticket_conflict` | 409 | Este ticket foi removido do sistema e não pode ser recebido de novo. | a resend of a removed ticket |

## Tables

| Table | Description |
|---|---|
| `weighing.scales` | scales; unique `(company_id, name)` among those not removed; `open_tickets_reported_at` is the last report of the tickets in progress |
| `weighing.open_tickets` | the tickets each scale has not finished (Tickets in progress): primary key `(scale_id, external_id)`, `ON DELETE CASCADE` with the scale; not exported |
| `weighing.scale_events` | the `event_id`s each scale applied (201, or 200 updated or unchanged): primary key `(scale_id, event_id)`, the `ticket_id` it reached (`ON DELETE CASCADE`, so purging the ticket frees them; index on `ticket_id`), the send's `fingerprint` (to answer `event_id_reused`), and `received_at`; written in the same transaction as the ticket; not exported |
