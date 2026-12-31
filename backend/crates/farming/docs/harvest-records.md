# Colheitas (harvest records)

The grain harvested from a plantio, typed in the farm from the cerealista's tickets, which the owners already file per talhão: one record per load, or one total (a total is just one record). The farm's grain is weighed at the cerealista, another company the farm can't read, so the colheita is recorded here.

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
| net_grams | `i64` | the peso líquido, greater than 0 and at most 100.000 kg (100 t, 100.000.000 g); above it, `invalid` on the weight. **To change (user, 2026-11-27, Phase 0 review, row P-085 answered NO; 2026-12-03; not built, backlog #117):** the 100 t ceiling stays, and a peso líquido from 60 t up to 100 t, both inclusive (60.000.000 g ≤ `net_grams` ≤ 100.000.000 g; "a partir de 60 t" includes the exact value, user 2026-12-03), needs an explicit confirmation of the person saving it (a per-load sanity check), on `register` and on an `update` that changes the weight. The rejected provisional rule (Maestro, 2026-10-27: no weight cap per load until the user decides one) no longer stands. How the confirmation travels (a request flag, as the negative balance's), its text, and what the assistant shows are for the spec of #117 |
| final_grams | `i64` | the peso final, after the discounts; greater than 0 and at most `net_grams` |
| destination_id | `Option<Uuid>` | where the grain went (the cerealista): a partner of the company (`PartnerDirectory`) |
| ticket_code | `Option<String>` | the ticket's code at the destination, as typed |
| notes | `Option<String>` | |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `field_harvest:create` | see HarvestRecord |
| get / list | owner or `field_harvest:read` | `list` ordered by `harvested_on DESC, created_at DESC, id DESC`; filters: `planting_id`, `field_id`, `harvest_id`, `property_id`, `destination_id`, `ticket_code` (exact match), and a period by `harvested_on` |
| update | owner or `field_harvest:update` | every field but `planting_id`, with the same rules; a removed talhão doesn't block it (only `register` checks it) |
| remove | owner or `field_harvest:delete` | it no longer counts |
| purge | owner only | |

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
