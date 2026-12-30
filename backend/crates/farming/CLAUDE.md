# Module: farming

The farm's land and what happens on it: propriedades, talhões (fields) with their area, the plantio of each talhão in each safra, the applications of products from the farm's stock on a plantio (with their doses and the cost the stock gives them), the colheita of each plantio, and each plantio's cost, productivity, and cost per saca. Only farms use it.

**Not this module's responsibility:**
- Products, safras (harvests), the stock, and its average cost: `inventory` module (an application asks it for the exits)
- Payables and lançamentos (a service or an expense of a talhão): `finance` module, which keeps the plantio on them
- Partners (the colheita's destination): `party` module
- Weighing at the cerealista: `weighing` module, in the cerealista's own company

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/fields-and-plantings.md` | `Property`, `Field`, `Planting`, the area and its units, their usecases, routes, errors, and tables | working on propriedades, talhões, or plantios, or on area units |
| `docs/machines.md` | `Machine`, its usecases, routes, errors, and table | working on the machine register |
| `docs/applications.md` | `Application` and `ApplicationItem`, doses and bombas, the stock flow (asked, posted, rejected, resent, canceled), their usecases, routes, errors, and tables | working on applications or on what they take from the stock |
| `docs/harvest-records.md` | `HarvestRecord` (a colheita), its usecases, routes, errors, and table | working on the colheita of a plantio |
| `docs/costs-and-yield.md` | a plantio's costs (applications and `finance` expenses), productivity, cost per saca, the safra's comparison, and how each figure is computed | working on costs, productivity, or the comparison |
| `docs/integration.md` | ports, public queries, events published and consumed, the inbox, the audit, the data export, and the company purge | changing what other modules read or receive from `farming`, or what it needs from them, or any usecase that writes an audit record |

## Company kinds

`COMPANY_KINDS = [Farm]`: a grain merchant never sees this module (its routes answer 404, see Company kinds in `backend/docs/authorization.md`).

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Propriedade (fazenda) | `Property` |
| Talhão | `Field` |
| Área (ha) | `area_m2` (kept in square meters) |
| Alqueire paulista ("alqueirinho", 2,42 ha) | `AreaUnit::AlqueirePaulista` |
| Alqueire mineiro ("alqueirão", 4,84 ha) | `AreaUnit::AlqueireMineiro` |
| Plantio (o talhão numa safra) | `Planting` |
| Área plantada | `planted_area_m2` |
| Cultivar | `cultivar` |
| Máquina (trator, colheitadeira...) | `Machine` |
| Aplicação | `Application` |
| Operação (plantio, adubação, pulverização, abastecimento) | `FieldOperation` |
| Dose por hectare / por alqueire | `dose_per_area` with `dose_area_unit` |
| Bomba (uma carga do pulverizador); alqueires por bomba ("Q/bomba") | `area_per_pump_m2` |
| Dose por bomba; número de bombas | `dose_per_pump`; `pumps` (computed) |
| Situação no estoque da aplicação | `StockStatus` |
| Lançar de novo | `resend` |
| Cancelar a aplicação | `cancel` |
| Colheita (uma carga ou um total) | `HarvestRecord` |
| Peso líquido; peso final (após descontos) | `net_grams`; `final_grams` |
| Destino (a cerealista) | `destination_id` (a `party` partner) |
| Código do ticket na cerealista | `ticket_code` |
| Produtividade (sacas por hectare, por alqueire) | `sacks_per_*` |
| Custo do talhão; custo por saca | a plantio's costs (see `docs/costs-and-yield.md`) |

## Quantities, areas, and money

- Areas are whole square meters (`i64`, `BIGINT`): the business keeps them in hectares, and 1 ha = 10.000 m², 1 alqueire paulista = 24.200 m², 1 alqueire mineiro = 48.400 m², so every unit converts exactly. The API receives and returns square meters; converting from and to ha and alqueires is the frontend's job (`lib/units.ts`), shown with 2 decimals, rounded half up. Area inputs open in alqueire paulista (see Area in `docs/fields-and-plantings.md`).
- Product quantities are in the product's smallest unit, as in `inventory` (grams, milliliters, units); grain weights in grams; money in cents. Sacas are 60 kg. A colheita's peso líquido is at most 100 t, and from 60 t the person saving it confirms it (see `docs/harvest-records.md`).
- Every ratio is computed in `i128` and rounded half up (see `docs/costs-and-yield.md`).

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
field:create  field:read  field:update  field:delete
field_application:create  field_application:read  field_application:delete
field_harvest:create  field_harvest:read  field_harvest:update  field_harvest:delete
field_cost:read
```

- `field:*` covers propriedades, talhões, plantios, and machines.
- `field_application:create` covers `register` and `resend`; `field_application:delete` covers `cancel`.
- `field_cost:read` covers a plantio's costs and the safra's comparison, which also show `finance`'s expenses.

## Routes

The standard routes (`/properties`, `/machines`, `/fields`, `/plantings`, `/field-applications`, `/harvest-records`), plus `POST /field-applications/{id}/resend`, `POST /field-applications/{id}/cancel`, `GET /plantings/{id}/costs`, and `GET /farming/reports/harvest?harvest_id=`. Applications have no update, remove, or purge route; machines only register, list, and update.

- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`; an update that changes nothing writes nothing.
- Names, the cultivar, the ticket code, and notes are trimmed, and are `invalid` when they hold a control character or exceed 200 characters, the same technical guard as the other modules'.
- Responses embed the names the screens show as flat fields: `property_name`, `field_name`, `harvest_name`, `crop`, `season` (`HarvestCatalog`), `product_name`, `product_category`, `product_subcategory`, `product_unit` (`ProductCatalog`), and `destination_name` (`PartnerDirectory`). A safra, product, or partner the other module no longer finds has its name `null`.

## Errors

Each topic file lists its own codes. A property, machine, field, planting, application, colheita, safra, product, or partner that doesn't exist in the company answers 404 `not_found`. Two requests at the same time can get the kernel's 409 `conflict` (versions and unique indexes).

## Tables

All tables live in the `farming` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`. Each topic file lists its own tables; `farming.inbox` is in `docs/integration.md`.

## Pending (do not implement until defined)

Nothing for now. Later items are in the backlog (`docs/product/backlog.md`, at the repository root): adding one plantio to several talhões at once, the colheita read from the cerealista's tickets, one expense split among several talhões, and a share of the farm's general expenses in the cost per saca.
