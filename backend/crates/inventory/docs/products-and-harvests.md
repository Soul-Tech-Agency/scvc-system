# Products and harvests

## Product

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company |
| category | `ProductCategory` | required; carries the sub-item (see Value objects); cannot change after creation |
| unit | `MeasurementUnit` | required; must be allowed by the category or sub-item; cannot change after creation, except `Unit` ↔ `FractionalUnit` while the product is in no movement line (user, 2026-12-17, #144 Q-3; then only by migration, see Changing whole to fractional) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariants:**
- Every category except `Other` has a list of sub-items, and a product in it always carries one. In code, `ProductCategory` is an enum with data (`ProductCategory::Grain(Crop)`, `ProductCategory::Fuel(FuelType)`, and so on), so an invalid combination can't exist.
- The category or the sub-item can restrict the product's unit (see Value objects).
- In the API and in the database, the category and its sub-item are two fields: `category` and `subcategory` (`NULL` only for `Other`).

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
| `Seed` | `seed` | Sementes | `Crop` | `Kilogram`, `Unit`, or `FractionalUnit` |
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

- `MeasurementUnit`: `Kilogram` (kept in grams), `Liter` (kept in milliliters), `Unit` (kept in whole units), or `FractionalUnit` (kept in thousandths of a unit, up to 3 decimals; user, 2026-12-17, #144). Stored as `kilogram` / `liter` / `unit` / `fractional_unit` (the code name and stored value are proposed; the Architect confirms; the value is only added). "any" in the table above includes `FractionalUnit`; a sub-item that sets `Unit` (a fuel) keeps only `Unit`.

| Variant | Product form (pt-BR) | Screens |
|---|---|---|
| `Kilogram` | kg | kg |
| `Liter` | L | L |
| `Unit` | un | un, whole numbers |
| `FractionalUnit` | Unidade (aceita decimais) | un, up to 3 decimals without trailing zeros ("4,57 un", "11 un"); never "sc", which is the 60 kg saca of grain |

## Changing whole to fractional (migration)

User decisions of 2026-12-17 (#144 Q-1, Q-6, Q-7). Nothing stored for a `Unit` product is rescaled: its movements, balances, input purchases and applications stay as they are.

- A `Unit` product that is in a movement line moves to fractional only through a new `FractionalUnit` product. The old one is renamed "{nome} (unidade inteira)", and the new one takes the old name.
- The balance moves by a manual pair of adjustments, for now: a decrease of each balance of the old product to 0 (company's own and each partner's), and an increase of the same quantity × 1000 in the new product, whose `cost` is the value the decrease took, so the value and the average cost per unit stay the same (see Average cost in `docs/stock-balances.md`). Adjustments carry no `used_in_harvest_id`, so neither counts as a harvest cost, and `finance` ignores both.
- The migration adjustments are the owner's only.
- The old product, once zeroed, is deactivated for new entries.
- Not decided (Pending 2 in `CLAUDE.md`): what "deactivated" refuses and who triggers it, a pending application or a negative partner balance of the old product, how a migration adjustment is told from an ordinary one, and whether a dedicated action replaces the manual pair after the production count.
- `HarvestSeason`: the type of a harvest, for any crop. Stored as `first` / `second` / `third`.

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `First` | `first` | 1ª safra (verão) |
| `Second` | `second` | 2ª safra (safrinha) |
| `Third` | `third` | 3ª safra (inverno) |

## Harvests

- **Grain is kept per harvest.** A balance of a `Grain` product also has a `harvest_id`: a harvest of the product's crop, or `None` (sem safra). João's soybean of 2024/25 and of 2025/26 are two balances.
- **An inbound ticket** goes to the company's harvest of the product's crop whose period contains the date of the ticket's `occurred_at` (its second weighing, in Brasília time), not the date it reached the system, so a retroactive ticket falls in the right harvest. When harvests of different types contain that date, it goes to the one with the latest `starts_on` (then the greatest id), the same "most recent" an outbound ticket uses; a user can choose another harvest for the ticket in `weighing`. When no harvest contains that date, it goes in without one (`None`), to be fixed with a `Correction` transfer.
- **An outbound ticket** comes out of the most recent harvest of the product's crop (latest `starts_on`) that started on or before that date and in which the owner has enough for the whole quantity; failing that, of the owner's balance without harvest. If none has enough, it is `insufficient_stock`. A user can choose another harvest for the ticket in `weighing`.
- **Other movements of grain** carry the harvest the user chooses, or `None`. The frontend suggests one by the same rules as tickets (for an exit, the most recent harvest), and the user can pick an earlier one. A `Purchase` or `Sale` transfer keeps the harvest on both lines; a `Correction` can change it.
- **Other products** (fuel, fertilizer, seeds, parts...) aren't kept per harvest: their lines and balances have `harvest_id` `None`. An `Exit` or a `Loss` of one can say which harvest the item was used in (`used_in_harvest_id`, optional), so the company knows how much of each item went to each harvest; the same stock can be used in several harvests.
- Changing a harvest's dates doesn't move stock already in it.

## Usecases

### Product

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `product:create` | name unique within the company; see the invariants in Product; every allowed unit, `Unit` included, from any caller (screen, integration key, assistant; user, 2026-12-17, #144 Q-8) |
| get / list | owner or `product:read` | `list` filters: `category`, `subcategory`, and `search` (by name) |
| update | owner or `product:update` | the name, and `unit` only between `Unit` and `FractionalUnit` while the product is in no movement line (otherwise `product_unit_locked`); `category` (with its sub-item) cannot |
| remove | owner or `product:delete` | blocked while any of its balances is not zero |
| purge | owner only | only for products that are in no movement line; publishes `ProductPurged` |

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
- `PATCH` bodies carry only the fields that change; an unknown field (such as `category` or `crop`) answers 400 `bad_request`; a product's `unit` is accepted only as in the `update` row above. An update that changes nothing writes nothing.
- Product and harvest names and the movements' `reason` are trimmed, and are `invalid` when they hold a control character or exceed 200 characters, the same technical guard as `party`'s text fields.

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
| `product_unit_locked` | 422 | O produto já tem movimentos: a unidade não muda mais. Para passar a aceitar decimais, crie um produto novo e migre o saldo. (text proposed, to approve) | product `update` of `unit` on a product in a movement line, or to or from `Kilogram`/`Liter` |

## Concurrency

- Registering a harvest or saving one (update or remove) first takes a transaction-level advisory lock per company and crop (`pg_advisory_xact_lock(hashtextextended('inventory.harvests:<company_id>:<crop>', 0))`), so writers of the same crop run one at a time and the exclusion constraint answers a plain 409 `conflict` instead of deadlocking. A deadlock (`40P01`) on that path still answers 409 `conflict`, as a safety net.

The locks that keep a product or harvest with stock from being removed, and one in use from being purged, are in Concurrency in `docs/integration.md`.

## Tables

| Table | Description |
|---|---|
| `inventory.products` | products; unique `(company_id, name)` among those not removed; a `CHECK` constraint allows only valid `(category, subcategory)` pairs: each category accepts only its own sub-items, and `Other` requires `subcategory` to be `NULL` |
| `inventory.harvests` | harvests; unique `(company_id, name)` among those not removed; `season` nullable, with a `CHECK` on its values added with the column; an exclusion constraint (`btree_gist`) so that harvests of the same crop and type in a company, not removed, never overlap: `EXCLUDE USING gist (company_id WITH =, crop WITH =, (COALESCE(season, '')) WITH =, daterange(starts_on, ends_on, '[]') WITH &&) WHERE (deleted_at IS NULL)`, a safety net behind the usecase's `harvest_overlap` check |

**The type's migration** (additive): it adds `season` (every existing harvest stays without a type, so nothing it holds changes), adds the new exclusion constraint, and then drops the old one (`company_id, crop, daterange`), in the same migration. Every existing row already meets the new constraint, which the old one implies, so no row can break it; the change only allows overlaps that were refused before, and narrows nothing.

A `CHECK` constraint passes when its expression evaluates to `NULL`. So, in the `(category, subcategory)` check, the branch of each category with sub-items must test `subcategory IS NOT NULL` explicitly. Without it, a grain product with no sub-item is accepted.
