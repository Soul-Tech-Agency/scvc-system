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
| Estoque próprio (a própria empresa como produtor na balança) | `own_stock` |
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
- Only `scale_id`, `external_id`, `scale_code`, `direction`, the two weights, and the two weighing times are required. Everything else is optional, so a ticket is never rejected because the scale left a field blank.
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
| name | `String` | required, cannot be empty; exactly as it came on this ticket, or the alias's name when a correction chose the alias |
| alias_id | `Uuid` | the product alias for the scale's product code (see Linking) |

### Participant

A person or company that took part in the ticket. Exists only inside a `Ticket`.

| Field | Type | Rules |
|---|---|---|
| partner_type | `PartnerType` (shared_kernel) | the participant's role in this ticket |
| name | `String` | required, cannot be empty; exactly as it came on this ticket, or the alias's name when a correction chose the alias |
| alias_id | `Uuid` | the participant alias for the scale's participant code (see Linking) |

### Discount

A discount the scale applied to the ticket. Exists only inside a `Ticket`.

| Field | Type | Rules |
|---|---|---|
| name | `String` | required, cannot be empty; exactly as it came on this ticket |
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
| name | `String` | the latest name received for this code |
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
| name | `String` | the latest name received for this code |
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
| name | `String` | the latest name received for this code |
| normalized_name | `String` | used only for searching (see Linking) |
| is_moisture | `bool` | marked by a user: this discount kind is the moisture reading ("Umidade"), whose `measured_value` `finance` reads to bill drying per moisture point (decided 2026-11-24, #56 S11); default `false`; at most one per scale (a second one is `DomainError::Rule` with code `moisture_alias_exists`, text from `ux-ui-designer`); the scale never sets it |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `Direction`: `Inbound` (entrada) or `Outbound` (saída). Stored as `inbound` / `outbound`.
- `Plate`: a vehicle plate. Normalized to uppercase letters and digits only (spaces and hyphens removed); cannot be empty. There is no country format check, because trucks from other Mercosur countries use other formats.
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
| `Rejected` | `inventory` refused it; `stock_rejection` has the code (`insufficient_stock`, only for a product outside `Grain` since #32, `product_not_found`, `product_unit_not_kilogram`, `owner_not_found`, `harvest_not_found`, `invalid_quantity` ("A quantidade do ticket é inválida."), or `counterparty_not_found` ("O cliente do ticket não está cadastrado nesta empresa."); both texts approved 2026-11-22, board question 29) |
| `ReversalRequested` | `revert` published `TicketStockReversalRequested`; waiting for `inventory` |
| `Reverted` | `inventory` reversed the movement; the ticket no longer counts in the stock |

- `register` sets `Skipped` (also for a ticket the automation sends with `third_party: true`, accepted since #6: decided 2026-11-22, board question 26; it never goes to the stock, rejected: 422 until #8); or `Requested` when the links are complete, publishing the event in the same transaction; or `AwaitingLinks`.
- Linking an alias doesn't touch tickets. Every minute, `app` runs `RequestTicketStockUseCase`, which moves the tickets in `AwaitingLinks` whose links are now complete to `Requested`, oldest `second_weighing_at` first, each in its own transaction with its event and its `ActionPerformed`. So a link and a ticket that arrive at the same time never miss each other, and old tickets reach the stock in the order they were weighed.
- `repost` puts a `Rejected` or `Reverted` ticket through the same check again: `Requested`, with a new event, `AwaitingLinks`, or `Skipped` (a ticket corrected to have no product or a net weight of 0). It clears `stock_rejection`. It can also set the ticket's `harvest_id` (or clear it, so `inventory` picks the harvest): to move a posted ticket to another harvest, `revert` it, then `repost` it with that harvest. The frontend suggests the most recent harvest, and the user can pick an earlier one.
- `revert` undoes a `Posted` ticket: it becomes `ReversalRequested` and publishes `TicketStockReversalRequested` with its `stock_movement_id`. `inventory` answers `TicketStockReversed` (the ticket becomes `Reverted`, and `stock_movement_id` is cleared) or `TicketStockReversalRejected` (it goes back to `Posted`, with the code in `stock_rejection`: `insufficient_stock` (only a product outside `Grain`; a grain reversal goes negative, #32 N6), `product_not_found`, `movement_not_found`, or `owner_not_found`, the ticket's partner was purged, shown as "O parceiro deste movimento não está mais cadastrado." (approved 2026-11-22, block L)).
- A ticket posted with the wrong producer or product is fixed by correcting the alias link, then `revert`, then `repost`. What was sent is final until then: relinking an alias doesn't change the stock by itself.
- When the alias link is right but the ticket is wrong (the operator picked another code, or a weight or time is wrong), `revert` it, correct it (see Correcting a ticket), then `repost` it.
- Removed tickets never go to the stock: the jobs ignore them.
- A producer may withdraw more grain than he has (decided 2026-11-23, #32, `docs/product/features/negative-grain-balance.md` at the repository root): the outbound ticket of a `Grain` product is `Posted` and his balance goes negative (see Stock and owners and Harvests in `crates/inventory/CLAUDE.md`); `insufficient_stock` remains only for a product outside `Grain` weighed in kg. Buying the difference is no longer required; when the producer agrees to buy instead of owing grain, the office still registers a transfer with purpose `Sale` from the company's own stock to him, which `finance` turns into a sale at the lousa plus the withdrawal markup (R$ 10,00 per saca by default) (N7).
- Tickets `Rejected` with `insufficient_stock` before #32 stay `Rejected`: nothing reposts them; a user reposts each one, and it is checked by the current rule (N11).
- `inventory`'s answers change a ticket only in the status that waits for them (`Requested` or `ReversalRequested`); any other answer is ignored.

## Rule error texts

Approved by the user (2026-11-22, board question 27):

| Code | Text |
|---|---|
| `ticket_not_repostable` | Só é possível relançar um ticket rejeitado ou desfeito. |
| `ticket_not_posted` | Só é possível desfazer um ticket lançado no estoque. |
| `ticket_in_stock` (remove, purge) | Desfaça o lançamento do ticket no estoque antes de excluí-lo. |
| `invalid_responsible` | O responsável precisa ser membro da empresa com acesso aos tickets. |
| `scale_has_tickets` | A balança tem tickets e não pode ser apagada. |
| `product_not_in_kilograms` | O produto precisa ser medido em quilos. |
| `ticket_conflict` | Este ticket já foi enviado com outros dados. |
| `name_in_use` (scale) | Já existe uma balança com este nome. |

`ticket_in_stock` on a correction keeps its own text (see Correcting a ticket).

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
- One `ActionPerformed` (`weighing.ticket.update`), with the whole ticket before and after (the fields above, with its product, participants, and discounts), the participants' names and the plates in `personal_fields` (`/participants/0/name`, `/tractor_plate`, `/trailer_plates/0`...), and the partners linked to its participants' aliases, before and after, in `subject_ids`.

## Alerts

Every scale has a responsible member (`responsible_user_id`), who is told when tickets wait too long to reach the stock.

- Every hour, `app` runs `AlertAwaitingTicketsUseCase`. It takes the tickets not removed that are in `AwaitingLinks` more than 24 hours after they arrived (`created_at`) and weren't alerted in the last 24 hours (`alerted_at`), groups them by scale, and for each scale publishes one `TicketsAwaitingStockDetected` with the scale, its responsible, and the number of tickets. In the same transaction, it sets `alerted_at` on those tickets, with one `ActionPerformed` per scale.
- So the responsible gets a message about 24 hours after a ticket gets stuck, and another one every 24 hours while it stays stuck.
- `notification` sends the message by WhatsApp: to the responsible, if they are still a member of the company, or else to the company's owners.
- This job and `RequestTicketStockUseCase` read tickets of every company, the only reads in this module not filtered by one company. They act on each ticket with `Actor::system(None, ticket_company_id)`.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
scale:create  scale:read  scale:update  scale:delete
ticket:create  ticket:read  ticket:update  ticket:delete
participant_alias:read  participant_alias:update
product_alias:read  product_alias:update
discount_alias:read  discount_alias:update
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
| get / list | owner or `ticket:read` | `list` is ordered by `second_weighing_at DESC, id DESC`; filters: `scale_id`, a period by `second_weighing_at`, `scale_code`, `direction`, `third_party`, `corrected`, `stock_status` (one value, or a comma-separated list of at most the 7 values, combined by OR, e.g. `awaiting_links,rejected` for "Precisam de atenção"; an unknown value is `DomainError::Invalid` with field `stock_status`), `product_alias_id`, `participant_alias_id`, `product_id` (tickets whose product alias is linked to that `inventory` product), and `partner_id` (tickets where any participant's alias is linked to that partner, optionally only for one `partner_type`) |
| repost | owner or `ticket:update` | `RepostTicketUseCase`; only for a `Rejected` or `Reverted` ticket (`DomainError::Rule` with code `ticket_not_repostable`); takes an optional `harvest_id`, which must be a harvest of the company (`HarvestCatalog`, `NotFound` otherwise); see Stock |
| revert | owner or `ticket:update` | `RevertTicketUseCase`; only for a `Posted` ticket (`DomainError::Rule` with code `ticket_not_posted`); see Stock |
| update | owner or `ticket:update`, users only | `UpdateTicketUseCase`; see Correcting a ticket |
| remove | owner or `ticket:delete` | blocked while `Requested`, `Posted`, or `ReversalRequested` (`DomainError::Rule` with code `ticket_in_stock`) |
| purge | owner only | same block as `remove`; frees the `external_id`. The frontend asks the owner to type a confirmation before calling it (design Q31). Its `ActionPerformed` (`weighing.ticket.purge`) keeps the whole ticket in `before` (the fields listed in Correcting a ticket, with its product, participants, discounts, and corrections), with the participants' names and the plates in `personal_fields` and the partners linked to its participants' aliases in `subject_ids`, so who purged it, when, and what it held stay in the audit. A name of a participant whose alias isn't linked to a partner, and the plates when neither the `Carrier` nor the `Driver` participant is linked to a partner, are written already anonymized (`"[anonymized]"`), since no later purge could reach them (decided 2026-11-22) |
| summary | owner or `ticket:read` | `SummarizeTicketsUseCase`, `GET /tickets/summary`, for the home dashboard (`docs/product/features/home-dashboard.md` and `docs/architecture/dashboard-contract.md` section 4.2, at the repository root); changes nothing. Today's tickets are the tickets not removed whose `second_weighing_at` falls on the current date in Brasília time: their count per `direction` and their total net weight per `direction`, also split per `inventory` product currently linked to the ticket's product alias (`by_product`; a ticket without a product, or whose alias isn't linked, counts in the row with `product_id` `None`); pesagens avulsas (`third_party`) only as a count of their own, out of the weights and out of `by_product`. `by_product` has only the products with a ticket today, each with its name from `ProductCatalog` (`None` for a product removed since), ordered by name (no name last), then `product_id`. Also the count of every ticket not removed in `AwaitingLinks` or `Rejected`, of any day (`needs_attention`). Totals only: no participant, plate, or document. The response also has `date` (today in Brasília) and `as_of` (the time of the read, with the Brasília offset), and is sent with `Cache-Control: no-store`. Integration keys holding `ticket:read` may call it |
| request_stock | `System` only | `RequestTicketStockUseCase`, run every minute by `app` (see Stock) |
| alert_awaiting | `System` only | `AlertAwaitingTicketsUseCase`, run every hour by `app` (see Alerts) |
| apply_stock_result | `System` only | `ApplyStockResultUseCase`, called by the `TicketStockPosted`, `TicketStockRejected`, `TicketStockReversed`, and `TicketStockReversalRejected` subscribers (see Stock) |

### ParticipantAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `participant_alias:read` | `list` filters: `scale_id`, `partner_type`, linked or unlinked (`own_stock` counts as linked), `partner_id`, and a search by name |
| update | owner or `participant_alias:update` | links the alias to a partner (sets `partner_id`; the partner must exist in the company, checked with `PartnerDirectory`), or a `Producer` alias to the company's own stock (sets `own_stock`), or unlinks it; nothing else changes |
| register / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

### ProductAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `product_alias:read` | `list` filters: `scale_id`, linked or unlinked, `product_id`, and a search by name |
| update | owner or `product_alias:update` | links the alias to an `inventory` product (sets `product_id`) or unlinks it (sets `None`); nothing else changes. The product is checked with `ProductCatalog`: it must exist in the company (`NotFound`) and be measured in kilograms (`DomainError::Rule` with code `product_not_in_kilograms`), because tickets weigh in kilograms |
| register / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

### DiscountAlias

| Usecase | Who can | Rules |
|---|---|---|
| get / list | owner or `discount_alias:read` | `list` filters: `scale_id` and a search by name |
| update | owner or `discount_alias:update` | only `is_moisture` (#56 S11): marks or unmarks the alias as the scale's moisture reading; changes no ticket; `ActionPerformed` `weighing.discount_alias.update`, before and after |
| register / remove / purge | — | not exposed: aliases are created by ticket `register` and deleted only with their scale or company |

## Linking scale codes to the system

Each scale identifies participants, products, and discounts by its own code (`external_id`) and sends a name that can change and can be duplicated. The same person can have two registrations in the scale, such as "Marco" with code 15 and "Marco Antonio" with code 87.

1. When a ticket is registered, each participant is looked up among its scale's participant aliases by `(partner_type, external_id)`, the product among its scale's product aliases by `external_id`, and each discount among its scale's discount aliases by `external_id`. If there is none, a new alias is created. If it exists and the name changed, the alias takes the new name. This must be safe under concurrent requests: unique index plus `INSERT ... ON CONFLICT`, then read the alias.
2. Each registration in a scale is one alias. Two registrations of the same person ("Marco" and "Marco Antonio") are two aliases: the user links both to the same partner, and from then on their tickets come together when filtering by that partner. Products work the same way: two scale codes for the same product ("MILHO" and "MILHO EM GRAO") are two product aliases, both linked to the same `inventory` product.
3. Aliases belong to one scale, because each scale has its own registries: code 15 in one scale and code 15 in another are different aliases. The same person in two scales means two aliases, both linked to the same partner.
4. Participant aliases are also per partner type, because a scale's codes can repeat between its registries (code 15 can be a customer and also a different driver). If the same person appears under two types, both aliases are linked to the same partner.
5. Linking or unlinking takes effect immediately in every search and filter, for past and future tickets (for the stock, see Stock). Linking never changes a ticket: it keeps the names as they came (only a correction changes a ticket; see Correcting a ticket).
6. Discount aliases have nothing to link to. They exist so that every discount kind the scale uses is known to the system, and so that discounts can be totaled by kind. One alias per scale can be marked as moisture (`is_moisture`, #56 S11).
7. `normalized_name` exists only for searching, so that "marco antonio" finds "MARCO ANTÔNIO": lowercase, accents removed (Unicode NFD, dropping combining marks), punctuation removed, spaces trimmed and collapsed.
8. `weighing` stores only the `partner_id` and the `product_id`, and never reads `party`'s or `inventory`'s tables. It checks them through its ports (see Ports); the frontend gets names and lists from `party`'s and `inventory`'s APIs.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)`, `names(company_id, ids)` | `party::find_partners` |
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, and `measured_in_kilograms` of the products that exist and aren't removed | `inventory::find_products` |
| `MembershipDirectory` | `allows(company_id, user_id, permission)`: whether the user is the owner of that company, or a member with that permission | `party::find_membership` |
| `HarvestCatalog` | `exists(company_id, harvest_id)`: whether the harvest exists in the company and isn't removed | `inventory::find_harvests` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_tickets(company_id, ids)` | `Vec<TicketSummary>` (`id`, `direction`, `net_weight_kg`, `carrier_id`: the partner linked to the `Carrier` participant, if any, `tractor_plate`, `trailer_plates`, and `second_weighing_at`) of the tickets that exist and are not removed; also `final_weight_kg`, `owner_id` (the partner linked to the `Producer` participant, `None` for `own_stock` or unlinked), `product_id` (the product linked to its product alias, if any), `third_party`, `stock_status`, and `moisture` (the `measured_value` of its discount whose alias `is_moisture`, if any) (#56; fields only added) | `finance` and `fiscal`, through their `TicketDirectory` ports |
| `search_tickets(company_id, owner_id, product_id, from, until)` | the same `TicketSummary` for the inbound tickets not removed whose owner and product are those, with `second_weighing_at` between the two Brasília dates, ordered by `second_weighing_at, id`; at most 500 | `finance`, for service contract ticket suggestions (#56) |
| `export_company(company_id)` | the company's files for its data export, in `balanca/`: `balancas.csv`, `tickets.csv` (with `third_party`, the stock status, and whether it was corrected), `participantes_dos_tickets.csv`, `descontos_dos_tickets.csv`, `correcoes_dos_tickets.csv`, and `codigos_da_balanca.csv` (the participant, product, and discount aliases), in the format of `crates/data_export/CLAUDE.md`; it reads a removed company; none for a company without scales | `data_export`, through its `CompanyDataSource` port |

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
| `weighing.tickets` | what the scale sent, changed only by a user's correction, with `third_party` and `sent_fingerprint`; unique `(scale_id, external_id)` including removed tickets; indexes on `(company_id, second_weighing_at DESC, id DESC)` (the list's order) and `(company_id, scale_code)`; `CHECK (discount_weight_kg BETWEEN 0 AND gross_weight_kg - tare_weight_kg)`; `trailer_plates` is a `TEXT[]` in the original order; `discount_weight_kg` holds the sum of the discounts; `net_weight_kg` and `final_weight_kg` are generated columns, for totals in SQL; `tractor_plate` and `deleted_at` are the only nullable columns |
| `weighing.ticket_products` | the product of each ticket that has one, 1:1 (primary key `ticket_id`): `company_id`, `name`, and `alias_id`; index on `alias_id` |
| `weighing.ticket_stock` | the stock state of each ticket, 1:1 (primary key `ticket_id`): `stock_status`, `stock_movement_id`, `stock_rejection`, `harvest_id`, and `alerted_at`, with `CHECK` constraints tying the movement and the rejection to the status; partial indexes on the tickets in `awaiting_links` (for the jobs and the summary) and in `rejected` (`ticket_stock_rejected_idx`, for the summary) |
| `weighing.ticket_participants` | participants of each ticket; primary key `(ticket_id, partner_type)`; `company_id`; index on `alias_id` |
| `weighing.ticket_corrections` | the corrections of each ticket; primary key `(ticket_id, corrected_at)`; `fields` is a non-empty `TEXT[]` |
| `weighing.ticket_discounts` | discounts of each ticket; primary key `(ticket_id, alias_id)`; `company_id`; index on `alias_id` |
| `weighing.participant_aliases` | participants as registered in each scale; unique `(scale_id, partner_type, external_id)` |
| `weighing.product_aliases` | products as registered in each scale; unique `(scale_id, external_id)` |
| `weighing.discount_aliases` | discount kinds as registered in each scale; unique `(scale_id, external_id)`; `is_moisture BOOLEAN NOT NULL DEFAULT false` (#56, only added; every existing row reads `false`) with a partial unique index on `(scale_id) WHERE is_moisture` |
| `weighing.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

- The ticket's child tables (`ticket_products`, `ticket_participants`, `ticket_discounts`, `ticket_stock`, `ticket_corrections`) carry `company_id`, with composite foreign keys `(company_id, ticket_id)` → `tickets` and `(company_id, alias_id)` → the alias tables, each on `UNIQUE (company_id, id)`.
- Every change of `ticket_stock` is guarded: `UPDATE ... WHERE stock_status = $expected` on a ticket not removed; 0 rows affected means another writer got there first, and the usecase does nothing more. `remove` and `purge` take `FOR UPDATE` on the ticket before checking its status.
- Aliases are upserted in a fixed order (the product, the participants by `(partner_type, external_id)`, the discounts by `external_id`), rewriting a row only when its name changed (`... DO UPDATE ... WHERE name IS DISTINCT FROM EXCLUDED.name`).
- Decimals are checked against their column (at most 3 places, within `NUMERIC(9,3)` or `NUMERIC(6,3)`) before the database, as `DomainError::Invalid`.
- `ticket_participants (company_id, alias_id, partner_type)` references `participant_aliases (company_id, id, partner_type)`, which has `UNIQUE (company_id, id, partner_type)`, so a participant always points to an alias of its own type.
- Size limits on what `register` receives, after trimming, as `DomainError::Invalid` with the field: codes (`external_id`, `scale_code`, and the codes of the product, participants, and discounts) up to 64 characters; names up to 200; each plate up to 10 after normalization; at most 5 trailer plates, 5 participants, and 30 discounts.
- `revert` clears `stock_rejection`, like `repost`.
- The stock job takes at most 500 tickets per run, each in its own transaction; a ticket that fails is logged (its id and company only) and skipped, and the run goes on.
- `PATCH /participant-aliases/{id}`: an absent field means no change; `partner_id: null` unlinks, and linking a partner or setting `own_stock` clears the other.
- Audit actions: `weighing.ticket.register`, `.request_stock`, `.repost`, `.revert`, `.apply_stock_result`, and `weighing.scale.alert_awaiting`.

## Pending (do not implement until defined)

From the rules review of 2026-11-23. Options, recommendation, and impact for each item are in `docs/product/decisoes-para-o-luan.md` (at the repository root), under the item's code. Until each one is decided, the rules above stand.

1. **Discounts and the producer's balance (PENDENTE — decisão do Luan; B1.1, backlog #33):** today `quantity_grams` is the net weight, and the discounts don't change the stock (see Stock). Open: (a) the final weight (`final_weight_kg`, net minus the scale's discounts) goes to the stock; (b) the net weight goes in and a second movement takes the discounts out; (c) as today. Recommended: (a), for inbound tickets only, by weighing date from a cutoff the user chooses. Tickets already posted never change. The scale's discounts are still used as received, never recalculated.
2. **Alert for rejected tickets (PENDENTE — decisão do Luan; B3.10, backlog #42):** the 24-hour alert (see Alerts) covers only `AwaitingLinks`. Proposed: it also counts `Rejected` tickets, any code (since #32, a grain exit is never rejected for balance, so the remaining codes are the ones listed in Stock). The message text would need the designer and the user's approval.
3. **Outbound ticket without a `Producer` participant (PENDENTE — decisão do Luan; B3.11, backlog #43):** today it never completes and waits in `AwaitingLinks` (see Stock). Open: (a) keep it, with the scale automation's setup confirming the producer is always sent; (b) an outbound ticket without a producer goes out of the company's own stock, with a mark on the ticket; (b') as (b), only when the ticket has a `Customer`. Recommended: (b'), because under (b) a forgotten producer turns a withdrawal into a sale of the company's own grain (`finance`, Applying a movement, step 3).
4. **A scale for a `Farm` (PENDENTE — decisão do Luan; B3.14, backlog #46):** this module serves only `GrainMerchant` (Company kinds in `backend/CLAUDE.md`), and a company's kind never changes (`crates/party/CLAUDE.md`, Company). Open: (a) the scale as a module turned on per company; (b) as today; (c) the kind can change. Recommended: (a). It changes the basis of board question 36 (permissions refused by company kind, 2026-11-22) from the kind to the enabled modules, and needs the Software Architect.
