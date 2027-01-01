# Products and harvests

## Product

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company |
| category | `ProductCategory` | required; carries the sub-item (see Value objects); cannot change after creation |
| unit | `MeasurementUnit` | required; must be allowed by the category or sub-item; cannot change after creation |
| package_grams | `Option<i64>` | what one bag or big bag weighs, in grams ("Quilos por embalagem"); only a `Seed` in `Kilogram` has it, and above zero (`invalid` on `package_grams`) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariants:**
- Every category except `Other` has a list of sub-items, and a product in it always carries one. In code, `ProductCategory` is an enum with data (`ProductCategory::Grain(Crop)`, `ProductCategory::Fuel(FuelType)`, and so on), so an invalid combination can't exist.
- The category or the sub-item can restrict the product's unit (see Value objects).
- In the API and in the database, the category and its sub-item are two fields: `category` and `subcategory` (`NULL` only for `Other`).
- `package_grams` (user, 2026-12-30; #107, AC-42 and AC-45) only helps to type a purchase by the package: balances, costs and movements stay in grams, and filling, changing or clearing it changes nothing already saved. It is empty in a seed registered before it. The rule is in the entity, for what is typed, and not in a database check.

## Harvest

A harvest (safra) of one crop, registered by the company, farm or grain merchant alike (e.g., "Soja 2025/26", from 2025-09-01 to 2026-04-30).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among harvests not removed |
| crop | `Crop` | required; the crop of the `Grain` products whose stock it holds; cannot change after creation |
| season | `Option<HarvestSeason>` | the type of safra (1ª safra or verão, 2ª safra or safrinha, 3ª safra); `None` = not said |
| starts_on | `NaiveDate` | required |
| ends_on | `NaiveDate` | required; not before `starts_on` |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariant:** two harvests of the same crop and the same type in the company never overlap (`DomainError::Rule` with code `harvest_overlap`); two without a type count as the same type. Harvests of different crops, or of the same crop and different types (Milho verão 2025/26 and Milho safrinha 2026), can: a farm plants corn more than once a year.

## Value objects

- `ProductCategory`: fixed enum. Every category except `Other` has its own list of sub-items, and some restrict the product's unit. **The sub-item lists are in `docs/product-categories.md` (in this module): read that file when working on `ProductCategory` or its sub-items.** Adding a category, a sub-item list, or a sub-item means changing the enums and adding a migration that updates the `CHECK` constraint on `inventory.products`.

| Variant | Stored as | Business term (pt-BR) | Sub-items | Allowed units |
|---|---|---|---|---|
| `Grain` | `grain` | Grãos | `Crop` | `Kilogram` |
| `Seed` | `seed` | Sementes | `Crop` | `Kilogram` or `Unit` |
| `Fertilizer` | `fertilizer` | Fertilizantes | `FertilizerType` | any |
| `SoilAmendment` | `soil_amendment` | Corretivos de solo | `SoilAmendmentType` | any |
| `Agrochemical` | `agrochemical` | Defensivos agrícolas | `AgrochemicalType` | any |
| `Biological` | `biological` | Biológicos e inoculantes | `BiologicalType` | any |
| `AnimalFeed` | `animal_feed` | Rações e nutrição animal | `FeedType` | any |
| `Veterinary` | `veterinary` | Saúde animal | `VeterinaryType` | any |
| `Fuel` | `fuel` | Combustíveis | `FuelType` | set by each sub-item |
| `Lubricant` | `lubricant` | Lubrificantes | `LubricantType` | any |
| `Packaging` | `packaging` | Embalagens | `PackagingType` | any |
| `Parts` | `parts` | Peças e manutenção | `PartType` | any |
| `Ppe` | `ppe` | EPI | `PpeType` | any |
| `Other` | `other` | Outros | — | any |

- `MeasurementUnit`: `Kilogram` (kept in grams), `Liter` (kept in milliliters), or `Unit` (kept in units). Stored as `kilogram` / `liter` / `unit`.
- `HarvestSeason`: the type of a harvest, for any crop. Stored as `first` / `second` / `third`.

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `First` | `first` | 1ª safra (verão) |
| `Second` | `second` | 2ª safra (safrinha) |
| `Third` | `third` | 3ª safra (inverno) |

## Harvests

- **Grain is kept per harvest.** A balance of a `Grain` product also has a `harvest_id`: a harvest of the product's crop, or `None` (sem safra). João's soybean of 2024/25 and of 2025/26 are two balances.
- **An inbound ticket** goes to the company's harvest of the product's crop whose period contains the date of the ticket's `occurred_at` (its second weighing, in Brasília time), not the date it reached the system, so a retroactive ticket falls in the right harvest. When harvests of different types contain that date, it goes to the one with the latest `starts_on` (then the greatest id), the same "most recent" an outbound ticket uses; a user can choose another harvest for the ticket in `weighing`. When no harvest contains that date, it goes in without one (`None`), to be fixed with a `Correction` transfer.
- **An outbound ticket** comes out of the owner's balance without harvest first, then of the harvests of the product's crop that started on or before that date, the oldest first, split over them when one isn't enough (user, 2026-12-29; ADR 0055). See Tickets in `docs/tickets-and-purchases.md`. A user can choose another harvest for the ticket in `weighing`.
- **Other movements of grain** carry the harvest the user chooses, or `None`. The frontend only suggests one, and the user can pick any other: for an entry, by the same rule as tickets; for an exit, the oldest started harvest in which the owner has the whole quantity, else `None` when that balance has it or no started harvest has grain, else nothing, and the user chooses (a line has one harvest, so it is not split as a ticket is). A `Purchase` or `Sale` transfer keeps the harvest on both lines; a `Correction` can change it.
- **Other products** (fuel, fertilizer, seeds, parts...) aren't kept per harvest: their lines and balances have `harvest_id` `None`. An `Exit` or a `Loss` of one can say which harvest the item was used in (`used_in_harvest_id`, optional), so the company knows how much of each item went to each harvest; the same stock can be used in several harvests.
- Changing a harvest's dates doesn't move stock already in it.

## Usecases

### Product

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `product:create` | name unique within the company; `package_grams` is optional; see the invariants in Product |
| get / list | owner or `product:read` | `list` filters: `category`, `subcategory`, and `search` (by name) |
| update | owner or `product:update` | only the name and `package_grams` can change (missing keeps it, `null` clears it); `category` (with its sub-item) and `unit` cannot |
| remove | owner or `product:delete` | blocked while any of its balances is not zero, and while it is the residue product of a grain not removed (`product_is_residue_product`); a removed grain no longer counts. Removing a grain clears its residue setting in the same transaction (user decision 26 (a), 2026-12-16) and re-checks `is_residue` on its old residue product. Products have no restore, so nothing re-links a removed grain |
| purge | owner only | only for products that are in no movement line and are not residue: some grain's residue product (removed or not) or `is_residue` still set (`product_is_residue_product`, 422); publishes `ProductPurged` |

### Residue settings (Resíduo da limpeza)

ADR 0046 D7.1, R2.4, R2.9, R7.3 and R7.6 (#127 AC-17, slice R1), with the user decisions 26 to 28 (a) of 2026-12-16: R7.6 wins over D7.1's crop branch, so a residue product is never a `Grain` product. Each `Grain` product may name the product its cleaning residue (quirera) enters. The settings only point to existing products of the active company: nothing creates a product, and changing a setting moves no stock (the old residue balance stays in the old product).

| Usecase | Who can | Rules |
|---|---|---|
| get (`GET /residue-settings`) | owner or `product:read` | one row per `Grain` product not removed, by name: `grain_product_id`, `grain_product_name`, `residue_product_id` and `residue_product_name` (`null` when none) |
| update (`PUT /residue-settings`) | the owner, in person (a member, an integration key or an assistant connection gets 403) | 1 to 100 rows `{ grain_product_id, residue_product_id \| null, expected_residue_product_id \| null }`, each grain once (`invalid`); all or nothing; the grain is a `Grain` product of the company, not removed, and the residue product one of the company, not removed (404 otherwise, with `index`); the residue product is not a `Grain` product ("O produto do resíduo não pode ser um produto de grão.") nor the grain itself (`invalid`), and is in kilograms (`product_not_in_kilograms`). As only grains have a residue product and a residue product is never a grain, no chain can exist. `expected_residue_product_id` is the compare-and-set: a grain whose setting is no longer that answers 409 `conflict`. A row with the same value changes nothing; each changed grain is audited as `inventory.residue_setting.update` (`before` and `after`: the grain's `product_id` and `name`, and its `residue_product_id`). The answer is every grain's setting after the change |
| report (`GET /residue-report?from=&to=`, EST-30) | owner, or both `movement:read` and `stock_balance:read` | how much residue the company produced, sold and used in a period, and what is left: Brasília's days, `from` and `to` included, at most 366 (`invalid` on `to`), as in the other reports. Only the company's own stock: partners' debts of residue are in Grain debts (`docs/stock-balances.md`). One row per product that receives a grain's residue now, and, while it has a figure, per other one that a cleaning ever entered or that a partner still owes (a removed one too), in grams. Residue only typed by hand leaves the report once no grain goes into its product, even of the periods before: the choice keeps no history. The figures: `opening`, `produced` (origin `ticket_residue`), `bought` (any other entry, and a purchase), `sold` (an exit with a buyer, and a sale by transfer, a charged debt included), `donated` (`debt_waived`), `without_buyer` (an exit of a ticket that named no customer, or one whose code wasn't linked when it entered the stock: linking it later doesn't change the movement, and it may be a sale), `used` (an exit typed by hand without a buyer, and a loss), `corrections` (adjustments and correction transfers), `other` (whatever fits in none, such as a transfer between companies) and `closing`, their sum. One query puts each line in exactly one part, so they always add up to the balance. A movement undone and its reversal count in none, whatever their dates. `ever_produced` says whether any cleaning stands in the stock, in any period |

- The routes serve only grain merchants: `residue_settings_router` is mounted with `RESIDUE_SETTINGS_COMPANY_KINDS` (`GrainMerchant`), so a farm gets 404.
- `is_residue`: set in the same transaction that makes a product some grain's residue product; cleared only when the product is no longer any grain's residue product and no partner balance of it is below zero, otherwise it stays (its debts are still a residue's: Quirera in money in `docs/stock-balances.md`).
- Concurrency: the update locks the grains, the new residue products and the replaced ones (`FOR UPDATE`, in id order), checks under the locks that each grain is still a `Grain` product not removed with the expected setting and each new residue product is not removed and not a `Grain` product, then writes; any of these answers 409 `conflict` and writes nothing. Removing or purging a product takes the same row lock and re-checks that no grain points to it (409 `conflict`).

### Harvest

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `harvest:create` | name unique within the company; see the invariant in Harvest |
| get / list | owner or `harvest:read` | `list` is ordered by `starts_on DESC, id DESC`; filters: `crop`, and a date (the harvests that contain it) |
| update | owner or `harvest:update` | the name, the dates, and the type (`season`, or `null` to clear it), with the same rules; `crop` cannot change |
| remove | owner or `harvest:delete` | blocked while any of its balances is not zero (`harvest_has_stock`) |
| purge | owner only | only for a harvest no movement ever used, in a line or as `used_in_harvest_id` (`harvest_in_use`) |
| costs | owner or `harvest:read` | `HarvestCostsUseCase`, `GET /harvests/{id}/costs`: for each product outside `Grain`, the quantity and the cost used in the harvest (the `Exit`s and `Loss`es with that `used_in_harvest_id`, minus their reversals), and their total |

## Routes

- The categories, sub-items, and allowed units are bundled in the frontend; the API validates them (`invalid` on `category`, `subcategory`, or `unit`).
- `GET /harvests/{id}/costs` answers `{ harvest_id, items, total }`, each item with the product's name, category, sub-item, and unit, ordered by product name. An item's quantity and cost, and the total, are summed without overflow and capped at the largest `BIGINT`.
- `PATCH` bodies carry only the fields that change; an unknown field (such as `category`, `unit`, or `crop`) answers 400 `bad_request`. An update that changes nothing writes nothing.
- Product and harvest names and the movements' `reason` are trimmed, and are `invalid` when they hold a control character, exceed 200 characters (names), or exceed 10,000 (the `reason`, "O motivo deve ter no máximo 10.000 caracteres.").

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `product_name_in_use` | 409 | Já existe um produto com este nome nesta companhia. | product `register` or `update` with the name of another product of the company, not removed |
| `harvest_name_in_use` | 409 | Já existe uma safra com este nome nesta companhia. | harvest `register` or `update` with the name of another harvest of the company, not removed |
| `harvest_overlap` | 422 | O período se sobrepõe ao da safra {nome}, da mesma cultura e do mesmo tipo. | harvest `register` or `update` whose period crosses another harvest of the same crop and type |
| `harvest_has_stock` | 422 | A safra ainda tem estoque. Zere os saldos dela antes de remover. | harvest `remove` while a balance of it is not zero |
| `harvest_in_use` | 422 | A safra já foi usada em movimentos de estoque e não pode ser apagada. | harvest `purge` of a harvest a movement used |
| `product_has_stock` | 422 | O produto ainda tem estoque. Zere os saldos dele antes de remover. | product `remove` while a balance of it is not zero |
| `product_in_use` | 422 | O produto já está em movimentos de estoque e não pode ser apagado. | product `purge` of a product in a movement line |
| `product_is_residue_product` | 422 | Este produto é o resíduo da limpeza de {grão}. Tire-o da página Resíduo da limpeza antes de remover. / Este produto foi o resíduo da limpeza de um grão e parceiros ainda devem dele. Ele não pode ser apagado. | product `remove` or `purge` of the residue product of a grain not removed; `purge` of a product still marked `is_residue` or pointed to by a removed grain (second text, proposed) |
| `product_not_in_kilograms` | 422 | O produto do resíduo precisa ser medido em quilos. | residue settings `update` with a residue product not in kilograms |

## Concurrency

- Registering a harvest or saving one (update or remove) first takes a transaction-level advisory lock per company and crop (`pg_advisory_xact_lock(hashtextextended('inventory.harvests:<company_id>:<crop>', 0))`), so writers of the same crop run one at a time and the exclusion constraint answers a plain 409 `conflict` instead of deadlocking. A deadlock (`40P01`) on that path still answers 409 `conflict`, as a safety net.

The locks that keep a product or harvest with stock from being removed, and one in use from being purged, are in Concurrency in `docs/integration.md`.

## Tables

| Table | Description |
|---|---|
| `inventory.products` | products; unique `(company_id, name)` among those not removed; a `CHECK` constraint allows only valid `(category, subcategory)` pairs: each category accepts only its own sub-items, and `Other` requires `subcategory` to be `NULL`. `residue_product_id` (nullable: the residue product of a grain, composite FK `(company_id, residue_product_id)` to `(company_id, id)`, `CHECK` it is not the product itself) and `is_residue` (`NOT NULL DEFAULT false`: the product is or was some grain's residue product) come from ADR 0046 M-I4 (slice G1, every existing row `NULL`/`false`); only the residue settings (slice R1, see Residue settings) write them. A product is residue when `is_residue` or some product's `residue_product_id` points to it (ADR 0046 R7.3), never by its category |
| `inventory.harvests` | harvests; unique `(company_id, name)` among those not removed; `season` nullable, with a `CHECK` on its values added with the column; an exclusion constraint (`btree_gist`) so that harvests of the same crop and type in a company, not removed, never overlap: `EXCLUDE USING gist (company_id WITH =, crop WITH =, (COALESCE(season, '')) WITH =, daterange(starts_on, ends_on, '[]') WITH &&) WHERE (deleted_at IS NULL)`, a safety net behind the usecase's `harvest_overlap` check |

**The type's migration** (additive): it adds `season` (every existing harvest stays without a type, so nothing it holds changes), adds the new exclusion constraint, and then drops the old one (`company_id, crop, daterange`), in the same migration. Every existing row already meets the new constraint, which the old one implies, so no row can break it; the change only allows overlaps that were refused before, and narrows nothing.

A `CHECK` constraint passes when its expression evaluates to `NULL`. So, in the `(category, subcategory)` check, the branch of each category with sub-items must test `subcategory IS NOT NULL` explicitly. Without it, a grain product with no sub-item is accepted.
