# drying: integration with other modules

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `FinanceDirectory` | `categories(company_id, ids)`: the `id`, `name`, and `kind` of the categories that exist and aren't removed; `category_expenses(company_id, category_ids, from, to, without_payroll)`: each category's amount in the period (see `docs/drying-cost.md`); `drying_fee(company_id)`: `drying_cleaning_fee_per_sack`, `None` while not set | `finance::find_categories`, `finance::find_category_expenses` (or `find_category_expenses_without_payroll`), `finance::find_settings` |
| `TicketDirectory` | `inbound_totals(company_id, from, to)`: per linked product, the final kilograms (after the discounts) of the inbound tickets in the period, in total and those with a moisture discount above 0 kg | `weighing::find_inbound_totals` |
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, and `category` of the products that exist and aren't removed | `inventory::find_products` |
| `MembershipDirectory` | `names(company_id, user_ids)`: the names of those users who are members of that company | `party::find_member_contacts` |

A product removed since its tickets arrived isn't found, so its grain isn't counted.

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company(company_id)` | the company's files for its data export, in `secagem/`: `custo_da_secagem.csv` (the categories that count and their percentages), `secadores.csv`, `silos.csv`, `turnos.csv`, and `leituras.csv` (times in Brasília with their seconds, moisture and temperatures without trailing zeros, as in the API), removed records included, in the format of `crates/data_export/docs/contents-and-format.md`; it reads a removed company; none for a company without any of them | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes:** none besides `ActionPerformed`.

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyPurged` | `party` | purges all of the company's cost items, dryers, silos, shifts, and readings (already in its data export) |

## Concurrency

- Shifts have a `version`; a change, or a reading added, changed, or removed, writes only with the version it read, otherwise `RepositoryError::Conflict` (409 `conflict`).
- Replacing the cost items takes a transaction-level advisory lock per company (`pg_advisory_xact_lock(hashtextextended('drying.cost_items:<company_id>', 0))`), so two replacements run one after the other.
- Purging a dryer or a silo locks its row (`FOR UPDATE`) and then checks that no shift or reading uses it; a new shift locks its dryer and a reading its silo (`FOR SHARE`) and refuses a removed one.

## Audit

Every change records an `ActionPerformed` (`drying.<entity>.<usecase>`, see Audit in `backend/docs/gateways-and-audit.md`):

- `personal_fields`: a shift's `/helper_name` and `/notes`. Dryer, silo, and temperature names are labels, not marked.
- `subject_ids`: none; the records name no partner. The operator is a member (a user id), never copied with his name.

## Tables

| Table | Description |
|---|---|
| `drying.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
