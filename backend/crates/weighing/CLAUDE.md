# Module: weighing

The company's scales and the tickets they produce (truck weighings), the link between how each scale identifies participants, products, and discounts and what the system knows about them, the stock entry or exit each ticket generates, and the alerts about tickets that don't reach the stock.

**Not this module's responsibility:**
- Registering partners (customers, producers, carriers, grain merchants, drivers): `party` module
- Registering products and keeping the stock: `inventory` module
- Reading the scale: a local automation next to each scale does that and only calls this module's API
- Issuing integration keys: `auth` module
- Sending the alerts: `notification` module

This file is the module's index: the rules every task here needs, then the topic files in `docs/`, one business subject each. Read only the topic files the task touches.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/scales-and-import.md` | `Scale` and its usecases; the scale program download (`GET /scale-program`); the import from the scale automation (`POST /tickets`, resends, `ticket_conflict`, blank fields, retroactive import) | working on scales, on the scale automation's API, or on what a ticket accepts when it arrives |
| `docs/tickets.md` | `Ticket`, `TicketProduct`, `Participant`, `Discount`, the value objects (`Direction`, `Plate`, `StockStatus`), the Ticket usecases table, the response fields of tickets, scales, and aliases, `GET /tickets` filters and search, ticket tables | reading, listing, showing, or removing tickets, or the API's response shapes |
| `docs/stock.md` | Stock (`TicketStockRequested`, `stock_status`, `repost`, `revert`, the every-minute job, the negative producer balance and its rollout reposts) and Alerts (the immediate alerts and their every-minute job, the old every-hour job), `weighing.ticket_stock`, `weighing.ticket_alerts` | anything about a ticket reaching, leaving, or waiting for the stock, harvests, or alerts |
| `docs/corrections.md` | Correcting a ticket (`UpdateTicketUseCase`, `PATCH /tickets/{id}`, which fields move the stock), `TicketCorrection`, its errors and table | correcting a ticket, the "Corrigido" mark, or marking a pesagem avulsa |
| `docs/linking.md` | Linking scale codes to the system; `ParticipantAlias`, `ProductAlias`, `DiscountAlias` (and its moisture mark), their usecases, routes, errors, and tables | linking a scale's participant or product code, marking a discount code as moisture, own stock, alias lists and search |
| `docs/scale-removals.md` | Tickets deleted or changed at the scale as built (B1 to B3): the presence report, the episodes and their states, the automatic path, the review decisions, the deletion reason, the redo pairing, filters, summary, errors, tables | anything about a ticket deleted or changed at the scale, its review, its reason or its redo |
| `docs/manual-tickets.md` | Manual tickets (#132, ADR 0049): the hidden manual scale and its kind filter, numbering, `RegisterManualTicketUseCase`, the duplicate check, their responses, list and search, export, audit, tables | anything about a manual ticket, or a new query on `weighing.scales` or the aliases |
| `docs/integration.md` | Ports, public queries (`find_tickets`, `export_company`), events published and consumed, Audit (`personal_fields`, `subject_ids`), `weighing.inbox` | another module reads or reacts to `weighing`, an event or port changes, or any usecase that writes an audit record |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Balança | `Scale` |
| Ticket da balança | `Ticket` |
| ID do ticket na balança | `external_id` (of the `Ticket`) |
| Código do ticket (o que vai para o produtor) | `scale_code` |
| Código na balança (participante, produto, desconto) | `external_id` (of the alias) |
| Tara | `tare_weight_kg` |
| Peso bruto | `gross_weight_kg` |
| Peso líquido ("líquido sem desconto": bruto menos tara) | `net_weight_kg` |
| Peso final ("líquido total", "líquido com desconto": o líquido menos os descontos, exato ao grama; o que vai para o estoque) | `final_weight_kg` |
| Peso lançado no estoque | `stock_weight_kg` (`null` for a ticket sent before the stock took the final weight: it took the net weight) |
| Data e hora da 1ª pesagem | `first_weighing_at` |
| Data e hora da 2ª pesagem | `second_weighing_at` |
| Entrada | `Direction::Inbound` |
| Saída | `Direction::Outbound` |
| Placa do cavalo | `tractor_plate` |
| Placas da carreta | `trailer_plates` |
| Desconto | `Discount` |
| Resultado da análise (ex.: umidade medida) | `measured_value` |
| Percentual de desconto | `discount_percentage` |
| Participante | `Participant` |
| Participante como cadastrado na balança | `ParticipantAlias` |
| Produto como cadastrado na balança | `ProductAlias` |
| Desconto como cadastrado na balança | `DiscountAlias` |
| Desconto de umidade (o código marcado como umidade) | `moisture` (of the `DiscountAlias`) |
| Vincular ao cadastro do sistema | link an alias |
| Situação no estoque | `stock_status` |
| Relançar no estoque | `repost` |
| Desfazer o lançamento (estorno) | `revert` |
| Responsável pela balança | `responsible_user_id` |
| Importação retroativa | old tickets sent through the same import |
| Estoque próprio (a própria companhia como produtor na balança) | `own_stock` |
| Safra do ticket | `harvest_id` (an `inventory` harvest) |
| Pesagem avulsa (de terceiros) | `third_party` |
| Corrigir o ticket | `update` a `Ticket` (see `docs/corrections.md`) |
| Ticket manual | `TicketOrigin::Manual` (`docs/manual-tickets.md`) |
| Número do ticket manual (M-{n}) | `number` (of `ManualTicketData`) |
| Nº do documento de origem | `source_document` |
| Motivo do ticket manual | `ManualReason` |
| Possível duplicado (S4, not built) | — |

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
scale:create  scale:read  scale:update  scale:delete
ticket:create  ticket:read  ticket:update  ticket:delete
participant_alias:read  participant_alias:update
product_alias:read  product_alias:update
discount_alias:read  discount_alias:update
manual_ticket:create
```

`ticket:update` covers `update` (correcting a ticket), `repost`, `revert`, and the decisions on a ticket deleted or changed at the scale (reason, "Estornar", "Manter no sistema", "Aplicar alteração", "Manter versão do sistema", undoing a redo pair; users only). The presence report uses `ticket:create`, like the import. `manual_ticket:create` ("Criar ticket manual", owner-granted, people only) creates a manual ticket and runs its duplicate check; `ticket:create` never does (see `docs/manual-tickets.md`).

## Routes

The standard routes (`/scales`, `/tickets`, `/participant-aliases`, `/product-aliases`, `/discount-aliases`), plus `POST /tickets/{id}/repost`, `POST /tickets/{id}/revert`, the routes of `docs/scale-removals.md`, and `GET /scale-program` (the scale app's installer, see `docs/scales-and-import.md`). Participant, product, and discount aliases have only `GET` (list and one) and `PATCH`.

- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`. An update of a scale or an alias that changes nothing writes nothing.
- Scale names, codes, names, and searches are trimmed, and `invalid` when they hold a control character or exceed 200 characters. A plate keeps only its letters and digits, uppercase, and is `invalid` only above 200 of them; in a correction too, a plate left empty is absent (a blank `tractor_plate` clears it, a blank entry of `trailer_plates` is dropped). The correction's `reason` may have line breaks.

Each topic file lists the routes of its subject.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

Each topic file lists the codes of its subject.

A scale, ticket, alias, partner, product, or harvest that doesn't exist in the company answers 404 `not_found`, and so does an alias of another scale, or of another role, chosen in a correction. An integration key that tries to correct a ticket gets 403 `forbidden`. A ticket changed at the same time (its `version`), or a scale purged while a ticket arrives (a ticket or alias whose scale is gone, or a scale that a ticket arrived for), answers the kernel's 409 `conflict`; the stock answers and the jobs that meet one are retried.

## Tables

All tables live in the `weighing` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

Each topic file lists the tables of its subject.

## Subjects of a `register` record linked later

A ticket's `register` record has no subjects when its participants are linked to partners only later (scales create aliases unlinked), so a partner purge never anonymizes the plates and names in that record. Decided by the user on 2026-11-27: `subject_ids` stay the links at the time of the record, and linking an alias later never changes past audit records. On a partner's or a user's purge, the records whose names match the person's name (ignoring case, accents, and spaces) are listed for review by the company's owners (the role that purges a partner; the platform admin never reads a company's data), never anonymized automatically; an owner anonymizes each match or dismisses it, and the list keeps a match at most 90 days. The whole review is in `docs/product/features/partner-purge-name-review.md` (at the repository root, decided 2026-11-27; not built, backlog #91).

## Pending (do not implement until defined)

- Manual ticket (#132), Q-16 (manual): who registers the discount kinds of manual tickets (blocks S2).
