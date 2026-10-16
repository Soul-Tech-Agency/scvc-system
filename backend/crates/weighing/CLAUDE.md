# Module: weighing

The company's scales and the tickets they produce (truck weighings), the link between how each scale identifies participants, products, and discounts and what the system knows about them, the stock entry or exit each ticket generates, and the alerts about tickets that don't reach the stock.

**Not this module's responsibility:**
- Registering partners (customers, producers, carriers, grain merchants, drivers): `party` module
- Registering products and keeping the stock: `inventory` module
- Reading the scale: a local automation next to each scale does that and only calls this module's API
- Issuing integration keys: `auth` module
- Sending the alerts: `notification` module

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
| Peso líquido | `net_weight_kg` |
| Peso final (após descontos) | `final_weight_kg` |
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
| Vincular ao cadastro do sistema | link an alias |
| Situação no estoque | `stock_status` |
| Relançar no estoque | `repost` |
| Desfazer o lançamento (estorno) | `revert` |
| Responsável pela balança | `responsible_user_id` |
| Importação retroativa | old tickets sent through the same import |
| Estoque próprio (a própria companhia como produtor na balança) | `own_stock` |
| Safra do ticket | `harvest_id` (an `inventory` harvest) |
| Pesagem avulsa (de terceiros) | `third_party` |
| Corrigir o ticket | `update` a `Ticket` (see Correcting a ticket) |

## Import

Tickets are sent by a local automation running next to each scale, through this module's API.

