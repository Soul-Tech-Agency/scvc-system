# weighing: manual tickets

A ticket a person types with no scale ("Ticket manual", #132). The business rules are in Manual ticket in `docs/tickets.md`; the storage model is ADR 0049 (`docs/adr/0049-manual-tickets-storage-model.md` at the repository root). Built: slices S1a (create, duplicate check, responses, list, search, export, audit), S1b (correction, purges, the B2/B3 exclusions), and S2 (discount kinds and discounts on inbound manual tickets, ADR 0049 rev 12 D6). The closed-harvest lock on a correction or a person's repost is built (Q-20 (manual) (a), user 2026-12-16).

## Terms

| Business term (pt-BR) | Code name |
|---|---|
| Ticket manual (origin "Manual"; a scale ticket's is "Balança") | `TicketOrigin::Manual` |
| Número do ticket manual (M-{n}) | `number` (of `ManualTicketData`) |
| Nº do documento de origem | `source_document` (`SourceDocument`) |
| Motivo do ticket manual | `ManualReason` |
| Lançado manualmente por | `created_by_user_id` |
| Criar ticket manual (the permission) | `manual_ticket:create` |
| Tipo de desconto do ticket manual | `ManualDiscountKind` (a `DiscountAlias` of the manual scale) |
| Em uso (o tipo está em algum ticket) | `in_use` |
| Possível duplicado (S4, not built) | — |

## The model

- **The manual scale.** `weighing.scales.kind` is `scale` or `manual`. A company has at most one `manual` scale (`scales_manual_key`), created inside the transaction of its first manual ticket (`INSERT ... ON CONFLICT DO NOTHING`, then `SELECT`), named `''`, never removed, with the creating user as its nominal `responsible_user_id`, which nothing reads. It never appears in an answer, a screen, `balancas.csv`, or an audit text. `Scale::restore_manual` loads it without the name check.
- **The manual ticket** is a `weighing.tickets` row on the manual scale, with `external_id` = `scale_code` = `M-{n}`, `third_party` always `false`, and `sent_fingerprint` computed as for an import over the ticket as created (never compared). `Ticket::origin()` is `TicketOrigin::Scale` or `TicketOrigin::Manual(ManualTicketData)`, loaded through the ticket's company.
- **Its aliases** are created already linked, on the manual scale, by the manual create and correction only, and carry no name. An existing manual alias is only locked, never relinked: a link a purge removed is never restored, and choosing that partner or product again answers 404. Aliases: product `external_id` = the product's id, participant `external_id` = the partner's id (or `own_stock` for "Estoque da companhia"). The ticket's `ticket_products.name` and `ticket_participants.name` are `NULL`. So every reader that resolves product, owner, customer, or carrier through aliases (`find_tickets`, `find_service_tickets`, `search_service_tickets`, `find_inbound_totals`, `find_refused_own_stock_exits`, the list filters, the stock) reads a manual ticket with no change.
- **The manual data** lives in `weighing.manual_tickets` (1:1, `ON DELETE CASCADE`): `number`, `reason`, `reason_text`, `source_document` and `source_document_key`, `created_by_user_id`, `via_assistant`. Every query reads it through `weighing.tickets` filtered by the company.

## Keeping manual tickets out of the scale flows

- `GET /tickets?scale_redo_target=true` and a person's redo pairing never take a manual ticket (the pairing requires the same scale: 404).
- Every `ScaleRepository` method except `manual` filters `kind = 'scale'`; `register` relies on the column's default. A path that takes a `scale_id` from outside answers 404 for the manual scale's id. `RegisterTicketUseCase` also checks `Scale::kind()`.
- Raw SQL on `weighing.scales` outside `ScaleRepository`: the company-purge count, the cap lock and `notice_cap`, `auto_reversals_between`, `awaiting_alerts`, and the export's `balancas.csv` filter `kind = 'scale'`. Safe without a filter: `presence_first_accepted_at` (reached only after `find_by_id`), the header of a held alert (written only by the import), the import's alias upserts (keyed by a checked `scale_id`), and the export's "has scales" `EXISTS` (a company with only manual tickets gets its files). The kinds' repository reads and holds only `kind = 'manual'` rows. **A new raw query on `weighing.scales` either filters `kind = 'scale'` or says here why it is safe.**
- The alias routes (`/participant-aliases`, `/product-aliases`, `/discount-aliases`) list and count only aliases of physical scales, and their `GET` and `PATCH` load the alias with `find_scale_alias`: a manual alias is 404 there. The repositories' `find_by_id` and `find_many` stay unfiltered, so a ticket reads its own manual aliases.
- A future query over tickets includes manual tickets by default, the safe default for money; a future query that lists scales or aliases filters `kind = 'scale'` unless it wants manual ones.

## Discount kinds and discounts (S2)

**Kinds** (`ManualDiscountKind`, usecases in `application/usecases/manual_discount_kind/`): a kind is a `weighing.discount_aliases` row of the company's manual scale, with `external_id` = its own id as text, a `name` (trimmed, 3 to 60 characters, `MANUAL_DISCOUNT_KIND_NAME_MIN_CHARS`/`_MAX_CHARS`, one line, with at least one letter or digit: "Informe o nome do tipo de desconto.", "Use pelo menos 3 caracteres.", "Use no máximo 60 caracteres.", "O nome não pode ter quebra de linha nem caracteres de controle.", "Use pelo menos uma letra ou um número." (`MANUAL_DISCOUNT_KIND_NAME_NEEDS_ALNUM`), on `name`; these texts are proposed and await the user's approval) and `moisture`. No new table.

| Usecase | Who can | Rules |
|---|---|---|
| list / get | owner, or `manual_ticket:create`, `ticket:read` or `discount_alias:read` (Q-16 (manual) (a)), users only (a key gets 403, ADR 0049 D6) | `GET /manual-discount-kinds` is paginated like every list (`page`, `per_page`, `meta`), ordered by `normalized_name, id`, filters `search` (part of the name, normalized) and `moisture`; `GET /manual-discount-kinds/{id}`. Each kind answers `in_use`: whether any ticket's discount uses it, removed tickets included. A scale's discount code or another company's kind is 404 |
| register | owner or `discount_alias:update`, users only (a key gets 403) | `POST /manual-discount-kinds` `{ name, moisture?, unit? }`, 201. Creates the manual scale when missing |
| update | the same | `PATCH /manual-discount-kinds/{id}` `{ name?, moisture?, unit? }` (`unit` `null` or blank clears it); nothing changed writes nothing. The repository holds the manual scale, then re-reads the kind's row `FOR UPDATE` and applies the change to it, so two changes at once never lose one; the audit's `before` is that row. A kind in use may still be renamed and re-marked (user 2026-12-16, 14 (a): no "deactivate") |
| remove | the same | `DELETE /manual-discount-kinds/{id}`, a hard delete answering the kind, only when no ticket uses it: 422 `manual_discount_kind_in_use` "Este tipo de desconto está em tickets e não pode ser removido." |

- **Unique name per company**, compared by `normalized_name` (case and accents ignored): 409 `manual_discount_kind_name_in_use` "Já existe um tipo de desconto com este nome.". Every create, rename and delete holds the manual scale row `FOR NO KEY UPDATE` first, so kinds' writers run one at a time without blocking the tickets' aliases.
- **The delete race:** the create of a manual ticket reads its kinds `FOR KEY SHARE` in its transaction, so a delete waits for it and then fails on `ticket_discounts_alias_id_fkey` (422 `manual_discount_kind_in_use`); a kind deleted first makes the create 404. A correction that meets a kind deleted after its check fails on the same key at save, answered 404.
- **Audit:** `weighing.manual_discount_kind.register`, `.update`, `.remove`, entity `manual_discount_kind`, with the kind (`id`, `company_id`, `name`, `moisture`, `unit`, `created_at`; never the hidden scale) before and after; no personal fields or subjects.

**Discounts on a manual ticket:** `discounts` is a list of `{ kind_id, weight_kg, measured_value?, discount_percentage? }` with the rules of `Discount` (kilograms typed with up to 3 decimals, never computed; each kind once; their sum not above the net weight, checked with the weights). **Inbound only:** discounts on an outbound ticket, at creation or as the result of a correction (a direction changed to outbound with discounts kept), are 422 `invalid` on `discounts` "Ticket de saída não tem desconto.". A kind not of the company's manual scale is 404.

- **Name: always the kind's current one (D-19, user 2026-12-16).** `ticket_discounts.name` is `NULL` on a manual discount; the repository reads the kind's name for it (a discount with a stored flag is a manual one), so a renamed kind shows its new name on every ticket, posted ones included, in the answers, the audit's ticket JSON and the export.
- **Moisture: as it was when saved (D-2, user 2026-12-16).** `ticket_discounts.moisture` holds the kind's mark when the discount was written: the create takes the current mark; a correction that sends `discounts` keeps the stored flag of a kind already on the ticket and gives a new kind the current mark. Changing a kind's mark never moves a saved discount. Since S2b a scale discount snapshots its code's mark the same way (see Moisture in `docs/linking.md`); a scale discount saved before S2b still holds `NULL` and follows its code's current mark until the backfill (S2c, not built). `find_inbound_totals` and `find_service_tickets`/`search_service_tickets` read `coalesce(d.moisture, da.moisture)`.
- **Correction:** `PATCH /tickets/{id}` of a manual ticket takes `discounts[].kind_id`; a discount with `alias_id` is `invalid` ("Escolha o produto e os participantes do cadastro."), one with neither is `invalid` ("Escolha o tipo de desconto."). On a scale ticket a `kind_id` is `invalid` ("Este campo é só do ticket manual."), one with neither is `invalid` ("Escolha o código do desconto.").
- **Answers:** each ticket discount carries `moisture` (the stored flag, or the code's current mark for a discount still `NULL`) and `unit` (its kind's or code's current unit); a manual discount's `external_id` is `null`. The audit's ticket JSON of a manual ticket lists its discounts as `kind_id`, `name` (the kind's current name), `moisture`, `measured_value`, `discount_percentage`, `weight_kg`. `descontos_dos_tickets.csv` ends with "Umidade" ("Sim" or empty, from the same `coalesce`).

## Number

`weighing.manual_ticket_counters (company_id, last_number)`: the create takes the next number with one upsert (`ON CONFLICT DO UPDATE SET last_number = last_number + 1 RETURNING`), which holds the company's counter row until commit, so creates of one company number one after the other. A failed create rolls the number back; a committed number is never given again, also after its ticket is purged. Shown `M-{n}`, no padding. Lock order in the create: the manual scale, the counter, the aliases (sorted by role and code), the ticket.

## Creating (`RegisterManualTicketUseCase`, `POST /manual-tickets`)

Owner or `manual_ticket:create` (owner-granted, people only): a user is required after the permission, so an integration key gets 403 even with `ticket:create`, and `System` never creates one. `ticket:create` never opens it. Checks, in order; the first failure answers and nothing is written:

1. Permission and user.
2. Shape: `direction`; the plates (`Plate`; at most 5 trailer plates, "Informe no máximo 5 placas da carreta."; a plate never echoed in a message); the reason; the document; the producer: `partners.producer` or `own_stock: true`, never both or neither ("Escolha o produtor ou o estoque da companhia.", on `partners.producer`). Roles `broker`, `employee`, `supplier` are unknown fields (400).
3. Weights and times: tare above 0, gross not below tare, **gross at most 100.000 kg** (`MANUAL_GROSS_MAX_KG`, "O peso bruto não pode passar de 100.000 kg."), second and first weighing not after now ("A data da pesagem não pode ser depois de agora."), the first absent is the second, the first not after the second.
4. **The 60 t confirmation** (`MANUAL_GROSS_CONFIRM_FROM_KG`): from 60.000 kg inclusive without `weight_confirmed: true`, 422 `weight_confirmation_required` on `gross_weight_kg`, "Confirme o peso bruto: é de 60.000 kg ou mais.". Not stored.
5. The registries: the product (404; not in kilograms: 422 `product_not_in_kilograms`, "O ticket só aceita produto medido em quilos."), each partner (404), the harvest (404).
6. **Closed harvest**, through the `ClosedHarvests` port: the chosen harvest, or without one the harvest of the product's crop holding the second weighing's date in Brasília, with a closing in force: 422 `manual_ticket_harvest_closed` "A safra {safra} está fechada. Um dono precisa reabrir a safra para lançar um ticket nela.", with `harvest_id`. A harvest closed between the check and the commit lets the ticket in (ADR 0032 D8).
7. Write, in one transaction: the manual scale if missing, the number, the aliases, the ticket and its rows, `manual_tickets`, `ticket_stock` through `register`'s check (`Requested` with `TicketStockRequested`, or `Skipped` for a final weight of 0; never `AwaitingLinks`, no alert), and one `ActionPerformed` `weighing.ticket.register_manual`. Answer 201 with the ticket.

**Reason** (`ManualReason`): `scale_down` ("Balança fora do ar"), `other_scale` ("Pesado em outra balança"), `paper_ticket` ("Ticket antigo em papel"), `other` ("Outro") with a text. Absent: "Escolha o motivo.". The text only with `other` and required with it, under the "Não cobrar" rule: trimmed, then counted in characters, from `MANUAL_REASON_OTHER_MIN_CHARS` (10, "Use pelo menos 10 caracteres.") to `MANUAL_REASON_OTHER_MAX_CHARS` (200, "Use no máximo 200 caracteres."); blank: "Explique o motivo."; a control character or line break: "O motivo não pode ter quebra de linha nem caracteres de controle.". With another reason, `invalid` on `reason_text`.

**Nº do documento de origem** (`SourceDocument`): optional, trimmed, at most 60 characters ("Use no máximo 60 caracteres.", on create and on a correction; user, 2026-12-16, Q-19 (manual); the database CHECK keeps `<= 200` as a looser safety net), no control characters, blank is absent. Stored as typed plus its key (letters and digits only, lowercase, accents removed); a document whose key comes out empty is `invalid` ("Informe o número do documento com letras ou números.").

**Logs:** the create and the duplicate check log ids, the outcome, and counts only; never a plate, the reason text, the document, or a name.

## Correcting (`UpdateTicketUseCase`, `PATCH /tickets/{id}`)

The rules of `docs/corrections.md` (reason, "Corrigido", the fields that move the stock only out of the stock, `ticket_in_stock`), with these differences for a manual ticket:

- The body carries registry ids: `product_id`, `partners` (each role a partner id or `null`), `own_stock`, `source_document` (`null` clears it; listed as `source_document` in the correction's fields), `weight_confirmed`. The product and partners are checked as on creation (404, `product_not_in_kilograms`), turned into manual aliases (product first, then the participants sorted by role and code, the create's order, in their own short transaction before the ticket's), and the ticket's rows keep `NULL` names. The producer is a partner or the own stock, never both or neither: `partners.producer` with an id clears the own stock, `own_stock: true` clears the partner, and any other result is `invalid` on `partners.producer`.
- Refused with 422 `invalid` on the field: `scale_code` ("O número do ticket manual não muda."), `third_party` ("Ticket manual não é pesagem avulsa."), and `product`, `participants`, `discounts` with alias ids ("Escolha o produto e os participantes do cadastro."). On a scale ticket, the manual fields are `invalid` ("Este campo é só do ticket manual."). A scale ticket's correction choosing a manual alias is 404, through the existing same-scale check.
- A changed gross weight: at most 100.000 kg (`invalid`), and from 60.000 kg `weight_confirmation_required` without `weight_confirmed: true`; a correction that leaves the gross weight alone never needs it. Weighing times not after now; at most 5 trailer plates (more than 20 entries are refused before parsing).
- The `update` record carries `manual` before and after, with `/manual/reason_text` and `/manual/source_document` in `personal_fields`.
- **Closed harvest (Q-20 (manual) (a), user 2026-12-16):** a correction that changes the second weighing's date, the product, or the direction is checked like the creation, through `ClosedHarvests` (`TicketSources::closed_harvests`), with the resulting product, date, and the ticket's chosen harvest: 422 `manual_ticket_harvest_closed`, the creation's text, nothing written. A correction that changes none of the three is not checked. It runs in `UpdateTicketUseCase::manual_changes` after the registry checks, before any alias is created.
- A correction of a ticket held by a scale-removal episode is refused before any alias is created. An unused manual alias may remain after a correction that fails later (its aliases are written in their own short transaction); harmless: it is linked and nameless, and the next choice of that record reuses it.

## Reposting

A person's repost (`RepostTicketUseCase`, `POST /tickets/{id}/repost`) of a manual ticket is refused with 422 `manual_ticket_harvest_closed` when its second weighing's date falls in a harvest of its product with a closing in force (the harvest the repost carries, or by the date). The system's automatic reposts (the closing's sobra `RepostSurplusTicketsUseCase`, the rollout `RepostDueTicketsUseCase`, the stock job) are never blocked (Q-C 2026-11-04).

## Purges

- `PartnerPurged` and `ProductPurged` unlink the manual aliases as any alias (they hold no name, so nothing else to erase); those manual tickets then wait in `AwaitingLinks` if reposted, with no alert (the manual scale is never alerted).
- `CompanyPurged` also deletes the company's `manual_ticket_counters`; `manual_tickets` goes by cascade, the manual scale and its aliases with the company's scales.
- A ticket's purge frees `M-{n}` as an `external_id`; the counter never gives it again.

## Duplicate check (`CheckManualDuplicatesUseCase`, `POST /manual-tickets/duplicate-check`)

Owner or `manual_ticket:create`, users only. Body `{ tractor_plate, direction, second_weighing_at }`; writes nothing, no audit. It counts the company's tickets not removed (`deleted_at IS NULL`; a ticket held by a scale-removal episode counts), scale or manual, of the same direction, with the same tractor plate (normalized by `Plate`) and a second weighing on the same Brasília day, in one query (`count(*) OVER ()`, the first 5 by `second_weighing_at, id`). The answer is `{ count, matches }`, with `matches` (`id`, `code`, `origin`, `second_weighing_at`) only for a caller who reads tickets (owner or `ticket:read`); never a plate or a name. No plate: `count` 0. It never blocks the create. The rate limit (60 a minute per user) is `app`'s.

## Reading

- One-ticket answers carry `origin` and `manual` (`number`, `reason`, `reason_text`, `source_document`, `created_by_user_id`, `created_by_name`, `via_assistant`); the list carries `manual` reduced to `number`, `reason`, `source_document`, never `reason_text`. A scale ticket answers `origin: "scale"`, `manual: null`.
- For a manual ticket `scale_id`, `scale_name`, `scale_responsible_user_id`, `scale_responsible_name` are `null`, and so are its product's and participants' alias `external_id` and `name`.
- `GET /tickets?origin=scale|manual` (any other value `invalid`); `scale_id` keeps only tickets of physical scales, so the manual scale's id returns nothing.
- The search also matches `source_document_key` (the text normalized the same way), the number for a search of digits only or `M-{n}`, and, when the company has a manual scale, the manual tickets whose product or a participant is linked to an id from `ProductCatalog::search_ids` and `PartnerDirectory::search_ids` (`party::search_partner_ids`, `inventory::search_product_ids`): the name only, removed records included, **at most 200 ids per registry and term**, ordered by name; a term matching more finds the manual tickets of the first 200 only.

## Export

- `balancas.csv` leaves the manual scale out.
- `tickets.csv` ends with "Origem" (`Balança` / `Manual`), "Número manual" (`M-{n}`), "Motivo do ticket manual" (the reason's words; "Outro: {texto}"), "Nº do documento de origem", "Lançado por" (the user's id); a manual ticket's "Id da balança" is empty.
- `codigos_da_balanca.csv` keeps the manual aliases, with "Ticket manual" in "Id da balança" and empty names.

## Audit

- `register_manual` is by the user (with the assistant connection when there is one), with the whole ticket in `after`; `subject_ids` are the partners chosen.
- Every record whose ticket JSON carries a manual ticket nests its data under `manual` (`number`, `reason`, `reason_text`, `source_document`, `created_by_user_id`, `via_assistant`) next to `"origin": "manual"`, and its `personal_fields` (`manual_ticket_personal_fields`) add `/manual/reason_text` and `/manual/source_document` to the scale ticket's list (plates, participants' names, corrections' reasons). Scale tickets' records are unchanged. `repost` and `revert` records carry only the stock state, so no manual data.

## Tables

| Table | Description |
|---|---|
| `weighing.scales.kind` | `scale` (default) or `manual`; `scales_kind_check`; unique `scales_manual_key (company_id) WHERE kind = 'manual'` |
| `weighing.manual_ticket_counters` | `company_id` (primary key), `last_number` (`> 0`) |
| `weighing.ticket_discounts.moisture` | `BOOLEAN`, nullable, no default (S2's migration `20261217120000`, additive; its down refuses while a snapshot is set): the kind's mark when a manual discount was saved; `NULL` on every scale discount |
| `weighing.manual_tickets` | `ticket_id` (primary key, references the ticket, `ON DELETE CASCADE`), `company_id`, `number` (unique per company), `reason` (`CHECK` of the four codes), `reason_text` (present exactly with `other`, `manual_tickets_reason_text_check`; at most 200, `manual_tickets_reason_text_length_check`), `source_document` (at most 200, `manual_tickets_source_document_length_check`) and `source_document_key` (not empty, present exactly with the document), `created_by_user_id`, `via_assistant` |

Pre-deploy read-only checks for the Maestro (both expected 0): `SELECT count(*) FROM weighing.scales WHERE btrim(name) = '';` and `SET statement_timeout = '30s'; SELECT count(*) FROM weighing.tickets WHERE scale_code ~* '^M-[0-9]+$';`.
