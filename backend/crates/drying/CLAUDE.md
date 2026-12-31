# Module: drying

The cerealista's dryer: what drying and cleaning cost per saca (from the expenses chosen in `finance`, over the grain received at the scale, compared with the drying and cleaning fee), and the drying log per shift (dryers, silos, shifts, readings every 30 minutes, the operator and the helper). Only grain merchants use it.

**It has no screens since 2026-12-24** (user, improvement round item 2). The tables, the records, the routes, the assistants' operations, the audit, and the data export stay.

**Not this module's responsibility:**
- The bills and their categories, and the drying and cleaning fee: `finance` module (read through a port)
- The tickets, their discounts, and which discount is moisture: `weighing` module (read through a port; the mark is set there)
- Which products are grain: `inventory` module
- Members (the operator): `party` module
- Employees and their pay: the employees' module (backlog #34, #37); the dryer staff's pay counts here, for now, as an expense category

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each.

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/drying-cost.md` | `DryingCostItem` (what counts and how much), the cost per saca and its report, how each figure is computed | working on what counts in the cost, or on the report |
| `docs/drying-log.md` | `Dryer`, `Silo`, `Shift`, `Reading`, the shifts' times, their usecases, routes, errors, and tables | working on the drying log, dryers, or silos |
| `docs/integration.md` | ports, public queries, events consumed, the inbox, the audit, the data export, and the company purge | changing what this module reads from others, or any usecase that writes an audit record |

## Company kinds

`COMPANY_KINDS = [GrainMerchant]`: a farm never sees this module (its routes answer 404, see Company kinds in `backend/docs/authorization.md`).

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Custo de secagem e limpeza | the cost report (`DryingCostReportUseCase`) |
| Entra no custo da secagem: a categoria e o percentual | `DryingCostItem` (`category_id`, `share`) |
| Sacas recebidas | `received_kg`, `received_sacks` |
| Sacas que passaram no secador (com desconto de umidade) | `dried_kg`, `dried_sacks` |
| Desconto de umidade | a `weighing` discount code marked `moisture` |
| Taxa de secagem e limpeza | `finance`'s `drying_cleaning_fee_per_sack` |
| Secador | `Dryer` |
| Nomes das temperaturas (Temperatura 1, 2, 3) | `temperature_names` |
| Silo | `Silo` |
| Turno: Dia (07:00 às 19:00), Noite (19:00 às 07:00) | `Shift`, `ShiftPeriod::Day` / `ShiftPeriod::Night` |
| Leitura | `Reading` |
| Horário da grade (de meia em meia hora, uma leitura por horário) | a `Reading`'s `read_at` on a slot (see Shifts in `docs/drying-log.md`) |
| Umidade de entrada; umidade de saída | `moisture_in`; `moisture_out` |
| Pontos retirados | `points_removed` (computed) |
| Operador; ajudante | `operator_user_id` (a member); `helper_name` |
| Lenha (comprada por metro, o metro estéreo) | an expense category of `finance`, e.g. "Lenha" |

## Money, weights, and figures

- Money in cents; grain weights in whole kilograms, as the tickets have them; sacas of 60 kg, reported in hundredths of a saca. Every division is computed in `i128` and rounded half up.
- Moisture is a percentage with at most one decimal (`NUMERIC(4,1)`), temperatures are °C with at most one decimal (`NUMERIC(5,1)`), answered as decimal strings without trailing zeros.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
drying_cost:read  drying_cost:update
dryer:create  dryer:read  dryer:update  dryer:delete
drying_shift:create  drying_shift:read  drying_shift:update  drying_shift:delete
```

- `dryer:*` covers dryers and silos.
- `drying_shift:create` opens a shift and adds readings to it; `drying_shift:update` changes the shift and changes or removes its readings.
- Marking a scale's discount code as moisture is `weighing`'s `discount_alias:update`.

## Routes

The standard routes (`/dryers`, `/silos`, `/drying-shifts`), plus `POST /drying-shifts/{id}/readings`, `PATCH` and `DELETE /drying-shifts/{id}/readings/{reading_id}`, `GET` and `PUT /drying/cost-items`, and `GET /drying/reports/cost?from=&to=` (both dates required).

- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`; an update that changes nothing writes nothing.
- Names, the helper's name, and notes are trimmed, and are `invalid` when they hold a control character or exceed 200 characters, the same technical guard as the other modules'.
- Responses embed the names the screens show as flat fields: `dryer_name`, `silo_name`, `operator_name` (`MembershipDirectory`), `product_name` (`ProductCatalog`), and `category_name` (`FinanceDirectory`). A category, product, or member the other module no longer finds has its name `null`.

## Errors

Each topic file lists its own codes. A dryer, silo, shift, reading, category, or product that doesn't exist in the company answers 404 `not_found`. Two requests at the same time can get the kernel's 409 `conflict` (versions and unique indexes).

## Tables

All tables live in the `drying` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`. Each topic file lists its own tables; `drying.inbox` is in `docs/integration.md`.

## Pending (do not implement until defined)

None.

Later items are in the backlog (`docs/product/backlog.md`, at the repository root): each employee's share of pay (after #37), firewood kept in the stock by the metro estéreo with what each shift burned, a cost weighted by the moisture points removed, and temperature alerts.