- The automation authenticates with an integration key of the company that has `ticket:create` (see Authorization in `backend/CLAUDE.md`), and sends the `scale_id` of the scale it reads. It must be a scale of the company that isn't removed; otherwise `register` returns `NotFound`.
- It sends only finished tickets, with both weighings done.
- The API receives weights in whole kilograms. If the scale works in tons with decimals, the automation converts them.
- The scale usually has two identifiers for a ticket: its internal id (`external_id`) and the code given to the producer (`scale_code`). Both are stored. If the scale has only one of them, the automation sends it in both fields.
- The automation sends `third_party` as `true` for a pesagem avulsa (a third party's truck the company weighs, which never moves the stock; see Stock); absent means `false`. A user can change it later (see Correcting a ticket). The company charges nothing for it: a pesagem avulsa generates nothing in `finance`.
- Resending is safe: if the scale already has a ticket with the same `external_id` and the data is identical to what the scale sent the first time (`sent_fingerprint`) or to the ticket's current data, `register` returns the existing ticket, as it is now, without an error. Otherwise, it returns `UseCaseError::Conflict` with code `ticket_conflict` and changes nothing: a resend never changes a ticket, and a ticket the scale sent wrong is corrected by a user (see Correcting a ticket).
- `external_id` stays unique within the scale even among removed tickets, so a resend can't bring back a ticket someone removed: it gets the conflict. Purging the ticket frees the id.
- Only `scale_id`, `external_id`, `scale_code`, `direction`, the two weights, and the two weighing times are required. Everything else is optional, so a ticket is never rejected because the scale left a field blank:
  - a product, participant, or discount with a code but a blank name keeps its code, with no name (the screens show the code);
  - one with a name but a blank code is dropped, because it can't be linked; one with both blank is ignored;
  - a plate keeps only its letters and digits (see `Plate`); one left empty is treated as absent.
- Dates and times come in ISO 8601 with the UTC offset (e.g., `2026-10-13T14:20:00-03:00`) and are stored as `TIMESTAMPTZ`.
- **Retroactive import:** tickets weighed before the company started using the system come through the same route. The automation sends them oldest first, and they move the stock like any other ticket (see Stock).

## Entities

### Scale

A scale of the company. Each scale has its own automation and its own registrations, so ticket ids and codes can repeat between scales.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among scales not removed (e.g., "Balança da matriz") |
| responsible_user_id | `Uuid` | required; the member who receives the scale's alerts (see Alerts); must be able to read the company's tickets, checked with `MembershipDirectory` for `ticket:read` (`DomainError::Rule` with code `invalid_responsible`) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`; a removed scale accepts no tickets |

### Ticket

Aggregate: loaded and saved together with its product, participants, discounts, corrections, and stock state. What the scale sent changes only through a user's correction (see Correcting a ticket); the stock fields (`stock_status` to `alerted_at`) change as the ticket goes to the stock, and are kept in their own table (see Tables).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| scale_id | `Uuid` | the `Scale` that weighed it |
| external_id | `String` | required; the ticket's internal id in the scale; unique within the scale, including removed tickets (see Import) |
| scale_code | `String` | required; the ticket code given to the producer |
| direction | `Direction` | required |
| tare_weight_kg | `i32` | required; greater than 0 |
| gross_weight_kg | `i32` | required; greater than or equal to `tare_weight_kg` |
| first_weighing_at | `DateTime<Utc>` | required; when the first weighing happened |
| second_weighing_at | `DateTime<Utc>` | required; when the second weighing happened; not before `first_weighing_at` |
| tractor_plate | `Option<Plate>` | |
| trailer_plates | `Vec<Plate>` | in the order they came; can be empty |
| product | `Option<TicketProduct>` | |
| participants | `Vec<Participant>` | at most one per partner type |
| discounts | `Vec<Discount>` | at most one per discount alias; their total `weight_kg` cannot exceed `net_weight_kg` |
| third_party | `bool` | a pesagem avulsa, which never moves the stock (see Stock); sent by the automation, `false` when absent; a user can change it (see Correcting a ticket) |
| sent_fingerprint | `String` | SHA-256 (hex) of the ticket's data as the scale sent it the first time, after normalization: every field `register` receives, in a fixed order; set in `new`, never changed; compared with a resend's (see Import) |
| corrections | `Vec<TicketCorrection>` | every correction, oldest first (see Correcting a ticket); a ticket with at least one is "Corrigido" |
| stock_status | `StockStatus` | see Stock |
| stock_movement_id | `Option<Uuid>` | the `inventory` movement, once `Posted` |
| stock_rejection | `Option<String>` | the code of `inventory`'s last refusal (see Stock) |
| harvest_id | `Option<Uuid>` | the harvest a user chose for the ticket's stock (see Stock); `None` = `inventory` picks it |
| alerted_at | `Option<DateTime<Utc>>` | when the last alert about this ticket went out (see Alerts) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

Computed, never received from outside:
- `net_weight_kg()` = `gross_weight_kg - tare_weight_kg`
- `final_weight_kg()` = `net_weight_kg` minus the sum of the discounts' `weight_kg`

The scale calculates the discounts. `weighing` stores them as received and never recalculates them.

### TicketProduct

The ticket's product. Exists only inside a `Ticket`.

| Field | Type | Rules |
|---|---|---|
| name | `Option<String>` | exactly as it came on this ticket (`None` when the scale sent the code without a name), or the alias's name when a correction chose the alias |
| alias_id | `Uuid` | the product alias for the scale's product code (see Linking) |

### Participant

A person or company that took part in the ticket. Exists only inside a `Ticket`.

| Field | Type | Rules |
|---|---|---|
| partner_type | `PartnerType` (shared_kernel) | the participant's role in this ticket |
| name | `Option<String>` | exactly as it came on this ticket (`None` when the scale sent the code without a name), or the alias's name when a correction chose the alias |
| alias_id | `Uuid` | the participant alias for the scale's participant code (see Linking) |

### Discount

A discount the scale applied to the ticket. Exists only inside a `Ticket`.

| Field | Type | Rules |
|---|---|---|
| name | `Option<String>` | exactly as it came on this ticket (`None` when the scale sent the code without a name) |
| alias_id | `Uuid` | the discount alias for the scale's discount code (see Linking) |
| measured_value | `Option<Decimal>` | the analysis result as the scale reports it (e.g., `18.0` for 18% moisture); greater than or equal to 0; `rust_decimal`, `NUMERIC(9,3)` in the database |
| discount_percentage | `Option<Decimal>` | the discount rate applied; between 0 and 100; `NUMERIC(6,3)` in the database |
| weight_kg | `i32` | required; greater than or equal to 0; the kilograms discounted |

### TicketCorrection

A user's correction of a ticket. Exists only inside a `Ticket`; never changed or removed.

| Field | Type | Rules |
|---|---|---|
| corrected_at | `DateTime<Utc>` | set in `new` |
| user_id | `Uuid` | the user who corrected it |
| reason | `String` | required, 3 to 500 characters after trimming (`DomainError::Invalid` with field `reason`) |
| fields | `Vec<String>` | the names of the fields it changed (e.g., `gross_weight_kg`, `participants.producer`) |

### ParticipantAlias

A participant as registered in one scale's software, identified by that scale's code for one partner type.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| scale_id | `Uuid` | the scale whose registry this code belongs to |
| partner_type | `PartnerType` (shared_kernel) | |
| external_id | `String` | the participant's code in the scale; unique together with `scale_id` and `partner_type` |
| name | `Option<String>` | the latest name received for this code; `None` until a ticket brings one, and a ticket without a name never erases it |
| normalized_name | `String` | used only for searching (see Linking) |
| partner_id | `Option<Uuid>` | the `party` partner this alias is linked to; `None` while unlinked |
| own_stock | `bool` | only for a `Producer` alias: linked to the company itself, for tickets of the company's own grain (e.g., its sales); never together with `partner_id` |
| created_at | `DateTime<Utc>` | set in `new` |

### ProductAlias

A product as registered in one scale's software, identified by that scale's code. It is linked to a product of the `inventory` module.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| scale_id | `Uuid` | the scale whose registry this code belongs to |
| external_id | `String` | the product's code in the scale; unique within the scale |
| name | `Option<String>` | the latest name received for this code; `None` until a ticket brings one, and a ticket without a name never erases it |
| normalized_name | `String` | used only for searching (see Linking) |
| product_id | `Option<Uuid>` | the `inventory` product this alias is linked to; `None` while unlinked |
| created_at | `DateTime<Utc>` | set in `new` |

### DiscountAlias

A discount kind as registered in one scale's software (moisture, impurity, shrinkage, damaged grains, and any other the scale uses), identified by that scale's code. Discount kinds are not a fixed list: a new kind appears in the system the first time the scale sends it, with no code change.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| scale_id | `Uuid` | the scale whose registry this code belongs to |
| external_id | `String` | the discount's code in the scale; unique within the scale |
| name | `Option<String>` | the latest name received for this code; `None` until a ticket brings one, and a ticket without a name never erases it |
| normalized_name | `String` | used only for searching (see Linking) |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `Direction`: `Inbound` (entrada) or `Outbound` (saída). Stored as `inbound` / `outbound`.
- `Plate`: a vehicle plate. Normalized to uppercase letters and digits only: every other character (spaces, hyphens, dots...) is dropped, and a plate left empty is absent. There is no country format check, because trucks from other Mercosur countries use other formats.
- `StockStatus`: `Skipped`, `AwaitingLinks`, `Requested`, `Posted`, `Rejected`, `ReversalRequested`, or `Reverted` (see Stock). Stored as `skipped` / `awaiting_links` / `requested` / `posted` / `rejected` / `reversal_requested` / `reverted`.
- `PartnerType` and `TicketStockKind`: from `shared_kernel`. `PartnerType` is stored as `customer`, `producer`, `carrier`, `grain_merchant`, or `driver`.

## Stock

Every ticket with a product and a net weight above 0, except a pesagem avulsa (`third_party`), moves the stock in `inventory`: an inbound ticket is an entry and an outbound ticket an exit. `weighing` asks for it with the `TicketStockRequested` event, and `inventory` answers with `TicketStockPosted` or `TicketStockRejected`.

| `TicketStockRequested` field | Value |
|---|---|
| `kind` | `Entry` for `Inbound`, `Exit` for `Outbound` |
| `product_id` | the `inventory` product linked to the ticket's product alias |
| `owner_id` | the partner linked to the ticket's `Producer` participant, or `None` (the company's own stock) when that alias is `own_stock` |
| `counterparty_id` | for an `Outbound` ticket, the partner linked to its `Customer` participant, if any: the buyer, for `finance`; `None` otherwise |
| `harvest_id` | the ticket's `harvest_id`, if a user chose one; otherwise `None`, and `inventory` picks the harvest by the ticket's date |
| `quantity_grams` | `net_weight_kg() × 1000`: the discounts don't change the stock |
| `occurred_at` | `second_weighing_at` |

The owner is always the producer: the scale always sends a `Producer` participant, in both directions. A ticket's links are complete when its product alias is linked to a product and its `Producer` participant's alias is linked to a partner or is `own_stock`. A ticket without a `Producer` participant never completes: it waits in `AwaitingLinks`, with alerts, until someone removes it.

| `stock_status` | Meaning |
|---|---|
| `Skipped` | a pesagem avulsa (`third_party`), no product, or a net weight of 0: the ticket never goes to the stock |
| `AwaitingLinks` | links are missing (see Alerts) |
| `Requested` | `TicketStockRequested` was published; waiting for `inventory` |
| `Posted` | `inventory` recorded the movement, kept in `stock_movement_id` |
| `Rejected` | `inventory` refused it; `stock_rejection` has the code (`insufficient_stock`, `product_not_found`, `product_unit_not_kilogram`, `owner_not_found`, `harvest_not_found`, or `invalid` for a quantity that isn't positive); any other code is kept as it comes |
| `ReversalRequested` | `revert` published `TicketStockReversalRequested`; waiting for `inventory` |
| `Reverted` | `inventory` reversed the movement; the ticket no longer counts in the stock |

- `register` sets `Skipped`; or `Requested` when the links are complete, publishing the event in the same transaction; or `AwaitingLinks`.
- Linking an alias doesn't touch tickets. Every minute, `app` runs `RequestTicketStockUseCase`, which moves the tickets in `AwaitingLinks` whose links are now complete to `Requested`, oldest `second_weighing_at` first, each in its own transaction with its event and its `ActionPerformed`. So a link and a ticket that arrive at the same time never miss each other, and old tickets reach the stock in the order they were weighed.
- `repost` puts a `Rejected` or `Reverted` ticket through the same check again: `Requested`, with a new event, `AwaitingLinks`, or `Skipped` (a ticket corrected to have no product or a net weight of 0). It clears `stock_rejection`. It can also set the ticket's `harvest_id` (or clear it, so `inventory` picks the harvest): to move a posted ticket to another harvest, `revert` it, then `repost` it with that harvest. The frontend suggests the most recent harvest, and the user can pick an earlier one.
- `revert` undoes a `Posted` ticket: it becomes `ReversalRequested` and publishes `TicketStockReversalRequested` with its `stock_movement_id`. `inventory` answers `TicketStockReversed` (the ticket becomes `Reverted`, and `stock_movement_id` is cleared) or `TicketStockReversalRejected` (it goes back to `Posted`, with the code in `stock_rejection`: `insufficient_stock`, `product_not_found`, `movement_not_found`, or `invalid` for a reversal `inventory` can't build).
- A ticket posted with the wrong producer or product is fixed by correcting the alias link, then `revert`, then `repost`. What was sent is final until then: relinking an alias doesn't change the stock by itself.
- When the alias link is right but the ticket is wrong (the operator picked another code, or a weight or time is wrong), `revert` it, correct it (see Correcting a ticket), then `repost` it.
- Removed tickets never go to the stock: the jobs ignore them.
- A producer who wants to withdraw more than he has gets his outbound ticket `Rejected` with `insufficient_stock`. He buys the difference (a transfer with purpose `Sale` from the company's own stock to him, which `finance` turns into a sale at the lousa plus the withdrawal markup, R$ 10,00 per saca by default), and then the ticket is reposted.
- `inventory`'s answers change a ticket only in the status that waits for them (`Requested` or `ReversalRequested`); any other answer is ignored.

## Correcting a ticket

A user corrects a ticket the scale sent wrong (a weight, a time, a plate, the producer or product code the operator picked, whether it is a pesagem avulsa) with `UpdateTicketUseCase` (`PATCH /tickets/{id}`, with only the fields that change).

- Owner or `ticket:update`, and only a user: an integration key gets `UseCaseError::Forbidden`, because the scale never corrects a ticket (see Import). A removed ticket is `NotFound`.
- Every correction needs a `reason` ("Motivo da correção") and adds a `TicketCorrection` to the ticket, with who, when, the reason, and the fields changed. A ticket with corrections shows the "Corrigido" mark: `get` returns them, and `list` returns `corrected` (true with at least one) and filters by it. The values before and after stay in the audit. A request that changes nothing is `DomainError::Rule` with code `ticket_unchanged`.
- Never change: `scale_id`, `external_id`, `sent_fingerprint`, and the stock fields (`stock_status` to `alerted_at`), which only Stock changes.
- **Fields that don't move the stock**, in any status: `scale_code`, `first_weighing_at`, `tractor_plate`, `trailer_plates`, `discounts`, and the `Carrier`, `Driver`, and `GrainMerchant` participants.
- **Fields that move the stock**, only while the ticket isn't in the stock (`Skipped`, `AwaitingLinks`, `Rejected`, or `Reverted`): `direction`, `tare_weight_kg`, `gross_weight_kg`, `second_weighing_at`, `product`, the `Producer` and `Customer` participants, and `third_party`. Otherwise it is `DomainError::Rule` with code `ticket_in_stock` ("Desfaça o lançamento do ticket no estoque antes de corrigir este campo."), and the user `revert`s the ticket first.
- The product and each participant change by choosing another alias of the ticket's scale (of the same partner type, for a participant), or are removed (`null`); the ticket takes the alias's current name. An alias of another scale is `NotFound`. Aliases are still created only by the scale. `discounts` is sent whole: the new list, each with a discount alias of the ticket's scale.
- After the change, every invariant of `register` holds (weights, times, one participant per type, discounts not above the net weight).
- After a change to a field that moves the stock:
  - a ticket marked `third_party` becomes `Skipped`, and `stock_rejection` is cleared;
  - any other `Skipped` or `AwaitingLinks` ticket goes through `register`'s check again: `Skipped`, `Requested` (publishing `TicketStockRequested` in the same transaction), or `AwaitingLinks`. So unmarking `third_party` sends the ticket to the stock like a new one;
  - any other `Rejected` or `Reverted` ticket keeps its status, and the user sends it to the stock with `repost`.
- So a posted ticket is fixed with `revert`, then `update` once it is `Reverted`, then `repost`; `finance` undoes what the old movement created and follows the new one.
- One `ActionPerformed` (`weighing.ticket.update`), with the whole ticket before and after (the fields above, with its product, participants, discounts, and corrections), the participants' names, the plates, and the corrections' reasons in `personal_fields` (`/participants/0/name`, `/tractor_plate`, `/trailer_plates/0`, `/corrections/0/reason`...), and the partners linked to its participants' aliases, before and after, in `subject_ids` (see Audit).

## Alerts

Every scale has a responsible member (`responsible_user_id`), who is told when tickets wait too long to reach the stock.

- Every hour, `app` runs `AlertAwaitingTicketsUseCase`. It takes the tickets not removed that are in `AwaitingLinks` more than 24 hours after they arrived (`created_at`) and weren't alerted in the last 24 hours (`alerted_at`), groups them by scale, and for each scale publishes one `TicketsAwaitingStockDetected` with the scale, its responsible, and the number of tickets. In the same transaction, it sets `alerted_at` on those tickets, with one `ActionPerformed` per scale.
- So the responsible gets a message about 24 hours after a ticket gets stuck, and another one every 24 hours while it stays stuck.
- `notification` sends the message by WhatsApp: to the responsible, if they are still a member of the company, or else to the company's owners.
- This job and `RequestTicketStockUseCase` read tickets of every company, the only reads in this module not filtered by one company. They act on each ticket with `Actor::system(None, ticket_company_id)`.

## Audit

Personal data in this module's audit records (see Audit in `backend/CLAUDE.md`):

- `personal_fields`: the plates (`/tractor_plate`, `/trailer_plates/0`...), the participants' names (`/participants/0/name`...), a participant alias's `/external_id` (a scale may use a CPF or CNPJ as the participant's code) and `/name`, and every free text a user writes (notes, descriptions, reasons). Today the only free text is each correction's `reason` (`/corrections/0/reason`...), in the records that carry a corrected ticket (`update`, `remove`, `purge`; a `register` record never has a correction); a free-text field added later to a ticket or a scale goes in `personal_fields` too.
- `subject_ids`: every partner the record is about. A record that carries the whole ticket lists the partners linked to its participants' aliases at the time of the record, whatever their role (producer, customer, carrier, driver, grain merchant); `update` lists them before and after. A participant alias's `update` lists its partner before and after, and `weighing.partner_purged` the purged partner.
- Deliberately not marked: the scale's name, the product and discount names and codes (labels, not free text); the stock records (`repost`, `revert`, `request_stock`, `apply_stock_result`), which hold only the stock state and have no `personal_fields` or `subject_ids`; and users (the correction's `user_id`, the scale's `responsible_user_id`), which are not in `subject_ids`.
- A partner's purge anonymizes every personal field of each record that lists it in `subject_ids`, including the other participants' names and the plates of the same ticket (the `audit` module's design).

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
scale:create  scale:read  scale:update  scale:delete
ticket:create  ticket:read  ticket:update  ticket:delete
participant_alias:read  participant_alias:update
product_alias:read  product_alias:update
discount_alias:read
```

`ticket:update` covers `update` (correcting a ticket), `repost`, and `revert`.

## Usecases

### Scale

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `scale:create` | name unique within the company; see `responsible_user_id` in Scale |
| get / list | owner or `scale:read` | `list` is ordered by `name, id` |
| update | owner or `scale:update` | only the name and the responsible can change |
| remove | owner or `scale:delete` | the scale stops accepting tickets; its tickets and aliases stay |
| purge | owner only | only for a scale without tickets (`DomainError::Rule` with code `scale_has_tickets`); also deletes its aliases |

### Ticket

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `ticket:create` (in practice, the scale automation's key) | see Import and Stock; resolves the product, each participant, and each discount to the scale's aliases (see Linking) in the same transaction |
| get / list | owner or `ticket:read` | `list` is ordered by `second_weighing_at DESC, id DESC`; filters: `scale_id`, a period by `second_weighing_at`, `scale_code`, `direction`, `third_party`, `corrected`, `stock_status`, `product_alias_id`, `participant_alias_id`, `product_id` (tickets whose product alias is linked to that `inventory` product), and `partner_id` (tickets where any participant's alias is linked to that partner, optionally only for one `partner_type`) |
| repost | owner or `ticket:update` | `RepostTicketUseCase`; only for a `Rejected` or `Reverted` ticket (`DomainError::Rule` with code `ticket_not_repostable`); takes an optional `harvest_id`, which must be a harvest of the company (`HarvestCatalog`, `NotFound` otherwise); see Stock |
| revert | owner or `ticket:update` | `RevertTicketUseCase`; only for a `Posted` ticket (`DomainError::Rule` with code `ticket_not_posted`); see Stock |
| update | owner or `ticket:update`, users only | `UpdateTicketUseCase`; see Correcting a ticket |
| remove | owner or `ticket:delete` | blocked while `Requested`, `Posted`, or `ReversalRequested` (`DomainError::Rule` with code `ticket_in_stock`) |
| purge | owner only | same block as `remove`; frees the `external_id` |
| request_stock | `System` only | `RequestTicketStockUseCase`, run every minute by `app` (see Stock) |
| alert_awaiting | `System` only | `AlertAwaitingTicketsUseCase`, run every hour by `app` (see Alerts) |
| apply_stock_result | `System` only | `ApplyStockResultUseCase`, called by the `TicketStockPosted`, `TicketStockRejected`, `TicketStockReversed`, and `TicketStockReversalRejected` subscribers (see Stock) |

### ParticipantAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `participant_alias:read` | `list` filters: `scale_id`, `partner_type`, linked or unlinked (`own_stock` counts as linked), `partner_id`, and a search by name or code |
| update | owner or `participant_alias:update` | links the alias to a partner (sets `partner_id`; the partner must exist in the company, checked with `PartnerDirectory`), or a `Producer` alias to the company's own stock (sets `own_stock`), or unlinks it; nothing else changes |
| register / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

### ProductAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `product_alias:read` | `list` filters: `scale_id`, linked or unlinked, `product_id`, and a search by name or code |
| update | owner or `product_alias:update` | links the alias to an `inventory` product (sets `product_id`) or unlinks it (sets `None`); nothing else changes. The product is checked with `ProductCatalog`: it must exist in the company (`NotFound`) and be measured in kilograms (`DomainError::Rule` with code `product_not_in_kilograms`), because tickets weigh in kilograms |
| register / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

### DiscountAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `discount_alias:read` | `list` filters: `scale_id` and a search by name or code |
| register / update / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

## Linking scale codes to the system

Each scale identifies participants, products, and discounts by its own code (`external_id`) and sends a name that can change and can be duplicated. The same person can have two registrations in the scale, such as "Marco" with code 15 and "Marco Antonio" with code 87.

1. When a ticket is registered, each participant is looked up among its scale's participant aliases by `(partner_type, external_id)`, the product among its scale's product aliases by `external_id`, and each discount among its scale's discount aliases by `external_id`. If there is none, a new alias is created. If it exists and the ticket brings a different name, the alias takes the new name; a ticket without a name leaves it as it is. This must be safe under concurrent requests: unique index plus `INSERT ... ON CONFLICT`, then read the alias.
2. Each registration in a scale is one alias. Two registrations of the same person ("Marco" and "Marco Antonio") are two aliases: the user links both to the same partner, and from then on their tickets come together when filtering by that partner. Products work the same way: two scale codes for the same product ("MILHO" and "MILHO EM GRAO") are two product aliases, both linked to the same `inventory` product.
3. Aliases belong to one scale, because each scale has its own registries: code 15 in one scale and code 15 in another are different aliases. The same person in two scales means two aliases, both linked to the same partner.
4. Participant aliases are also per partner type, because a scale's codes can repeat between its registries (code 15 can be a customer and also a different driver). If the same person appears under two types, both aliases are linked to the same partner.
5. Linking or unlinking takes effect immediately in every search and filter, for past and future tickets (for the stock, see Stock). Linking never changes a ticket: it keeps the names as they came (only a correction changes a ticket; see Correcting a ticket).
6. Discount aliases have nothing to link to. They exist so that every discount kind the scale uses is known to the system, and so that discounts can be totaled by kind.
7. `normalized_name` exists only for searching, so that "marco antonio" finds "MARCO ANTÔNIO": lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation removed, spaces trimmed and collapsed. An alias list's search also matches the code (`external_id`), normalized the same way, so a code the scale sent without a name is found by typing it ("prd087" finds "PRD-087").
8. `weighing` stores only the `partner_id` and the `product_id`, and never reads `party`'s or `inventory`'s tables. It checks them through its ports (see Ports); the frontend gets names and lists from `party`'s and `inventory`'s APIs.

## Routes

The standard routes (`/scales`, `/tickets`, `/participant-aliases`, `/product-aliases`, `/discount-aliases`), plus `POST /tickets/{id}/repost` and `POST /tickets/{id}/revert`. Participant and product aliases have only `GET` (list and one) and `PATCH`; discount aliases only `GET`.

- `POST /tickets` is the import (see Import): it answers 201 with the new ticket, or 200 with the existing one when the resend is identical. `third_party`, the plates, the product, the participants (`partner_type`, `external_id`, `name`), and the discounts (`external_id`, `name`, `measured_value`, `discount_percentage`, `weight_kg`) may be absent or `null`, and so may each entry's `external_id` and `name` (see Import for blank codes, names, and plates); a product, participant, or discount without a name is answered with `name` `null`. `measured_value` and `discount_percentage` come as numbers or strings.
- Responses embed the names the screens show as flat fields. A ticket carries `scale_name`, `scale_responsible_user_id`, and `scale_responsible_name`; its product, the alias's code (`external_id`) and the linked `product_id`, `product_name`, `product_category`, `product_subcategory`, and `product_unit` (so a member with only `ticket:read` sees them); each participant, the alias's `external_id`, `partner_id`, `partner_name`, and `own_stock`; each discount, the alias's `external_id`; `harvest_name`; `corrected`; and each correction's `user_name`. A scale carries `responsible_name` and `last_ticket_at` (when its latest ticket arrived, removed or not). Aliases carry `scale_name`, and `partner_name` or `product_name`; a product alias also carries `product_category`, `product_subcategory`, and `product_unit`. Names come through the ports, only for the active company: a partner, product, or harvest no longer found, or a user who is no longer a member, gives `null` (and so do the product's category, subcategory, and unit).
- Weights are whole kilograms; `net_weight_kg`, `discount_weight_kg`, and `final_weight_kg` are computed. `measured_value` and `discount_percentage` are answered as decimal strings without trailing zeros (`"18"`, `"3.125"`).
- `GET /tickets` takes the filters of the Usecases table, plus `from` and `to` (ISO 8601 with an offset, on `second_weighing_at`, both included) and `search`: part of the ticket code, of the scale's ticket id, of a plate (letters and digits), or of a participant's or the product's name, as it came on the ticket or as its code is named now (without accents or capitals). `scale_code` matches the whole code; `partner_type` needs `partner_id`. `GET /tickets/{id}` and the list return the same ticket, with its corrections oldest first.
- `PATCH /tickets/{id}` takes `reason` and only the fields that change: `scale_code`, `direction`, the weights, the weighing times, `tractor_plate` (`null` or blank clears it), `trailer_plates` (the whole list), `product` (an alias id, or `null`), `participants` (an object keyed by role, `producer`, `customer`, `carrier`, `driver`, `grain_merchant`, each an alias id or `null`), `discounts` (the whole list, each `alias_id`, `measured_value`, `discount_percentage`, `weight_kg`), and `third_party`. A discount kept from the ticket keeps its name; a new one takes its alias's name.
- `POST /tickets/{id}/repost` takes `{ harvest_id }`: a harvest of the company, `null` to let `inventory` pick it, or absent (`{}`) to keep the ticket's choice. `POST /tickets/{id}/revert` has no body.
- `PATCH /participant-aliases/{id}` takes `{ partner_id }` (a partner), `{ own_stock: true }` (a producer to the company's own stock), or `{ partner_id: null, own_stock: false }` (unlink); a field left out keeps its side of the link. `PATCH /product-aliases/{id}` takes `{ product_id }` or `{ product_id: null }`.
- Scales are listed by `name, id`; aliases newest first (`created_at DESC, id DESC`), with `linked` (`own_stock` counts as linked) and a `search` by part of the name or of the code (`external_id`), without accents, capitals, or punctuation (see Linking).
- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`. An update of a scale or an alias that changes nothing writes nothing.
- Scale names, codes, names, and searches are trimmed, and `invalid` when they hold a control character or exceed 200 characters. A plate keeps only its letters and digits, uppercase, and is `invalid` only above 200 of them; in a correction too, a plate left empty is absent (a blank `tractor_plate` clears it, a blank entry of `trailer_plates` is dropped). The correction's `reason` may have line breaks.
- `RequestTicketStockUseCase` and `AlertAwaitingTicketsUseCase` run through `request_ticket_stock(pool, request_id)` and `alert_awaiting_tickets(pool, request_id)`, which `app` schedules every minute and every hour.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/CLAUDE.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `scale_name_in_use` | 409 | Já existe uma balança com este nome nesta companhia. | scale `register` or `update` with the name of another scale of the company, not removed |
| `invalid_responsible` | 422 | O responsável precisa ser membro da companhia e poder ver os tickets. | scale `register` or `update` with a responsible who isn't the owner or a member with `ticket:read` |
| `scale_has_tickets` | 422 | A balança tem tickets e não pode ser apagada. Apague os tickets dela antes. | scale `purge` of a scale with tickets, removed or not |
| `ticket_conflict` | 409 | A balança já enviou este ticket com outros dados. Um ticket enviado errado é corrigido no sistema. | a resend that matches neither the first send nor the ticket as it is now |
| `ticket_conflict` | 409 | Este ticket foi removido do sistema e não pode ser recebido de novo. | a resend of a removed ticket |
| `ticket_unchanged` | 422 | A correção não altera nenhum campo do ticket. | ticket `update` that changes nothing |
| `ticket_in_stock` | 422 | Desfaça o lançamento do ticket no estoque antes de corrigir este campo. | ticket `update` of a field that moves the stock while `Requested`, `Posted`, or `ReversalRequested` |
| `ticket_in_stock` | 422 | Desfaça o lançamento do ticket no estoque antes de removê-lo. | ticket `remove` or `purge` while `Requested`, `Posted`, or `ReversalRequested` |
| `ticket_not_repostable` | 422 | Só um ticket recusado pelo estoque ou com o lançamento desfeito pode ser relançado. | `repost` of a ticket not `Rejected` or `Reverted` |
| `ticket_not_posted` | 422 | Só um ticket lançado no estoque pode ter o lançamento desfeito. | `revert` of a ticket not `Posted` |
| `own_stock_not_producer` | 422 | Só um produtor pode ser vinculado ao estoque da companhia. | participant alias `update` to the own stock on an alias that isn't a `Producer` |
| `product_not_in_kilograms` | 422 | Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos. | product alias `update` to a product not measured in kilograms |

A scale, ticket, alias, partner, product, or harvest that doesn't exist in the company answers 404 `not_found`, and so does an alias of another scale, or of another role, chosen in a correction. An integration key that tries to correct a ticket gets 403 `forbidden`. A ticket changed at the same time (its `version`), or a scale purged while a ticket arrives (a ticket or alias whose scale is gone, or a scale that a ticket arrived for), answers the kernel's 409 `conflict`; the stock answers and the jobs that meet one are retried.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)`, `names(company_id, ids)` | `party::find_partners` |
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, `measured_in_kilograms`, `category`, `subcategory` (`None` when the product has none), and `unit` of the products that exist and aren't removed | `inventory::find_products` |
| `MembershipDirectory` | `allows(company_id, user_id, permission)`: whether the user is the owner of that company, or a member with that permission; `names(company_id, user_ids)`: the names of those users who are members of that company | `party::find_membership`, `party::find_member_contacts` |
| `HarvestCatalog` | `exists(company_id, harvest_id)`: whether the harvest exists in the company and isn't removed; `names(company_id, ids)`: the names of those that do | `inventory::find_harvests` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_tickets(company_id, ids)` | `Vec<TicketSummary>` (`id`, `scale_code`, `direction` (`inbound` or `outbound`), `net_weight_kg`, `carrier_id`: the partner linked to the `Carrier` participant, if any, `tractor_plate`, `trailer_plates`, and `second_weighing_at`) of the tickets that exist and are not removed | `finance` and `fiscal`, through their `TicketDirectory` ports |
| `export_company(company_id)` | the company's files for its data export, in `balanca/`: `balancas.csv`, `tickets.csv` (with `third_party`, the stock status, and whether it was corrected), `participantes_dos_tickets.csv`, `descontos_dos_tickets.csv`, `correcoes_dos_tickets.csv`, and `codigos_da_balanca.csv` (the participant, product, and discount aliases), in the format of `crates/data_export/CLAUDE.md`; it reads a removed company; none for a company without scales. In `tickets.csv`, `stock_rejection` is written in short words: `insufficient_stock` "Saldo insuficiente", `product_not_found` "Produto não encontrado", `owner_not_found` "Dono não encontrado", `harvest_not_found` "Safra não encontrada", `invalid` "Dados inválidos", `product_unit_not_kilogram` "Produto não está em quilos", `movement_not_found` "Movimento não encontrado", and any other code as it came; in `correcoes_dos_tickets.csv`, `corrected_at` has its seconds (`dd/mm/aaaa HH:mm:ss`) | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `TicketStockRequested` | a ticket becomes `Requested` (`register`, `request_stock`, or `repost`) | `ticket_id`, `company_id`, `kind`, `product_id`, `owner_id`, `counterparty_id`, `harvest_id`, `quantity_grams`, `occurred_at` (see Stock) | `inventory` (records the entry or exit) |
| `TicketStockReversalRequested` | after `revert` | `ticket_id`, `company_id`, `movement_id` | `inventory` (reverses the movement) |
| `TicketsAwaitingStockDetected` | `alert_awaiting`, once per scale | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_count` | `notification` (sends the alert) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyPurged` | `party` | purges all of the company's scales, tickets, and aliases (already in its data export) |
| `PartnerPurged` | `party` | unlinks every participant alias linked to that partner (`partner_id` back to `None`) |
| `ProductPurged` | `inventory` | unlinks every product alias linked to that product (`product_id` back to `None`) |
| `TicketStockPosted` | `inventory` | `Requested` → `Posted`, keeping `movement_id` in `stock_movement_id` |
| `TicketStockRejected` | `inventory` | `Requested` → `Rejected`, keeping `code` in `stock_rejection` |
| `TicketStockReversed` | `inventory` | `ReversalRequested` → `Reverted`, clearing `stock_movement_id` |
| `TicketStockReversalRejected` | `inventory` | `ReversalRequested` → `Posted`, keeping `code` in `stock_rejection` |

## Tables

All tables live in the `weighing` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `weighing.scales` | scales; unique `(company_id, name)` among those not removed |
| `weighing.tickets` | what the scale sent, changed only by a user's correction, with `third_party`, `sent_fingerprint`, and the aggregate's `version` (see Concurrency in `backend/CLAUDE.md`); unique `(scale_id, external_id)` including removed tickets; index on `(company_id, scale_code)`; `trailer_plates` is a `TEXT[]` in the original order; `discount_weight_kg` holds the sum of the discounts; `net_weight_kg` and `final_weight_kg` are generated columns, for totals in SQL; `tractor_plate` and `deleted_at` are the only nullable columns |
| `weighing.ticket_products` | the product of each ticket that has one, 1:1 (primary key `ticket_id`): `name` and `alias_id`; index on `alias_id` |
| `weighing.ticket_stock` | the stock state of each ticket, 1:1 (primary key `ticket_id`): `stock_status`, `stock_movement_id`, `stock_rejection`, `harvest_id`, and `alerted_at`, with `CHECK` constraints tying the movement and the rejection to the status; a partial index on the tickets in `awaiting_links`, for the jobs |
| `weighing.ticket_participants` | participants of each ticket; primary key `(ticket_id, partner_type)` |
| `weighing.ticket_corrections` | the corrections of each ticket; primary key `(ticket_id, corrected_at)`; `fields` is a non-empty `TEXT[]` |
| `weighing.ticket_discounts` | discounts of each ticket, with their `position` in the order they came; primary key `(ticket_id, alias_id)` |
| `weighing.participant_aliases` | participants as registered in each scale; unique `(scale_id, partner_type, external_id)` |
| `weighing.product_aliases` | products as registered in each scale; unique `(scale_id, external_id)` |
| `weighing.discount_aliases` | discount kinds as registered in each scale; unique `(scale_id, external_id)` |
| `weighing.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

- **Subjects of a `register` record linked later.** A ticket's `register` record has no subjects when its participants are linked to partners only later (scales create aliases unlinked), so a partner purge never anonymizes the plates and names in that record. Should there be a rule for it? Until decided, `subject_ids` are taken from the links at the time of the record, and linking an alias later never changes past audit records.
