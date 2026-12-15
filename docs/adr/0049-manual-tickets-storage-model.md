# ADR 0049: Manual tickets (#132): storage model

**Status:** Proposed (2026-12-15), Software Architect with the Database Architect's view of the migration. Nothing built. Track **Full** (stock, money downstream, a migration on `weighing`'s core tables, a new permission).

- **Spec:** `docs/product/features/manual-ticket.md` (AC-1..AC-26, Slices, Checks against the modules, Contradiction 1). **User decisions:** Q-1..Q-13 (manual), 2026-12-15, as given in the Architect's task (summarised in Context). **Screens:** `frontend/docs/design/screens/weighing/ticket-manual-form.md` and `ticket-manual.md` (branch `agent/ux-manual`); D7.3 and D11 settle the two contract points the Maestro raised from them (the 60 t confirmation and who finds the duplicate).
- **Docs read:** `backend/CLAUDE.md`, `backend/docs/production-data.md`, `backend/docs/database.md`, `backend/docs/authorization.md`; `backend/crates/weighing/CLAUDE.md`, `docs/tickets.md`, `docs/linking.md`, `docs/stock.md`, `docs/integration.md`, `docs/corrections.md`, `docs/scale-removals.md`, `docs/scales-and-import.md`; `crates/weighing/migrations/*`; `infra/database/queries.rs`, `ticket_repository.rs`, `scale_repository.rs`, `export/mod.rs`; `usecases/ticket/register.rs`, `update.rs`, `report_presence.rs`; B2/B3 on `agent/int-scale` (migrations `20261213120000`, `20261214120000`, `20261215120000`; `redo.rs`, the cap and average queries, `redo_candidates`), read with `git show`; `crates/inventory/docs/products-and-harvests.md`, `tickets-and-purchases.md`, `integration.md`; `finance::find_harvests_with_closing_in_force`; ADR 0045 (period close, branch `agent/arch-close`) for the month lock.

## Context

### The user's decisions (2026-12-15)

