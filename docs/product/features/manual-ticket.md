# Manual ticket (ticket manual)

**Status:** specified; Q-1 to Q-14 (manual) decided by the user 2026-12-15 and Q-20 (manual) 2026-12-16 (`docs/delivery/decisions.md`); the data model waits for the Software Architect (see Contradictions); Q-16 (manual) open, for S2 · **Backlog:** #132 · **Modules:** `weighing` (the ticket, its number, its stock request, lists, corrections, export, audit), `inventory` (unchanged: the same `TicketStockRequested`), `finance`, `fiscal`, `drying` (unchanged, but their reads of tickets through `weighing`'s public queries must include manual tickets), `data_export`, `notification` (#101, when built), the MCP assistant, frontend · **Company kinds:** `GrainMerchant` (the kinds of `weighing`, [authorization](../../../backend/docs/authorization.md))

Rules: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket) (the decided rules, not built), [weighing index](../../../backend/crates/weighing/CLAUDE.md), [Ticket](../../../backend/crates/weighing/docs/tickets.md#ticket), [Stock](../../../backend/crates/weighing/docs/stock.md#stock), [Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket), [Import](../../../backend/crates/weighing/docs/scales-and-import.md#import), [scale removals](../../../backend/crates/weighing/docs/scale-removals.md), [Linking](../../../backend/crates/weighing/docs/linking.md), [weighing integration](../../../backend/crates/weighing/docs/integration.md), [inventory tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [inventory index](../../../backend/crates/inventory/CLAUDE.md) (negative balances), [finance, purchases, sales, withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md) (receipts and their fee), [mcp-assistant](mcp-assistant.md) (full access, preview on every write).

## Problem

The user (2026-12-15): he wants to create tickets in the system with no link to the scale, with the same structure as a scale ticket. Today a ticket exists only when the scale app sends it (`POST /tickets`, which requires `scale_id`, `external_id`, and `scale_code`); a load the scale did not register (the scale's computer was down, the truck was weighed at another company's scale, an old paper ticket) cannot enter the system, so the producer's balance, the sale, the withdrawal, and the fees are wrong or are fixed with manual stock movements that are not tickets.

Who has it: the office clerk who types the paper ticket; the owner, who wants the producer's balance and the stock to show every load.

## Name

"Pesagem avulsa" already means a scale ticket that moves no stock (`third_party`, [third-party-weighing](third-party-weighing.md)). The new ticket is the **"Ticket manual"** (pt-BR on the screens: "Ticket manual", mark "Manual"; origin "Lançado manualmente"; scale tickets' origin "Balança"). The code names are for the Architect; the terms are listed in [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket) and go to `weighing`'s glossary (its `CLAUDE.md`) when it is built.

## What is decided

| Topic | Rule |
|---|---|
| Structure | the same as a scale ticket: direction, product, participants (producer, customer, carrier, driver, grain merchant), gross and tare weights and their times, discounts, plates, harvest choice |
| Scale | no scale: not imported, not linked to any scale's codes |
| Stock | the same check and posting as a scale ticket: `TicketStockRequested` with the final weight, the same `inventory` answers, negative producer balance, own-stock refusal (sobra técnica) |
| Afterwards | the same corrections (reason, "Corrigido"), `revert`, `repost`, remove and purge rules |
| User's answers, 2026-12-15 | Q-1 (c), Q-2 (c), Q-3 (b), Q-4 (b) with the attachment in a later slice, Q-5 (a), Q-6 (a), Q-7 changed (the warning in S1, the "Possível duplicado" mark in S4, no "Substituir" for now), Q-8 (b), Q-9 changed (confirmation from 60 t, cap 100 t, as P-085 of 2026-12-14; on creation and on correction), Q-10 (a), Q-11 changed (only with the "Criar ticket manual" permission), Q-12 (a), Q-13 (a) |
| User's answer, 2026-12-16 | Q-20 (manual) (a): a closed harvest refuses a manual ticket on creation, on a person's correction that changes its date, product, or direction, and on a person's repost; the system's automatic reposts are never blocked (AC-10, AC-14, AC-15). Rejected: (b), refusing only on creation |

## User stories

- As an office clerk, I want to type a ticket the scale did not register (paper ticket, another company's scale, the scale's computer down), so that the producer's balance and the stock include that load.
- As an office clerk, I want the manual ticket to behave like a scale ticket afterwards (correct, revert, repost, sale, withdrawal, NF-e), so that I learn nothing new.
- As an owner, I want to choose who may type manual tickets, and every manual ticket marked, numbered apart, with who typed it and why, so that I can audit typed weights, which are easier to get wrong or to forge than the scale's.
- As an owner, I want a manual ticket never to collide with or be overwritten by the scale's tickets, and to be warned when it may be the same truck as another ticket, so that the grain is not counted twice.

## Acceptance criteria

### Creating

- **AC-1. Create.** Given the owner or a member with the permission "Criar ticket manual", when they create a manual ticket with direction, product (a product of the company measured in kilograms), producer (a partner of the company, or "Estoque próprio"), gross and tare weights, the second weighing's date and time, and the reason, then the ticket is created with origin manual, no scale, its manual number, who created it and when, and goes through `register`'s stock check in the same transaction: `Requested` with `TicketStockRequested` (`quantity_grams` the final weight, `occurred_at` the second weighing time), or `Skipped` for a final weight of 0. The first weighing's date and time is optional; when empty it is the second's. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket), [Stock](../../../backend/crates/weighing/docs/stock.md#stock).
- **AC-2. The links are complete at once.** Given the product and producer are chosen from the company's registries (not scale codes), then a manual ticket never waits in `AwaitingLinks` and never sends the awaiting-link alert. Rule: [Stock](../../../backend/crates/weighing/docs/stock.md#stock).
- **AC-3. The ticket's invariants.** Given a gross weight below the tare, a tare of 0, a second weighing before the first, discounts above the net weight, or two participants of one role, then 422 `invalid` on the field and nothing is written. A product not measured in kilograms answers 422 `product_not_in_kilograms` with its own text, "O ticket só aceita produto medido em quilos." (today's text speaks of linking a scale code); a partner, product, or harvest not in the company, 404 `not_found`. Rule: [Ticket](../../../backend/crates/weighing/docs/tickets.md#ticket), [Linking](../../../backend/crates/weighing/docs/linking.md#usecases).
- **AC-4. No future date.** Given a weighing time after now, then 422 `invalid` "A data da pesagem não pode ser depois de agora." Past dates are accepted, as the retroactive import is. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket).
- **AC-5. Number.** Given a company's manual tickets, then each gets the next number of the company's own sequence, shown as "M-{n}" (M-1, M-2...), never reused, never equal to a scale code because of the prefix; the optional "Nº do documento de origem" (paper ticket, other scale's ticket) is stored and searchable. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket).
- **AC-6. Permission.** Given a member without "Criar ticket manual" (with or without `ticket:create`), then 403; given an integration key (the scale app's), then 403 even with `ticket:create`. The owner gives and removes "Criar ticket manual" as any other permission. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket).
- **AC-7. Reason.** Given no reason, then 422 `invalid` on `reason`. The reason is one of "Balança fora do ar", "Pesado em outra balança", "Ticket antigo em papel", "Outro"; with "Outro" a text is required, from 10 to 200 characters, as the "Não cobrar" reason (Q-14 (manual), user 2026-12-15): given "Outro" with no text, or a text under 10 or over 200 characters, then 422 `invalid` on the text and nothing is written. The text is a personal field in the audit. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket), [Audit](../../../backend/crates/weighing/docs/integration.md#audit).
- **AC-8. Weight limits.** Given a gross weight above 100.000 kg, then 422 `invalid` and nothing is written; given a gross weight from 60.000 kg, inclusive, up to 100.000 kg, then the ticket is saved only with the explicit confirmation of the person who saves it (without it, nothing is written). Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket).
- **AC-9. Harvest.** Given an inbound manual ticket, then the user may choose its harvest (`harvest_id`) or leave it for `inventory`; an outbound one follows the outbound rule (FIFO by harvest once #99 is built). Rule: [Stock, `harvest_id`](../../../backend/crates/weighing/docs/stock.md#stock).
- **AC-10. Closed harvest.** Given a manual ticket whose date falls in a harvest of the product with a closing in force, then 422 "A safra {safra} está fechada. Reabra a safra para lançar um ticket nela." and nothing is written. The same refusal, with the same text, applies when a person corrects or reposts a manual ticket (AC-14, AC-15; Q-20 (manual) (a), user 2026-12-16). The system's automatic reposts (the harvest closing's sobra, the automatic re-send of refused tickets, Q-C 2026-11-04) are never blocked. When the month close (#129) exists, a manual ticket follows the same lock as the other typed dates. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket).
- **AC-11. No pesagem avulsa.** The create form offers no "Pesagem avulsa", and a correction of a manual ticket cannot mark it. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket).
- **AC-12. Discounts (slice 2).** Given an inbound manual ticket, when the user adds discounts, each has a kind from the company's list of discount kinds for manual tickets (registered by users, e.g. Umidade, Impureza; who registers them: Q-16 (manual)), the kilograms typed with up to 3 decimals (never computed by the system, as the scale's are stored as received), and optionally the measured value and percentage; a kind marked moisture counts for `drying` and the drying and cleaning fee exactly as a scale code marked moisture. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket), [Discount](../../../backend/crates/weighing/docs/tickets.md#discount), [DiscountAlias](../../../backend/crates/weighing/docs/linking.md#discountalias).
- **AC-26. Possible duplicate warning (S1).** Given a new manual ticket whose tractor plate and direction match another ticket not removed (scale or manual) whose second weighing is on the same day (Brasília time), when the user saves, then the screen warns "Já existe o ticket {código} com a placa {placa} neste dia. Confira se não é o mesmo caminhão." and the user may still save it; without a tractor plate there is no warning. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket).

