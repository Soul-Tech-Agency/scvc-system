# weighing: tickets

## Ticket

Aggregate: loaded and saved together with its product, participants, discounts, corrections, and stock state. What the scale sent changes only through a user's correction (see `docs/corrections.md`); the stock fields (`stock_status` to `alerted_at`) change as the ticket goes to the stock, and are kept in their own table (see `docs/stock.md`).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| scale_id | `Uuid` | the `Scale` that weighed it |
| external_id | `String` | required; the ticket's internal id in the scale; unique within the scale, including removed tickets (see `docs/scales-and-import.md`) |
| scale_code | `String` | required; the ticket code given to the producer |
| direction | `Direction` | required |
| tare_weight_kg | `i32` | required; greater than 0 |
| gross_weight_kg | `i32` | required; greater than or equal to `tare_weight_kg`. The limits count the peso bruto, inclusive (user, 2026-12-03 and 2026-12-14, P-085; built, backlog #117). **Manual correction** (`PATCH /tickets/{id}`): a changed gross weight is at most 100.000 kg (above it, `invalid`, whatever `weight_confirmed` says), and from 60.000 kg it needs the explicit confirmation of the person who saves it; a correction that leaves the gross weight alone is never refused for it, even on a ticket already above the limit. **Import** (`POST /tickets` from the scale app, nobody to confirm): never refused nor held out of the stock, at any weight; from 60.000 kg it is only marked (A very heavy gross weight, below). Before the release, a read-only check of the tickets already above 100 t in production goes to the user |
| first_weighing_at | `DateTime<Utc>` | required; when the first weighing happened |
| second_weighing_at | `DateTime<Utc>` | required; when the second weighing happened; not before `first_weighing_at` |
| tractor_plate | `Option<Plate>` | |
| trailer_plates | `Vec<Plate>` | in the order they came; can be empty |
| product | `Option<TicketProduct>` | |
| participants | `Vec<Participant>` | at most one per partner type |
| discounts | `Vec<Discount>` | at most one per discount alias; their total `weight_kg` cannot exceed `net_weight_kg` |
| third_party | `bool` | a pesagem avulsa, which never moves the stock (see `docs/stock.md`); sent by the automation, `false` when absent; a user can change it (see `docs/corrections.md`) |
| sent_fingerprint | `String` | SHA-256 (hex) of the ticket's data as the scale sent it the first time, after normalization: every field `register` receives, in a fixed order; set in `new`, never changed; `last_sent_fingerprint`, the same for the version the scale sent last, changes with the scale's updating resend; compared with a resend's (see `docs/scales-and-import.md`). A discount's weight is normalized without trailing zeros, and a whole one without a decimal point (`857`, `857.5`), so a ticket sent before discounts had decimals keeps its fingerprint |
| corrections | `Vec<TicketCorrection>` | every correction, oldest first (see `docs/corrections.md`); a ticket with at least one is "Corrigido" |
| stock_status | `StockStatus` | see `docs/stock.md` |
| stock_movement_id | `Option<Uuid>` | the `inventory` movement, once `Posted` |
| stock_rejection | `Option<String>` | the code of `inventory`'s last refusal (see `docs/stock.md`) |
| harvest_id | `Option<Uuid>` | the harvest a user chose for the ticket's stock (see `docs/stock.md`); `None` = `inventory` picks it |
| alerted_at | `Option<DateTime<Utc>>` | when the last alert about this ticket went out (see `docs/stock.md`) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`, with `removal_reason` and `removed_by_user_id` (both `None` on a ticket removed before the reason was asked; the user also `None` when an integration key removed it) |

Computed, never received from outside:
- `net_weight_kg()` = `gross_weight_kg - tare_weight_kg`
- `final_weight_kg()` = `net_weight_kg` minus the sum of the discounts' `weight_kg`, exact to the gram (34.300 kg minus 857,5 kg is 33.442,5 kg)

The scale calculates the discounts. `weighing` stores them as received and never recalculates them.

### TicketProduct

The ticket's product. Exists only inside a `Ticket`.

| Field | Type | Rules |
|---|---|---|
| name | `Option<String>` | exactly as it came on this ticket (`None` when the scale sent the code without a name), or the alias's name when a correction chose the alias |
| alias_id | `Uuid` | the product alias for the scale's product code (see `docs/linking.md`) |

### Participant

A person or company that took part in the ticket. Exists only inside a `Ticket`.

| Field | Type | Rules |
|---|---|---|
| partner_type | `PartnerType` (shared_kernel) | the participant's role in this ticket |
| name | `Option<String>` | exactly as it came on this ticket (`None` when the scale sent the code without a name), or the alias's name when a correction chose the alias |
| alias_id | `Uuid` | the participant alias for the scale's participant code (see `docs/linking.md`) |

### Discount

A discount the scale applied to the ticket. Exists only inside a `Ticket`.

| Field | Type | Rules |
|---|---|---|
| name | `Option<String>` | exactly as it came on this ticket (`None` when the scale sent the code without a name) |
| alias_id | `Uuid` | the discount alias for the scale's discount code (see `docs/linking.md`) |
| measured_value | `Option<Decimal>` | the analysis result as the scale reports it (e.g., `18.0` for 18% moisture); greater than or equal to 0; `rust_decimal`, `NUMERIC(9,3)` in the database |
| discount_percentage | `Option<Decimal>` | the discount rate applied; between 0 and 100; `NUMERIC(6,3)` in the database |
| weight_kg | `Decimal`, kept in grams (`weight_grams`, `i64`) | required; greater than or equal to 0; the kilograms discounted, with up to 3 decimal places (grams), kept exactly and never rounded: the scale weighs in whole kilograms, but a discount is a percentage of the net weight (2,5% of 34.300 kg = 857,5 kg); more places are `invalid` |

**A single discount (user, 2026-12-29).** An inbound ticket with exactly one kind of discount above 0 kg is warned about until a person with `ticket:update` approves it with a description. It does not hold the ticket: the stock is not touched. `warns_single_discount` is `true` on every ticket registered from the release on and `false` on the older ones, which are never warned about; `single_discount_approval` keeps who, when and why (`weighing.tickets.single_discount_*`). A change to the weight or kind of a discount, by a person or by the scale, clears the approval, and the warning comes back if there is still only one kind. The filter `single_discount_waiting` feeds the list and the bell.

**No discount at all (user, 2026-12-30).** An inbound ticket of corn or soybean with no discount above 0 kg gets the same warning, approval, filter and `single_discount` data, and is never held either. It needs the product linked, since only `inventory` knows the crop. A ticket that never goes to the stock (`skipped`) is not warned about. `warns_no_discount` works as `warns_single_discount`: only tickets registered from the release on. Other products (fertilizer, other grains) are not warned about without a discount; the warning of a single discount covers every product, as before.

**A very heavy gross weight (#117, user 2026-12-03).** A scale ticket is never refused or held for its weight. From 60.000 kg gross (inclusive) it is accepted, goes to the stock as any other, and waits for a person with `ticket:update` to say the weight is right; above 100.000 kg only the words on the screen change. `warns_heavy_weight` is `true` on every ticket registered from the release on and `false` on the older ones, until their gross weight changes; the last check keeps who, when and which weight (`weighing.tickets.weight_checked_*`) and counts only for that weight, so a new heavy weight waits again. The person sends the weight they saw: another one is refused (`weight_changed`). A manual ticket never waits: its weight was confirmed when typed (`docs/manual-tickets.md`). The filter `weight_check_waiting` feeds the list.

### Value objects

- `Direction`: `Inbound` (entrada) or `Outbound` (saída). Stored as `inbound` / `outbound`.
- `Plate`: a vehicle plate. Normalized to uppercase letters and digits only: every other character (spaces, hyphens, dots...) is dropped, and a plate left empty is absent. There is no country format check, because trucks from other Mercosur countries use other formats.
- `StockStatus`: `Skipped`, `AwaitingLinks`, `Requested`, `Posted`, `Rejected`, `ReversalRequested`, or `Reverted` (see `docs/stock.md`). Stored as `skipped` / `awaiting_links` / `requested` / `posted` / `rejected` / `reversal_requested` / `reverted`.
- `PartnerType` and `TicketStockKind`: from `shared_kernel`. `PartnerType` is stored as `customer`, `producer`, `carrier`, `grain_merchant`, `driver`, `broker`, `employee`, or `supplier` (the last three only widen the `CHECK`: scales have no broker, employee, or supplier role).
- The import (`POST /tickets`) rejects a participant with the `broker`, `employee`, or `supplier` role with the same 422 `invalid` on `partner_type` ("Tipo de parceiro inválido.") as an unknown role; the filters by `partner_type` accept them and find nothing.

## Manual ticket

**Decided by the user 2026-12-15 (#132 Q-1 to Q-14 (manual)); slice S1a built (create, duplicate check, list, export, audit; see `docs/manual-tickets.md`), the correction (S1b) and the discounts (S2) built too.** Spec: `docs/product/features/manual-ticket.md` at the repository root. A ticket a person types in the system with no scale ("Ticket manual"; mark "Manual"; origin "Lançado manualmente"), with the scale ticket's structure, that goes to the stock like one. It is not a pesagem avulsa (`third_party`). How it is stored is ADR 0049 (a hidden manual scale with linked aliases, see `docs/manual-tickets.md`): every read that goes through aliases includes manual tickets.

| Topic | Rule |
|---|---|
| Who creates it | the owner, or a member with the new permission "Criar ticket manual" (code name for the Architect), which the owner gives to whom he wants; users only (and the assistant acting for one, below). An integration key (the scale app's) gets 403 even with `ticket:create`; `ticket:create` never creates a manual ticket (Q-3 (b)) |
| Required fields | the direction, the product, the producer or the own stock, the gross weight and the tare, the second weighing and the tractor plate; nothing else (user, 2026-12-29, BAL-43) |
| Weights and times | gross and tare required, with the `Ticket`'s invariants; the second weighing's date and time required (it decides the stock's `occurred_at` and the harvest); the first's optional, and when empty it is the second's; none after now (422 `invalid` "A data da pesagem não pode ser depois de agora."); past dates accepted, as in the retroactive import (Q-1 (c)) |
| Weight limits | gross above 100.000 kg is `invalid`; from 60.000 kg gross, inclusive, the person who saves it confirms explicitly (Q-9, changed by the user: 60 t, cap 100 t, as P-085 of 2026-12-14). The same limits on a correction of a manual ticket |
| Number | the next number of the company's own sequence, shown "M-{n}" (M-1, M-2...), never reused, never equal to a scale code because of the prefix; plus an optional "Nº do documento de origem" (the paper ticket's or the other scale's number), stored and found by the search (Q-2 (c)) |
| Reason | optional since 2026-12-29 (BAL-43; without one the ticket reads "Outro: Não informado"), one of "Balança fora do ar", "Pesado em outra balança", "Ticket antigo em papel", "Outro" (with a text); the text is a personal field in the audit. The attachment (photo or PDF of the paper ticket, optional) comes in a later slice (S3, with the file storage #33) (Q-4 (b)) |
| Product and participants | chosen from the company's registries, not scale codes: a product of the company measured in kilograms, a producer that is a partner of the company or "Estoque da companhia", the other roles partners of the company (never `broker`, `employee`, `supplier`). The links are complete at once: never `AwaitingLinks`, never an awaiting-link alert |
| Discounts | inbound only; the scale's five kinds, fixed: Umidade, Impureza, Ardido, Quebrado and Avariado. The person types the percentage and the system works out the kilograms with the scale tickets' calculation. Umidade counts for `drying` and the drying and cleaning fee as a scale code marked moisture (user, 2026-12-30; replaces Q-6 (a), kinds registered by users with the kilograms typed). See Discounts in `docs/manual-tickets.md` |
| Stock | it waits for someone responsible to approve it (Approval in `docs/manual-tickets.md`), or is `Skipped` for a final weight of 0; once approved, the same check and posting as a scale ticket (see `docs/stock.md`), with the same answers and the same balances below zero: the producer's, and the company's own grain |
| Closed harvest | a manual ticket whose date falls in a harvest of its product with a closing in force is refused: 422 "A safra {safra} está fechada. Reabra a safra para lançar um ticket nela." (code for the Architect). When the month close (#129) exists, a manual ticket follows the same lock as the other typed dates (Q-8 (b)). The same refusal applies to a person's correction that changes its date, product, or direction, and to a person's repost (Q-20 (manual) (a), user 2026-12-16); the system's automatic reposts (the closing's sobra, the rollout's and the stock job's re-sends) are never blocked (Q-C 2026-11-04). See `docs/manual-tickets.md` |
| Pesagem avulsa | never: the create form doesn't offer it, and a correction of a manual ticket cannot mark it (Q-10 (a)) |
| Lists, filters, export | in the same list as the scale's tickets, with the mark "Manual" in place of the scale's name; a filter by origin ("Balança" / "Manual"); a filter by a scale never returns a manual ticket; the search finds the number and the "Nº do documento de origem"; every other filter works on it; the company's data export carries each ticket's origin (Q-5 (a)) |
| Possible duplicate | *(Since 2026-12-29 the mark of S4 is replaced: the later of the two waits for a person, `docs/manual-tickets.md`.)* **S1:** on saving, when another ticket not removed (scale or manual) has the same tractor plate and the same direction on the same day (of the second weighing, Brasília time), the screen warns "Já existe o ticket {código} com a placa {placa} neste dia. Confira se não é o mesmo caminhão." and the user may still save. **S4:** a scale ticket that arrives matching a manual ticket the same way gives both the mark "Possível duplicado", with a filter; nothing is reversed automatically. No "Substituir pelo ticket da balança" button for now (Q-7, changed by the user) |
| Scale flows | outside every one: the import never finds, updates, or conflicts with it; no presence report, deletion or change episode, or place in the scale app's reconciliation; not in a scale's daily cap or daily ticket average; never the redo ticket of a ticket deleted at the scale, for now (Q-13 (a); see `docs/scale-removals.md`) |
| Refusal alert (#101) | to the user who created it, if still a member, else to the owners (Q-12 (a)) |
| The assistant | creates a manual ticket only through the preview and the confirmation token, recorded "via assistente", and only for a user who is the owner or has "Criar ticket manual" (Q-11 (a), changed by the user) |
| Existing data | every existing ticket reads as origin "Balança", its data, stock, and audit unchanged; the change is additive (`backend/docs/production-data.md`) |

Terms (pt-BR → code, the code names for the Architect): "Ticket manual" (origin manual; a scale ticket's origin is "Balança"), "Lançado manualmente por {nome} em {data e hora}" (who created it and when), "Nº do documento de origem", "Motivo do ticket manual", "Criar ticket manual" (the permission), "Possível duplicado" (S4).

The "Outro" text is at least 10 characters, one line (Q-14 (manual), answered 2026-12-15), with a technical ceiling of 10.000 (BAL-32).

## Usecases

### Ticket

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `ticket:create` (in practice, the scale automation's key); a person also needs `manual_ticket:manage`, because a ticket sent here never waits for approval | without `ticket:read` the answer has no names nor what people wrote; closed to the assistant: what it typed would enter as weighed by the scale, without "Manual" and without approval; see `docs/scales-and-import.md` and `docs/stock.md`; resolves the product, each participant, and each discount to the scale's aliases (see `docs/linking.md`) in the same transaction |
| register_manual | owner or `manual_ticket:create`, users only | `RegisterManualTicketUseCase`, `POST /manual-tickets`; see `docs/manual-tickets.md` |
| check duplicates | owner or `manual_ticket:create`, users only | `CheckManualDuplicatesUseCase`, `POST /manual-tickets/duplicate-check`; see `docs/manual-tickets.md` |
| get / list | owner or `ticket:read` | `list` is ordered by `second_weighing_at DESC, id DESC`; filters: `scale_id`, a period by `second_weighing_at`, `scale_code`, `direction`, `third_party`, `corrected`, `stock_status`, `product_alias_id`, `participant_alias_id`, `product_id` (tickets whose product alias is linked to that `inventory` product), `partner_id` (tickets where any participant's alias is linked to that partner, optionally only for one `partner_type`), `origin` (`scale` or `manual`), and `negative_balance` (`true`: the tickets whose posting left the producer's balance below zero, see `docs/stock.md`; `false`: the others) |
| repost | owner or `ticket:update` | `RepostTicketUseCase`; only for a `Rejected` or `Reverted` ticket (`DomainError::Rule` with code `ticket_not_repostable`); takes an optional `harvest_id`, which must be a harvest of the company (`HarvestCatalog`, `NotFound` otherwise); see `docs/stock.md` |
| revert | owner or `ticket:update` | `RevertTicketUseCase`; only for a `Posted` ticket (`DomainError::Rule` with code `ticket_not_posted`); see `docs/stock.md` |
| update | owner or `ticket:update`, users only | `UpdateTicketUseCase`; see `docs/corrections.md`. Without `ticket:read`, the answer of this and of every other write has no names nor what people wrote |
| approve_single_discount | owner or `ticket:update`, users only | `ApproveSingleDiscountUseCase`, `POST /tickets/{id}/single-discount/approve`; needs a `reason` (at least 3 characters, technical ceiling of 10.000); 422 `single_discount_not_waiting` when there is nothing to approve; also approves a ticket with no discount; closed to the assistant |
| check_weight | owner or `ticket:update`, users only | `CheckWeightUseCase`, `POST /tickets/{id}/weight-check` with `{ gross_weight_kg }`, the weight the person saw; no reason; the stock is not touched; 422 `weight_changed` or `weight_check_not_waiting` |
| choose_without_harvest | owner or `ticket:update`, users only | `ChooseWithoutHarvestUseCase`, `POST /tickets/without-harvest`; leaves up to 100 tickets "Sem safra", or undoes it, with one answer per ticket; switched off; see `docs/stock.md` |
| remove | owner or `ticket:delete` | needs a `reason` (at least 3 characters, technical ceiling of 10.000), kept with who and when; blocked while `Requested`, `Posted`, or `ReversalRequested` (`DomainError::Rule` with code `ticket_in_stock`) |
| purge | nobody | always 422 `ticket_never_purged` |
| request_stock | `System` only | `RequestTicketStockUseCase`, run every minute by `app` (see `docs/stock.md`) |
| alert_awaiting | `System` only | `AlertAwaitingTicketsUseCase`, run every hour by `app` (see `docs/stock.md`) |
| apply_stock_result | `System` only | `ApplyStockResultUseCase`, called by the `TicketStockPosted`, `TicketStockRejected`, `TicketStockReversed`, and `TicketStockReversalRejected` subscribers (see `docs/stock.md`) |
| repost_surplus_tickets | `System` only | `RepostSurplusTicketsUseCase`, called by the `HarvestSurplusRecorded` subscriber: reposts a harvest closing's sobra tickets (see `docs/stock.md`) |

**A ticket is never deleted for good (user, 2026-12-29).** Removing hides it, asks for a reason and keeps it findable: `list` leaves removed tickets out, and `removed=true` lists only them, each with `removal` (reason, who; the time is `deleted_at`). `get` and every other usecase still answer 404. Only the company purge deletes tickets.

## Routes

- Responses embed the names the screens show as flat fields. A ticket carries `scale_name`, `scale_responsible_user_id`, and `scale_responsible_name`; its product, the alias's code (`external_id`) and the linked `product_id`, `product_name`, `product_category`, `product_subcategory`, and `product_unit` (so a member with only `ticket:read` sees them); each participant, the alias's `external_id`, `partner_id`, `partner_name`, and `own_stock`; each discount, the alias's `external_id`; `harvest_name`; `corrected`; and each correction's `user_name`. A scale carries `responsible_name` and `last_ticket_at` (when its latest ticket arrived, removed or not). Aliases carry `scale_name`, and `partner_name` or `product_name`; a product alias also carries `product_category`, `product_subcategory`, and `product_unit`. Names come through the ports, only for the active company: a partner, product, or harvest no longer found, or a user who is no longer a member, gives `null` (and so do the product's category, subcategory, and unit).
- The gross, tare, and net weights are whole kilograms (integers). A discount's `weight_kg`, `discount_weight_kg` (their sum), `final_weight_kg`, and `stock_weight_kg` may have up to 3 decimal places and are answered as decimal strings without trailing zeros (`"857.5"`, `"33442.5"`, `"857"`), like `measured_value`; `net_weight_kg`, `discount_weight_kg`, and `final_weight_kg` are computed. `stock_weight_kg` is the weight the ticket sent to the stock (its final weight), `null` when it never sent one or sent it before the stock took the final weight (then it was the net weight; see `docs/stock.md`). `measured_value` and `discount_percentage` are answered as decimal strings without trailing zeros (`"18"`, `"3.125"`).
- `residue` (`weight_kg`, `product_id`, `product_name`, `movement_id`) is the entry the load's impurity made in the company's own stock, while the ticket is there; `residue_skipped` (`no_residue_product`, `residue_product_unavailable`) says why it made none. Each is absent when it has nothing to say, never `null` (Residue in `docs/stock.md`).
- `GET /tickets` takes the filters of the Usecases table, plus `from` and `to` (ISO 8601 with an offset, on `second_weighing_at`, both included) and `search`: part of the ticket code, of the scale's ticket id, of a plate (letters and digits), or of a participant's or the product's name, as it came on the ticket or as its code is named now (without accents or capitals). `scale_code` matches the whole code; `partner_type` needs `partner_id`. `GET /tickets/{id}` and the list return the same ticket, with its corrections oldest first.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `ticket_in_stock` | 422 | Desfaça o lançamento do ticket no estoque antes de removê-lo. | ticket `remove` while `Requested`, `Posted`, or `ReversalRequested` |
| `ticket_never_purged` | 422 | Um ticket não é apagado de vez. Use Remover: ele sai das listas e continua guardado com o motivo. | ticket `purge`, whoever asks |

## Tables

| Table | Description |
|---|---|
| `weighing.tickets` | what the scale sent, changed only by a correction (a user's, or the scale's resend), with `third_party`, `sent_fingerprint`, `last_sent_fingerprint` (nullable: `NULL` until the scale's first updating resend), and the aggregate's `version` (see Concurrency in `backend/docs/database.md`); unique `(scale_id, external_id)` including removed tickets; index on `(company_id, scale_code)`; partial index `tickets_single_discount_waiting_idx` on the entries whose discounts may wait for a check; `trailer_plates` is a `TEXT[]` in the original order; `discount_weight_grams` (`BIGINT`) holds the sum of the discounts in grams; `net_weight_kg` and `final_weight_grams` (`net_weight_kg × 1000 − discount_weight_grams`) are generated columns, for totals in SQL; `tractor_plate`, `deleted_at`, and `last_sent_fingerprint` are the only nullable columns |
| `weighing.ticket_products` | the product of each ticket that has one, 1:1 (primary key `ticket_id`): `name` and `alias_id`; index on `alias_id` |
| `weighing.ticket_participants` | participants of each ticket; primary key `(ticket_id, partner_type)` |
| `weighing.ticket_discounts` | discounts of each ticket, with their `position` in the order they came and `weight_grams` (`BIGINT`); primary key `(ticket_id, alias_id)` |

### Discount weights in grams

Discount weights were whole kilograms (`INTEGER` columns). They became grams, additively, in one migration:
- `weighing.ticket_discounts` gains `weight_grams BIGINT NOT NULL`, filled with `weight_kg × 1000`; `weighing.tickets` gains `discount_weight_grams BIGINT NOT NULL`, filled with `discount_weight_kg × 1000`, and the generated `final_weight_grams`. A `DO` block checks that the row counts and the sums match, and fails the migration otherwise (see `backend/docs/production-data.md`).
- The old `weight_kg` and `discount_weight_kg` lost their `NOT NULL` (a widening) and were no longer written or read; they were dropped later (see below), and so was the old generated `final_weight_kg` column.
- Every existing value stays the same weight: a whole kilogram is the same number of grams.
- `weighing.tickets.final_weight_kg` was dropped (user approved, 2026-10-26): it was generated from `discount_weight_kg`, which is no longer written, so it was unreliable and nothing read it. The final weight is `final_weight_grams`. The down file recreates the generated column.
- `weighing.ticket_discounts.weight_kg` and `weighing.tickets.discount_weight_kg` were dropped (user approved, 2026-10-27), in one migration that first checks row by row that every value still there (not `NULL`) times 1000 equals its grams (`weight_grams`, `discount_weight_grams`), and stops without dropping anything otherwise. A `NULL` holds nothing: rows written after the grams migration never filled it. The down file recreates both columns (nullable `INTEGER`) from the grams, for the values that are whole kilograms; a value with a fraction of a kilogram stays `NULL`.