| Q | Decision |
|---|---|
| Q-1 | Gross and tare required; the 2nd weighing date and time required; the 1st optional, defaulting to the 2nd; no date in the future |
| Q-2 | Automatic per-company number `M-{n}`, never reused, never equal to a scale code; plus an optional, searchable "Nº do documento de origem" |
| Q-3 | New permission "Criar ticket manual", people only, never the scale key |
| Q-4 | Required reason from a list ("Balança fora do ar", "Pesado em outra balança", "Ticket antigo em papel", "Outro" with a text); the attachment in a later slice. The minimum length of the "Outro" text is still open (Q-14 (manual)) |
| Q-5 | Same list as scale tickets, a "Manual" mark, an origin filter, origin in the export |
| Q-6 | Company discount kinds for manual tickets, created by the user, each optionally marked moisture; kilograms typed, never computed |
| Q-7 | Slice 1 warns on save about the same tractor plate, direction and day; slice 4 adds the "Possível duplicado" mark |
| Q-8 | Refused when it falls in a closed harvest |
| Q-9 | 100 t gross cap; confirmation from 60 t inclusive; without the confirmation nothing is written |
| Q-10 | No pesagem avulsa |
| Q-11 | The assistant may create one only when the member has "Criar ticket manual" |
| Q-12 | The refusal alert (#101) goes to the creator if still a member, else to the owners |
| Q-13 | Never a redo pairing |

### Facts from the code

1. `weighing.tickets` has `scale_id UUID NOT NULL REFERENCES weighing.scales`, `external_id TEXT NOT NULL` (unique with `scale_id`, removed tickets included), `scale_code TEXT NOT NULL`, `sent_fingerprint TEXT NOT NULL`.
2. The ticket's product, participants and discounts are child rows whose `alias_id` is `NOT NULL` and references the scale's aliases (`ticket_products.alias_id`, `ticket_participants.alias_id`, `ticket_discounts.alias_id`; the last one is in the primary key `(ticket_id, alias_id)`). Every alias has `scale_id NOT NULL REFERENCES weighing.scales ON DELETE CASCADE`.
3. **Every reader resolves the product, the owner, the buyer, the carrier and moisture through the aliases**: `find_tickets` (carrier), `find_service_tickets` and `search_service_tickets` (owner, product, moisture values), `find_inbound_totals` (product, moisture), `find_refused_own_stock_exits` (product, own stock, customer), the ticket list filters `product_id` and `partner_id`, the search, the stock's completeness check and `TicketStockRequested`'s `product_id`, `owner_id`, `counterparty_id`, the audit's `subject_ids`, the export (`codigos_da_balanca.csv`), and the 2026-11-04 rollout `UPDATE`.
4. **Every scale flow is keyed by a scale the caller names**: the import (`register` looks up `scales.find_by_id(company, scale_id)`), the presence report (`PUT /scales/{scale_id}/tickets/{external_id}/presence`, same lookup), B2's daily cap and 30-day average (`WHERE t.scale_id = $1`), B3's redo candidates (`n.scale_id = o.scale_id`) and person's pairing (`target.scale_id() == old.scale_id()`, else `NotFound`), the alert jobs (grouped per scale, to its responsible), the future B4 external-ids route (per scale).
5. `weighing.scales.responsible_user_id` is `NOT NULL`; scale names are trimmed and required, unique per company among scales not removed (`scales_company_name_key`, partial on `deleted_at IS NULL`).
6. Precedent for additive constraints: B3's migration `20261214120000` added `CHECK ... NOT VALID` on new columns of `ticket_corrections` and `ticket_stock` ("their new columns are null or false on every existing row, so no row can break them, and the tables are not scanned"), and the product alias `no_stock` column came with its `CHECK`.

## Options weighed

| | A. A company "manual scale" whose aliases are created already linked | B. Direct registry links on the ticket, scale fields made optional | C. A separate `manual_tickets` aggregate (own tables, own stock state) |
|---|---|---|---|
| Production migration | additive only: one column on `scales`, two new tables; no existing column changes | `DROP NOT NULL` on `scale_id`, `external_id`, `scale_code`, `sent_fingerprint`, on the three `alias_id` columns, and a new primary key for `ticket_discounts` (its PK contains `alias_id`): **needs the user's approval** and a PK rebuild on a large table | additive |
| Readers (fact 3) | **unchanged**: a manual ticket's aliases are linked, so every join resolves | every reader gets a second path (`COALESCE(alias.partner_id, ticket.partner_id)` or a `UNION`), now and in every future query | every reader gets a `UNION` with the second aggregate; stock, corrections, revert, repost, remove, purge, the jobs and the subscribers are duplicated |
| What a forgotten spot does | **shows** something extra (the manual scale in a list): visible, caught by tests, no money effect | **silently drops** manual tickets from a drying total, a service contract statement, a sobra técnica or an NF-e: money wrong, unseen | same as B, worse |
| Scale flows (fact 4) | out by construction: they look a scale up by id, and the lookup never returns the manual scale (D3) | out (no scale) | out |
| Cost of the hiding | one choke point (`ScaleRepository` lookups filter `kind = 'scale'`) plus the alias routes, alert job and export (D3 table) | none | none |
| "The same structure" (spec) | literal: same aggregate, same usecases, same state machine | same aggregate, two shapes of child rows | two aggregates |

**Decision: A.** The asymmetry decides it: in A a missed filter shows a stray "manual scale" somewhere; in B or C a missed path loses manual tickets from finance, fiscal or drying without anyone noticing. A also needs no narrowing migration, and it keeps one aggregate, one state machine and one set of usecases, which is what the user asked ("the same structure", "behave like a scale ticket afterwards").

Rejected also: **D. Aliases with a nullable `scale_id`** (manual aliases belonging to no scale). Same reader benefit as A, but it narrows `participant_aliases`, `product_aliases` and `discount_aliases` (`DROP NOT NULL` plus every unique key `(scale_id, ...)` stops guarding the NULL rows) and needs the user's approval; A gets the same with an additive row.

## Decision

### D1. The model

1. **The manual scale.** `weighing.scales` gets `kind` (`scale` | `manual`, default `scale`). A company has at most one `manual` scale, created lazily, inside the transaction of its first manual ticket or first manual discount kind (D6), with `INSERT ... ON CONFLICT (company_id) WHERE kind = 'manual' DO NOTHING` then `SELECT`. Its fields: `name` = `''` (the empty string: user scale names are required and trimmed, so no user scale can ever have it, and the existing `scales_company_name_key` never collides), `responsible_user_id` = the user whose action created it (the column is `NOT NULL`; the value is **never read** for a manual scale: no alert addresses it, see D3), `deleted_at` always `NULL` (no route reaches it to remove or purge it). The manual scale is an implementation device: it never appears in an API answer, a screen, the export's `balancas.csv`, a log line meant for people, or an audit record's text.
2. **The manual ticket** is a `weighing.tickets` row on the manual scale:
   - `external_id` = `scale_code` = `M-{n}` (D4). The existing unique `(scale_id, external_id)` is a second guard on the number.
   - `sent_fingerprint` = the existing fingerprint function over the ticket as created (so the column keeps its meaning, "the data as first registered"); `last_sent_fingerprint` stays `NULL`; neither is ever compared, since no resend reaches a manual ticket.
   - `third_party` = `false`, always (Q-10).
   - `first_weighing_at` = the typed one, or `second_weighing_at` when absent (Q-1).
   - The stock row, corrections, version, `deleted_at`: as any ticket.
3. **Its aliases are created already linked**, in the manual scale, by the manual create and the manual correction only (get or create, `INSERT ... ON CONFLICT` on the existing unique keys, then read):

| Choice on the form | Alias in the manual scale |
|---|---|
| Product P | `product_aliases`: `external_id` = `P` (UUID text), `product_id` = `P`, `no_stock` = `false`, `name` = the product's name now (from `ProductCatalog`), refreshed by each manual ticket that uses it |
| Partner X as role R | `participant_aliases`: `partner_type` = R, `external_id` = `X` (UUID text), `partner_id` = `X`, `own_stock` = `false`, `name` = the partner's name now (from `PartnerDirectory::names`), refreshed by each manual ticket that uses it |
| "Estoque próprio" as producer | `participant_aliases`: `partner_type` = `producer`, `external_id` = `own_stock`, `partner_id` `NULL`, `own_stock` = `true`, `name` `NULL` |
| Discount kind K (S2) | the kind **is** a `discount_aliases` row of the manual scale (D6) |

   The ticket's child rows (`ticket_products.name`, `ticket_participants.name`) are written `NULL` for a manual ticket: the screens show `product_name` and `partner_name`, which the responses already carry through the ports, and no copy of a partner's name lands on the ticket (LGPD minimisation). The alias's `name` exists only so the list's search finds a manual ticket by the producer's or product's name, as it finds a scale ticket by its alias's name (D9); D12 erases it when the partner is purged. A discount row of a manual ticket keeps `name` = the kind's name at the time (a label, not personal data), as a scale discount keeps the name it came with.
4. **The manual data** lives in a 1:1 table `weighing.manual_tickets` (`backend/docs/database.md`: data of one kind of row goes in its own table): `number`, `reason`, `reason_text`, `source_document` and its search key, `created_by_user_id`, `via_assistant`. A ticket is manual exactly when its scale is the manual scale; the repository writes the `manual_tickets` row in the same transaction as the ticket, and a test guards the equivalence (D15).
5. **In the entity:** `Scale` gets `kind: ScaleKind { Scale, Manual }`. `Ticket` gets `origin: TicketOrigin`, `Scale` or `Manual(ManualTicketData { number, reason: ManualReason, source_document: Option<SourceDocument>, created_by_user_id, via_assistant })`, loaded by the repository with a `LEFT JOIN weighing.manual_tickets`. `ManualReason` is `ScaleDown`, `OtherScale`, `PaperTicket`, or `Other(text)`.

### D2. Every alias-based read includes manual tickets, with no change

Because the manual aliases are linked, each reader of fact 3 returns manual tickets exactly as it returns a linked scale ticket. **None of these queries changes**; D15 lists the tests that prove each one.

| Reader | What a manual ticket gives |
|---|---|
| `find_tickets` (finance, fiscal) | `scale_code` = `M-{n}`, the carrier partner, the plates, the weights: the NF-e and freights work unchanged |
| `find_service_tickets`, `search_service_tickets` (finance, #84) | `owner_id` (or `None` for own stock), `product_id`, `stock_status`, `stock_movement_id`, and `moisture_values` from the kinds marked moisture (S2) |
| `find_inbound_totals` (drying) | counted in `final_kg`, and in `final_kg_with_moisture` when a kind marked moisture has kilograms above 0 (S2) |
| `find_refused_own_stock_exits` (finance, sobra técnica) | an own-stock outbound manual ticket refused with `insufficient_stock` is part of the closing's sobra, and `RepostSurplusTicketsUseCase` reposts it |
| Stock completeness, `TicketStockRequested` | always complete at creation: `Requested` (or `Skipped` for a final weight of 0), never `AwaitingLinks` (AC-2) |
| `GET /tickets` filters `product_id`, `partner_id` (+ `partner_type`), `stock_status`, `corrected`, `negative_balance`, `direction`, period | work unchanged |
| Audit `subject_ids` | the partners linked to the ticket's aliases: known at creation (AC-20) |
| `request_stock` job, `repost_due`, `apply_stock_result`, the `inventory` answer subscribers | unchanged; a manual ticket is an ordinary ticket to them |

`inventory`, `finance`, `fiscal`, `drying` and `data_export` change nothing (`data_export` reads `weighing::export_company`, D10).

### D3. Keeping manual tickets out of every scale flow

The single choke point: **every existing `ScaleRepository` lookup (`find_by_id`, `find_any`, `find_many`, `list` and its count, `name_taken`, `last_tickets`, `has_tickets`) adds `AND kind = 'scale'`**. The manual scale is reached only through two new methods, `manual(company_id)` and `ensure_manual(company_id, user_id)` (D1.1), which only the manual usecases call. So every path that takes a `scale_id` from outside answers 404 for the manual scale's id, by the code that already answers 404 for an unknown scale.

| Flow | How it stays out | Answer |
|---|---|---|
| Import `POST /tickets` (even by an owner, who has `ticket:create`) | `scales.find_by_id` filters `kind`; `RegisterTicketUseCase` also checks `scale.kind() == Scale` (defence in depth) | 404 `not_found` |
| Presence report `PUT /scales/{id}/tickets/{external_id}/presence` | same lookup | 404 `not_found` |
| Scale CRUD (`GET /scales`, `GET/PATCH/DELETE /scales/{id}`, purge), `last_ticket_at`, the scale program | same lookups | not listed; 404 |
| Alias routes `GET/PATCH /participant-aliases`, `/product-aliases`, `/discount-aliases` (list, get, update) | their queries join `weighing.scales s` with `s.kind = 'scale'` (list and count) and the get/update lookups do too; manual discount kinds have their own routes (D6) | not listed; 404 on get and `PATCH` (a manual alias can never be relinked or marked from the scale screens) |
| The scale's alias upsert in the import | keyed by the import's `scale_id`, which is never the manual scale | — |
| Scale removals B1/B2/B3 (episodes, review, reasons, daily cap, 30-day average, auto-reversal summaries) | episodes open only through the presence report or the scale's resend, both refused above; the cap and the average are computed per `scale_id` of a physical scale (fact 4), so manual tickets never count | — |
| Redo pairing (B3) | automatic candidates are `n.scale_id = o.scale_id` (never the manual scale); the person's pairing refuses a target of another scale (`NotFound`). **Added:** the list filter `scale_redo_target=true` excludes tickets of the manual scale (Q-13), and a test pins the pairing refusal | 404 on pairing |
| B4 external-ids route (not built) | takes a `scale_id` through the same lookup | 404 |
| Awaiting-link alerts | `immediate`: decided only in the import's path, never in the manual create or correction. `hourly` (`AlertAwaitingTicketsUseCase`) and `dispatch_awaiting_alerts`: their queries add `s.kind = 'scale'`, so a manual ticket that ever reaches `AwaitingLinks` (its product or partner purged, then reposted) never alerts the manual scale's nominal responsible (AC-2) | — |
| Export `balancas.csv` | excludes `kind = 'manual'` (D10) | — |

### D4. The number and its concurrency

- New table `weighing.manual_ticket_counters (company_id PK, last_number BIGINT NOT NULL CHECK (last_number > 0))`. The create takes the next number in its own transaction with `INSERT INTO weighing.manual_ticket_counters (company_id, last_number) VALUES ($1, 1) ON CONFLICT (company_id) DO UPDATE SET last_number = manual_ticket_counters.last_number + 1 RETURNING last_number`.
- The upsert holds the company's counter row lock until commit: concurrent creates in one company run their numbering one after the other; other companies are not touched. A create that fails rolls the increment back, so no number is skipped by a failure; a committed number is never given again, also after its ticket is purged (the counter only grows): "never reused" (Q-2).
- `manual_tickets` has unique `(company_id, number)`, and the ticket's `(scale_id, external_id)` is unique: two guards.
- **Lock order** in the create transaction, so no two writers deadlock: (1) `ensure_manual` scale; (2) the counter; (3) the aliases, sorted by (table, `partner_type`, `external_id`); (4) the ticket and its rows. The manual correction takes (3) and (4) only, never the counter.
- **Display:** `M-{n}`, no padding (`M-1`, `M-12`). The search finds `M-12` and `12` (D9). "Never equal to a scale code": a scale code is free text sent by the scale app, which the system cannot refuse; the prefix makes a clash impossible for every scale code seen so far only if no scale ticket has a code of the form `M-<digits>`. Pre-deploy read-only check: `SELECT count(*) FROM weighing.tickets t JOIN weighing.scales s ON s.id = t.scale_id WHERE t.scale_code ~ '^M-[0-9]+$';` must be 0; if not, the Maestro tells the user before S1 ships. Even then, the list shows the "Manual" mark and the origin.

### D5. The permission

- New permission **`manual_ticket:create`** ("Criar ticket manual"), in `weighing::PERMISSIONS`. `resource:action` with the standard action `create`.
- **People only, three locks:**
  1. `shared_kernel::value_objects::KEY_FORBIDDEN_PERMISSION_PREFIXES` gains `"manual_ticket:"`: `auth` refuses it on an integration key's `register` and `update` (rule B11's mechanism), so no key ever carries it.
  2. `RegisterManualTicketUseCase` starts with `actor.require("manual_ticket:create")?` and then requires a user (`actor.user_id()`, else `UseCaseError::Forbidden`), as `UpdateTicketUseCase` does: an integration key gets 403 even with `ticket:create` (AC-6), and `System` never creates one.
  3. `ticket:create` keeps meaning the scale app's import and presence report; it never opens the manual create.
- The owner has it (owners have every permission). It is not owner-granted only (any member who manages members may grant it), and it is not in the assistant's `NEVER_GRANTED`: an assistant connection with full scope acts as the member, so it creates a manual ticket exactly when the member has the permission (Q-11), and `via_assistant` records it (D7). The assistant's tool, with its preview and confirmation token, comes with the assistant's next batch (spec, Slices).
- Correct, revert, repost, remove: `ticket:update` / `ticket:delete` as for any ticket (AC-14, AC-15). Read: `ticket:read`.
- The discount kinds' permissions: D6 and Question 2.

### D6. Manual discount kinds (S2)

- A kind is a **`discount_aliases` row of the manual scale**: `external_id` = the row's own id as text (stable, meaningless), `name` required (3 to 60 characters, trimmed, no control characters), `normalized_name` as today, `moisture` the existing mark. So `ticket_discounts.alias_id`, `find_inbound_totals` and `find_service_tickets`' moisture reading, and the export's discount rows work unchanged. No migration.
- **Unique name per company**, compared by `normalized_name` (no case, accents, punctuation): checked by the usecase while it holds the manual scale row with `SELECT ... FOR UPDATE` (taken by every create, rename and delete of a kind), so two writers cannot create "Umidade" and "umidade" at once; 409 `manual_discount_kind_name_in_use` "Já existe um tipo de desconto com este nome.". No new index.
- **Usecases** (`ManualDiscountKind`): `list` / `get`; `register` (name, `moisture`); `update` (name, `moisture`); `remove` (hard delete, only when no ticket uses it: 422 `manual_discount_kind_in_use` "Este tipo de desconto está em tickets e não pode ser apagado."). Users only. Changing `moisture` behaves as on a scale code today: it counts for every ticket with that kind, past ones included (`drying`, the fee). Renaming changes the label for the future; tickets keep the name they were saved with.
- **Routes:** `GET /manual-discount-kinds` (ordered by `normalized_name, id`; `search`, `moisture`), `GET /manual-discount-kinds/{id}`, `POST /manual-discount-kinds`, `PATCH /manual-discount-kinds/{id}`, `DELETE /manual-discount-kinds/{id}`. A kind of another company, or a scale's discount alias id, is 404.
- **On a manual ticket:** `discounts` is a list of `{ kind_id, weight_kg, measured_value?, discount_percentage? }`, with today's rules of `Discount` (weight with up to 3 decimals, never computed; sum not above the net weight; at most one per kind). **Only on an inbound ticket**: an outbound one with discounts is 422 `invalid` on `discounts` ("Ticket de saída não tem desconto."), since "na saída não existe desconto" (`docs/stock.md`).
- Audit: `weighing.manual_discount_kind.register`, `.update`, `.remove`, with the kind before and after; no personal fields or subjects.

### D7. Creating a manual ticket (`RegisterManualTicketUseCase`, `POST /manual-tickets`)

#### D7.1 Body (S1; `discounts` from S2)

```json
{
  "direction": "inbound",
  "product_id": "uuid",
  "partners": { "producer": "uuid", "customer": "uuid", "carrier": "uuid", "driver": "uuid", "grain_merchant": "uuid" },
  "own_stock": false,
  "gross_weight_kg": 45000,
  "tare_weight_kg": 15000,
  "first_weighing_at": null,
  "second_weighing_at": "2026-12-15T14:20:00-03:00",
  "tractor_plate": "ABC1D23",
  "trailer_plates": ["DEF2G34"],
  "harvest_id": null,
  "reason": "paper_ticket",
  "reason_text": null,
  "source_document": "000123",
  "weight_confirmed": false,
  "discounts": []
}
```

- `partners`: every role optional except the producer, which is either `partners.producer` (a partner) or `own_stock: true` ("Estoque próprio"), never both and never neither (422 `invalid` on `partners.producer`: "Escolha o produtor ou o estoque próprio."). Roles `broker`, `employee`, `supplier` do not exist here (400, unknown field). Each partner must exist in the company (`PartnerDirectory::exists`, else 404 `not_found`).
- `product_id`: required; must exist (`ProductCatalog`, 404 `not_found`) and be measured in kilograms (422 `product_not_in_kilograms`, with this usecase's own text "O ticket só aceita produto medido em quilos.", AC-3).
- `harvest_id`: optional; a harvest of the company (`HarvestCatalog::exists`, 404). Allowed in both directions today, as `repost` allows; when #99 is built, an outbound ticket loses it as every outbound ticket does.
- `reason`: `scale_down` ("Balança fora do ar"), `other_scale` ("Pesado em outra balança"), `paper_ticket` ("Ticket antigo em papel"), `other` ("Outro"). Absent: 422 `invalid` on `reason` "Escolha o motivo.". `reason_text` only with `other` and required with it: trimmed, line breaks allowed, from `MANUAL_REASON_OTHER_MIN_CHARS` to 500 characters (422 `invalid` on `reason_text`: "Explique o motivo." / "Use pelo menos {n} caracteres." / "Use no máximo 500 caracteres."); with another reason, 422 `invalid` on `reason_text`. **`MANUAL_REASON_OTHER_MIN_CHARS` is one constant** in `weighing`'s enterprise layer, used by the value object and its tests; its value waits for Q-14 (manual) (the PO recommends 10) and is the only line that changes when the user answers. The frontend's `MANUAL_REASON_OTHER_MIN` mirrors it.
- `source_document`: optional; trimmed, at most 200 characters, no control characters (422 `invalid`); blank is absent. Stored as typed, plus `source_document_key` (letters and digits only, lowercase, accents removed) for the search.
- Plates: today's `Plate` (letters and digits, uppercase; blank absent).

#### D7.2 Checks, in this order (the first failure answers; nothing is written)

1. Permission and user (D5).
2. Shape and value objects: required fields, plates, reason, document, the producer rule, discounts' shape.
3. Weights and times: `tare_weight_kg > 0`; `gross_weight_kg >= tare_weight_kg`; **`gross_weight_kg <= 100000`** (422 `invalid` on `gross_weight_kg` "O peso bruto não pode passar de 100.000 kg."); `second_weighing_at <= now` and `first_weighing_at <= now` (422 `invalid` on the field: "A data da pesagem não pode ser depois de agora."); first not after second (today's rule); discounts not above the net weight (today's rule).
4. **The 60 t confirmation** (D7.3).
5. The registries: product, partners, harvest (404 / 422 above).
6. **Closed harvest** (Q-8, D8): 422 `manual_ticket_harvest_closed`.
7. Write (D7.4).

#### D7.3 The 60 t confirmation (contract point 1)

- Request field **`weight_confirmed: bool`**, optional, default `false`, on `POST /manual-tickets` and on `PATCH /tickets/{id}` of a manual ticket.
- **Create:** when `gross_weight_kg >= 60000` (inclusive) and `weight_confirmed` is not `true`, the API answers **422 `weight_confirmation_required`**, `field` `gross_weight_kg`, message "Confirme o peso bruto: é de 60.000 kg ou mais." and writes nothing (Q-9: "without the confirmation, nothing is written"). Below 60.000 kg the field is ignored. Above 100.000 kg it is `invalid` whatever the field says (check 3 comes first).
- **Correct:** the same 422 only when `gross_weight_kg` is among the fields the correction changes and the new value is `>= 60000`; a correction that leaves the gross weight alone never needs it (the screens' Q-M6). The 100 t cap applies to a manual ticket's corrected gross weight too (422 `invalid`).
- The code is generic on purpose (`weight_confirmation_required`, not `manual_...`): #117 will need the same confirmation (from 80 t) on the correction of scale tickets, and reuses the code and the field with its own threshold.
- The constants `MANUAL_GROSS_CONFIRM_FROM_KG = 60000` and `MANUAL_GROSS_MAX_KG = 100000` live in the enterprise layer.
- Not stored: the confirmation is a gate, and the audit record of the create or correction is the trace (the weight is in it).

#### D7.4 What is written, in one transaction

The manual scale (if missing), the number, the aliases, `weighing.tickets` (D1.2), `ticket_products`, `ticket_participants`, `ticket_discounts`, `manual_tickets` (`created_by_user_id` = the user; `via_assistant` = `actor` has an assistant connection), `ticket_stock` through `register`'s check: `Requested` with `TicketStockRequested` in the outbox (`kind`, `product_id`, `owner_id` (`None` for own stock), `counterparty_id` (the customer on an outbound ticket), `harvest_id`, `quantity_grams` = the final weight, `occurred_at` = `second_weighing_at`), or `Skipped` for a final weight of 0. One `ActionPerformed` `weighing.ticket.register_manual` by the user (origin assistant when it is), `after` = the whole ticket plus `origin`, `number`, `reason`, `reason_text`, `source_document`; `personal_fields`: the plates, `/reason_text`, `/source_document` (free text a user writes, `docs/integration.md` Audit); `subject_ids`: the partners chosen (AC-20).

Answer: 201 with the ticket (D9).

### D8. Closed harvest (Q-8) and the month close

- New `weighing` port **`ClosedHarvests`**: `closed(company_id, product_id, harvest_id: Option<Uuid>, on: NaiveDate) -> Result<Option<HarvestRef { id, name }>, _>`: with a `harvest_id`, that harvest if it has a closing in force; without, the first harvest of the product's crop whose period contains `on` (the 2nd weighing's date in Brasília time) that has a closing in force. `app` implements it with a new `inventory` public query `find_harvests_on(company_id, product_id, on) -> Vec<HarvestSummary>` (the harvests of the product's crop containing that date, `inventory`'s own rule) and the existing `finance::find_harvests_with_closing_in_force`.
- Refusal: 422 **`manual_ticket_harvest_closed`** "A safra {safra} está fechada. Reabra a safra para lançar um ticket nela." (AC-10).
- Applied on the create. On the correction and the person's repost of a manual ticket: see Question 1. Never on the system's reposts (the sobra técnica, the rollout, `request_stock`): a closing never blocks them (Q-C of 2026-11-04).
- A harvest closed between the check and the commit lets the ticket in, as it lets a scale ticket in; ADR 0032 D8 accepted that race for closings.
- **Month close (ADR 0045, not built):** when it is, `inventory` refuses a ticket dated in a closed month with `period_closed` (ADR 0045 S2b), which reaches a manual ticket like any other. The create should also refuse it up front through ADR 0045's `weighing::ClosedPeriods` port, as every typed date does there; that is a line in ADR 0045's weighing slice, not in this one.

### D9. Reading a manual ticket

- **Response** (every route answering a ticket): new `origin` (`scale` | `manual`) and `manual` (`null` for a scale ticket; for a manual one `{ number, reason, reason_text, source_document, created_by_user_id, created_by_name, via_assistant }`; `created_by_name` through `MembershipDirectory::names`, `null` for a user no longer a member; `reason_text` and `source_document` are answered to whoever reads the ticket, `ticket:read`). For a manual ticket `scale_id`, `scale_name`, `scale_responsible_user_id` and `scale_responsible_name` are `null` (**`scale_id` becomes nullable in the OpenAPI**: a widening the frontend must handle), and the product's and participants' alias `external_id` are `null` (they hold registry UUIDs, meaningless on a screen). `scale_code` and `external_id` carry `M-{n}`. Everything else is as today. Every existing ticket answers `origin: "scale"`, `manual: null` and its data unchanged (AC-24).
- **List** (`GET /tickets`): new filter `origin=scale|manual` (by the manual scale's id: `t.scale_id = $manual` or `<>`, using the existing `tickets_scale_created_idx`; with no manual scale, `manual` returns nothing and `scale` everything). `scale_id=<a scale>` never returns a manual ticket (AC-16). The search adds `manual_tickets.source_document_key` (the search text normalized the same way) and the number: `M-12` matches `scale_code` as today; a search of digits only also matches `number::text`. The producer's and the product's names match through the manual aliases' `normalized_name`, as for a scale ticket. Order as today.
- **Detail:** the screens build "Lançado manualmente por {nome} em {data e hora}" from `manual.created_by_name` and `created_at`.

### D10. Export (`export_company`, AC-21)

- `balancas.csv`: the manual scale is left out.
- `tickets.csv`: new columns at the end, "Origem" (`Balança` / `Manual`), "Número manual" (`M-{n}` or empty), "Motivo do ticket manual" (the reason's words; "Outro: {texto}"), "Nº do documento de origem", "Lançado por" (the user's id, as `correcoes_dos_tickets.csv` carries the corrector's). For a manual ticket the scale column is empty.
- `codigos_da_balanca.csv`: keeps the manual scale's aliases (so each `alias_id` of `participantes_dos_tickets.csv` and `descontos_dos_tickets.csv` still resolves to its partner, product, own-stock mark and moisture mark), with "Ticket manual" in the scale column; the manual discount kinds are there with their moisture mark.
- "None for a company without scales" becomes "none for a company without scales and without manual tickets": the existing `EXISTS (... weighing.scales ...)` is already true once the manual scale exists.

### D11. The duplicate warning (Q-7, contract point 2)

**Decision: (b), the API finds the match**, in a check endpoint the form calls before saving, never in the list call. Reasons: the clerk may create manual tickets without `ticket:read`; the server's normalization is the one the import uses, so the screen cannot drift from it; S4's "Possível duplicado" mark reuses the same query; the assistant's preview (Q-11) calls the same endpoint.

- **`POST /manual-tickets/duplicate-check`** (POST, so the plate never travels in a URL or an access log), owner or `manual_ticket:create`, users only. Body `{ tractor_plate, direction, second_weighing_at }`. Answer 200 `{ "data": [ { "id", "code", "origin", "second_weighing_at" } ] }`, at most 5, ordered by `second_weighing_at, id`; `[]` when the plate is absent or blank (tickets without a plate get no warning). It writes nothing and records no audit.
- **Match:** tickets of the company **not removed**, scale or manual, with the same `direction`, `tractor_plate` equal after `Plate` normalization (letters and digits only, uppercase; the stored plates are already normalized, so the query compares `t.tractor_plate = $plate` exactly), and `second_weighing_at` in the same Brasília day as the given one (`>= day::timestamp AT TIME ZONE 'America/Sao_Paulo'` and `< (day + 1)...`), through the existing `tickets_company_second_weighing_idx`. Trailer plates are not compared.
- **Personal data:** the answer never echoes a plate or a name: only the ticket's id, its code, its origin and time. The screen shows the plate the person typed. A caller learns only that a ticket with that code exists that day for the plate he typed; that is the warning the user asked for, given to whoever may create manual tickets. The plate is never logged (the endpoint logs only the count).
- **Not blocking:** `POST /manual-tickets` never refuses for a duplicate and has no duplicate flag; the screen shows "Já existe o ticket {código} com a placa {placa} neste dia. Confira se não é o mesmo caminhão." (AC-26) and lets the person save. A correction never warns (spec).
- **S4 (later):** the mark is a new table (`weighing.ticket_duplicate_flags`, the pair, when, dismissed by whom) filled by the import when a scale ticket arrives matching a manual one with the same query; designed with S4.

### D12. Afterwards: correct, revert, repost, remove, purge, purges

- **Correction (`PATCH /tickets/{id}`, AC-14):** same usecase, rules, reason, "Corrigido", `ticket_in_stock`, audit. For a **manual** ticket the body carries **registry ids**: `product_id`, `partners` (as in D7.1, each role a partner id or `null`), `own_stock`, `discounts` (each `kind_id`, S2), `source_document`, `weight_confirmed` (D7.3); the usecase resolves them to manual aliases (D1.3) and the existing alias-based change logic runs unchanged (fields that move the stock, `ticket_in_stock`, the check again). Refused on a manual ticket with 422 `invalid` on the field: `scale_code` ("O número do ticket manual não muda."), `third_party` ("Ticket manual não é pesagem avulsa.", Q-10), `product` and `participants` with alias ids ("Escolha o produto e os participantes do cadastro."). Refused on a scale ticket with 422 `invalid`: `product_id`, `partners`, `own_stock`, `source_document`, `weight_confirmed`. `reason` of the creation never changes. The changed-fields list names `source_document` when it changes.
- **Revert, repost, remove, purge (AC-15):** unchanged usecases and errors. A purge frees `M-{n}` as an `external_id` but the counter never gives it again (D4). `manual_tickets` goes with the ticket (`ON DELETE CASCADE`).
- **`PartnerPurged`:** as today, unlinks every participant alias of that partner, the manual ones included; **added:** on the manual scale's aliases of that partner it also sets `name` to `NULL` and `normalized_name` to `''` (the name came from the registry, not from a scale). The manual tickets of that partner then show "Parceiro removido" and, if reposted, wait in `AwaitingLinks` without alerts until corrected.
- **`ProductPurged`:** unlinks, manual aliases included (unchanged code).
- **`CompanyPurged`:** also deletes `weighing.manual_ticket_counters` of the company (`manual_tickets` goes by cascade; the manual scale and its aliases with the company's scales). The purge order in `company_data_repository` gains the counters.
- **#101 (refusal alert, not built):** for a manual ticket the recipient is `manual_tickets.created_by_user_id` if still a member, else the owners (Q-12); the text names "Ticket manual M-{n}" instead of the scale. The data is stored now; the alert is built with #101.

### D13. Migration (weighing, additive only)

One migration, after `int-scale`'s `20261215120000`: **`20261216120000_add_manual_tickets`**.

```sql
-- ADR 0049: manual tickets. A company's manual tickets live on one hidden
-- scale of kind 'manual', with aliases created already linked; the manual
-- data in its own 1:1 table, and a per-company counter for the M-{n} number.
-- Additive only: a new column with a constant default on weighing.scales and
-- two new tables. The check is NOT VALID and the unique index is partial on
-- kind = 'manual': every existing row has kind = 'scale', so no existing row
-- is checked or indexed. No existing row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.scales
  ADD COLUMN kind TEXT NOT NULL DEFAULT 'scale',
  ADD CONSTRAINT scales_kind_check CHECK (kind IN ('scale', 'manual')) NOT VALID;

CREATE UNIQUE INDEX scales_manual_key ON weighing.scales (company_id) WHERE kind = 'manual';

CREATE TABLE weighing.manual_ticket_counters (
  company_id  UUID PRIMARY KEY,
  last_number BIGINT NOT NULL CHECK (last_number > 0)
);

CREATE TABLE weighing.manual_tickets (
  ticket_id           UUID PRIMARY KEY REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  company_id          UUID NOT NULL,
  number              BIGINT NOT NULL CHECK (number > 0),
  reason              TEXT NOT NULL
                      CHECK (reason IN ('scale_down', 'other_scale', 'paper_ticket', 'other')),
  reason_text         TEXT,
  source_document     TEXT,
  source_document_key TEXT,
  created_by_user_id  UUID NOT NULL,
  via_assistant       BOOLEAN NOT NULL DEFAULT false,
  CONSTRAINT manual_tickets_number_key UNIQUE (company_id, number),
  CONSTRAINT manual_tickets_reason_text_check
    CHECK ((reason = 'other') = (reason_text IS NOT NULL)),
  CONSTRAINT manual_tickets_source_document_check
    CHECK ((source_document IS NULL) = (source_document_key IS NULL))
);
```

- `weighing.scales` is a small table; the plain `CREATE UNIQUE INDEX` (not `CONCURRENTLY`) indexes zero rows and takes a brief lock under the 5 s `lock_timeout`. No column is added to `weighing.tickets` or its child tables, so the large tables take no lock.
- The minimum of `reason_text` is not in a `CHECK` (it is still open, Q-14, and a `CHECK` would need a migration to change); the value object enforces it.
- **Down file** (development only): a `DO` block raises an exception when any `weighing.scales` row has `kind = 'manual'` ("manual tickets exist: roll forward"), so a down never leaves manual tickets looking like scale tickets; otherwise it drops `manual_tickets`, `manual_ticket_counters`, `scales_manual_key`, the check and the column. Once manual tickets exist, production only rolls forward.
- **No user approval is needed**: no `NOT NULL` is dropped, no existing value changes, the only constraints on an existing table are on the new column, `NOT VALID` (B3's precedent, fact 6) or partial on a value no existing row has. Pre-deploy read-only checks for the Maestro (expected 0 both): `SELECT count(*) FROM weighing.scales WHERE btrim(name) = '';` (no user scale already holds the manual scale's name), and the `M-<digits>` code check of D4.
- S2 (discount kinds), S3 (attachment, with #33) and S4 (duplicate flags) need no migration in S2 and their own in S3 and S4.

### D14. Shared changes

| Area | Change | Owner |
|---|---|---|
| `shared_kernel` | `KEY_FORBIDDEN_PERMISSION_PREFIXES` += `"manual_ticket:"`, with its test | backend integration task |
| `inventory` (module) | public query `find_harvests_on(company_id, product_id, on: NaiveDate) -> Vec<HarvestSummary>` (the harvests of the product's crop, not removed, whose period contains `on`), exported from `lib.rs`, with its DB test | `backend-dev`, Owns: inventory (parallel to weighing S1a) |
| `app` | adapter for `weighing::ClosedHarvests` (`inventory::find_harvests_on` + `finance::find_harvests_with_closing_in_force`); wiring of `RegisterManualTicketUseCase`, the duplicate check, the kinds' usecases; mounting `/manual-tickets` and `/manual-discount-kinds` (inside weighing's router); `openapi.json` regenerated | backend integration task |
| OpenAPI | new: `POST /manual-tickets`, `POST /manual-tickets/duplicate-check`, the five `/manual-discount-kinds` routes; `GET /tickets` `origin`; ticket `origin`, `manual`, nullable `scale_id`, nullable alias `external_id` on product and participants; `PATCH /tickets/{id}` fields `product_id`, `partners`, `own_stock`, `source_document`, `weight_confirmed` (S2: `discounts[].kind_id`); errors `weight_confirmation_required`, `manual_ticket_harvest_closed`, `manual_discount_kind_name_in_use`, `manual_discount_kind_in_use`; `manual_ticket:create` in `GET /permissions` | backend integration task |
| Frontend shared | `src/lib/api/schema.ts` regenerated; `src/lib/permissions.ts` label "Criar ticket manual" for `manual_ticket:create` | frontend integration task |
| No change | `finance`, `fiscal`, `drying`, `data_export`, `notification`, `auth` code (the key refusal comes from the kernel list), events and payloads | — |

### D15. Tests the implementation must have

**Migration (`migration_tests.rs`, `sqlx::test`)**
1. Up on a database with scales, tickets (with products, participants, discounts, corrections, stock, removals): every scale has `kind = 'scale'`; row counts and a hash of every row of `tickets`, `ticket_products`, `ticket_participants`, `ticket_discounts`, `ticket_stock`, and the aliases are identical before and after.
2. A second `manual` scale in one company is refused; one per company in two companies is accepted; `kind = 'other'` is refused for a new row.
3. `manual_tickets`: duplicate `(company_id, number)` refused; `reason = 'other'` without text and another reason with text refused; document without key refused.
4. Down refuses with a manual scale present; down then up is clean without one.

**Enterprise (unit)**
5. Gross 100 000 accepted, 100 001 `invalid`; 59 999 needs no confirmation, 60 000 without `weight_confirmed` is `weight_confirmation_required`, with it accepted.
6. `second_weighing_at` one second in the future `invalid`; the first absent equals the second; the first after the second `invalid`; tare 0 and gross below tare `invalid`.
7. `ManualReason`: each code; `other` with `MANUAL_REASON_OTHER_MIN_CHARS - 1` and 501 characters refused, at the bounds accepted (the tests read the constant, never a literal); text with another reason refused.
8. `SourceDocument`: trimming, 200 limit, control characters, key normalization.
9. Discounts on an outbound manual ticket refused; discounts above the net weight refused.
10. Display `M-{n}`.

**Usecases (fakes)**
11. Permission matrix: owner ok; member with `manual_ticket:create` ok; member with only `ticket:create` 403; integration key with `ticket:create` 403; `System` 403; assistant connection of a member with the permission ok, `via_assistant = true`, audit origin assistant.
12. Product not found 404, not in kilograms 422 with the manual text; partner not found 404; harvest not found 404; closed harvest 422 (chosen harvest, and by date); producer and own stock together, and neither, `invalid`.
13. Stock: `Requested` with every `TicketStockRequested` field (own stock → `owner_id` `None`; outbound with customer → `counterparty_id`; `quantity_grams` the final weight; `occurred_at` the 2nd weighing); gross equal to tare → `Skipped`; never `AwaitingLinks`; no alert row, no awaiting event.
14. Audit `weighing.ticket.register_manual`: `personal_fields` include plates, `/reason_text`, `/source_document`; `subject_ids` the partners chosen.
15. Duplicate check: same plate (typed with hyphen and lowercase), direction and Brasília day → match (a scale ticket and a manual one); another day at 23:30 / 00:30 Brasília around midnight UTC → as the Brasília day says; other direction, removed ticket, other company → no match; no plate → `[]`; the answer has no plate; key 403.
16. Correction of a manual ticket: product and producer changed through registry ids while out of the stock; `ticket_in_stock` while posted; `scale_code`, `third_party`, alias ids refused; registry fields on a scale ticket refused; gross raised to 60 000 without confirmation 422, with it ok, a plate-only correction needs none; above 100 000 `invalid`.
17. Discount kinds (S2): create, rename, moisture mark, unique name ignoring case and accents, delete in use refused, a scale's discount alias as `kind_id` 404, another company's kind 404, key 403.

**Database (`sqlx::test`)**
18. 20 concurrent creates in one company → numbers 1..20, no gap, no duplicate, one manual scale; two companies number independently; a create that fails after taking the number leaves no gap; purge `M-3` then create → `M-4`... never `M-3`.
19. Hiding: `GET /scales` (list and total), get, update, remove, purge of the manual scale's id → not listed / 404; `POST /tickets` with the manual scale's id by an owner → 404; presence report on `M-1` → 404; participant, product, discount alias lists exclude manual aliases and `GET`/`PATCH` of one → 404; the hourly awaiting alert ignores a manual ticket in `AwaitingLinks`; a scale ticket with `external_id` `M-1` on a real scale is a different ticket and never touches the manual one.
20. B2/B3 (after `int-scale` is merged): the daily cap and 30-day average of a scale ignore manual tickets; a person's redo pairing with a manual target → 404; `scale_redo_target=true` excludes manual tickets.
21. Readers include manual tickets: `find_tickets` (code `M-n`, carrier); `find_service_tickets` and `search_service_tickets` (owner, product, posted inbound; S2: moisture values); `find_inbound_totals` (counted; S2: with moisture); `find_refused_own_stock_exits` (an own-stock outbound manual ticket refused with `insufficient_stock`) and `RepostSurplusTicketsUseCase` reposting it.
22. List: `origin` both ways and with no manual scale; `scale_id` never returns manual; `product_id`, `partner_id`, `negative_balance`, period on manual; search by `M-12`, `12`, the source document with other punctuation, the producer's name.
23. Responses: a manual ticket answers `origin`, `manual`, `scale_id` `null`; **every existing ticket** answers `origin: "scale"`, `manual: null`, and the same fields as before (snapshot).
24. Export: `balancas.csv` without the manual scale; the new `tickets.csv` columns for both origins; `codigos_da_balanca.csv` with "Ticket manual" rows; a company with only manual tickets gets its `balanca/` files.
25. `PartnerPurged` unlinks and erases the names of manual aliases (and leaves scale aliases' names as today); `ProductPurged` unlinks; `CompanyPurged` leaves no row in `manual_tickets`, `manual_ticket_counters`, or the manual scale.
26. `shared_kernel`: a key with `manual_ticket:create` is refused by `auth` (`register` and `update`).

## Slices for backend-dev

Each slice is one branch of at most one day; S1a and the inventory query run in parallel.

| Slice | Content | Owner | Waits for |
|---|---|---|---|
| S1-inv | `inventory::find_harvests_on` + test | `backend-dev`, Owns: inventory | — |
| S1a | Migration D13; `ScaleKind` and the lookup filter (D3, whole table); `TicketOrigin`, `manual_tickets` repository; numbering (D4); `RegisterManualTicketUseCase`, `POST /manual-tickets` (no discounts), the 60 t confirmation (D7.3), the `ClosedHarvests` port with a fake; the duplicate check (D11); responses, list filter, search (D9); export (D10); audit; weighing's `PERMISSIONS`; tests 1-8, 10-15, 18, 19, 21-24 | `backend-dev`, Owns: weighing | `int-scale` merged to `main` (both touch `ticket_repository.rs`, `scale_repository.rs`, the export and migrations); Q-14 for the constant's value |
| S1b | Correction of manual tickets (D12), `PartnerPurged`/`CompanyPurged` additions, the B2/B3 exclusions (test 20), tests 16, 20, 25 | `backend-dev`, Owns: weighing (same instance) | S1a approved by `backend-qa`; Question 1 |
| S1-I | Integration: `shared_kernel` prefix (test 26), `app` adapter and wiring, `openapi.json`, full backend validation | `backend-dev` Integration | S1a, S1b, S1-inv approved |
| S2 | Manual discount kinds (D6) and discounts on manual tickets (create and correction); tests 9, 17, the S2 parts of 21 | `backend-dev`, Owns: weighing | S1-I; Question 2 |
| later | S3 attachment (#33), S4 duplicate mark, the assistant's tool, #101's recipient | per spec | — |

The module docs change in the same branches: `weighing/CLAUDE.md` (permission, glossary "Ticket manual" = `TicketOrigin::Manual`, "Número do ticket manual" = `number`, topic table), a new topic file `weighing/docs/manual-tickets.md` (D1, D4-D8, D11, D12), and the lines in `tickets.md`, `linking.md`, `stock.md` (alerts), `corrections.md`, `scales-and-import.md` (scale kind), `scale-removals.md` and `integration.md` (queries, audit, export) that D2-D12 touch.

## Questions for the user (pt-BR)

**Q-A1 (manual). As travas do ticket manual valem também ao corrigir e ao relançar?** O limite de 100 t e a confirmação a partir de 60 t já valem na correção de um ticket manual. Falta a safra fechada.
- (a) Sim: a correção de um ticket manual que muda a data, o produto ou o sentido, e o relançamento feito por uma pessoa, são recusados em safra fechada, como a criação. Os relançamentos automáticos do sistema (sobra técnica do fechamento) nunca são barrados.
- (b) Só na criação: depois de criado, o ticket manual segue as regras do ticket da balança (o fechamento não bloqueia).
- **Recomendo (a):** senão basta criar o ticket com outra data e depois corrigir para a safra fechada.

**Q-A2 (manual). Quem cadastra os tipos de desconto do ticket manual (Umidade, Impureza...)?**
- (a) Quem hoje pode marcar um código de desconto da balança como umidade (a permissão de alterar descontos da balança); quem pode criar ticket manual só escolhe da lista.
- (b) Uma permissão nova, "Gerenciar tipos de desconto do ticket manual".
- (c) Só o dono.
- **Recomendo (a):** é o mesmo poder de hoje (decidir o que conta como umidade para a secagem e a taxa), sem mais uma permissão na tela.

Still open from the spec and needed before S1a ships: **Q-14 (manual)**, the minimum of the "Outro" text (one constant, D7.1).

## Consequences

- One aggregate, one state machine, no reader of another module changes; the risk moves to the hiding of the manual scale, which is concentrated in `ScaleRepository` and covered by tests 19 and 20.
- A future query that lists scales or aliases must filter `kind = 'scale'` unless it wants manual tickets; a future query over tickets includes manual tickets by default, which is the safe default for money. The new topic file says so.
- The manual scale's `responsible_user_id` holds a user who receives nothing from it; a future feature that reads a scale's responsible must go through `ScaleRepository`, which never returns the manual scale.
- A manual alias keeps a partner's name until that partner is purged or until a later manual ticket refreshes it; a partner renamed in `party` is found by the old name until then (the screens always show the current name).