### After creating

- **AC-13. Stock answers.** Given a manual ticket `Requested`, then `TicketStockPosted`, `TicketStockRejected`, the negative-producer-balance fact, and the sobra técnica of an own-stock exit apply exactly as to a scale ticket. Rule: [Stock](../../../backend/crates/weighing/docs/stock.md#stock).
- **AC-14. Corrections.** Given a manual ticket, when a user with `ticket:update` corrects it, then the same rules hold (reason, "Corrigido", fields that move the stock only out of the stock, `ticket_in_stock` otherwise), except that the product and the participants are changed by choosing records of the company's registries, not scale codes; a corrected gross weight above 100.000 kg is 422 `invalid`, and from 60.000 kg, inclusive, the correction needs the explicit confirmation of the person who saves it, as on creation (AC-8; P-085, user 2026-12-14). Given a correction that changes the manual ticket's date, product, or direction, when the result falls in a harvest of the (new) product with a closing in force, then 422 "A safra {safra} está fechada. Reabra a safra para lançar um ticket nela." and nothing is written; a correction that changes none of the three is not checked against the closing (AC-10; Q-20 (manual) (a), user 2026-12-16). Rule: [Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket).
- **AC-15. Revert, repost, remove, purge.** Same usecases, permissions, and errors as a scale ticket (`ticket_not_repostable`, `ticket_not_posted`, `ticket_in_stock`), plus one: given a person reposts a manual ticket whose date falls in a harvest of its product with a closing in force, then 422 "A safra {safra} está fechada. Reabra a safra para lançar um ticket nela." and nothing is written. The system's automatic reposts of a manual ticket (the harvest closing's sobra, the automatic re-send of refused tickets) are never blocked by a closing (AC-10; Q-20 (manual) (a), user 2026-12-16). Rule: [Ticket usecases](../../../backend/crates/weighing/docs/tickets.md#usecases).
- **AC-16. Lists and filters.** Given the ticket list, then a manual ticket shows the mark "Manual" in place of the scale's name; the list filters by origin ("Balança" / "Manual"); filtering by a scale never returns a manual ticket; the search finds its number and its "Nº do documento de origem"; every other filter (`direction`, `product_id`, `partner_id`, `stock_status`, `corrected`, `negative_balance`, period) works on it. Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket).
- **AC-17. Detail.** Given a manual ticket's screen, then it shows "Lançado manualmente por {nome} em {data e hora}", the reason, and the "Nº do documento de origem" when there is one.
- **AC-18. Outside every scale flow.** Given a manual ticket, then the scale import (`POST /tickets`) never finds, updates, or conflicts with it; it never gets a presence report, a deletion or change episode, a redo pairing (not for now), or a place in the scale app's reconciliation, and never counts in a scale's daily cap or daily ticket average. Rule: [scale removals](../../../backend/crates/weighing/docs/scale-removals.md).
- **AC-19. Other modules read it as a ticket.** Given a manual ticket, then `finance` (receipts and their drying and cleaning fee, sales, withdrawals and their fee, freights, service contracts and their ticket suggestions, the harvest closing's sobra), `fiscal` (NF-e of the ticket's sale: number, plates, carrier), and `drying` (inbound totals) treat it as a scale ticket; every public query that today reads the product and producer through scale codes (`find_tickets`, `find_service_tickets`, `search_service_tickets`, `find_inbound_totals`, `find_refused_own_stock_exits`) returns it, with its number in place of `scale_code`. Rule: [weighing integration, Public queries](../../../backend/crates/weighing/docs/integration.md#public-queries).
- **AC-20. Audit.** Given a manual ticket created, then one `ActionPerformed` records it by the user, with the whole ticket; the plates, participants' names, and the reason's text in `personal_fields`; and the partners chosen in `subject_ids` (known at creation, unlike a scale ticket's). Rule: [Audit](../../../backend/crates/weighing/docs/integration.md#audit).
- **AC-21. Export.** Given the company's data export, then `tickets.csv` carries each ticket's origin, the manual number, the "Nº do documento de origem", who created it, and the reason; a company with manual tickets and no scale still gets its `balanca/` files. Rule: [weighing integration, Public queries](../../../backend/crates/weighing/docs/integration.md#public-queries).
- **AC-22. Refused by the stock (with #101).** Given a manual ticket `Rejected` (other than the sobra técnica), then the refusal alert of #101 goes to the user who created it, if still a member, else to the owners. Rule: [Alerts, refused tickets](../../../backend/crates/weighing/docs/stock.md#alerts).
- **AC-23. The assistant.** In S1 the assistant cannot create a manual ticket at all, whoever the member is (user 2026-12-15). When the assistant's tool ships: given a member connected with full access who is the owner or has "Criar ticket manual", then the assistant can create a manual ticket only through the preview and the confirmation token, recorded "via assistente"; given a member without that permission, then the assistant cannot create one (refused as on the screen). Rule: [Manual ticket](../../../backend/crates/weighing/docs/tickets.md#manual-ticket), [mcp-assistant](mcp-assistant.md).
- **AC-24. Existing data.** Given the release, then every existing ticket reads as origin "Balança", with its data, stock, and audit unchanged; the change is additive (`backend/docs/production-data.md`).

### Later slices

- **AC-25. Attachment (slice 3).** Given a manual ticket, then the user may attach the photo or PDF of the paper ticket, optional, readable by who reads the ticket; the file rules are the file storage's (#33).
- **AC-27. Possible duplicate mark (slice 4).** Given a scale ticket that arrives matching a manual ticket as in AC-26 (same tractor plate, same direction, same day), then both get the mark "Possível duplicado" and a filter lists them; nothing is reversed automatically. No "Substituir pelo ticket da balança" button for now.

## Slices

| Slice | What the user gets | Modules | Waits for |
|---|---|---|---|
| S1 | Create, list, mark, filter, correct, revert, repost, remove a manual ticket without discounts (enough for outbound tickets, which have no discounts, and for inbound ones without discounts), with the 60 t confirmation and the 100 t cap on creation and on correction (AC-8, AC-14) and the simple possible-duplicate warning on saving (AC-26); export, audit, every downstream read (AC-1 to AC-11, AC-13 to AC-21, AC-24, AC-26). The assistant cannot create a manual ticket at all in S1 (user 2026-12-15) | `weighing`, frontend; `data_export` reads through `weighing` | the Architect's model (code dependencies only) |
| S2 | Discounts on inbound manual tickets, with moisture for drying and the fee (AC-12) | `weighing`, frontend | Q-16 (manual) |
| S3 | The paper ticket's attachment (AC-25) | `weighing`, file storage, frontend | #33 |
| S4 | The "Possível duplicado" mark and its filter (AC-27) | `weighing`, frontend | S1 |
| — | The assistant (AC-23) and the refusal alert (AC-22) come with the assistant's next batch and with #101 | `mcp`, `notification` | those batches |

If the user prefers inbound tickets only with discounts, S1 and S2 ship together.

## Checks against the modules

| Module | Finding |
|---|---|
| `weighing` | the `Ticket` requires `scale_id`, `external_id` (unique per scale), `scale_code`, and `sent_fingerprint`, and holds its product, participants, and discounts as **scale aliases** (`alias_id`); every alias belongs to one scale and is created only by the import. A manual ticket has none of these: see Contradictions 1. Alerts are addressed to the scale's responsible (none here: AC-22). The new permission "Criar ticket manual" goes in `PERMISSIONS` and in the index's permission list when built |
| `inventory` | nothing changes: `TicketStockRequested` and its answers carry no scale; the harvest closing state is read for AC-10 (a port for the Architect) |
| `finance` | follows `inventory`'s movements (receipt, sale, withdrawal, fees) by `ticket_id`; reads tickets through `TicketDirectory` (`find_tickets`, `find_service_tickets`, `search_service_tickets`, `find_refused_own_stock_exits`), which today resolve owner and product through aliases |
| `fiscal` | reads `find_tickets` (plates); a manual outbound ticket's sale is issued the same way |
| `drying` | reads `find_inbound_totals`, which leaves out tickets whose product alias isn't linked and reads moisture from discount aliases |
| scale removals (B1 built; B2, B3 on `agent/int-scale`) | everything is keyed by scale (presence route by `scale_id` and `external_id`, daily cap per scale, redo pairing "of the same scale"); a manual ticket stays out (AC-18). No conflict with B2/B3 as long as manual tickets have no scale. AC-27 (S4) adds a check to the import's path, outside the removal flows |
| `data_export` | `export_company` gives nothing "for a company without scales" (AC-21 changes it) |
| MCP assistant | full access means every usecase the member can do, always with a preview; AC-23 adds that the member must be the owner or have "Criar ticket manual" |
| `party` | partners are read through `PartnerDirectory`; roles `broker`, `employee`, `supplier` are not ticket roles, as in the import |

## Out of scope

- Tickets of a farm (`Farm`): farms record harvests in `farming`.
- A manual ticket created from an NF-e or the producer's note (nota do produtor); reading weights from a photo by OCR.
- Computing discounts from a classification table (the system never computes discounts; no such table exists).
- A manual ticket of a product that "não vai ao estoque" (Lenha): the scale's `no_stock` mark stays a scale-code mark.
- A manual pesagem avulsa (Q-10 (a)).
- Turning a manual ticket into a scale ticket, or the reverse; the "Substituir pelo ticket da balança" button (Q-7 (c), not now).
- A manual ticket as the redo ticket of a ticket deleted at the scale (Q-13 (a), not now).
- Printing the manual ticket (the printable forms, #87, [printable-forms](printable-forms.md), may add it later).

## Contradictions

1. **"The same structure" vs the ticket's model.** A ticket's product, participants, and discounts are scale codes (aliases) of its scale, and `scale_id`, `external_id`, `scale_code`, `sent_fingerprint` are required ([Ticket](../../../backend/crates/weighing/docs/tickets.md#ticket), [Linking](../../../backend/crates/weighing/docs/linking.md)). A manual ticket chooses partners and products from the registries. How to store it (a company "virtual scale" whose codes are created already linked, or direct links on the ticket with the scale fields optional) is a technical choice for the Software Architect (in progress on `agent/arch-manual`), with the Database Architect for the migration; either way every read that goes through aliases must include manual tickets (AC-16, AC-19).
2. **Backlog numbers** #126 to #131 are already used on other branches (ADR 0042, `agent/po-socio`); this feature takes #132. The Maestro checks the number when merging.

## Open questions (for the user, in pt-BR)

- **Q-16 (manual). Quem cadastra os tipos de desconto dos tickets manuais (etapa 2).**
  - (a) Quem já pode marcar os códigos de desconto da balança como umidade (`discount_alias:update`).
  - (b) Uma permissão nova, "Cadastrar tipos de desconto".
  - (c) Só o dono.
  - **Recomendo (a):** é a mesma pessoa que hoje cuida da marcação de umidade, que decide a taxa de secagem.
