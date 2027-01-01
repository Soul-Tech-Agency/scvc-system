# weighing: manual tickets

A ticket a person types with no scale ("Ticket manual", #132). The business rules are in Manual ticket in `docs/tickets.md`; the storage model is ADR 0049 (`docs/adr/0049-manual-tickets-storage-model.md` at the repository root). Built: slices S1a (create, duplicate check, responses, list, search, export, audit) and S1b (correction, purges, the B2/B3 exclusions). The discounts (S2) are built as five fixed kinds (user, 2026-12-30), so there is no list of kinds to register. The closed-harvest lock on a correction or a person's repost is built (Q-20 (manual) (a), user 2026-12-16).

## Terms

| Business term (pt-BR) | Code name |
|---|---|
| Ticket manual (origin "Manual"; a scale ticket's is "Balança") | `TicketOrigin::Manual` |
| Número do ticket manual (M-{n}) | `number` (of `ManualTicketData`) |
| Nº do documento de origem | `source_document` (`SourceDocument`) |
| Motivo do ticket manual | `ManualReason` |
| Lançado manualmente por | `created_by_user_id` |
| Criar ticket manual (the permission) | `manual_ticket:create` |
| Aprovar ticket manual (the permission) | `manual_ticket:manage` |
| Esperando aprovação | `awaiting_approval` (`ManualApproval::Waiting`) |
| Recusado na aprovação | `approval_refused` (`ManualApproval::Refused`) |
| Conferir duplicado | `possible_duplicate` (`docs/stock.md`) |

## The model

- **The manual scale.** `weighing.scales.kind` is `scale` or `manual`. A company has at most one `manual` scale (`scales_manual_key`), created inside the transaction of its first manual ticket (`INSERT ... ON CONFLICT DO NOTHING`, then `SELECT`), named `''`, never removed, with the creating user as its nominal `responsible_user_id`, which nothing reads. It never appears in an answer, a screen, `balancas.csv`, or an audit text. `Scale::restore_manual` loads it without the name check.
- **The manual ticket** is a `weighing.tickets` row on the manual scale, with `external_id` = `scale_code` = `M-{n}`, `third_party` always `false`, and `sent_fingerprint` computed as for an import over the ticket as created (never compared). `Ticket::origin()` is `TicketOrigin::Scale` or `TicketOrigin::Manual(ManualTicketData)`, loaded through the ticket's company.
- **Its aliases** are created already linked, on the manual scale, by the manual create and correction only, and carry no name. An existing manual alias is only locked, never relinked: a link a purge removed is never restored, and choosing that partner or product again answers 404. Aliases: product `external_id` = the product's id, participant `external_id` = the partner's id (or `own_stock` for "Estoque da companhia"). The ticket's `ticket_products.name` and `ticket_participants.name` are `NULL`. So every reader that resolves product, owner, customer, or carrier through aliases (`find_tickets`, `find_service_tickets`, `search_service_tickets`, `find_inbound_totals`, `find_refused_own_stock_exits`, the list filters, the stock) reads a manual ticket with no change.
- **The manual data** lives in `weighing.manual_tickets` (1:1, `ON DELETE CASCADE`): `number`, `reason`, `reason_text`, `source_document` and `source_document_key`, `created_by_user_id`, `via_assistant`. Every query reads it through `weighing.tickets` filtered by the company.

## Keeping manual tickets out of the scale flows

- `GET /tickets?scale_redo_target=true` and a person's redo pairing never take a manual ticket (the pairing requires the same scale: 404).
- Every `ScaleRepository` method except `manual` filters `kind = 'scale'`; `register` relies on the column's default. A path that takes a `scale_id` from outside answers 404 for the manual scale's id. `RegisterTicketUseCase` also checks `Scale::kind()`.
- Raw SQL on `weighing.scales` outside `ScaleRepository`: the company-purge count, the cap lock and `notice_cap`, `auto_reversals_between`, `awaiting_alerts`, and the export's `balancas.csv` filter `kind = 'scale'`. Safe without a filter: `presence_first_accepted_at` (reached only after `find_by_id`), the header of a held alert (written only by the import), the import's alias upserts (keyed by a checked `scale_id`), and the export's "has scales" `EXISTS` (a company with only manual tickets gets its files). **A new raw query on `weighing.scales` either filters `kind = 'scale'` or says here why it is safe.**
- The alias routes (`/participant-aliases`, `/product-aliases`, `/discount-aliases`) list and count only aliases of physical scales, and their `GET` and `PATCH` load the alias with `find_scale_alias`: a manual alias is 404 there. The repositories' `find_by_id` and `find_many` stay unfiltered, so a ticket reads its own manual aliases.
- A future query over tickets includes manual tickets by default, the safe default for money; a future query that lists scales or aliases filters `kind = 'scale'` unless it wants manual ones.

## Number

`weighing.manual_ticket_counters (company_id, last_number)`: the create takes the next number with one upsert (`ON CONFLICT DO UPDATE SET last_number = last_number + 1 RETURNING`), which holds the company's counter row until commit, so creates of one company number one after the other. A failed create rolls the number back; a committed number is never given again, also after its ticket is purged. Shown `M-{n}`, no padding. Lock order in the create: the manual scale, the counter, the aliases (sorted by role and code), the ticket.

## Creating (`RegisterManualTicketUseCase`, `POST /manual-tickets`)

Owner or `manual_ticket:create` (owner-granted, people only): a user is required after the permission, so an integration key gets 403 even with `ticket:create`, and `System` never creates one. `ticket:create` never opens it.

**What must be typed** (user, 2026-12-29, BAL-43): the direction, the product, whose grain it is (the producer, or the company's own stock), the gross weight and the tare, the second weighing and the tractor plate. Everything else is optional, the reason too.

Checks, in order; the first failure answers and nothing is written:

1. Permission and user.
2. Shape: `direction`; the plates (`Plate`; the tractor's is required and has at least one number, "Informe a placa do cavalo.": "SEM PLACA" would make different trucks look like the same one (Maestro, 2026-12-30); at most 5 trailer plates, "Informe no máximo 5 placas da carreta."; a plate never echoed in a message); the reason; the document; the producer: `partners.producer` or `own_stock: true`, never both or neither ("Escolha o produtor ou o estoque da companhia.", on `partners.producer`). Roles `broker`, `employee`, `supplier` are unknown fields (400).
3. Weights and times: tare above 0, gross not below tare, **gross at most 100.000 kg** (`MANUAL_GROSS_MAX_KG`, "O peso bruto não pode passar de 100.000 kg."), second and first weighing not after now ("A data da pesagem não pode ser depois de agora."), the first absent is the second, the first not after the second.
4. **The 60 t confirmation** (`MANUAL_GROSS_CONFIRM_FROM_KG`): from 60.000 kg inclusive without `weight_confirmed: true`, 422 `weight_confirmation_required` on `gross_weight_kg`, "Confirme o peso bruto: é de 60.000 kg ou mais.". Not stored.
5. The registries: the product (404; not in kilograms: 422 `product_not_in_kilograms`, "O ticket só aceita produto medido em quilos."), each partner (404), the harvest (404).
6. **Closed harvest**, through the `ClosedHarvests` port: the chosen harvest, or without one the harvest of the product's crop holding the second weighing's date in Brasília, with a closing in force: 422 `manual_ticket_harvest_closed` "A safra {safra} está fechada. Reabra a safra para lançar um ticket nela.", with `harvest_id`. A harvest closed between the check and the commit lets the ticket in (ADR 0032 D8).
7. Write, in one transaction: the manual scale if missing, the number, the aliases, the ticket and its rows, `manual_tickets`, `ticket_stock` through `register`'s check (`Rejected` with `awaiting_approval`, with no `TicketStockRequested` until someone approves it (Approval, below), or `Skipped` for a final weight of 0; never `AwaitingLinks`, no alert), and one `ActionPerformed` `weighing.ticket.register_manual`. Answer 201 with the ticket.

**Reason** (`ManualReason`): `scale_down` ("Balança fora do ar"), `other_scale` ("Pesado em outra balança"), `paper_ticket` ("Ticket antigo em papel"), `other` ("Outro") with a text. Optional: absent, `null` or blank, the ticket keeps `other` with the text "Não informado". The text only with `other` and required with it, under the "Não cobrar" rule: trimmed, then counted in characters, from `MANUAL_REASON_OTHER_MIN_CHARS` (10, "Use pelo menos 10 caracteres.") to the technical ceiling `REASON_MAX_CHARS` (10.000, "Use no máximo 10.000 caracteres.", BAL-32); blank: "Explique o motivo."; a control character or line break: "O motivo não pode ter quebra de linha nem caracteres de controle.". With another reason, `invalid` on `reason_text`.

**Nº do documento de origem** (`SourceDocument`): optional, trimmed, at most 60 characters ("Use no máximo 60 caracteres.", on create and on a correction; user, 2026-12-16, Q-19 (manual); the database CHECK keeps `<= 200` as a looser safety net), no control characters, blank is absent. Stored as typed plus its key (letters and digits only, lowercase, accents removed); a document whose key comes out empty is `invalid` ("Informe o número do documento com letras ou números.").

**Logs:** the create and the duplicate check log ids, the outcome, and counts only; never a plate, the reason text, the document, or a name.

## Retries of a register

`POST /manual-tickets` takes an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `weighing.write_idempotency` for 7 days. The same key and body again answers 200 with the ticket it saved, and saves nothing: no other ticket, number, action or event. A caller with `ticket:read` gets the ticket as it is now. Without it, the ticket comes as it was created, without what the stock answered since and without names (What the answer shows in `docs/scales-and-import.md`), and one corrected since answers `idempotency_key_reused`. A ticket removed since answers `idempotency_record_removed`. The key is claimed before every other lock of the creation.

## Discounts

User, 2026-12-30 (replaces Q-6 and Q-16 (manual)): an inbound manual ticket takes the scale's five kinds of discount, and no other. The person types the percentage of each and the system works out the kilograms, with the scale tickets' calculation. Code: `enterprise/value_objects/manual_discount.rs`.

| Kind (pt-BR) | Code (`ManualDiscountKind`) | Mark |
|---|---|---|
| Umidade | `moisture` | moisture |
| Impureza | `impurity` | impurity |
| Ardido | `burnt` | none |
| Quebrado | `broken` | none |
| Avariado | `damaged` | none |

- **Body:** `manual_discounts`, an object with a decimal string or number per kind, on the create and on the correction. An unknown kind is 400. A kind absent, `null` or 0 is no discount.
- **Percentage:** 0 to 100 with up to 3 decimal places, else `invalid` on `manual_discounts.<kind>`. More than 100% together is `invalid` on `manual_discounts` ("Os descontos somam mais de 100% do peso líquido."). On an exit, a percentage above 0 is `invalid` on `manual_discounts` ("Saída não tem desconto.").
- **Kilograms,** as the scale app works them out (`map_discounts`, `desktop/scale-app/crates/source-bj/src/mapping.rs`): each percentage is taken from the net weight, never from what another discount left. The final weight is rounded once, to the gram, half away from zero. Each discount is rounded to the gram, and the largest one (the first in the order above, when equal) takes the gram left over. 30.000 kg with 4% and 1% ends in 28.500 kg.
- **Storage:** each kind is a `discount_aliases` row of the manual scale, with the kind's code and name and its mark, created with the first ticket that uses it and shared by every later one. So `drying` and the drying and cleaning fee count a manual ticket's Umidade as they count a scale's code marked moisture. The scale's alias routes never list these rows, and nobody unmarks them.
- **Measured value:** never asked, always `null`. A service contract billed per moisture point has no point to read on a manual ticket.
- **After going back to a version before these discounts:** it reads the tickets, but a weight or direction corrected through it keeps the old kilograms, so the final weight is wrong. To notice it once the newer version is back, this read-only query lists the tickets whose kilograms don't match their percentages; expected none:

  ```sql
  SELECT t.company_id, t.id, m.number
  FROM weighing.tickets t
  JOIN weighing.manual_tickets m ON m.ticket_id = t.id
  JOIN weighing.ticket_discounts d ON d.ticket_id = t.id
  WHERE t.deleted_at IS NULL
  GROUP BY t.id, m.number
  HAVING t.direction = 'outbound'
      OR abs(t.discount_weight_grams
             - (t.gross_weight_kg - t.tare_weight_kg) * 10 * sum(d.discount_percentage)) > 1;
  ```

  Undo the posting first if the ticket is in the stock. "Corrigir" sends only what changed, so when the weights and percentages are already right there is nothing to send: save a different gross weight and then the right one (two corrections), or send the same `gross_weight_kg` again through the API (`PATCH /tickets/{id}`). Either works all the kilograms out again, and clears them on an exit.
- The screen shows the same kilograms while the person types (`frontend/src/features/weighing/lib/manual-discounts.ts`, the same cases in both tests); the API's are the ones stored.

## Approval (`DecideManualTicketUseCase`)

User, 2026-12-30: a ticket typed by hand enters the stock only after someone responsible approves it ("Apenas os responsáveis"): an owner, or a member with `manual_ticket:manage` ("Aprovar ticket manual", owner-granted, given to nobody automatically). Each may approve a ticket they typed.

- **On since 2026-12-30.** `MANUAL_APPROVAL_ACTIVE` (`register_manual.rs`) and the frontend's `MANUAL_APPROVAL_OFFERED` (`frontend/src/features/weighing/lib/manual-ticket.ts`), for what it says before a ticket has an approval, are `true`, always together. Go back only to a version that reads the approval: an older one shows a waiting ticket as "Recusado pelo estoque", and its "Relançar" posts it with no approval.
- **Storage:** `manual_tickets.approval_required`, `approval_decided_at`, `approval_decided_by_user_id`, `approval_refusal_reason`. A ticket created before the rule has `approval_required = false` and counts as approved while nothing changes; no release rewrites a row. A change to what reaches the stock turns that ticket's `approval_required` to `true` (After a change, below).
- **Waiting:** where the ticket would be `Requested` it is `Rejected` with `awaiting_approval`, and no `TicketStockRequested` is published. A ticket that never goes to the stock (final weight 0) doesn't wait.
- **Approving,** `POST /manual-tickets/{id}/approve` `{ version }`: records who and when and asks for the stock in the same transaction. The possible-duplicate check still runs, so an approved ticket may stop in "Conferir duplicado". An entry whose note has a purchase of supplies in the stock is 422 `ticket_note_has_purchase` and keeps waiting (`docs/stock.md`). It takes the harvest and "Sem safra" the ticket already has; a closed harvest is 422 `manual_ticket_harvest_closed` and the ticket keeps waiting. A closed month is accepted: `inventory` answers `period_closed`, and the ticket enters by itself when the month reopens, with no second approval.
- **Refusing,** `POST /manual-tickets/{id}/refuse` `{ version, reason }`: the reason follows the "Não cobrar" rule. The ticket stays, `Rejected` with `approval_refused`, and can still be approved.
- **After a change,** what reaches the stock must be what was approved (user, 2026-12-30). An approved ticket waits again when a correction changes what goes to the stock, when a person relaunches it with another harvest choice, and when it is marked or unmarked "Sem safra". So does a ticket from before the rule. A refused ticket waits again whatever changed. Relaunched with nothing changed, a ticket asks for no new approval. "Another harvest" compares the choice (`harvest_id` and `without_harvest`), so naming the harvest the stock had picked by itself counts as a change. The system's own reposts (a closing's surplus, a month reopened) never ask. An approved ticket that is undone and corrected stays `Reverted`: it waits once relaunched, and its page says so. Known limit: a ticket from before the rule corrected while the constant was off, and relaunched after it is on, is not noticed.
- **Not grain yet:** a ticket waiting, refused, or changed and not approved again counts in neither `find_inbound_totals` nor `find_weighed_by_month`. `count_manual_tickets_awaiting_approval` tells `finance` how many of a harvest wait.
- **A repost** never replaces an approval: 422 `manual_ticket_awaiting_approval` or `manual_ticket_refused`.
- **Two people at once:** `version` is the ticket's, from `manual.approval.version`. The second gets 409 `conflict` and nothing is written.
- **Who can't:** the decider also needs `ticket:read`. An integration key gets 403. The assistant gets 403 and the two operations are closed to it. Nobody goes around the approval by sending what the scale's program sends: `POST /tickets`, the presence report and the list of tickets in progress ask a person for `manual_ticket:manage` too (`require_scale_sender`) and are closed to the assistant, and only who approves gives an integration key `ticket:create` (`backend/crates/auth/docs/integration-keys.md`). A key made before that rule (2026-12-31) keeps sending until it is revoked.
- **Reading:** `manual.approval` (`status`, `version`, who, when, the reason) is present only on a ticket that needs approval; `GET /tickets?manual_approval=waiting|refused|none`; `awaiting_approval` in `GET /scale-reviews/summary`, whose `rejected` leaves both codes out.
- **Audit:** `weighing.ticket.manual_approved` and `weighing.ticket.manual_refused`; the reason is a personal field.

## Correcting (`UpdateTicketUseCase`, `PATCH /tickets/{id}`)

The rules of `docs/corrections.md` (reason, "Corrigido", the fields that move the stock only out of the stock, `ticket_in_stock`), with these differences for a manual ticket:

- The body carries registry ids: `product_id`, `partners` (each role a partner id or `null`), `own_stock`, `source_document` (`null` clears it; listed as `source_document` in the correction's fields), `weight_confirmed`. The product and partners are checked as on creation (404, `product_not_in_kilograms`), turned into manual aliases (product first, then the participants sorted by role and code, the create's order, in their own short transaction before the ticket's), and the ticket's rows keep `NULL` names. The producer is a partner or the own stock, never both or neither: `partners.producer` with an id clears the own stock, `own_stock: true` clears the partner, and any other result is `invalid` on `partners.producer`.
- The tractor plate changes but is never taken off nor changed to one without a number: `invalid` on `tractor_plate`. A ticket typed before the rule, without a plate or with words in its place, is corrected in its other fields as it is.
- `manual_discounts` is the whole new list, by percentage (`{}` clears it). When the gross weight, the tare or the direction changes, the kilograms are worked out again from the percentages the ticket has, and a ticket that becomes an exit loses its discounts. It moves the stock when a kilogram changes, so it is refused with `ticket_in_stock` while the ticket is in the stock.
- Refused with 422 `invalid` on the field: `scale_code` ("O número do ticket manual não muda."), `third_party` ("Ticket manual não é pesagem avulsa."), and `product`, `participants`, `discounts` with alias ids ("Escolha o produto e os participantes do cadastro."). On a scale ticket, the manual fields but `weight_confirmed` are `invalid` ("Este campo é só do ticket manual."). A scale ticket's correction choosing a manual alias is 404, through the existing same-scale check.
- A changed gross weight: at most 100.000 kg (`invalid`), and from 60.000 kg `weight_confirmation_required` without `weight_confirmed: true`; a correction that leaves the gross weight alone never needs it. Weighing times not after now; at most 5 trailer plates (more than 20 entries are refused before parsing).
- The `update` record carries `manual` before and after, with `/manual/reason_text` and `/manual/source_document` in `personal_fields`.
- **Closed harvest (Q-20 (manual) (a), user 2026-12-16):** a correction that changes the second weighing's date, the product, or the direction is checked like the creation, through `ClosedHarvests` (`TicketSources::closed_harvests`), with the resulting product, date, and the ticket's chosen harvest: 422 `manual_ticket_harvest_closed`, the creation's text, nothing written. A correction that changes none of the three is not checked. It runs in `UpdateTicketUseCase::manual_changes` after the registry checks, before any alias is created.
- A correction of a ticket held by a scale-removal episode is refused before any alias is created. An unused manual alias may remain after a correction that fails later (its aliases are written in their own short transaction); harmless: it is linked and nameless, and the next choice of that record reuses it.

## Reposting

A person's repost (`RepostTicketUseCase`, `POST /tickets/{id}/repost`) of a manual ticket is refused with 422 `manual_ticket_harvest_closed` when its second weighing's date falls in a harvest of its product with a closing in force (the harvest the repost carries, or by the date). The system's automatic reposts (the closing's sobra `RepostSurplusTicketsUseCase`, the rollout `RepostDueTicketsUseCase`, the stock job) are never blocked (Q-C 2026-11-04).

## Purges

- `PartnerPurged` and `ProductPurged` unlink the manual aliases as any alias (they hold no name, so nothing else to erase); those manual tickets then wait in `AwaitingLinks` if reposted, with no alert (the manual scale is never alerted).
- `CompanyPurged` also deletes the company's `manual_ticket_counters`; `manual_tickets` goes by cascade, the manual scale and its aliases with the company's scales.
- A ticket is never purged alone (`docs/tickets.md`); the counter never gives a number again.

## Duplicate check (`CheckManualDuplicatesUseCase`, `POST /manual-tickets/duplicate-check`)

Owner or `manual_ticket:create`, users only. Body `{ tractor_plate, direction, second_weighing_at }`; writes nothing, no audit. It counts the company's tickets not removed (`deleted_at IS NULL`; a ticket held by a scale-removal episode counts), scale or manual, of the same direction, with the same tractor plate (normalized by `Plate`) and a second weighing on the same Brasília day, in one query (`count(*) OVER ()`, the first 5 by `second_weighing_at, id`). The answer is `{ count, matches }`, with `matches` (`id`, `code`, `origin`, `second_weighing_at`) only for a caller who reads tickets (owner or `ticket:read`); never a plate or a name. No plate: `count` 0. It never blocks the create. The rate limit (60 a minute per user) is `app`'s.

## Same truck twice

**Same truck twice (user, 2026-12-29).** A manual and a scale ticket with the same plate, direction and day: the later one waits for a person. Replaces the mark on both of 2026-12-15. A new manual ticket waits for its approval first and is compared when someone approves it: with a scale ticket of the same load already in the stock it stays `rejected`, now with `possible_duplicate`, also after the warning of the duplicate check. The person posts it with "Lançar mesmo assim" (`repost` with `post_anyway`), or removes one of the two. Without a plate nothing is compared. The rule is in "Same truck typed and weighed" (`docs/stock.md`).

## Reading

- One-ticket answers carry `origin` and `manual` (`number`, `reason`, `reason_text`, `source_document`, `created_by_user_id`, `created_by_name`, `via_assistant`); the list carries `manual` reduced to `number`, `reason`, `source_document`, never `reason_text`. A scale ticket answers `origin: "scale"`, `manual: null`.
- For a manual ticket `scale_id`, `scale_name`, `scale_responsible_user_id`, `scale_responsible_name` are `null`, and so are its product's and participants' alias `external_id` and `name`.
- `GET /tickets?origin=scale|manual` (any other value `invalid`); `scale_id` keeps only tickets of physical scales, so the manual scale's id returns nothing.
- The search also matches `source_document_key` (the text normalized the same way), the number for a search of digits only or `M-{n}`, and, when the company has a manual scale, the manual tickets whose product or a participant is linked to an id from `ProductCatalog::search_ids` and `PartnerDirectory::search_ids` (`party::search_partner_ids`, `inventory::search_product_ids`): the name only, removed records included, **at most 200 ids per registry and term**, ordered by name; a term matching more finds the manual tickets of the first 200 only.

## Export

- `balancas.csv` leaves the manual scale out.
- `tickets.csv` ends with "Origem" (`Balança` / `Manual`), "Número manual" (`M-{n}`), "Motivo do ticket manual" (the reason's words; "Outro: {texto}"), "Nº do documento de origem", "Lançado por" (the user's id), then the seven columns of "Não lançar" (`docs/stock.md`): when, who, the reason, what covers it, that exit's id, its quantity, and the load posted anyway, and later the removal, the single discount, "Escolhido sem safra" (`Sim` / `Não`), and when and by whom the gross weight was checked; a manual ticket's "Id da balança" is empty.
- `codigos_da_balanca.csv` keeps the manual aliases, with "Ticket manual" in "Id da balança" and empty names.

## Audit

- `register_manual` is by the user (with the assistant connection when there is one), with the whole ticket in `after`; `subject_ids` are the partners chosen.
- Every record whose ticket JSON carries a manual ticket nests its data under `manual` (`number`, `reason`, `reason_text`, `source_document`, `created_by_user_id`, `via_assistant`) next to `"origin": "manual"`, and its `personal_fields` (`manual_ticket_personal_fields`) add `/manual/reason_text` and `/manual/source_document` to the scale ticket's list (plates, participants' names, corrections' reasons). Scale tickets' records are unchanged. `repost` and `revert` records carry only the stock state, so no manual data.

## Tables

| Table | Description |
|---|---|
| `weighing.scales.kind` | `scale` (default) or `manual`; `scales_kind_check`; unique `scales_manual_key (company_id) WHERE kind = 'manual'` |
| `weighing.manual_ticket_counters` | `company_id` (primary key), `last_number` (`> 0`) |
| `weighing.manual_tickets` | `ticket_id` (primary key, references the ticket, `ON DELETE CASCADE`), `company_id`, `number` (unique per company), `reason` (`CHECK` of the four codes), `reason_text` (present exactly with `other`, `manual_tickets_reason_text_check`; at most 10,000 since `20270117110000`, `manual_tickets_reason_text_length_check`), `source_document` (at most 200, `manual_tickets_source_document_length_check`) and `source_document_key` (not empty, present exactly with the document), `created_by_user_id`, `via_assistant` |

Pre-deploy read-only checks for the Maestro (both expected 0): `SELECT count(*) FROM weighing.scales WHERE btrim(name) = '';` and `SET statement_timeout = '30s'; SELECT count(*) FROM weighing.tickets WHERE scale_code ~* '^M-[0-9]+$';`.
