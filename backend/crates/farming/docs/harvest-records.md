# Colheitas (harvest records)

The grain harvested from a plantio, typed in the farm from the cerealista's tickets, which the owners already file per talhão: one record per load, or one total (a total is just one record). The farm's grain is weighed at the cerealista, another company, so the colheita is recorded here; a farm linked to the cerealista can fill it from one of its tickets there (see The cerealista's ticket).

- A colheita never moves the stock: `inventory` keeps the stock per company as the place where the grain is, and the farm's grain is at the cerealista, as the farm's balance there.
- Productivity and the cost per saca use the peso final (after the moisture and impurity discounts); the peso líquido is shown beside it (see `docs/costs-and-yield.md`).

## Entities

### HarvestRecord

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| planting_id | `Uuid` | a plantio of the company, not removed, whose talhão isn't removed (`field_removed`); cannot change |
| harvested_on | `NaiveDate` | required; not in the future (Brasília's today) |
| net_grams | `i64` | the peso líquido, greater than 0 and at most 100.000 kg (100 t, 100.000.000 g); above it, `invalid` on the weight. From 60 t (60.000.000 g, inclusive) the person saving it confirms the weight, on `register` and on an `update` that changes it (see Confirmations). An `update` that leaves the peso líquido as it was is never refused or asked for it, even above 100 t: a colheita saved before the limit stays editable |
| final_grams | `i64` | the peso final, after the discounts; greater than 0 and at most `net_grams` |
| destination_id | `Option<Uuid>` | where the grain went (the cerealista): a partner of the company (`PartnerDirectory`) |
| ticket_code | `Option<String>` | the ticket's code at the destination, as typed; the code of another colheita asks for a confirmation (see Confirmations) |
| ticket | `Option<LinkedTicket>` | the ticket of the linked cerealista a person chose, as it was then: `company_id`, `id`, `code`, `weighed_on`, `net_grams`, `final_grams` (see The cerealista's ticket) |
| notes | `Option<String>` | |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `field_harvest:create` | see HarvestRecord |
| get / list | owner or `field_harvest:read` | `list` ordered by `harvested_on DESC, created_at DESC, id DESC`; filters: `planting_id`, `field_id`, `harvest_id`, `property_id`, `destination_id`, `ticket_code` (the whole code, ignoring case and outer spaces, as the confirmation compares it), and a period by `harvested_on` |
| update | owner or `field_harvest:update` | every field but `planting_id`, with the same rules; a removed talhão doesn't block it (only `register` checks it) |
| remove | owner or `field_harvest:delete` | it no longer counts |
| purge | owner only | |

## Confirmations

Two refusals that the person can confirm (user, 2026-12-03 and 2026-12-29). Neither blocks: the same request with the flag saves. A flag that wasn't needed is ignored.

| When | Without the flag: 422, nothing saved | Flag |
|---|---|---|
| the peso líquido, new or changed, is from 60 t to 100 t | `weight_confirmation_required` on `net_grams`: "Confirme o peso líquido: é de 60.000 kg ou mais." | `weight_confirmed: true` |
| the ticket code, new or changed, is already in another colheita of the company, whatever its destination | `ticket_code_confirmation_required` on `ticket_code`: "O ticket 4521 já está em outra colheita: 10/03/2026, Talhão A, 30.000 kg de peso líquido. Confirme para salvar assim mesmo." | `ticket_code_confirmed: true` |
| the ticket of the cerealista, newly chosen, is already linked to another colheita | the same code and message | the same |

- The code is compared ignoring case and outer spaces. A removed colheita, an empty code, and the colheita being edited don't count. With several, the message shows the newest.
- Who has no `field_harvest:read` gets the ticket's message without the date, the talhão, and the weight.
- A load split between two talhões keeps the same code in both: the person confirms.
- It is a warning, not a unique rule: two registers of the same code at the same instant both save, and nothing already saved is checked.
- The assistant never sends a flag by its own choice: its preview shows the warning and sets the flag for the person to confirm (`backend/mcp/CLAUDE.md`).
- The confirmation isn't stored. A refused request doesn't use up its `Idempotency-Key`.

## Routes

- The API takes and answers weights in grams; the screens type and show kg and sacas.
- A record carries its plantio's `field_name`, `property_name`, and `harvest_name`, and `destination_name`.

## Retries of a register

`POST /harvest-records` takes an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `farming.write_idempotency` for 7 days. The same key and body again answers 200 with the colheita it saved, and saves nothing: no other colheita or action. A caller with `field_harvest:read` gets the colheita as it is now. Without it, one corrected since answers `idempotency_key_reused`. A colheita removed since answers `idempotency_record_removed`.

## Errors

`invalid` messages: a weight of 0 or below "Informe o peso."; a peso líquido above 100 t "O peso não pode passar de 100 toneladas."; a peso final above the peso líquido "O peso final não pode passar do peso líquido."; a date in the future "A data não pode ser no futuro.". A removed talhão answers `field_removed` (see `docs/fields-and-plantings.md`).

## Tables

| Table | Description |
|---|---|
| `farming.harvest_records` | colheitas; with `version`; `CHECK (final_grams > 0 AND final_grams <= net_grams)`; indexes on `planting_id` and `(company_id, harvested_on)` |

## The cerealista's ticket

User, 2026-12-29 (FAZ-20): the farm picks its own ticket in the linked cerealista instead of typing it. The link between the companies is the one of `backend/crates/party/docs/company-links.md`.

- **What can be chosen**: the `Inbound` tickets, not "pesagem avulsa", not removed, in the cerealista's stock (`posted`), whose producer is the partner of the company link. A link whose partner no longer has the farm's document gives no ticket, none of its tickets can be chosen (404), and a colheita linked before reads `state` `null`. Nothing else crosses the companies: no other producer, price, driver, or plate.
- **Who can choose**: a person with `field_harvest:create` or `:update` in the farm and `ticket:read` (or owner) in the cerealista. An integration key and the assistant are always refused (403).
- `GET /harvest-records/grain-merchant-tickets?weighed_from=&weighed_to=` answers, per linked cerealista, `access` (the first that applies: `partner_removed`, `forbidden`, `document_mismatch`, `ok`) and, for `ok`, the 100 newest tickets of the period, each with `used` when a colheita not removed already has it and, for who has `field_harvest:read`, `uses` (each one's date, talhão, safra, and weights); `more` says that the period has others.
- `ticket: { grain_merchant_id, id }` in the register and in the update links it; `null` unlinks; not sent changes nothing. A key reads `null` even when there is a ticket, so its `null` changes nothing either: only a person unlinks. The date, the code, and the weights of the colheita are the ones sent: one ticket may be split between talhões. The screen fills only what the other linked colheitas left of it, never below zero and never the final above the net. A total above the ticket is not refused: confirming the repeated ticket is enough (user, 2026-12-29). A ticket of another company or producer is 404.
- **Corrected later**: the answer compares the ticket now with the one kept and says `state` `same`, `changed`, or `gone` (undone, removed, or no longer the farm's). It never changes the colheita. Choosing the ticket again keeps the new figures. `state` is `null` for who doesn't read the cerealista's tickets.
- **What a reader gets**: the copy (cerealista, code, day, weights) and `state`, never the ticket's id there: it is only in the list a ticket is chosen from. The History and `colheitas.csv` don't bring it either; records written before 2026-12-31 keep it. In the colheita's answers an integration key gets `ticket` `null`; `ticket_code` it reads as any other field. In the History the copy is `[restricted]` to a key and to the assistant (Protected values in `backend/crates/audit/CLAUDE.md`).
