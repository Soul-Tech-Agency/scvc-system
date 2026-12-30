# Propriedades, talhões, and plantios

## Entities

### Property

A fazenda of the company (Paraúna...). Optional: a company with one fazenda needs none.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among propriedades not removed; case-sensitive, as safras' names |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Field

A talhão: a plot of the farm.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| property_id | `Option<Uuid>` | a propriedade of the company, not removed; `None` = no propriedade |
| name | `String` | required; unique among the talhões not removed of the same propriedade (or, without one, among those without one); without regard to case ("Talhão A" = "talhão a" = "TALHÃO A"; user, 2026-11-27, row P-077, backlog #115). Accents and inner spaces still tell names apart, and the name is kept as typed. Checked only when the name or the propriedade changes, and never against the talhão itself, so a pair that already existed stays and keeps being edited. Slice 1, the rule in the code: built in code, not verified. Slice 2, the unique index, is not built: until then two registrations at the same moment can still create a pair (spec: `docs/product/features/field-name-uniqueness.md`, at the repository root) |
| area_m2 | `i64` | required; greater than 0; the area in square meters (see Area) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Planting

A plantio: one talhão in one safra (an `inventory` `Harvest`, which gives the crop and its type, such as milho verão or safrinha). Applications, colheitas, and `finance`'s expenses point to a plantio, so a talhão's costs and yield are always per safra.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| field_id | `Uuid` | a talhão of the company, not removed; cannot change |
| harvest_id | `Uuid` | a safra of the company, not removed (`HarvestCatalog`); cannot change |
| planted_area_m2 | `i64` | greater than 0 and at most the talhão's `area_m2` when it is set; starts as the talhão's area |
| planted_on | `Option<NaiveDate>` | the planting date |
| cultivar | `Option<String>` | the variety, as typed |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

**Invariants:**
- One crop per talhão per safra: a talhão has at most one plantio not removed in each safra (`planting_exists`). A talhão split between two crops is registered as two talhões.
- A talhão in two safras of different crops or types (Soja 2025/26, then Milho safrinha 2026) has two plantios.
- Plantios of different safras may add up to more than the talhão's area, even when the safras share dates: one crop may follow the other. The screen warns and never blocks (FAZ-01, 2026-12-29); the API answers as before.
- Changing a talhão's area later doesn't change its plantios' `planted_area_m2`, nor the figures computed from them.

### Value objects

- `AreaUnit`: `Hectare` (10.000 m²), `AlqueirePaulista` (24.200 m²), or `AlqueireMineiro` (48.400 m²). Stored as `hectare` / `alqueire_paulista` / `alqueire_mineiro`. Used by applications' doses (see `docs/applications.md`); areas themselves are always stored in m².

## Area

- The business keeps areas in hectares and shows them also in alqueire paulista ("alqueirinho") and alqueire mineiro ("alqueirão"), each with 2 decimals, rounded half up: "242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro".
- The user may type an area in any of the three units; every area input (a talhão's area, a plantio's planted area, an application's applied area and alqueires por bomba) opens in alqueire paulista, and the user may switch it to hectares or alqueire mineiro. The frontend converts it to m² with integer math: up to 4 decimals in hectares, and up to 2 in alqueires (0,01 alqueire is a whole number of m²). Storage stays in m² (hectares). 100 alqueires paulistas, 242 ha, and 50 alqueires mineiros are the same 2.420.000 m².

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| property register / update | owner or `field:create` / `field:update` | the name, unique |
| property get / list | owner or `field:read` | `list` ordered by `name, id`; filter `search` (by name) |
| property remove | owner or `field:delete` | its talhões keep it, with its name |
| property purge | owner only | only for a propriedade no talhão ever used (`property_in_use`) |
| field register | owner or `field:create` | see Field |
| field get / list | owner or `field:read` | `list` ordered by the propriedade's name (`None` first), then `name, id`; filters: `property_id`, `without_property=true`, `search` (by name) |
| field update | owner or `field:update` | the name, the propriedade, and the area, with the same rules |
| field remove | owner or `field:delete` | leaves the lists; its plantios, applications, colheitas, and costs stay as history, but its plantios take no new application or colheita (`field_removed`), and it takes no new plantio |
| field purge | owner only | only for a talhão without plantios (`field_in_use`) |
| planting register | owner or `field:create` | see Planting; `planted_area_m2` defaults to the talhão's area |
| planting get / list | owner or `field:read` | `list` ordered by the safra's `starts_on` (newest first), then the talhão's name; filters: `field_id`, `harvest_id`, `property_id` |
| planting update | owner or `field:update` | `planted_area_m2`, `planted_on`, `cultivar`; the area at most the talhão's |
| planting remove / purge | owner or `field:delete` / owner only | only for a plantio without applications (canceled included), colheitas (removed ones included), or `finance` expenses (`FinanceDirectory.planting_expenses`); `planting_in_use` otherwise |

- **A plantio's purge is a soft delete** (decided by the user, 2026-10-26, for #39): it sets `deleted_at`, as `remove` does, instead of deleting the row, so a `finance` expense that was removed keeps pointing at a plantio that still exists (its `planting_name` still reads). It records `farming.planting.purge` with the plantio as it was before, as every purge does (see Audit in `docs/integration.md`); a plantio already removed can be purged, keeping its `deleted_at`. The plantio leaves every list and can't be read by its id afterwards, as a removed one. This is an exception to "`purge` is a hard `DELETE`" (`backend/docs/usecases.md`). The company purge still deletes it.
- A purged plantio keeps its talhão in use: the talhão's purge still answers `field_in_use`.

## Routes

- A field carries `area_m2`, `property_id`, and `property_name`; a planting carries `field_name`, `property_name`, `harvest_name`, `crop`, `season`, `starts_on`, and `ends_on` of its safra, and `planted_area_m2`.
- `PATCH /plantings/{id}` with `field_id` or `harvest_id` answers 400 `bad_request` (unknown field).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `property_name_in_use` | 409 | Já existe uma propriedade com este nome. | property `register` or `update` with a name in use |
| `field_name_in_use` | 409 | Já existe um talhão com este nome nesta propriedade. | field `register` or `update` with a name in use, in any case, in the same propriedade, or among those without one |
| `planting_exists` | 409 | O talhão já tem plantio nesta safra. | planting `register` of a talhão already in that safra |
| `field_removed` | 422 | Este talhão foi removido. | a new plantio, application, or colheita on a removed talhão |
| `property_in_use` | 422 | A propriedade já tem talhões e não pode ser apagada. | property `purge` of one a talhão uses or used |
| `field_in_use` | 422 | O talhão já tem plantios e não pode ser apagado. | field `purge` of a talhão with plantios |
| `planting_in_use` | 422 | O plantio já tem aplicações, colheitas ou despesas e não pode ser removido. | planting `remove` or `purge` (see Usecases) |

A planting `register` on a removed talhão answers 422 `field_removed`. `GET /plantings` keeps listing the plantios of a removed talhão (history stays).

`planting_in_use` looks at the plantio's applications (canceled included), its colheitas (removed ones included), and `finance`'s expenses (`FinanceDirectory.planting_expenses`). A plantio whose only expense was removed can be purged; the purge is soft (see Usecases), so that removed title or transaction keeps pointing at it.

An area of 0 or below is `invalid` on `area_m2` ("A área deve ser maior que zero."), and a missing one reads "Informe a área do talhão."; a planted area above the talhão's is `invalid` on `planted_area_m2` ("A área plantada não pode passar da área do talhão."). A talhão name past 200 characters is `invalid` on `name` ("O nome deve ter no máximo 200 caracteres.").

## Tables

| Table | Description |
|---|---|
| `farming.properties` | propriedades; unique `(company_id, name)` among those not removed |
| `farming.fields` | talhões; unique `(company_id, property_id, name)` with `NULLS NOT DISTINCT` among those not removed (case-sensitive: the rule without regard to case is only in the code, see Field); `CHECK (area_m2 > 0)` |
| `farming.plantings` | plantios; with `version`; unique `(field_id, harvest_id)` among those not removed; `CHECK (planted_area_m2 > 0)`; index on `(company_id, harvest_id)` |
