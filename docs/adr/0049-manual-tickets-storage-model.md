# ADR 0049: Manual tickets (#132): storage model

**Status:** Proposed, revision 15 (2026-12-16), revision 2 approved by the Database Architect and QA [Security], Software Architect with the Database Architect's view of the migration. Nothing built. Track **Full** (stock, money downstream, a migration on `weighing`'s core tables, a new permission).

- **Revision 15 (2026-12-16, text only):** the DBA's last change before the S2b and S2c briefs: the batched backfill's loop reads `pending` first and stops at `updated = 0 OR total >= pending`, so it can never run forever (R1); test 4 for the batched variant (R2); Q-22's fill in its own migration if the batched variant is used; the guard reads `:'since'`, the moment the new version started serving.
- **Revision 14 (2026-12-16):** the DBA's approval of D16 with changes, before S2c: the preview gets a `LEFT JOIN` on the stock row, a total line, grouping by harvest id, the reader's full rule, `ON_ERROR_STOP` and a lock timeout, the Q-22 query, and a rerun on deploy day (P1-P7); the backfill is one checked `DO` block, runs in a stop-then-start deploy, has a batched variant and a `SELECT 1;` down (B1-B4); the unit `CHECK` is validated in its `ALTER` and its down refuses while units exist (U1-U2); a guard test and a guard check `docs/ops/checks/weighing-moisture-null-guard.sql` (item 4).
- **Revision 13 (2026-12-16):** the user's 18 (a) and D-43b (`docs/delivery/decisions.md` on `agent/delivery-1210`), new section D16. Every scale discount snapshots its code's moisture mark (import; a resend or correction keeps a kept code's flag). A one-time backfill freezes the old ones after the user's "pode aplicar" on a preview (`docs/ops/checks/weighing-moisture-snapshot-preview.sql`); the readers keep the `COALESCE`. An optional `unit` on every discount kind and code gives "Leitura {valor}{unidade}". Slices S2b and S2c; Q-22 (manual) open.
- **Revision 12 (2026-12-16):** the user's D-19 and D-2 on the manual discount kinds: a ticket's discount reads its kind's current name (no snapshot), and stores the moisture flag as it was when saved, which the drying and fee reads use (D6, D1.3, D2, S2's migration in D13, tests 1, 9, 17); the kinds answer `in_use`; one closed-harvest text for everyone, "A safra {safra} está fechada. Um dono precisa reabrir a safra para lançar um ticket nela." (15 (c), D8); the in-use text "Este tipo de desconto está em tickets e não pode ser removido.".
- **Revision 11 (2026-12-16, text only):** "Estoque da companhia" replaces "Estoque próprio" across the whole system, scale tickets and prints included (user, 2026-12-16); this ADR already used it since revision 9, and D7.1 now says the label is system-wide.
- **Revision 10 (2026-12-16, text only):** Q-21 (manual) decided (a): a partner with several types shows in the form's producer and participant search unless all its types are `broker`, `employee` or `supplier` (D7.1). No question is open.
- **Revision 9 (2026-12-16):** the user's answers of 2026-12-16: Q-16 (manual) (a), the kinds are managed with `discount_alias:update` and the owner always may (D6; their assistant operations become `write`, D14); Q-17, the own-stock option reads "Estoque da companhia" (D1.3, D7.1); Q-18, the pickers hide partners whose types are all `broker`, `employee` or `supplier`, the mixed case open as Q-21 (manual) (D7.1); Q-19, `source_document` at most 60 characters in the value object, the `CHECK` kept at `<= 200` (D7.1, test 8).
- **Revision 8 (2026-12-16):** the user decided Q-20 (manual) (a) (`docs/delivery/decisions.md` @ `b9b98029`): a person's correction of a manual ticket that changes the date, product or direction, and a person's repost, are refused in a closed harvest with `manual_ticket_harvest_closed` and the creation's text; the system's reposts never are. D8 and D12 updated; built on `agent/s1a` @ `46cc422c` with the shared `ensure_harvest_open`.
- **Revision 7 (2026-12-16, text only):** from S1a's QA: D13a and test 14 match the code. `repost` and `revert` keep today's stock-only record (no ticket JSON, no `manual`, no personal fields or subjects), so the manual `personal_fields` function covers `register_manual`, `update`, `remove` and `purge` only.
- **Revision 6 (2026-12-15, text only):** from the S1a code review and the DBA: a digits-only search matches the number exactly (`m.number = $n`, D9); D13 states the brief `SHARE ROW EXCLUSIVE` the new foreign key takes on `weighing.tickets`; test 3 names each constraint as the code does.
- **Revision 5 (2026-12-15, text only):** D13 names the two length `CHECK`s of `manual_tickets` (`manual_tickets_reason_text_length_check`, `manual_tickets_source_document_length_check`), whose automatic names collided with the named constraints (S1a build); rules unchanged.
- **Revision 4 (2026-12-15):** the user answered Q-14 (manual): "10 caracteres no mínimo, 200 no máximo, igual ao 'Não cobrar'". The "Outro" text is 10 to 200 characters, under the "Não cobrar" reason rule of ADR 0042 D2.4 (trimmed, counted in characters, no control character, so no line break); the migration's `CHECK` is `<= 200`; Q-14 leaves the open questions and S1a's dependencies (D7.1, D13, tests 3 and 7).
- **Revision 3 (2026-12-15, text only):** the approvals' remaining notes. The id searches are ordered before the limit, keep soft-removed partners and products, match the name only, escape `LIKE`, and answer `[]` for an empty term (DBA S1, Security N-1, N-2; D9, D14, test 29). An empty document key is 422 `invalid` (DBA S2; D7.1, test 8). D9 says how the list gets the scale's kind and names (DBA S3; test 23). `register` relies on the column's default (DBA nit; D3). The duplicate check is one query (DBA, D11).
- **Revision 2 (2026-12-15):** the review of revision 1 (`dcacf9d7`) by the Database Architect and QA [Security], both "approved with changes", folded in: D3 is a rule, not a list, with every raw SQL on `weighing.scales` classified (DBA M1); the alias filter lives in the alias routes only (DBA M2); the kinds' lock and the FK race (DBA M3); a plain `CHECK` on `scales.kind`, length `CHECK`s on `manual_tickets`, the pre-deploy check, "not removed", the list filters, `PartnerPurged`, the manual scale's rehydration (DBA L1-L7); `manual_ticket:create` is owner-granted (Security M-1, the user's own words in Q-3); one `personal_fields` function for every record carrying a manual ticket, and the audit nests the manual data under `manual` (Security M-2); the duplicate check answers ids and codes only with `ticket:read` (L-1); the assistant's operation classes (L-3); `auth`'s own text per forbidden prefix (L-4); **no name on manual aliases**, search through the registries' ids (L-5); `reason_text` only in the ticket's detail (L-6); every `manual_tickets` query filtered by the ticket's company (I-3); at most 5 trailer plates (I-4); no plate, reason text or document in a log (I-6). The open questions are now numbered by the PO: Q-20 and Q-16 (manual); Q-14 (manual) is still open.
- **Spec:** `docs/product/features/manual-ticket.md` (AC-1..AC-26, Slices, Checks against the modules, Contradiction 1). **User decisions:** Q-1..Q-13 (manual), 2026-12-15 (summarised in Context). **Screens:** `frontend/docs/design/screens/weighing/ticket-manual-form.md` and `ticket-manual.md` (branch `agent/ux-manual`); D7.3 and D11 settle the two contract points raised from them (the 60 t confirmation, and who finds the duplicate).
- **Docs read:** `backend/CLAUDE.md`, `backend/docs/production-data.md`, `backend/docs/database.md`, `backend/docs/authorization.md`, `backend/app/docs/middleware.md` (rate limits), `backend/assistant-operations.txt`; `backend/crates/weighing/CLAUDE.md`, `docs/tickets.md`, `docs/linking.md`, `docs/stock.md`, `docs/integration.md`, `docs/corrections.md`, `docs/scale-removals.md`, `docs/scales-and-import.md`; `crates/weighing/migrations/*`; `infra/database/queries.rs`, `ticket_repository.rs`, `scale_repository.rs`, `company_data_repository.rs`, `ticket_alerts.rs`, `export/mod.rs`; `usecases/ticket/register.rs`, `update.rs`, `report_presence.rs`; B2/B3 on `agent/int-scale` and `agent/rel-scale` (migrations `20261213120000`, `20261214120000`, `20261215120000`; `redo.rs`, `scale_repository.rs` `auto_reversal_volumes` and `set_auto_reversal`, `ticket_repository.rs` cap lock, `notice_cap`, `presence_first_accepted_at`, `auto_reversals_between`, `awaiting_alerts`, `redo_candidates`), read with `git show`; `crates/auth/docs/integration-keys.md` (B11); `crates/party/docs/partners.md` (search); `crates/inventory/docs/products-and-harvests.md`, `tickets-and-purchases.md`, `integration.md`; `finance::find_harvests_with_closing_in_force`; ADR 0045 (period close, branch `agent/arch-close`).

## Context

### The user's decisions (2026-12-15)

| Q | Decision |
|---|---|
| Q-1 | Gross and tare required; the 2nd weighing date and time required; the 1st optional, defaulting to the 2nd; no date in the future |
| Q-2 | Automatic per-company number `M-{n}`, never reused, never equal to a scale code; plus an optional, searchable "Nº do documento de origem" |
| Q-3 | (b) "Uma permissão nova, 'Criar ticket manual', que o dono dá a quem quiser; só pessoas, nunca a chave da balança" |
| Q-4 | Required reason from a list ("Balança fora do ar", "Pesado em outra balança", "Ticket antigo em papel", "Outro" with a text); the attachment in a later slice. Q-14 (manual), answered the same day: the "Outro" text has "10 caracteres no mínimo, 200 no máximo, igual ao 'Não cobrar'" |
| Q-5 | Same list as scale tickets, a "Manual" mark, an origin filter, origin in the export |
| Q-6 | Company discount kinds for manual tickets, created by the user, each optionally marked moisture; kilograms typed, never computed. Q-16 (manual), decided 2026-12-16 (a): managed with `discount_alias:update`; the owner always may |
| Q-7 | Slice 1 warns on save about the same tractor plate, direction and day; slice 4 adds the "Possível duplicado" mark |
| Q-8 | Refused when it falls in a closed harvest. Q-20 (manual), decided 2026-12-16 (a): also a person's correction that changes the date, product or direction, and a person's repost; never the system's reposts |
| Q-9 | 100 t gross cap; confirmation from 60 t inclusive; without the confirmation nothing is written |
| Q-10 | No pesagem avulsa |
| Q-11 | The assistant may create one only when the member has "Criar ticket manual" |
| Q-12 | The refusal alert (#101) goes to the creator if still a member, else to the owners |
| Q-13 | Never a redo pairing |

### Facts from the code

1. `weighing.tickets` has `scale_id UUID NOT NULL REFERENCES weighing.scales`, `external_id TEXT NOT NULL` (unique with `scale_id`, removed tickets included), `scale_code TEXT NOT NULL`, `sent_fingerprint TEXT NOT NULL`.
2. The ticket's product, participants and discounts are child rows whose `alias_id` is `NOT NULL` and references the scale's aliases (`ticket_products.alias_id`, `ticket_participants.alias_id`, `ticket_discounts.alias_id`; the last one is in the primary key `(ticket_id, alias_id)`). Every alias has `scale_id NOT NULL REFERENCES weighing.scales ON DELETE CASCADE`.
3. **Every reader resolves the product, the owner, the buyer, the carrier and moisture through the aliases**: `find_tickets` (carrier), `find_service_tickets` and `search_service_tickets` (owner, product, moisture values), `find_inbound_totals` (product, moisture), `find_refused_own_stock_exits` (product, own stock, customer), the ticket list filters `product_id` and `partner_id`, the search, the stock's completeness check and `TicketStockRequested`'s `product_id`, `owner_id`, `counterparty_id`, the audit's `subject_ids`, the export (`codigos_da_balanca.csv`), and the 2026-11-04 rollout `UPDATE`.
4. **Every scale flow is keyed by a scale the caller names**: the import (`register` looks up `scales.find_by_id(company, scale_id)`), the presence report (same lookup), B2's daily cap and 30-day average (`WHERE t.scale_id = $1`), B2's auto-reversal settings (`PUT /scales/{id}/auto-reversal`), B3's redo candidates (`n.scale_id = o.scale_id`) and person's pairing (`target.scale_id() == old.scale_id()`, else `NotFound`), the alert jobs (grouped per scale, to its responsible), the future B4 external-ids route (per scale).
5. `weighing.scales.responsible_user_id` is `NOT NULL`; scale names are trimmed and required, unique per company among scales not removed (`scales_company_name_key`, partial on `deleted_at IS NULL`).
6. `party` already searches partners by `normalized_name` (`shared_kernel::text::normalize_for_search`), and `inventory` searches products by name (`crates/party/docs/partners.md`, `crates/inventory/docs/products-and-harvests.md`); neither exposes the search to other modules yet.

## Options weighed

| | A. A company "manual scale" whose aliases are created already linked | B. Direct registry links on the ticket, scale fields made optional | C. A separate `manual_tickets` aggregate (own tables, own stock state) |
|---|---|---|---|
| Production migration | additive only: one column on `scales`, two new tables; no existing column changes | `DROP NOT NULL` on `scale_id`, `external_id`, `scale_code`, `sent_fingerprint`, on the three `alias_id` columns, and a new primary key for `ticket_discounts` (its PK contains `alias_id`): **needs the user's approval** and a PK rebuild on a large table | additive |
| Readers (fact 3) | **unchanged**: a manual ticket's aliases are linked, so every join resolves | every reader gets a second path (`COALESCE(alias.partner_id, ticket.partner_id)` or a `UNION`), now and in every future query | every reader gets a `UNION` with the second aggregate; stock, corrections, revert, repost, remove, purge, the jobs and the subscribers are duplicated |
| What a forgotten spot does | **shows** something extra (the manual scale in a list): visible, caught by tests, no money effect | **silently drops** manual tickets from a drying total, a service contract statement, a sobra técnica or an NF-e: money wrong, unseen | same as B, worse |
| Scale flows (fact 4) | out by construction: they look a scale up by id, and the lookup never returns the manual scale (D3) | out (no scale) | out |
| Cost of the hiding | one rule in `ScaleRepository` plus the alias routes, the alert jobs and the export (D3) | none | none |
| "The same structure" (spec) | literal: same aggregate, same usecases, same state machine | same aggregate, two shapes of child rows | two aggregates |

**Decision: A.** The asymmetry decides it: in A a missed filter shows a stray "manual scale" somewhere; in B or C a missed path loses manual tickets from finance, fiscal or drying without anyone noticing. A also needs no narrowing migration, and it keeps one aggregate, one state machine and one set of usecases, which is what the user asked ("the same structure", "behave like a scale ticket afterwards").

Rejected also: **D. Aliases with a nullable `scale_id`** (manual aliases belonging to no scale). Same reader benefit as A, but it narrows the three alias tables (`DROP NOT NULL`, and every unique key `(scale_id, ...)` stops guarding the `NULL` rows) and needs the user's approval; A gets the same with an additive row.

## Decision

### D1. The model

1. **The manual scale.** `weighing.scales` gets `kind` (`scale` | `manual`, default `scale`). A company has at most one `manual` scale, created lazily, inside the transaction of its first manual ticket or first manual discount kind, with `INSERT ... ON CONFLICT (company_id) WHERE kind = 'manual' DO NOTHING` then `SELECT`. Its fields: `name` = `''` (the empty string: user scale names are required and trimmed, so no user scale can have it, and the existing `scales_company_name_key` never collides), `responsible_user_id` = the user whose action created it (the column is `NOT NULL`; the value is **never read** for a manual scale: no alert addresses it, D3), `deleted_at` always `NULL` (no route reaches it to remove or purge it). `ScaleRepository::manual` and `ensure_manual` rehydrate it as `Scale` with `ScaleKind::Manual` **without** the `ScaleName` validation (its name is `''` by design; `Scale::restore_manual` takes no name), so loading it never fails. The manual scale is an implementation device: it never appears in an API answer, a screen, the export's `balancas.csv`, a log line meant for people, or an audit record's text.
2. **The manual ticket** is a `weighing.tickets` row on the manual scale:
   - `external_id` = `scale_code` = `M-{n}` (D4). The existing unique `(scale_id, external_id)` is a second guard on the number.
   - `sent_fingerprint` = the existing fingerprint function over the ticket as created (the column keeps its meaning, "the data as first registered"); `last_sent_fingerprint` stays `NULL`; neither is ever compared, since no resend reaches a manual ticket.
   - `third_party` = `false`, always (Q-10).
   - `first_weighing_at` = the typed one, or `second_weighing_at` when absent (Q-1).
   - The stock row, corrections, version, `deleted_at`: as any ticket.
3. **Its aliases are created already linked, and carry no name**, in the manual scale, by the manual create and the manual correction only (get or create, `INSERT ... ON CONFLICT` on the existing unique keys, then read). The upsert of a manual alias **never writes `name`** (`name` `NULL`, `normalized_name` `''`), and the ticket's child rows (`ticket_products.name`, `ticket_participants.name`) are written `NULL` for a manual ticket: no copy of a partner's name lands in `weighing` (LGPD minimisation, Security L-5). The screens show `product_name` and `partner_name`, which the responses already carry through the ports, so a renamed partner shows its current name; the search reaches manual tickets by name through the registries (D9).

| Choice on the form | Alias in the manual scale |
|---|---|
| Product P | `product_aliases`: `external_id` = `P` (UUID text), `product_id` = `P`, `no_stock` = `false`, no name |
| Partner X as role R | `participant_aliases`: `partner_type` = R, `external_id` = `X` (UUID text), `partner_id` = `X`, `own_stock` = `false`, no name |
| "Estoque da companhia" as producer | `participant_aliases`: `partner_type` = `producer`, `external_id` = `own_stock`, `partner_id` `NULL`, `own_stock` = `true`, no name |
| Discount kind K (S2) | the kind **is** a `discount_aliases` row of the manual scale (D6), the one manual alias with a name (a company label, not personal data) |

   A discount row of a manual ticket keeps **no name** (`ticket_discounts.name` `NULL`): it refers to its kind and reads the kind's **current** name, so a renamed kind shows its new name on every ticket, posted ones included (D-19, user 2026-12-16; D6). It keeps instead its **moisture flag as it was when the discount was saved** (D-2; D6).
4. **The manual data** lives in a 1:1 table `weighing.manual_tickets` (`backend/docs/database.md`: data of one kind of row goes in its own table): `number`, `reason`, `reason_text`, `source_document` and its search key, `created_by_user_id`, `via_assistant`. A ticket is manual exactly when its scale is the manual scale; the repository writes the `manual_tickets` row in the same transaction as the ticket, and a test guards the equivalence (D15). **Every query that reads `manual_tickets` reaches it through `weighing.tickets t` filtered by `t.company_id`** (`JOIN weighing.tickets t ON t.id = m.ticket_id AND t.company_id = $company`), never by `m.company_id` alone (Security I-3).
5. **In the entity:** `Scale` gets `kind: ScaleKind { Scale, Manual }`. `Ticket` gets `origin: TicketOrigin`, `Scale` or `Manual(ManualTicketData { number, reason: ManualReason, source_document: Option<SourceDocument>, created_by_user_id, via_assistant })`, loaded by the repository with a `LEFT JOIN weighing.manual_tickets`. `ManualReason` is `ScaleDown`, `OtherScale`, `PaperTicket`, or `Other(text)`.

### D2. Every alias-based read includes manual tickets, with no change

Because the manual aliases are linked, each reader of fact 3 returns manual tickets exactly as it returns a linked scale ticket. **None of these queries changes**, except the moisture reading of S2 (D6: `COALESCE(d.moisture, da.moisture)`, so a scale discount still reads its code's current mark and a manual one its stored flag); D15 lists the tests that prove each one.

| Reader | What a manual ticket gives |
|---|---|
| `find_tickets` (finance, fiscal) | `scale_code` = `M-{n}`, the carrier partner, the plates, the weights: the NF-e and freights work unchanged |
| `find_service_tickets`, `search_service_tickets` (finance, #84) | `owner_id` (or `None` for own stock), `product_id`, `stock_status`, `stock_movement_id`, and `moisture_values` from the discounts whose **stored** flag is moisture (S2, D6) |
| `find_inbound_totals` (drying) | counted in `final_kg`, and in `final_kg_with_moisture` when a discount whose **stored** flag is moisture has kilograms above 0 (S2, D6) |
| `find_refused_own_stock_exits` (finance, sobra técnica) | an own-stock outbound manual ticket refused with `insufficient_stock` is part of the closing's sobra, and `RepostSurplusTicketsUseCase` reposts it |
| Stock completeness, `TicketStockRequested` | always complete at creation: `Requested` (or `Skipped` for a final weight of 0), never `AwaitingLinks` (AC-2) |
| `GET /tickets` filters `product_id`, `partner_id` (+ `partner_type`), `stock_status`, `corrected`, `negative_balance`, `direction`, period | work unchanged |
| Audit `subject_ids` | the partners linked to the ticket's aliases: known at creation (AC-20) |
| `request_stock` job, `repost_due`, `apply_stock_result`, the `inventory` answer subscribers | unchanged; a manual ticket is an ordinary ticket to them |

`inventory`, `finance`, `fiscal`, `drying` and `data_export` change nothing in these reads (`data_export` reads `weighing::export_company`, D10).

### D3. Keeping manual tickets out of every scale flow

**The rule (DBA M1):** every `ScaleRepository` method **except `manual` and `ensure_manual`** filters `kind = 'scale'`, today's and any added later. Today that is `fetch`, `find_by_id`, `find_any`, `find_many`, `list` and its count, `name_taken`, `last_tickets`, `has_tickets`, `save`, `purge`, and B2's `auto_reversal_volumes` and `set_auto_reversal` (on `agent/rel-scale`). `register` has nothing to filter: its `INSERT` leaves `kind` out and takes the column's default `'scale'`, so a scale registered through the routes is always physical. So every path that takes a `scale_id` from outside answers 404 for the manual scale's id, through the code that already answers 404 for an unknown scale. Only the manual usecases call `manual` and `ensure_manual`.

**Raw SQL on `weighing.scales` outside `ScaleRepository`**, each classified:

| Where | Classification |
|---|---|
| `company_data_repository::count` (the `"scales": n` of the company-purge audit) | **gets the filter** (`AND kind = 'scale'`): the owner is told how many scales he purges, not a device |
| `ticket_repository`, the cap lock `SELECT id FROM weighing.scales ... FOR UPDATE` (~1075 on `rel-scale`) and `notice_cap` `UPDATE ... auto_cap_notified_at` (~1112) | **gets the filter** (a manual scale id makes the lock find no row, which already answers `Conflict`): its `scale_id` comes from an episode, which only a physical scale's presence report or resend opens, so the filter changes nothing today and keeps a future caller safe |
| `ticket_repository`, `presence_first_accepted_at` `UPDATE` (~785) | **safe without a filter**: reached only from `ReportScalePresenceUseCase` after `find_by_id`, which already refused the manual scale |
| `ticket_repository::auto_reversals_between`, the daily summary's `JOIN weighing.scales s` (~2278) | **gets `AND s.kind = 'scale'`**: rows come from automatic episodes, which never exist for a manual ticket; the filter keeps the summary's recipient (the scale's responsible) from ever being the manual scale's nominal one |
| `ticket_repository::awaiting_alerts` (hourly alert, ~2526) | **gets `AND s.kind = 'scale'`**: a manual ticket that ever reaches `AwaitingLinks` (its product or partner purged, then reposted) never alerts the manual scale's nominal responsible (AC-2) |
| `ticket_alerts.rs:240`, the header of a held alert (`SELECT company_id, name, responsible_user_id ... WHERE id = $1`) | **safe without a filter**: held alert rows are written only in the import's path (`immediate` mode), which never runs for a manual ticket; a filter would turn a missing row into a `fetch_one` error |
| The import's alias upserts (`... WHERE scale_id = $1 AND external_id = ...`) | **safe**: keyed by the import's `scale_id`, which `find_by_id` already checked |
| Export `balancas.csv` (`FROM weighing.scales`) and the "has scales" `EXISTS` | `balancas.csv` **gets the filter**; the `EXISTS` stays unfiltered on purpose (a company with only manual tickets gets its `balanca/` files, D10) |

A new raw query on `weighing.scales` either filters `kind = 'scale'` or says in the topic file why it is safe.

**The aliases (DBA M2).** The kind filter goes in the **alias routes** only: the list and its count of `/participant-aliases`, `/product-aliases` and `/discount-aliases` join `weighing.scales s ... AND s.kind = 'scale'`, and their route usecases' get and update load the alias with a new `find_scale_alias` (the same query with the join), so a manual alias is not listed and its `GET` or `PATCH` is 404: it can never be relinked or marked from the scale screens. The repositories' `find_by_id` and `find_many`, which the ticket reads and the correction use, **stay unfiltered**: a ticket must read its own manual aliases. A **scale ticket's correction is already safe**: it refuses any alias whose `scale_id` differs from the ticket's (`NotFound`, the existing equality guard in `docs/corrections.md`), so it can never pick a manual alias; a manual ticket's correction takes registry ids, never alias ids (D12).

**The flows, as a result:**

| Flow | Answer |
|---|---|
| Import `POST /tickets` with the manual scale's id (even by an owner, who has `ticket:create`) | 404 `not_found`; `RegisterTicketUseCase` also checks `scale.kind() == Scale` (defence in depth) |
| Presence report `PUT /scales/{id}/tickets/{external_id}/presence` | 404 `not_found` |
| Scale CRUD, `last_ticket_at`, the scale program, B2's `PUT /scales/{id}/auto-reversal` | not listed; 404 |
| Scale removals B1/B2/B3 (episodes, review, reasons, daily cap, 30-day average, auto-reversal summaries) | episodes open only through the presence report or the scale's resend, both refused; the cap and the average count per physical `scale_id`, so manual tickets never count |
| Redo pairing (B3) | automatic candidates are `n.scale_id = o.scale_id`; the person's pairing refuses a target of another scale (404). **Added:** `scale_redo_target=true` excludes tickets of the manual scale (Q-13) |
| B4 external-ids route (not built) | 404, through the same lookup |
| Awaiting-link alerts | `immediate` is decided only in the import's path; `hourly` and the dispatch filter `kind` (table above) |

### D4. The number and its concurrency

- New table `weighing.manual_ticket_counters (company_id PK, last_number BIGINT NOT NULL CHECK (last_number > 0))`. The create takes the next number in its own transaction with `INSERT INTO weighing.manual_ticket_counters (company_id, last_number) VALUES ($1, 1) ON CONFLICT (company_id) DO UPDATE SET last_number = manual_ticket_counters.last_number + 1 RETURNING last_number`.
- The upsert holds the company's counter row lock until commit: concurrent creates in one company number one after the other; other companies are not touched. A create that fails rolls the increment back, so no number is skipped by a failure; a committed number is never given again, also after its ticket is purged (the counter only grows): "never reused" (Q-2).
- `manual_tickets` has unique `(company_id, number)`, and the ticket's `(scale_id, external_id)` is unique: two guards.
- **Lock order** in the create transaction: (1) `ensure_manual` scale; (2) the counter; (3) the aliases, sorted by (table, `partner_type`, `external_id`); (4) the ticket and its rows. The manual correction takes (3) and (4) only, never the counter.
- **Display:** `M-{n}`, no padding. "Never equal to a scale code": a scale code is free text the system cannot refuse; the prefix keeps them apart as long as no scale ticket has a code of the form `M-<digits>`. **Pre-deploy read-only check** (DBA L2), off-peak, with a timeout: `SET statement_timeout = '30s'; SELECT count(*) FROM weighing.tickets WHERE scale_code ~* '^M-[0-9]+$';` must be 0; if not, the Maestro tells the user before S1 ships. Even then, the list shows the "Manual" mark and the origin.

### D5. The permission

- New permission **`manual_ticket:create`** ("Criar ticket manual"), in `weighing::PERMISSIONS`; `resource:action` with the standard action `create`.
- **Owner-granted (Security M-1, the user's decision Q-3 (b): "que o dono dá a quem quiser"):** added to `shared_kernel::value_objects::OWNER_GRANTED_PERMISSIONS`, so `party` refuses a non-owner who grants it to a member (`auth` also refuses owner-granted permissions on keys).
- **People only, three locks:**
  1. `KEY_FORBIDDEN_PERMISSION_PREFIXES` gains `"manual_ticket:"`. `auth` refuses it on a key's `register` and `update` with **its own text per prefix** (Security L-4): today's "Chaves de integração não acessam câmeras nem gravações." for `camera:` and `camera_recording:`, and **"Chaves de integração não criam ticket manual."** for `manual_ticket:`. That is a code change in `auth` (the prefix list becomes prefix → message) and a doc change in B11 (`crates/auth/docs/integration-keys.md`) and in `backend/docs/authorization.md`.
  2. `RegisterManualTicketUseCase` starts with `actor.require("manual_ticket:create")?` and then requires a user (`actor.user_id()`, else `UseCaseError::Forbidden`), as `UpdateTicketUseCase` does: an integration key gets 403 even with `ticket:create` (AC-6), and `System` never creates one.
  3. `ticket:create` keeps meaning the scale app's import and presence report; it never opens the manual create.
- The owner has it. It is not in the assistant's `NEVER_GRANTED`: an assistant connection with full scope acts as the member, so it may create a manual ticket exactly when the member has the permission (Q-11), and `via_assistant` records it. Until the assistant's tool and its preview exist, the operation is **closed** to the assistant (D14).
- Correct, revert, repost, remove: `ticket:update` / `ticket:delete` as for any ticket (AC-14, AC-15). Read: `ticket:read`.
- The discount kinds: `discount_alias:update` for the writes, the owner always (Q-16 (manual), decided (a); D6).

### D6. Manual discount kinds (S2)

- A kind is a **`discount_aliases` row of the manual scale**: `external_id` = the row's own id as text (stable, meaningless), `name` required (3 to 60 characters, trimmed, no control characters), `normalized_name` as today, `moisture` the kind's **current** mark. `ticket_discounts.alias_id` points to it.
- **Name: always the current one (D-19, user 2026-12-16).** A manual ticket's discount stores no name (`ticket_discounts.name` `NULL`); every read (the ticket's answers, the audit's ticket JSON, the export's `descontos_dos_tickets.csv`) takes the kind's current name (`COALESCE(d.name, da.name)`). Renaming a kind shows the new name on every ticket that uses it, posted ones included. A scale discount keeps the name it came with, as today.
- **Moisture: as it was when the discount was saved (D-2, user 2026-12-16).** New nullable column `weighing.ticket_discounts.moisture BOOLEAN` (S2's migration, D13): **`true`/`false` on every manual discount** (and, from revision 13, on every scale discount written from then on, D16; the scale discounts written before stay `NULL` until D16's backfill), the kind's mark at the moment the discount row is written. Who writes it:
  - the create: each discount takes its kind's current mark;
  - a correction that sends `discounts`: a discount whose kind was already on the ticket keeps its stored flag (its kilograms, measured value or percentage may change, the flag does not); a discount of a kind new on the ticket takes the kind's current mark; a removed one goes with its row.
  - Changing a kind's mark never touches a saved discount: it affects only discounts saved afterwards.
- **Reads use the stored flag.** `find_inbound_totals` (`final_kg_with_moisture`) and `find_service_tickets`/`search_service_tickets` (`moisture_values`) read `COALESCE(d.moisture, da.moisture)`: the stored flag when there is one (every manual discount, and every scale discount from D16 on), the code's current mark only for an old scale discount not yet backfilled (D16). That is the only change to those queries (D2). The ticket's answers carry each discount's `moisture` (the same `COALESCE`); the audit's ticket JSON and `descontos_dos_tickets.csv` (a new column "Umidade", "Sim" or empty, from the same `COALESCE`) carry it too.
- **Unique name per company**, compared by `normalized_name`: checked by the usecase while it holds the manual scale row with **`SELECT ... FOR NO KEY UPDATE`** (DBA M3; it serialises the kinds' writers without blocking the `FOR KEY SHARE` that the new alias rows' foreign key takes on `weighing.scales`), taken by every create, rename and delete of a kind; 409 `manual_discount_kind_name_in_use` "Já existe um tipo de desconto com este nome.". No new index.
- **Usecases** (`ManualDiscountKind`): `list` / `get`; `register` (name, `moisture`); `update` (name, `moisture`); `remove` (hard delete, only when no ticket uses it). Users only. Renaming shows the new name everywhere (above); changing `moisture` applies only to discounts saved afterwards (above). `list` and `get` answer a read field **`in_use: bool`**: whether any ticket's discount (removed tickets included, since the foreign key still holds them) uses the kind (`EXISTS (SELECT 1 FROM weighing.ticket_discounts WHERE alias_id = k.id)`, through the existing `ticket_discounts_alias_idx`); the screen uses it to offer or hide "Remover", and the server still checks on `remove`.
- **The delete race (DBA M3).** The usecase checks "no ticket uses it", then deletes; a manual create or correction may commit a discount with that kind in between. The database's `ticket_discounts_alias_id_fkey` then decides, and the repositories map its violation: on the **kind's delete** (a `ticket_discounts` row now references it) to 422 `manual_discount_kind_in_use` "Este tipo de desconto está em tickets e não pode ser removido." (the same code and text as the usecase's own check); on a **manual create or correction** (the kind was deleted first) to 404 `not_found` on `discounts`.
- **Routes:** `GET /manual-discount-kinds` (ordered by `normalized_name, id`; `search`, `moisture`), `GET /manual-discount-kinds/{id}`, `POST /manual-discount-kinds`, `PATCH /manual-discount-kinds/{id}`, `DELETE /manual-discount-kinds/{id}`. A kind of another company, or a scale's discount alias id, is 404.
- **Permissions (Q-16 (manual), decided 2026-12-16, option (a)):** `register`, `update` and `remove` take the owner or `discount_alias:update`, the permission that already marks a scale's discount code as moisture (the same power: deciding what counts as moisture for drying and the fee); users only, an integration key gets 403. `list` and `get` take the owner, `manual_ticket:create`, `ticket:read` or `discount_alias:read`, since whoever creates a manual ticket must pick a kind. No new permission.
- **On a manual ticket:** `discounts` is a list of `{ kind_id, weight_kg, measured_value?, discount_percentage? }`, with today's rules of `Discount` (up to 3 decimals, never computed; sum not above the net weight; at most one per kind). **Only on an inbound ticket**: an outbound one with discounts is 422 `invalid` on `discounts` ("Ticket de saída não tem desconto.").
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

- `partners`: every role optional except the producer, which is either `partners.producer` (a partner) or `own_stock: true` (shown as **"Estoque da companhia"**, Q-17 (manual), decided 2026-12-16; the user extended it the same day to the whole system, scale tickets and prints included, replacing "Estoque próprio" everywhere), never both and never neither (422 `invalid` on `partners.producer`: "Escolha o produtor ou o estoque da companhia."). Roles `broker`, `employee`, `supplier` do not exist here (400, unknown field). Each partner must exist in the company (`PartnerDirectory::exists`, else 404 `not_found`). **The pickers (Q-18 (manual), decided 2026-12-16):** the producer and participant search of the form hides the partners whose types are **all** among `broker`, `employee` and `supplier` (none of them is a ticket role); the hiding is a rule of the screen's search over `party`'s partner list, and the create's existence check is unchanged. A partner with several types, some of them ticket roles and some not, **is shown** (Q-21 (manual), decided by the user 2026-12-16, option (a)): only a partner whose types are all `broker`, `employee` or `supplier` is hidden.
- `product_id`: required; must exist (`ProductCatalog`, 404 `not_found`) and be measured in kilograms (422 `product_not_in_kilograms`, with this usecase's own text "O ticket só aceita produto medido em quilos.", AC-3).
- `harvest_id`: optional; a harvest of the company (`HarvestCatalog::exists`, 404). Allowed in both directions today, as `repost` allows; when #99 is built, an outbound ticket loses it as every outbound ticket does.
- `reason`: `scale_down` ("Balança fora do ar"), `other_scale` ("Pesado em outra balança"), `paper_ticket` ("Ticket antigo em papel"), `other` ("Outro"). Absent: 422 `invalid` on `reason` "Escolha o motivo.". `reason_text` only with `other` and required with it, under the **"Não cobrar" reason rule** (ADR 0042 D2.4: required, trimmed, no control character) with the user's bounds (Q-14 (manual)): trimmed first, then counted in characters (Unicode scalar values, Rust `chars().count()`, the same count as Postgres `char_length`), from **`MANUAL_REASON_OTHER_MIN_CHARS = 10`** to **`MANUAL_REASON_OTHER_MAX_CHARS = 200`**; a control character (a line break included) is refused, as in "Não cobrar". 422 `invalid` on `reason_text`: "Explique o motivo." (absent or blank) / "Use pelo menos 10 caracteres." / "Use no máximo 200 caracteres." / "O motivo não pode ter quebra de linha nem caracteres de controle." With another reason, 422 `invalid` on `reason_text`. The two constants live in `weighing`'s enterprise layer and are used by the value object and its tests; the frontend's `MANUAL_REASON_OTHER_MIN` (and its maximum) mirror them, and the screen's field is single-line or drops line breaks (the screen spec shows a `Textarea`: the designer adjusts it).
- `source_document`: optional; trimmed, **at most 60 characters** (Q-19 (manual), decided 2026-12-16; counted in characters after trimming), no control characters (422 `invalid` on `source_document`: "Use no máximo 60 caracteres."); blank is absent. The migration's `CHECK` stays at `<= 200` as approved: the value object is the rule, the `CHECK` only a wider safety net. Stored as typed, plus `source_document_key` (letters and digits only, lowercase, accents removed). The `SourceDocument` value object refuses a document whose key comes out empty (only punctuation or spaces, such as `"--/--"`): 422 `invalid` on `source_document`, "Informe o número do documento com letras ou números.". So the key is never empty, and the `CHECK` of D13 is only the safety net.
- Plates: today's `Plate` (letters and digits, uppercase; blank absent). **At most 5 trailer plates** (Security I-4): a sixth is 422 `invalid` on `trailer_plates` ("Informe no máximo 5 placas da carreta."), on the create and the manual correction. A 422 on a plate never echoes the value in its message.

#### D7.2 Checks, in this order (the first failure answers; nothing is written)

1. Permission and user (D5).
2. Shape and value objects: required fields, plates, reason, document, the producer rule, discounts' shape.
3. Weights and times: `tare_weight_kg > 0`; `gross_weight_kg >= tare_weight_kg`; **`gross_weight_kg <= 100000`** (422 `invalid` on `gross_weight_kg` "O peso bruto não pode passar de 100.000 kg."); `second_weighing_at <= now` and `first_weighing_at <= now` (422 `invalid` on the field: "A data da pesagem não pode ser depois de agora."); first not after second; discounts not above the net weight.
4. **The 60 t confirmation** (D7.3).
5. The registries: product, partners, harvest (404 / 422 above).
6. **Closed harvest** (D8): 422 `manual_ticket_harvest_closed`.
7. Write (D7.4).

#### D7.3 The 60 t confirmation (contract point 1)

- Request field **`weight_confirmed: bool`**, optional, default `false`, on `POST /manual-tickets` and on `PATCH /tickets/{id}` of a manual ticket.
- **Create:** when `gross_weight_kg >= 60000` (inclusive) and `weight_confirmed` is not `true`, the API answers **422 `weight_confirmation_required`**, `field` `gross_weight_kg`, message "Confirme o peso bruto: é de 60.000 kg ou mais." and writes nothing (Q-9). Below 60.000 kg the field is ignored. Above 100.000 kg it is `invalid` whatever the field says (check 3 comes first).
- **Correct:** the same 422 only when `gross_weight_kg` is among the fields the correction changes and the new value is `>= 60000`; a correction that leaves the gross weight alone never needs it (the screens' Q-M6). The 100 t cap applies to a manual ticket's corrected gross weight too.
- The code is generic on purpose (`weight_confirmation_required`): #117 will need the same confirmation (from 80 t) on the correction of scale tickets, and reuses the code and the field with its own threshold.
- The constants `MANUAL_GROSS_CONFIRM_FROM_KG = 60000` and `MANUAL_GROSS_MAX_KG = 100000` live in the enterprise layer.
- Not stored: the confirmation is a gate; the audit record of the create or correction holds the weight.

#### D7.4 What is written, in one transaction

The manual scale (if missing), the number, the aliases, `weighing.tickets` (D1.2), `ticket_products`, `ticket_participants`, `ticket_discounts`, `manual_tickets` (`created_by_user_id` = the user; `via_assistant` = the actor has an assistant connection), `ticket_stock` through `register`'s check: `Requested` with `TicketStockRequested` in the outbox (`kind`, `product_id`, `owner_id` (`None` for own stock), `counterparty_id` (the customer on an outbound ticket), `harvest_id`, `quantity_grams` = the final weight, `occurred_at` = `second_weighing_at`), or `Skipped` for a final weight of 0. One `ActionPerformed` `weighing.ticket.register_manual` (D13a). Answer: 201 with the ticket (D9).

**Logs (Security I-6):** the create, the duplicate check and the correction never log a plate, `reason_text`, `source_document` or a name; they log ids, the outcome and counts only.

### D8. Closed harvest (Q-8) and the month close

- New `weighing` port **`ClosedHarvests`**: `closed(company_id, product_id, harvest_id: Option<Uuid>, on: NaiveDate) -> Result<Option<HarvestRef { id, name }>, _>`: with a `harvest_id`, that harvest if it has a closing in force; without, the first harvest of the product's crop whose period contains `on` (the 2nd weighing's date in Brasília time) that has a closing in force. `app` implements it with a new `inventory` public query `find_harvests_on(company_id, product_id, on) -> Vec<HarvestSummary>` and the existing `finance::find_harvests_with_closing_in_force`.
- Refusal: 422 **`manual_ticket_harvest_closed`** "A safra {safra} está fechada. Um dono precisa reabrir a safra para lançar um ticket nela." (AC-10; one text for everyone, whoever the caller is, 15 (c), user 2026-12-16).
- **Where it applies** (Q-8; Q-20 (manual), decided by the user 2026-12-16, option (a), `docs/delivery/decisions.md`): the create; **a person's correction of a manual ticket that changes `second_weighing_at`, the product or the direction** (checked on the ticket as it will be after the correction: its new date, product and harvest choice); and **a person's repost of a manual ticket** (`POST /tickets/{id}/repost`, with the harvest it will be posted in: the one the request names, or the ticket's choice, or the one containing the date). All three answer the same 422 `manual_ticket_harvest_closed` with the creation's text and write nothing. One shared check, `ensure_harvest_open`, is called by `RegisterManualTicketUseCase`, by `UpdateTicketUseCase` (the manual changes path) and by `RepostTicketUseCase` (only for a person's repost of a manual ticket); a scale ticket is never checked.
- **Never on the system's reposts:** `RepostSurplusTicketsUseCase` (the sobra técnica, which by definition names the closed harvest), the rollout's `RepostDueTicketsUseCase`, and `request_stock` do not call the check: a closing never blocks them (Q-C of 2026-11-04). A correction that changes nothing of the three fields (a plate, the driver, the document) is never checked.
- A harvest closed between the check and the commit lets the ticket in, as it lets a scale ticket in (ADR 0032 D8 accepted that race).
- **Month close (ADR 0045, not built):** `inventory` will refuse a ticket dated in a closed month with `period_closed`, which reaches a manual ticket like any other. The create should also refuse it up front through ADR 0045's `weighing::ClosedPeriods` port; that is a line in ADR 0045's weighing slice.

### D9. Reading a manual ticket

- **Every route answering one ticket** (`GET /tickets/{id}`, the create, the correction, repost, revert, the review decisions): new `origin` (`scale` | `manual`) and `manual` (`null` for a scale ticket; for a manual one `{ number, reason, reason_text, source_document, created_by_user_id, created_by_name, via_assistant }`; `created_by_name` through `MembershipDirectory::names`, `null` for a user no longer a member).
- **The list** (`GET /tickets`, Security L-6) carries `origin` and `manual` reduced to `{ number, reason, source_document }` (the row shows "Doc. n"): **`reason_text` never goes in the list**, only in the one-ticket answers above.
- For a manual ticket `scale_id`, `scale_name`, `scale_responsible_user_id` and `scale_responsible_name` are `null` (**`scale_id` becomes nullable in the OpenAPI**), and the product's and participants' alias `external_id` and `name` are `null`. `scale_code` and `external_id` carry `M-{n}`. Every existing ticket answers `origin: "scale"`, `manual: null` and its data unchanged (AC-24).
- **List filters (DBA L4, S3).** The list query adds `JOIN weighing.scales s ON s.id = t.scale_id` for the kind. It does not read the names through this join: on `rel-scale`, the views take the scales' names from `find_many`, which filters `kind = 'scale'` (D3), so a manual ticket's scale fields come out `null`. `origin=manual` → `s.kind = 'manual'`; `origin=scale` → `s.kind = 'scale'`; absent → both. `scale_id=X` adds `s.kind = 'scale'`, so the manual scale's id returns nothing. `scale_id=<a scale>` never returns a manual ticket (AC-16).
- **Search.** As today (code, scale id, plate, names through the scale aliases), plus: `manual_tickets.source_document_key` matched with the search text normalized the same way; a search of digits only also matches the number **exactly**, `m.number = $n` with the digits parsed as a `BIGINT` (`12` finds `M-12`, never `M-120`; digits beyond the `BIGINT` range match no number), and `M-12` matches `scale_code`. **By name, for manual tickets (Security L-5, the reviewer's preferred option):** when the company has a manual scale and the search is not blank, the usecase asks `PartnerDirectory::search_ids(company_id, text, 200)` and `ProductCatalog::search_ids(company_id, text, 200)` (new port methods; `app` implements them with new public queries `party::search_partner_ids` and `inventory::search_product_ids`), and a manual ticket matches when one of its manual aliases is linked to a returned id. Both queries follow the same rules (DBA S1, Security N-1, N-2):
  - they match the **name only** (`normalized_name` of the partner or product), never a document, a phone or any other field;
  - the term goes through `shared_kernel::text::normalize_for_search`, and an empty result (a blank or punctuation-only term) answers `[]` without querying;
  - `%`, `_` and `\` in the term are escaped in the `LIKE` pattern (`ESCAPE '\'`), and every value is a bind parameter;
  - they filter by the actor's `company_id`;
  - they **keep soft-removed partners and products** (no `deleted_at` filter), so a manual ticket of a removed partner is still found by name, as a scale ticket is through its alias;
  - `ORDER BY normalized_name, id LIMIT 200`, so which 200 come back is stable. A term matching more than 200 partners or products finds the manual tickets of the first 200 only, a limit stated in the topic file (a 3-letter term is the realistic case; the screens' search is for narrowing). The fallback (names on manual aliases) is not used.

### D10. Export (`export_company`, AC-21)

- `balancas.csv`: the manual scale is left out.
- `tickets.csv`: new columns at the end, "Origem" (`Balança` / `Manual`), "Número manual" (`M-{n}` or empty), "Motivo do ticket manual" (the reason's words; "Outro: {texto}"), "Nº do documento de origem", "Lançado por" (the user's id, as `correcoes_dos_tickets.csv` carries the corrector's). For a manual ticket the scale column is empty.
- `codigos_da_balanca.csv`: keeps the manual scale's aliases (so each `alias_id` of `participantes_dos_tickets.csv` and `descontos_dos_tickets.csv` resolves to its partner, product, own-stock mark and moisture mark), with "Ticket manual" in the scale column and empty names; the manual discount kinds are there with their name and moisture mark.
- The export reads `manual_tickets` through the company's tickets (D1.4). A company with only manual tickets gets its `balanca/` files: the existing "has scales" `EXISTS` is true once the manual scale exists.

### D11. The duplicate warning (Q-7, contract point 2)

**Decision: (b), the API finds the match**, in a check endpoint the form calls before saving, never through the list. Reasons: the clerk may create manual tickets without `ticket:read`; the server's plate normalization is the one the import uses, so the screen cannot drift from it; S4's "Possível duplicado" mark reuses the same query; the assistant's preview calls the same endpoint.

- **`POST /manual-tickets/duplicate-check`** (POST, so the plate never travels in a URL or an access log), owner or `manual_ticket:create`, users only. Body `{ tractor_plate, direction, second_weighing_at }`. It writes nothing and records no audit.
- **Answer (Security L-1):** `{ "data": { "count": n, "matches": [ { "id", "code", "origin", "second_weighing_at" } ] } }`. `matches` (at most 5, ordered by `second_weighing_at, id`) is present **only when the caller can also read tickets** (owner or `ticket:read`); otherwise the answer is `{ "data": { "count": n } }` and the screen warns "Já existe um ticket com a placa {placa} neste dia. Confira se não é o mesmo caminhão." without a code. With matches, the screen uses AC-26's text with the first code. The answer never echoes a plate or a name; the screen shows the plate the person typed. `count` is 0 when the plate is absent or blank (tickets without a plate get no warning).
- **Match:** tickets of the company with **`t.deleted_at IS NULL`** (DBA L3: "not removed" means exactly that; a ticket held by a scale-removal episode is not removed and still counts, since the truck may still be the same; any other reading is the user's call), scale or manual, the same `direction`, `t.tractor_plate = $plate` where `$plate` is the body's plate through `Plate` (letters and digits only, uppercase, the same normalization the stored plates went through, so the comparison is exact), and `second_weighing_at` in the same Brasília day (`>= ($day::timestamp AT TIME ZONE 'America/Sao_Paulo')` and `< (($day + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo')`), through the existing `tickets_company_second_weighing_idx`. Trailer plates are not compared.
- **One query:** the matches and the count come from a single `SELECT t.id, t.scale_code, ..., count(*) OVER () AS total ... ORDER BY t.second_weighing_at, t.id LIMIT 5`; `count` is the first row's `total` (0 with no row). When the caller has no `ticket:read`, the usecase drops the rows and answers `count` only.
- **Invalid input:** a plate above 200 characters or a bad direction or time is 422 `invalid` on the field, whose message never contains the value.
- **Rate limit:** 60 calls per minute per user (`app`'s rate limit per user, `backend/app/docs/middleware.md` item 12), above which 429 `too_many_requests`, so the endpoint cannot be used to sweep plates.
- **Not blocking:** `POST /manual-tickets` never refuses for a duplicate and has no duplicate flag. A correction never warns (spec).
- **S4 (later):** the mark is a new table (`weighing.ticket_duplicate_flags`) filled by the import when a scale ticket arrives matching a manual one with the same query; designed with S4.

### D12. Afterwards: correct, revert, repost, remove, purge, purges

- **Correction (`PATCH /tickets/{id}`, AC-14):** same usecase, rules, reason, "Corrigido", `ticket_in_stock`. For a **manual** ticket the body carries **registry ids**: `product_id`, `partners` (as in D7.1, each role a partner id or `null`), `own_stock`, `discounts` (each `kind_id`, S2), `source_document`, `trailer_plates` (at most 5), `weight_confirmed` (D7.3); the usecase resolves them to manual aliases (D1.3, no names written) and the existing alias-based change logic runs unchanged. Refused on a manual ticket with 422 `invalid` on the field: `scale_code` ("O número do ticket manual não muda."), `third_party` ("Ticket manual não é pesagem avulsa.", Q-10), `product` and `participants` with alias ids ("Escolha o produto e os participantes do cadastro."). Refused on a scale ticket with 422 `invalid`: `product_id`, `partners`, `own_stock`, `source_document`, `weight_confirmed`. The creation's `reason` never changes. The changed-fields list names `source_document` when it changes.
- **Closed harvest on the correction and the repost (Q-20 (manual), decided (a)):** a person's correction of a manual ticket that changes the date, the product or the direction, and a person's repost of a manual ticket, are refused in a closed harvest with 422 `manual_ticket_harvest_closed` (D8); the system's reposts never are.
- **Revert, repost, remove, purge (AC-15):** unchanged usecases and errors, except the closed-harvest check above on a person's repost of a manual ticket. A purge frees `M-{n}` as an `external_id` but the counter never gives it again (D4). `manual_tickets` goes with the ticket (`ON DELETE CASCADE`).
- **`PartnerPurged` (DBA L5):** unchanged: one `UPDATE` unlinks every participant alias of the partner, the manual ones included. Manual aliases hold no name (D1.3), so there is nothing to erase and no second statement. The manual tickets of that partner then show "Parceiro removido" and, if reposted, wait in `AwaitingLinks` without alerts until corrected.
- **`ProductPurged`:** unlinks, manual aliases included (unchanged code).
- **`CompanyPurged`:** also deletes `weighing.manual_ticket_counters` of the company (`manual_tickets` goes by cascade; the manual scale and its aliases with the company's scales). The purge order in `company_data_repository` gains the counters.
- **#101 (refusal alert, not built):** for a manual ticket the recipient is `manual_tickets.created_by_user_id` if still a member, else the owners (Q-12); the text names "Ticket manual M-{n}" instead of the scale.

### D13. Migration (weighing, additive only)

One migration, after `int-scale`'s `20261215120000`: **`20261216120000_add_manual_tickets`**.

```sql
-- ADR 0049: manual tickets. A company's manual tickets live on one hidden
-- scale of kind 'manual', with aliases created already linked; the manual
-- data in its own 1:1 table, and a per-company counter for the M-{n} number.
-- Additive only: a new column with a constant default on the small table
-- weighing.scales (its check is validated: every existing row takes 'scale'),
-- a partial unique index that holds no existing row (kind = 'manual'), and
-- two new tables. No existing row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.scales
  ADD COLUMN kind TEXT NOT NULL DEFAULT 'scale',
  ADD CONSTRAINT scales_kind_check CHECK (kind IN ('scale', 'manual'));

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
  reason_text         TEXT
    CONSTRAINT manual_tickets_reason_text_length_check CHECK (char_length(reason_text) <= 200),
  source_document     TEXT
    CONSTRAINT manual_tickets_source_document_length_check CHECK (char_length(source_document) <= 200),
  source_document_key TEXT CHECK (source_document_key <> ''),
  created_by_user_id  UUID NOT NULL,
  via_assistant       BOOLEAN NOT NULL DEFAULT false,
  CONSTRAINT manual_tickets_number_key UNIQUE (company_id, number),
  CONSTRAINT manual_tickets_reason_text_check
    CHECK ((reason = 'other') = (reason_text IS NOT NULL)),
  CONSTRAINT manual_tickets_source_document_check
    CHECK ((source_document IS NULL) = (source_document_key IS NULL))
);
```

- `scales_kind_check` is a plain, validated `CHECK` (DBA L1): `weighing.scales` is a tiny table, the scan is instant, and every existing row takes the default `'scale'`, as B1's precedent on this table. The plain `CREATE UNIQUE INDEX` (not `CONCURRENTLY`) indexes zero rows. No column is added to `weighing.tickets` or its child tables, and no large table is scanned or rewritten. The one lock on a large table is brief: creating `manual_tickets` with its foreign key to `weighing.tickets` takes `SHARE ROW EXCLUSIVE` on `weighing.tickets` for the rest of the migration's transaction (it blocks writes to tickets, not reads, and needs no scan, since the new table is empty), bounded by the 5 s `lock_timeout`: on a busy table the migration fails and is retried instead of queueing the system behind it.
- The two length `CHECK`s are named `manual_tickets_reason_text_length_check` and `manual_tickets_source_document_length_check`: left unnamed inline, Postgres would name them `manual_tickets_reason_text_check` and `manual_tickets_source_document_check`, which collide with the table constraints of those names (found in the S1a build, `agent/s1a`). The rules are unchanged.
- No minimum length for `reason_text` in a `CHECK` (DBA L7): the value object enforces the minimum of 10 (Q-14), and the `CHECK` guards only the maximum, as the finance reasons' `CHECK`s do.
- **Down file** (development only): a `DO` block raises an exception when any `weighing.scales` row has `kind = 'manual'` ("manual tickets exist: roll forward"); otherwise it drops `manual_tickets`, `manual_ticket_counters`, `scales_manual_key`, the check and the column.
- **No user approval is needed**: no `NOT NULL` is dropped, no existing value changes, and the only constraints on an existing table are on the new column, whose every existing value is the default the constraint accepts. Pre-deploy read-only checks for the Maestro (both expected 0): `SELECT count(*) FROM weighing.scales WHERE btrim(name) = '';` and the `M-<digits>` check of D4.
- **S2's migration** (`weighing`, after D13's; D6): `ADD COLUMN moisture BOOLEAN` on `weighing.ticket_discounts`, nullable, no default, no `CHECK`:
  ```sql
  SET LOCAL lock_timeout = '5s';
  ALTER TABLE weighing.ticket_discounts ADD COLUMN moisture BOOLEAN;
  ```
  Additive and metadata-only (no rewrite, no scan; every existing row reads `NULL`, which means "a scale discount, read the code's current mark"): a brief `ACCESS EXCLUSIVE` on `ticket_discounts` bounded by the 5 s `lock_timeout`. No existing value changes, so no approval is needed. Its down drops the column (development only). Which rows hold a value is the repository's rule (manual discounts only), guarded by tests, not a cross-table `CHECK`.
- S3 and S4 bring their own migrations.

### D13a. The audit of a manual ticket (Security M-2)

- One function, **`manual_ticket_personal_fields(&Ticket)`** (in `usecases/ticket/mod.rs`, next to today's `personal_fields`), builds the `personal_fields` of **every** record that carries a manual ticket's JSON: `register_manual`, `update`, `remove`, `purge` (and any later one that carries the ticket). It lists `/manual/reason_text`, `/manual/source_document`, `/tractor_plate`, `/trailer_plates/n`, `/participants/n/name`, and each participant's alias `/participants/n/external_id` and `/participants/n/alias_name` when present; for `update` it covers `before` and `after`. The scale ticket's function stays as it is.
- **The stock records are unchanged.** `repost` and `revert` of a manual ticket (and `request_stock`, `apply_stock_result`, the system's reposts) write today's stock record: the stock state only (`stock_json`), no ticket JSON, no `manual`, no `personal_fields` and no `subject_ids`, exactly as for a scale ticket (`docs/integration.md`, Audit). They hold no personal data, so `manual_ticket_personal_fields` does not apply to them; `weighing/docs/manual-tickets.md` says the same.
- The record's ticket JSON nests the manual data **under `manual`**, as the response does: `{ ..., "origin": "manual", "manual": { "number", "reason", "reason_text", "source_document", "created_by_user_id", "via_assistant" } }`.
- `register_manual` is by the user (origin assistant when it is); `subject_ids` = the partners chosen (AC-20); `update`, `remove` and `purge` list the partners linked to the ticket's aliases, as today; the stock records list none.

### D14. Shared changes

| Area | Change | Owner |
|---|---|---|
| `shared_kernel` | `OWNER_GRANTED_PERMISSIONS` += `"manual_ticket:create"`; `KEY_FORBIDDEN_PERMISSION_PREFIXES` += `"manual_ticket:"`, as a prefix → message pair (or a parallel lookup) so each prefix has its refusal text; tests | backend integration task |
| `auth` (module) | the key refusal answers the prefix's own text ("Chaves de integração não criam ticket manual."); `crates/auth/docs/integration-keys.md` B11 and `backend/docs/authorization.md` updated | `backend-dev`, Owns: auth (small; can ride in the integration task) |
| `party` (module) | public query `search_partner_ids(company_id, term, limit)`: the name only, removed partners included, escaped `LIKE`, `[]` for an empty term, `ORDER BY normalized_name, id` (D9); test 29 | `backend-dev`, Owns: party |
| `inventory` (module) | public queries `find_harvests_on(company_id, product_id, on)` and `search_product_ids(company_id, term, limit)` (same rules as `party`'s, D9), with DB tests (test 29) | `backend-dev`, Owns: inventory |
| `app` | adapters: `weighing::ClosedHarvests` (`inventory::find_harvests_on` + `finance::find_harvests_with_closing_in_force`), `PartnerDirectory::search_ids`, `ProductCatalog::search_ids`; the rate limit per user on `POST /manual-tickets/duplicate-check` (60/min, `app/docs/middleware.md` item 12); wiring of the new usecases; `openapi.json` regenerated | backend integration task |
| `backend/assistant-operations.txt` | `weighing_manual_ticket_register` **closed** (label "Criar ticket manual") until the assistant's tool and preview exist; `weighing_manual_ticket_duplicate_check` **full_read** ("Verificar possível ticket duplicado"); `weighing_manual_discount_kind_get` / `_list` **read**; `_register`, `_update` **write**, `_remove` **write** with delete `physical` (Q-16 (manual) decided: the assistant acts as the member, who needs `discount_alias:update` or to be the owner; labels "Cadastrar tipo de desconto do ticket manual", "Atualizar tipo de desconto do ticket manual", "Remover tipo de desconto do ticket manual") | backend integration task |
| OpenAPI | new: `POST /manual-tickets`, `POST /manual-tickets/duplicate-check`, the five `/manual-discount-kinds` routes; `GET /tickets` `origin`; ticket `origin`, `manual` (full in one-ticket answers, reduced in the list), nullable `scale_id`, nullable alias `external_id` on product and participants; `PATCH /tickets/{id}` fields `product_id`, `partners`, `own_stock`, `source_document`, `weight_confirmed` (S2: `discounts[].kind_id`); errors `weight_confirmation_required`, `manual_ticket_harvest_closed`, `manual_discount_kind_name_in_use`, `manual_discount_kind_in_use`; `manual_ticket:create` in `GET /permissions` | backend integration task |
| Frontend shared | `src/lib/api/schema.ts` regenerated; `src/lib/permissions.ts` label "Criar ticket manual", shown as owner-granted | frontend integration task |
| No change | `finance`, `fiscal`, `drying`, `data_export`, `notification`; events and payloads | — |

### D15. Tests the implementation must have

**Migration (`migration_tests.rs`, `sqlx::test`)**
1. (S2's migration) Up on a database with discounts: every existing `ticket_discounts` row has `moisture` `NULL`, and every scale reader (`find_inbound_totals`, `find_service_tickets`) answers the same as before.
1a. Up on a database with scales, tickets (with products, participants, discounts, corrections, stock, removals): every scale has `kind = 'scale'`; row counts and a hash of every row of `tickets`, `ticket_products`, `ticket_participants`, `ticket_discounts`, `ticket_stock` and the aliases are identical before and after.
2. A second `manual` scale in one company is refused; one per company in two companies is accepted; `kind = 'other'` is refused.
3. `manual_tickets`, each refusal asserted by its constraint name as the migration creates it: a duplicate `(company_id, number)` (`manual_tickets_number_key`); `other` without text and another reason with text (`manual_tickets_reason_text_check`, cross-field); a document without key or a key without document (`manual_tickets_source_document_check`, cross-field); `reason_text` of 201 characters (`manual_tickets_reason_text_length_check`); `source_document` of 201 characters (`manual_tickets_source_document_length_check`); an empty key (`manual_tickets_source_document_key_check`, the inline check's automatic name). At 200 characters both texts are accepted.
4. Down refuses with a manual scale present; down then up is clean without one.

**Enterprise (unit)**
5. Gross 100 000 accepted, 100 001 `invalid`; 59 999 needs no confirmation, 60 000 without `weight_confirmed` is `weight_confirmation_required`, with it accepted.
6. `second_weighing_at` one second in the future `invalid`; the first absent equals the second; the first after the second `invalid`; tare 0 and gross below tare `invalid`.
7. `ManualReason`: each code; `other` with 9 and 201 characters refused, 10 and 200 accepted (the tests read the two constants); counted after trimming (10 characters surrounded by spaces accepted) and in characters, not bytes (10 accented characters accepted); a line break or another control character refused; text with another reason refused.
8. `SourceDocument`: trimming, 60 accepted and 61 refused (422 `invalid`, counted in characters after trimming), control characters, key normalization; a document whose key is empty (`"--/--"`, `"   ."`) is 422 `invalid` on `source_document`. Six trailer plates refused, five accepted; the plate errors don't contain the value.
9. Discounts on an outbound manual ticket refused; discounts above the net weight refused. A manual discount is written with `name` `NULL` and `moisture` = its kind's mark at that moment; a scale discount is written with `moisture` `NULL`.
10. Display `M-{n}`; `Scale::restore_manual` loads a scale named `''`.

**Usecases (fakes)**
11. Permission matrix: owner ok; member with `manual_ticket:create` ok; member with only `ticket:create` 403; integration key with `ticket:create` 403; `System` 403; assistant connection of a member with the permission ok, `via_assistant = true`, audit origin assistant.
12. Product not found 404, not in kilograms 422 with the manual text; partner not found 404; harvest not found 404; closed harvest 422 (chosen harvest, and by date); producer and own stock together, and neither, `invalid`.
13. Stock: `Requested` with every `TicketStockRequested` field (own stock → `owner_id` `None`; outbound with customer → `counterparty_id`; `quantity_grams` the final weight; `occurred_at` the 2nd weighing); gross equal to tare → `Skipped`; never `AwaitingLinks`; no alert row, no awaiting event. The manual aliases and child rows carry no name.
14. Audit, for `register_manual`, `update`, `remove` and `purge` of a manual ticket: the manual data under `manual`; `personal_fields` include `/manual/reason_text`, `/manual/source_document`, the plates, the participants' names and alias fields when present (and `before`'s for `update`); `subject_ids` the partners. For `repost` and `revert` of a manual ticket: the record carries the stock state only, with no ticket JSON, no `manual`, and empty `personal_fields` and `subject_ids`, the same shape as a scale ticket's.
15. Duplicate check: same plate (typed with a hyphen and lowercase), direction and Brasília day → match (a scale ticket and a manual one, and one held by a scale-removal episode); around midnight (23:30 and 00:30 Brasília) the Brasília day decides; other direction, removed ticket, other company → no match; no plate → `count` 0; with `ticket:read` the answer has `matches` without any plate, without it only `count`; key 403; the log line has no plate.
16. Correction of a manual ticket: product and producer changed through registry ids while out of the stock; `ticket_in_stock` while posted; `scale_code`, `third_party`, alias ids refused; registry fields on a scale ticket refused; gross raised to 60 000 without confirmation 422, with it ok, a plate-only correction needs none; above 100 000 `invalid`; a sixth trailer plate refused. A scale ticket's correction choosing a manual alias id → 404. Closed harvest (Q-20 (manual)): a correction moving the date, the product or the direction into a closed harvest → 422 `manual_ticket_harvest_closed`, nothing written; a plate-only correction of a ticket in a closed harvest passes; a person's repost into a closed harvest → the same 422; `RepostSurplusTicketsUseCase` and `RepostDueTicketsUseCase` repost a manual ticket in a closed harvest; a scale ticket's correction and repost are never checked.
17. Discount kinds (S2): create, rename (the new name shows on a posted ticket's discount, in its answer, the audit's ticket JSON of a later record and the export), moisture mark (a ticket saved before the change keeps its stored flag in its answer, `find_inbound_totals` and `find_service_tickets`; a ticket saved after takes the new mark; a correction keeping the kind keeps the flag, one adding a new kind takes the current mark), `in_use` false then true after a ticket uses the kind (and still true when that ticket is removed), unique name ignoring case and accents, delete in use refused, a scale's discount alias as `kind_id` 404, another company's kind 404, key 403; permissions: the owner and a member with `discount_alias:update` may write, a member with only `manual_ticket:create` or `ticket:read` may list and get but gets 403 on a write. **Concurrency (`sqlx::test`):** two creates of "Umidade" and "umidade" at once → one 201, one 409; a delete racing a manual create using the kind → either the delete is 422 `manual_discount_kind_in_use` and the ticket exists, or the delete wins and the create is 404, never both written and never a 500.

**Database (`sqlx::test`)**
18. 20 concurrent creates in one company → numbers 1..20, no gap, no duplicate, one manual scale; two companies number independently; a create that fails after taking the number leaves no gap; purge `M-3` then create → never `M-3`.
19. Hiding: `GET /scales` (list and total), get, update, remove, purge, and `PUT /scales/{id}/auto-reversal` of the manual scale's id → not listed / 404; `POST /tickets` with the manual scale's id by an owner → 404; presence report on `M-1` → 404; participant, product, discount alias lists and counts exclude manual aliases, and `GET`/`PATCH` of one → 404, while `GET /tickets/{id}` of the manual ticket still shows its product and partners; the hourly awaiting alert and the auto-reversal summary ignore manual tickets; the company-purge audit's `scales` count excludes the manual scale; a scale ticket with `external_id` `M-1` on a real scale is a different ticket and never touches the manual one.
20. B2/B3 (after `int-scale`/`rel-scale` are merged): the daily cap and 30-day average of a scale ignore manual tickets; the cap lock with the manual scale's id finds no row; a person's redo pairing with a manual target → 404; `scale_redo_target=true` excludes manual tickets.
21. Readers include manual tickets: `find_tickets` (code `M-n`, carrier); `find_service_tickets` and `search_service_tickets` (owner, product, posted inbound; S2: moisture values); `find_inbound_totals` (counted; S2: with moisture); `find_refused_own_stock_exits` (an own-stock outbound manual ticket refused with `insufficient_stock`) and `RepostSurplusTicketsUseCase` reposting it.
22. List: `origin` both ways and with no manual scale; `scale_id` = the manual scale's id → empty; `scale_id` of a real scale never returns manual; `product_id`, `partner_id`, `negative_balance`, period on manual; search by `M-12`, `12`, the source document typed with other punctuation, and the producer's and product's names (through the fake `search_ids`); the list item's `manual` has no `reason_text`.
23. Responses: a manual ticket answers `origin` and `manual`, with `scale_id`, `scale_name`, `scale_responsible_user_id` and `scale_responsible_name` all `null`, in `GET /tickets/{id}` and in the list; **every existing ticket** answers `origin: "scale"`, `manual: null`, and the same fields as before (snapshot).
24. Export: `balancas.csv` without the manual scale; the new `tickets.csv` columns for both origins; `codigos_da_balanca.csv` with "Ticket manual" rows; a company with only manual tickets gets its `balanca/` files.
25. `PartnerPurged` unlinks manual and scale aliases (scale names kept as today); `ProductPurged` unlinks; `CompanyPurged` leaves no row in `manual_tickets`, `manual_ticket_counters`, or the manual scale.
26. `shared_kernel` and `auth`: a key with `manual_ticket:create` is refused on `register` and `update` with "Chaves de integração não criam ticket manual."; the camera prefixes keep their text; a non-owner granting `manual_ticket:create` to a member is refused by `party`.
27. **Cross-company (Security I-3):** a manual ticket of company A is never read, listed, searched, exported, matched by the duplicate check, or corrected from company B, including with B's request naming A's ticket id, A's manual scale id, A's kind id or A's alias id; two companies with `M-1` each never see each other's.
28. The repository equivalence: every ticket of the manual scale has a `manual_tickets` row and no ticket of another scale has one.
29. `party::search_partner_ids` and `inventory::search_product_ids` (`sqlx::test`, in their modules): a name part finds the record, a removed one included; a CPF term, a phone term and a punctuation-only term find nothing (`[]`); `%` and `_` in the term match literally; another company's records are never returned; with more than the limit, the first ones by `normalized_name, id` come back.

### D16. Revision 13: the moisture mark of scale codes applies only to the next tickets, and a unit per discount kind

**D16.1 Decision 18 (a) (user, 2026-12-16, `docs/delivery/decisions.md` on `agent/delivery-1210`).** Today a scale discount stores `moisture` `NULL` and follows its code's live mark, so marking or unmarking a code rewrites the drying totals and the unbilled fees of past and closed periods. From now on a scale discount snapshots its code's mark, as a manual discount does (D6):

- **Who writes it** (`weighing.ticket_discounts.moisture`, the column of S2's migration):
  - the import's `register` of a new ticket: each discount takes its code's current mark (`discount_aliases.moisture`, read in the same transaction that upserts the alias);
  - a **scale resend** or a **person's correction** of a scale ticket that saves `discounts`: a discount whose code (alias) was already on the ticket **keeps its stored flag**, whatever else of it changes (kilograms, measured value, percentage, name); a discount of a code new on the ticket takes the code's current mark; a removed one goes with its row. The same rule as a manual ticket's correction (D6). A kept discount whose stored flag is still `NULL` (an old ticket before the backfill) stays `NULL`, so it keeps reading the live mark until the backfill, exactly as today.
  - Marking or unmarking a code (`PATCH /discount-aliases/{id}`) never touches a saved discount.
- **Release order.** (1) S2b (below) ships the writers; from its release, new scale discounts are frozen and old ones still follow the live mark, as today. (2) The user sees the preview and says "pode aplicar". (3) The backfill migration ships, on its own branch and PR, merged only after that answer.
- **The backfill** (`weighing`, its own migration, after S2b's; version **`20261219120000_backfill_scale_discount_moisture`**, unique in the module's sequence; renumbered by the integration if another migration took a later version first). One `DO` block counts the rows to freeze, runs the `UPDATE`, reads its row count, and refuses when the counts differ or any `NULL` is left (DBA B1):
  ```sql
  -- ADR 0049 D16 (user decision 18 (a), 2026-12-16; "pode aplicar" recorded in
  -- docs/delivery/decisions.md after the preview docs/ops/checks/
  -- weighing-moisture-snapshot-preview.sql). Data only: freezes, on every
  -- discount that still follows its code's live mark, the mark it is read with
  -- now. No figure changes at this moment; later mark changes stop moving
  -- these tickets. Idempotent: only rows still NULL are written.
  SET LOCAL lock_timeout = '5s';

  DO $$
  DECLARE
    pending   bigint;
    updated   bigint;
    remaining bigint;
  BEGIN
    SELECT count(*) INTO pending
    FROM weighing.ticket_discounts WHERE moisture IS NULL;

    UPDATE weighing.ticket_discounts d
    SET moisture = da.moisture
    FROM weighing.discount_aliases da
    WHERE da.id = d.alias_id AND d.moisture IS NULL;
    GET DIAGNOSTICS updated = ROW_COUNT;

    SELECT count(*) INTO remaining
    FROM weighing.ticket_discounts WHERE moisture IS NULL;

    IF updated <> pending OR remaining <> 0 THEN
      RAISE EXCEPTION 'moisture backfill: % to freeze, % frozen, % left',
        pending, updated, remaining;
    END IF;
  END $$;
  ```
  **How it runs (DBA B2):** it ships in a **stop-then-start deploy** (the old app is stopped before the new one starts and migrates), so no import or correction writes while it runs. Its row locks are held until the migration commits. A lock timeout, a deadlock or the `RAISE` fails the migration, nothing is written, and **the app does not start**: the integration or the DBA resolves it and the deploy is run again. It runs once per database (sqlx records it), and running its `UPDATE` again writes nothing.
  **Batching (DBA B3):** not needed below 500 000 rows to freeze (the preview's line 0). If the preview shows more, the integration replaces the file before merging with a `-- no-transaction` migration holding **one `DO` block** that commits inside its loop:
  ```sql
  -- no-transaction
  DO $$
  DECLARE
    pending   bigint;
    updated   bigint;
    total     bigint := 0;
    remaining bigint;
  BEGIN
    SELECT count(*) INTO pending
    FROM weighing.ticket_discounts WHERE moisture IS NULL;

    LOOP
      PERFORM set_config('lock_timeout', '5s', true);
      UPDATE weighing.ticket_discounts d
      SET moisture = da.moisture
      FROM weighing.discount_aliases da
      WHERE da.id = d.alias_id AND d.moisture IS NULL
        AND d.ticket_id IN (
          SELECT ticket_id FROM weighing.ticket_discounts
          WHERE moisture IS NULL LIMIT 10000);
      GET DIAGNOSTICS updated = ROW_COUNT;
      total := total + updated;
      COMMIT;
      EXIT WHEN updated = 0 OR total >= pending;
    END LOOP;

    SELECT count(*) INTO remaining
    FROM weighing.ticket_discounts WHERE moisture IS NULL;
    IF remaining <> 0 THEN
      RAISE EXCEPTION 'moisture backfill: % to freeze, % frozen, % left',
        pending, total, remaining;
    END IF;
  END $$;
  ```
  `set_config(..., true)` is local to each batch's transaction, so it is set again after every `COMMIT`. **The loop always ends (DBA R1):** `pending` is read once before it and `total` adds every batch's row count, so the loop stops when a batch writes nothing or when it has written as many rows as there were to freeze; a row that stays `NULL` (whatever the cause) then makes the final check raise instead of looping forever. A batch already committed stays (the rule and the idempotence are the same: a rerun continues with the rows still `NULL`).
  **Down (DBA B4):** `SELECT 1;` with a comment: putting the rows back to `NULL` cannot tell which were `NULL` before, and it is not needed, since every reader gives the same figure for a frozen value and for the live mark it was frozen from.
  - The migration changes no value's meaning (`backend/docs/production-data.md`): each row gets the value it is read with at that moment. It still changes production data, so it waits for the user's "pode aplicar" after the preview, as the user asked.
- **The preview** (read-only, for the user): **`docs/ops/checks/weighing-moisture-snapshot-preview.sql`**, run **after S2b is released** (so the `NULL` rows are the old ones only). `\set ON_ERROR_STOP on`; a `READ ONLY` transaction with a 60 s `statement_timeout` and a 5 s `lock_timeout`. It shows, without personal data (company and harvest ids, harvest names as labels, counts and sacas; no partner, plate, code, name or ticket number):
  - **0.** the total: discounts to freeze and distinct tickets, with exactly the backfill's `WHERE` (per-group ticket counts below cannot be summed: a ticket with discounts frozen both ways appears in both groups);
  - **1.** per company and harvest (grouped by the harvest's id: the posted movement's first line, else the ticket's chosen harvest, else "sem safra ou não lançado", tickets without a stock row included through a `LEFT JOIN`), how many tickets and discounts are frozen as "umidade" and as "sem umidade";
  - **2.** per company and harvest, the inbound tickets counted as dried and their **sacas secas** (60 kg), with the reader's full rule (`find_inbound_totals`: product alias linked to a product, final weight above 0, not removed, not pesagem avulsa, a moisture discount with kilograms above 0);
  - **3.** for Q-22 (a), per company, the scale codes (`kind = 'scale'`) marked moisture with no unit, with exactly the `WHERE` of the fill.
  Its header says that no figure moves when the backfill runs, and that rows frozen as "sem umidade" also stop following later mark changes.
- **"Pode aplicar" (DBA P7):** the user's answer is given on the preview's result. If any code's moisture mark or unit changes between that answer and the deploy day, the preview is **run again on the deploy day** and shown again before S2c ships.
- **The guard (DBA item 4):** a second read-only check, **`docs/ops/checks/weighing-moisture-null-guard.sql`**, counts the discounts with `moisture IS NULL` in total and among the tickets created since `since`, **the moment the new version started serving** (`psql -v since='2026-12-18 00:00:00-03'`, read in the query as `:'since'`). After each release with S2b, the count since the deploy must be 0; after S2c, the total must be 0 too. A non-zero answer goes to the Maestro.
- **Q-22 (a)'s fill, if chosen,** is in the same S2c migration, after the backfill (or, **if the batched variant is used, in its own ordinary migration right after it**, with its own count-and-refuse `DO`), with exactly the preview's query 3 `WHERE`: `UPDATE weighing.discount_aliases da SET unit = '%' FROM weighing.scales s WHERE s.id = da.scale_id AND s.kind = 'scale' AND da.moisture AND da.unit IS NULL`, inside the same `DO` with the same count-and-refuse check.
- **The readers** **keep `COALESCE(d.moisture, da.moisture)`** permanently, as the safety net. After the backfill every row holds a value and the `COALESCE` always returns it, so it costs nothing and protects against a row a future writer forgets. Switching to `d.moisture` alone needs a `NOT NULL` on the column first, a narrowing that needs the user's approval; it is not proposed now.
- **Tests (S2b and the backfill):**
  1. Import: a new scale ticket's discounts store their codes' marks; unmarking the code afterwards changes nothing in `find_inbound_totals`, `find_service_tickets` or the ticket's answer for that ticket, and a ticket imported after the change takes the new mark.
  2. Resend: a resend changing a kept code's kilograms, measured value or percentage keeps the stored flag; a resend adding a new code stores its current mark; a resend removing a code removes the row. The same three cases for a person's correction of a scale ticket.
  3. A kept discount still `NULL` (seeded as before the release) stays `NULL` through a resend and a correction, and keeps reading the live mark.
  4. Backfill migration (migration test): with marked and unmarked codes, every `NULL` row gets its code's mark; rows already set are untouched (a manual discount, and a frozen scale one whose code changed since); `find_inbound_totals` and `find_service_tickets` answer the same before and after; a second run writes 0 rows and passes its checks (0 to freeze, 0 frozen, 0 left); the `DO` raises, writing nothing, when the counts differ or a `NULL` is left (forced in the test, e.g. a trigger that keeps one row `NULL`); the down (`SELECT 1;`) changes nothing; if the batched variant is used, the same cases with more than one batch, and, with a row forced to stay `NULL`, **the batched variant raises; the committed batches stay; a rerun after removing the cause finishes** (DBA R2). With Q-22 (a), the fill sets "%" only on scale codes marked moisture with no unit (not on a manual kind, an unmarked code, or a code with a unit).
  4a. **Guard (S2b):** after every write path (import of a new ticket, resend, a person's correction of a scale ticket, the manual create and correction), no `ticket_discounts` row written by it has `moisture IS NULL`.
  5. The preview and the guard run in a `READ ONLY` transaction and their output columns hold no personal data (checked in the DBA's review of the files); the preview's line 0 equals the backfill's `pending` on the same data.

**D16.2 Decision D-43b (user, 2026-12-16): a unit per discount kind, "Leitura 18,5%".**

- **Field:** `unit: Option<String>` on `DiscountAlias`, so **both** the manual discount kinds and the scale's discount codes have it: the scale sends measured values too, and the review line reads them the same way. Validation: trimmed; blank means none (`null`); 1 to 10 characters, counted after trimming; no control character; else 422 `invalid` on `unit` ("Use no máximo 10 caracteres." / "A unidade não pode ter quebra de linha nem caracteres de controle."). Examples: "%", "g/L", "ppm".
- **Always the current one, like the name** (D-19): the unit is a label of the kind or code, never snapshotted on a ticket; changing it changes the line on every ticket.
- **API:**
  - `GET /manual-discount-kinds` and `/{id}`, `GET /discount-aliases` and `/{id}`: answer `unit` (`null` when none).
  - `POST /manual-discount-kinds` and `PATCH /manual-discount-kinds/{id}`: accept `unit` (optional; `null` or blank clears it).
  - `PATCH /discount-aliases/{id}`: accepts `{ unit }` beside `{ moisture }`, either or both (the existing rule "nothing else changes" widens to these two), same permission `discount_alias:update`, users only; an update that changes nothing writes nothing.
  - Each discount in a ticket's answers carries `unit` (its kind's or code's current one).
  - Audit: the kind's and the code's records carry `unit` before and after; not personal.
- **The default "%":** the screens prefill "%" when a kind or code is marked moisture and has no unit; the API stores exactly what is sent and never defaults it (an API or assistant caller that sends no unit gets none).
- **The line:** "Leitura {valor}{unidade}" when the discount has a `measured_value`, the value in pt-BR (decimal comma, no trailing zeros: "18,5") and the unit appended as stored ("Leitura 18,5%", "Leitura 0,8g/L"); with no unit, "Leitura {valor}"; with no measured value, no line. The screens compose it from `measured_value` and `unit`; the API answers the two fields, not the sentence.
- **Migration (additive, S2b):** version **`20261218120000_add_discount_alias_unit`**:
  ```sql
  SET LOCAL lock_timeout = '5s';

  ALTER TABLE weighing.discount_aliases
    ADD COLUMN unit TEXT,
    ADD CONSTRAINT discount_aliases_unit_check
      CHECK (unit IS NULL OR (char_length(unit) BETWEEN 1 AND 10));
  ```
  Nullable, no default: every existing row reads `NULL`. The `CHECK` is added **validated in the same `ALTER TABLE`** (DBA U1): the column is new and `NULL` on every row, so the check passes at once, and `discount_aliases` is small, so the scan under the `ALTER`'s lock is brief and bounded by the 5 s `lock_timeout`. No approval needed. **Down (DBA U2):** a `DO` block refuses (raises) while any `unit IS NOT NULL` ("units are set: roll forward"); otherwise it drops the check and the column.
- **The existing scale codes marked moisture** start with no unit, so their lines read "Leitura 18,5" until someone sets "%". Whether to fill "%" on them once is **Question Q-22 (manual)** below (a data change, so under the same preview and "pode aplicar" as the backfill if chosen).
- **Export:** `codigos_da_balanca.csv` gains a column "Unidade" (empty when none).
- **Tests (S2b):** create, update and clear a kind's and a code's unit; 10 accepted, 11 refused, blank stored as `null`, a control character refused; the ticket's discount answers carry the current unit, and changing it changes the answer of a posted ticket; the migration leaves every row `NULL`; a member without `discount_alias:update` gets 403 on the code's `PATCH { unit }`.

## Slices for backend-dev

Each slice is one branch of at most one day; the module queries run in parallel with S1a.

| Slice | Content | Owner | Waits for |
|---|---|---|---|
| S1-mod | `inventory::find_harvests_on`, `inventory::search_product_ids`, `party::search_partner_ids`, with test 29 | `backend-dev`, Owns: inventory; another, Owns: party | — |
| S1a | Migration D13; `ScaleKind`, the D3 rule and every row of its table, `find_scale_alias`; `TicketOrigin`, `manual_tickets` repository; numbering (D4); `RegisterManualTicketUseCase`, `POST /manual-tickets` (no discounts), the 60 t confirmation (D7.3), the `ClosedHarvests` and `search_ids` ports with fakes; the duplicate check (D11); responses, list filter, search (D9); export (D10); audit (D13a); weighing's `PERMISSIONS`; tests 1-8, 10-15, 18, 19, 21-24, 27, 28 | `backend-dev`, Owns: weighing | `int-scale` and `rel-scale` merged to `main` (both touch `ticket_repository.rs`, `scale_repository.rs`, the export and migrations) |
| S1b | Correction of manual tickets (D12), `CompanyPurged` addition, the B2/B3 exclusions; tests 16, 20, 25 | `backend-dev`, Owns: weighing (same instance) | S1a approved by `backend-qa` (the closed-harvest line of Q-20 (manual) was built in S1a, `agent/s1a` @ `46cc422c`) |
| S1-I | Integration: `shared_kernel`, `auth` text and docs, `app` adapters, rate limit and wiring, `assistant-operations.txt`, `openapi.json`; test 26; full backend validation | `backend-dev` Integration | S1a, S1b, S1-mod approved |
| S2 | S2's migration (`ticket_discounts.moisture`, D13); manual discount kinds (D6) with `in_use`; discounts on manual tickets (create and correction) with the current name and the stored moisture flag; the `COALESCE` in the two moisture reads; tests 1 (S2 part), 9, 17, the S2 parts of 21 | `backend-dev`, Owns: weighing | S1-I |
| S2b | D16 (revision 13): the scale discounts' moisture snapshot on import, resend and correction; the unit (`20261218120000_add_discount_alias_unit`, the field, the routes, the export column); D16.1's tests 1-3 and 4a (the guard) and D16.2's tests; after its release the guard check `docs/ops/checks/weighing-moisture-null-guard.sql` | `backend-dev`, Owns: weighing (the S2 developer) | S2's gates passed |
| S2c | D16.1's backfill migration `20261219120000_backfill_scale_discount_moisture` (and Q-22's fill if chosen), on its own branch and PR; D16.1's test 4 | `backend-dev`, Owns: weighing | S2b released; the user's "pode aplicar" after the preview |
| later | S3 attachment (#33), S4 duplicate mark, the assistant's tool (opens `weighing_manual_ticket_register`), #101's recipient | per spec | — |

The module docs change in the same branches: `weighing/CLAUDE.md` (permission, glossary "Ticket manual" = `TicketOrigin::Manual`, "Número do ticket manual" = `number`, topic table), a new topic file `weighing/docs/manual-tickets.md` (D1, D3's rule, D4-D8, D11-D13a, the 200-id search limit), and the lines in `tickets.md`, `linking.md`, `stock.md` (alerts), `corrections.md`, `scales-and-import.md` (scale kind), `scale-removals.md` and `integration.md` (queries, audit, export) that D2-D13a touch.

## Questions for the user (numbered by the PO)

Decided: Q-14 (manual) (2026-12-15, revision 4); Q-20 (manual) (2026-12-16, option (a), revision 8, D8 and D12); Q-16 (a), Q-17, Q-18 and Q-19 (manual) (2026-12-16, revision 9, D6, D7.1, D14); Q-21 (manual) (2026-12-16, option (a), revision 10, D7.1).

Open:

- **Q-22 (manual). Unidade dos códigos de umidade da balança que já existem.** Os códigos de desconto da balança já marcados como umidade começam sem unidade, e a linha do ticket fica "Leitura 18,5", sem o "%".
  - (a) Preencher "%" uma vez em todos os códigos da balança marcados como umidade hoje, junto com o congelamento da umidade, depois que o senhor vir a prévia (quantos códigos) e disser "pode aplicar".
  - (b) Deixar sem unidade; quem cuida dos códigos coloca "%" em cada um pela tela.
  - **Recomendo (a):** são poucos códigos, todos de umidade, e a leitura fica certa em todos os tickets de uma vez; nada de peso, secagem ou taxa muda, só o texto da leitura.

Also waiting for the user (not a question): the "pode aplicar" for D16.1's backfill, after the preview `docs/ops/checks/weighing-moisture-snapshot-preview.sql`.

## Consequences

- One aggregate, one state machine, no reader of another module changes; the risk moves to the hiding of the manual scale, which is one rule in `ScaleRepository` plus the classified raw SQL of D3, covered by tests 19, 20 and 27.
- A future query that lists scales or aliases must filter `kind = 'scale'` unless it wants manual tickets; a future query over tickets includes manual tickets by default, which is the safe default for money. The new topic file says so.
- The manual scale's `responsible_user_id` holds a user who receives nothing from it; every query that reads a scale's responsible either goes through `ScaleRepository` or filters `kind` (D3).
- `weighing` holds no copy of a partner's name for manual tickets; the search by name reaches them through `party`'s and `inventory`'s ids, capped at 200 matches per term.
