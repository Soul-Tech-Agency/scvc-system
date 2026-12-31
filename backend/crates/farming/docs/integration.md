# farming: integration with other modules

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, `category`, `subcategory`, and `unit` of the products that exist and aren't removed | `inventory::find_products` |
| `HarvestCatalog` | `find(company_id, ids)`: the `name`, `crop`, `season`, `starts_on`, and `ends_on` of the safras that exist and aren't removed | `inventory::find_harvests` |
| `StockDirectory` | `quantity(company_id, product_id, owner_id, harvest_id)`: the balance's quantity, 0 if there is none; `used_outside_fields(company_id, harvest_id)`: the cents of the products used in the harvest without an application | `inventory::find_balances`, `inventory::find_used_outside_fields` |
| `PartnerDirectory` | `exists(company_id, partner_id)`, `names(company_id, ids)` | `party::find_partners` |
| `FinanceDirectory` | `planting_expenses(company_id, planting_ids)`: for each plantio, its manual payables and manual outgoing lançamentos not removed (`kind`, `id`, `description`, `category_name`, `date`, `amount`, already less discounts and what wasn't charged, `interest`, apart from it, `payroll`); `general_expenses(company_id, from, to)`: the cents of the period that belong to no plantio, never payroll | `finance::find_planting_expenses`, `finance::find_general_expenses` |
| `GrainMerchantTickets` | `linked_to(farm_id)`: the cerealistas linked to the farm, with its partner in each; `allows(merchant_id, user_id)`: whether the member has `ticket:read` there; `search(merchant, from, to, limit)` and `find(merchant, ids)`: the tickets of that partner in the stock, with the `id`, code, product name, time, and weights only | `party::find_company_links_of_farm`, `PartyMembershipDirectory`, `weighing::find_owner_tickets`, `weighing::find_service_tickets`, `inventory::find_products` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_plantings(company_id, ids)` | `Vec<PlantingSummary>` (`id`, `field_id`, `field_name`, `property_name`, `harvest_id`, `removed`) of the plantios that exist, removed and purged ones included (a purge is soft) | `finance`, through its `PlantingDirectory` port: it refuses a `removed` plantio when it checks an expense's plantio, and uses the name otherwise, so a removed expense keeps its `planting_name` |
| `find_machines(company_id, ids)` | `Vec<MachineSummary>` (`id`, `name`, `active`) of the company's machines, inactive ones included. It checks no permission | `finance`, through its `PlantingDirectory` port, for the machine a bill names: it refuses an inactive one being chosen, and uses the name otherwise |
| `find_harvested_by_month(company_id, harvest_ids, from, until)` | the final grams of the colheitas not removed of these safras, per month of `harvested_on` with one. `until` is not included. It checks no permission | `dashboard`, through `app` (ADR 0030 D13) |
| `find_planting_costs(company_id, harvest_id)` | `Vec<PlantingCost>` (`planting_id`, `field_name`, `property_name`, `planted_area_m2`, `applications`): the plantios of a safra as the comparison reads them, with the cents of their `Posted` applications. It checks no permission | `dashboard`, through `app` (ADR 0030 D13) |
| `find_planting_yields(company_id, harvest_id)` | `Vec<PlantingYield>` (`planting_id`, `field_name`, `property_name`, `planted_area_m2`, `final_grams`): the plantios of a safra with a colheita, and their peso final. It checks no permission | `dashboard`, through `app` (ADR 0030 D13) |
| `export_company(company_id)` | the company's files for its data export, in `lavoura/`: `propriedades.csv`, `talhoes.csv` (the area in hectares, with 4 decimals), `plantios.csv`, `aplicacoes.csv` (with the stock status in words, as the screen shows it, and the machine's id), `itens_das_aplicacoes.csv` (the dose with its unit, the quantity in the product's smallest unit, the cost), `colheitas.csv` (weights in kg), and `maquinas.csv` (the type in words, active or not), removed and canceled records included, in the format of `crates/data_export/docs/contents-and-format.md`; it reads a removed company; none for a company without propriedades, talhões, or machines | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes** (also in the catalog in `crates/shared_kernel/docs/events.md`)

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `FieldApplicationStockRequested` | an application becomes `Requested` (`register`, `resend`) | `application_id`, `company_id`, `harvest_id` (the plantio's safra), `occurred_at` (the start of `started_on` in Brasília time), `items` (`product_id`, `quantity`) | `inventory` (registers the exits) |
| `FieldApplicationReversalRequested` | `cancel` of a `Posted` application | `application_id`, `company_id` | `inventory` (reverses the exits) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `FieldApplicationStockPosted` | `inventory` | `Requested` → `Posted`, keeping each item's `movement_id` and `cost` |
| `FieldApplicationStockRejected` | `inventory` | `Requested` → `Rejected`, keeping `code` and `product_id` |
| `FieldApplicationStockReversed` | `inventory` | `ReversalRequested` → `Canceled` |
| `FieldApplicationReversalRejected` | `inventory` | `ReversalRequested` → `Posted`, keeping `code` in `stock_rejection` |
| `CompanyPurged` | `party` | purges all of the company's propriedades, talhões, plantios, applications, and colheitas (already in its data export), and its registers' idempotency keys |

`PartnerPurged` is not consumed: colheitas keep the destination's id as history. An answer for an application in another status writes only the inbox entry.

## Concurrency

- Applications, plantios, and colheitas have a `version`; a change writes only with the version it read, otherwise `RepositoryError::Conflict` (409 `conflict`).
- A new application or colheita locks its plantio (`FOR SHARE`) and refuses a removed one; a plantio's `remove` or `purge` locks it (`FOR UPDATE`) and then checks its applications and colheitas, so a plantio never loses one written at the same time. A plantio's `finance` expenses are checked through the port, outside that lock.

## Audit

Every change records an `ActionPerformed` (`farming.<entity>.<usecase>`, see Audit in `backend/docs/gateways-and-audit.md`):

- `personal_fields`: every free text a user types: an application's `/notes` and a colheita's `/notes`. Names of propriedades and talhões, the cultivar, and the ticket code are labels, not marked.
- `subject_ids`: a colheita's destination partner (before and after on `update`). The other records are about no partner.
- `apply_stock_result` records hold only the stock state, with no personal fields or subjects.

## Tables

| Table | Description |
|---|---|
| `farming.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
