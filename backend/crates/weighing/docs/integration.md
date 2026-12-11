# weighing: integration with other modules

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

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
| `find_service_tickets(company_id, ids)` (#84; ADR 0034 D3) | per ticket of the company not removed: `id`, `scale_code`, `direction`, `third_party`, `net_weight_kg` (`i32`), `final_weight_grams` (`Option<i64>`), `owner_id` (the partner linked to the `Producer` participant's alias; `None` if unlinked or `own_stock`), `product_id` (the product linked to its product alias, if any), `stock_status` (this module's value as text), `stock_movement_id` (`Option<Uuid>`: the `inventory` entry movement while `posted` or `reversal_requested`, `None` otherwise; ADR 0034 D15.2), `moisture_values` (`Vec<Decimal>`: the `measured_value` of each of its discounts whose alias is marked `moisture`, `NULL` ones left out), and `second_weighing_at`. `final_weight_grams` comes from `weighing.tickets` (a generated, `NOT NULL` column), so it is always present in practice. Tickets and aliases are filtered by `company_id`; the child tables (participants, products, discounts, stock) have no `company_id` and are reached only through the company-filtered ticket | `finance`, through its `TicketDirectory` port (a service contract's links and statements) |
| `search_service_tickets(company_id, search: ServiceTicketSearch)` (#84; ADR 0034 D3); `ServiceTicketSearch` holds `owner_id`, `product_id`, `from`, `until`, `after`, `limit` | the `find_service_tickets` summaries of the `Inbound` tickets not removed, not `third_party`, and with stock status `posted` (filtered in SQL), whose `Producer` alias is linked to `owner_id` and whose product alias is linked to `product_id`, with `second_weighing_at` between the start of `from` and the end of `until` in Brasília time; ordered by `(second_weighing_at, id)`; keyset paging: `after` is the `(second_weighing_at, id)` of the last row seen, `limit` 1 to 200. Tickets and aliases are filtered by `company_id`; the child tables are reached only through the company-filtered ticket | `finance`, through its `TicketDirectory` port (a service contract's ticket suggestions) |
| `find_purchase_tickets(company_id, ids)` (#130; ADR 0041 PS1, W-1) | `Vec<PurchaseTicketSummary>`, per ticket of the company **removed or not**: `id`, `scale_code`, `direction`, `third_party`, `final_weight_grams` (`Option<i64>`, the current final weight), `owner_id` and `product_id` (as in `find_service_tickets`), `stock_status` (this module's value as text), `stock_movement_id` (as in `find_service_tickets`), `removed` (`deleted_at` set), and `second_weighing_at`; ordered by `(second_weighing_at, id)`. A ticket of another company or an id that doesn't exist is absent. No posted harvest: `weighing` doesn't store the harvest `inventory` posted the entry to (`ticket_stock.harvest_id` is only the user's choice); `app`'s adapter reads it from `stock_movement_id` through `inventory::find_movement_harvests` (ADR 0041 rev 3, IN-1). No "excluído na balança" state (ADR 0008 Delta 1, not built). Tickets and aliases are filtered by `company_id`; the child tables are reached only through the company-filtered ticket | `finance`, through its `TicketDirectory` port (`purchase_tickets`: the purchase split, the ticket link, and the derived alerts "Ticket estornado na balança" and "compras passam do peso") |
| `find_producer_purchase_tickets(company_id, owner_id, product_id, scale_code_prefix, limit)` (#130; ADR 0041 6a, W-2) | the `find_purchase_tickets` summaries of the `Inbound` tickets not removed, not `third_party`, and with stock status `posted`, whose `Producer` alias is linked to `owner_id` and whose product alias is linked to `product_id`, and, when `scale_code_prefix` is given, whose `scale_code` starts with it (taken literally, `%` and `_` included); newest first, ordered by `(second_weighing_at, id)` descending; `limit` 1 to 100 (`MAX_PRODUCER_PURCHASE_TICKETS`), no paging: an older ticket is found by its code. No free weight and no harvest: `finance` sums its purchases and `app`'s adapter resolves the harvest (IN-1). Tickets and aliases are filtered by `company_id`; the child tables are reached only through the company-filtered ticket | `finance`, through its `TicketDirectory` port (`producer_purchase_tickets`: the "Ligar a um ticket" picker) |
| `find_inbound_totals(company_id, from, to)` | `Vec<InboundTotal>`: for each `inventory` product linked to the tickets' product aliases, `final_kg` (the sum of `final_weight_grams`, the weight the stock takes, rounded per product to whole kilograms half up) and `final_kg_with_moisture` (the same, only the tickets with a discount whose alias is marked `moisture` with `weight_grams` above 0), over the inbound tickets not removed and not `third_party`, with a final weight above 0, whose `second_weighing_at` falls between the start of `from` and the end of `to` in Brasília time; tickets whose product alias isn't linked are left out | `drying`, through its `TicketDirectory` port |
| `find_refused_own_stock_exits(company_id, product_ids, harvest_id, from, to)` | `Vec<RefusedExitSummary>` (`id`, `scale_code`, `product_id`, `quantity_grams`: the final weight in grams, `customer_id`: the partner linked to the `Customer` participant, if any, and `second_weighing_at`) of the `Outbound` tickets not removed and not `third_party` whose `Producer` alias is `own_stock`, whose product alias is linked to one of `product_ids`, that are `Rejected` with `insufficient_stock`, whose `harvest_id` is the given one or `None`, and whose `second_weighing_at` is between `from` and `to`; ordered by `second_weighing_at` | `finance`, through its `TicketDirectory` port (a harvest's sobra técnica) |
| `export_company(company_id)` | the company's files for its data export, in `balanca/`: `balancas.csv`, `tickets.csv` (with `third_party`, the stock status, the discounts' total and the final weight with up to 3 decimal places, the weight sent to the stock, empty before the stock took the final weight, and whether it was corrected), `participantes_dos_tickets.csv`, `descontos_dos_tickets.csv` (each weight with up to 3 decimal places), `correcoes_dos_tickets.csv`, and `codigos_da_balanca.csv` (the participant, product, and discount aliases, a discount's moisture mark as "Umidade" or empty, and a product code's `no_stock` mark in "Não vai ao estoque" as "Sim" or empty), in the format of `crates/data_export/docs/contents-and-format.md`; it reads a removed company; none for a company without scales. In `tickets.csv`, `stock_rejection` is written in short words: `insufficient_stock` "Saldo insuficiente", `product_not_found` "Produto não encontrado", `owner_not_found` "Dono não encontrado", `harvest_not_found` "Safra não encontrada", `invalid` "Dados inválidos", `product_unit_not_kilogram` "Produto não está em quilos", `movement_not_found` "Movimento não encontrado", and any other code as it came; in `correcoes_dos_tickets.csv`, `corrected_at` has its seconds (`dd/mm/aaaa HH:mm:ss`) | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `TicketStockRequested` | a ticket becomes `Requested` (`register`, `request_stock`, `repost`, or `repost_surplus_tickets`) | `ticket_id`, `company_id`, `kind`, `product_id`, `owner_id`, `counterparty_id`, `harvest_id`, `quantity_grams` (the final weight), `occurred_at` (see `docs/stock.md`) | `inventory` (records the entry or exit) |
| `TicketStockReversalRequested` | after `revert` | `ticket_id`, `company_id`, `movement_id` | `inventory` (reverses the movement) |
| `TicketsAwaitingStockDetected` | `alert_awaiting`, once per scale; only with `AWAITING_ALERT_MODE=hourly` | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_count` | `notification` (sends the alert) |
| `TicketAwaitingLinkDetected` (**sensitive**) | `register` (the ticket enters `AwaitingLinks`, not held) or `dispatch_awaiting_alerts` (a held ticket, `held: true`); only with `AWAITING_ALERT_MODE=immediate` | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `ticket_id`, `scale_code`, `second_weighing_at`, `producer_name`, `missing_product`, `missing_producer`, `held` (see `docs/stock.md`, Alerts) | `notification` (sends the message) |
| `TicketsAwaitingLinkSummarized` | `dispatch_awaiting_alerts`, once per group | `company_id`, `scale_id`, `scale_name`, `responsible_user_id`, `reason` (`catch_up`, `night`, `ceiling`), `ticket_count`, `from`, `to`, `product_codes` (at most 10), `product_code_count`, `producer_code_count` (never the codes or names) | `notification` (sends the summary) |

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
| `HarvestSurplusRecorded` | `inventory` | reposts a harvest closing's sobra tickets in its harvest (`repost_surplus_tickets`, see `docs/stock.md`) |

## Audit

Personal data in this module's audit records (see Audit in `backend/docs/gateways-and-audit.md`):

- `personal_fields`: the plates (`/tractor_plate`, `/trailer_plates/0`...), the participants' names (`/participants/0/name`...), a participant alias's `/external_id` (a scale may use a CPF or CNPJ as the participant's code) and `/name`, and every free text a user writes (notes, descriptions, reasons). Today the only free text is each correction's `reason` (`/corrections/0/reason`...), in the records that carry a corrected ticket (`update`, `remove`, `purge`; a `register` record never has a correction); a free-text field added later to a ticket or a scale goes in `personal_fields` too.
- `subject_ids`: every partner the record is about. A record that carries the whole ticket lists the partners linked to its participants' aliases at the time of the record, whatever their role (producer, customer, carrier, driver, grain merchant); `update` lists them before and after. A participant alias's `update` lists its partner before and after, and `weighing.partner_purged` the purged partner.
- A discount alias's `update` (the moisture mark) records the alias before and after, with no personal fields or subjects.
- The alert records (`weighing.ticket_alert.dispatch`) hold the scale, the kind (`summary` or `night_single`), the count, and the ticket ids: no names, codes, or personal fields. The producer's name and code are in no log, no audit record, no `weighing.ticket_alerts` row, and no summary event; only `TicketAwaitingLinkDetected` carries the name, and it is `sensitive`.
- Deliberately not marked: the scale's name, the product and discount names and codes (labels, not free text); the stock records (`repost`, `revert`, `request_stock`, `apply_stock_result`), which hold only the stock state and have no `personal_fields` or `subject_ids`; and users (the correction's `user_id`, the scale's `responsible_user_id`), which are not in `subject_ids`.
- A partner's purge anonymizes every personal field of each record that lists it in `subject_ids`, including the other participants' names and the plates of the same ticket (the `audit` module's design).

## Tables

| Table | Description |
|---|---|
| `weighing.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
