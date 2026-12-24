# Integration

## Ports

`EvaluationSources::open()` gives one `EvaluationSession` per evaluation, which is the four figure ports over one connection. `app` implements them.

| Port | Methods | Source |
|---|---|---|
| `FinanceFigures` | `account_balance`, `titles_totals`, `open_contracts`, `unsigned_contracts`, `positions`, `receiving_capacity`, `board_prices` | `finance` |
| `StockFigures` | `stock`, `negative_balances`, `third_party_grain` | `inventory` |
| `HarvestCalendar` | `harvests`, `harvests_in_progress` | `inventory` |
| `ProductCatalog` | `products`, `grain_products` | `inventory` |
| `CatalogOptions` | `accounts`, `products`, `harvests` | `finance` and `inventory`, on the pool |

What an implementation must keep:

- One SQL statement per method, inside the session's `REPEATABLE READ READ ONLY` transaction, with a savepoint and a local `statement_timeout` of `SourceCall::time_limit`. A failed call leaves the session usable.
- Every method filters `SourceCall::company_id`. Removed products and harvests are not returned. `account_balance` answers `None` for an account that is not in the company.
- Money is in cents and quantities in the smallest unit (grams, milliliters, units). A product or harvest missing from a map is zero, except in `board_prices` and `per_product`, where it means no board price.
- `Product::crop` is present only for the grain category.
- `receiving_capacity` receives the answer of `third_party_grain`, because `finance` does not read `inventory`'s tables; that answer has only positive balances.
- `Traded::priced_value` and `priced_quantity` cover only what has a price, without rounding.

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_company_dashboards(pool, company_id, page)` | 200 `CompanyDashboard` per page (`user_id`, layout, `updated_at`) and whether there are more | the company export |

## Events

Publishes only `ActionPerformed`.

| Event consumed | What it does |
|---|---|
| `UserPurged` | deletes the user's dashboards in every company |
| `CompanyPurged` | deletes the company's dashboards |

Both are idempotent through `dashboard.inbox`, in the same transaction as the deletion.

## Audit

| Action | When |
|---|---|
| `dashboard.dashboard.update`, `.reset`, `.suggest` | each write, with the cards before and after, `/cards/{i}/title` in `personal_fields`, and the dashboard and the member as subjects |
| `dashboard.user_purged`, `dashboard.company_purged` | a purge that deleted something, with the count only |

Reads are not audited.

## Tables

| Table | Description |
|---|---|
| `dashboard.dashboards` | one row per member and company; `layout` is JSON with its number in `layout_schema` (1). The 65 536-byte check is a backstop of the route's 32 KB |
| `dashboard.inbox` | events already processed |

A new layout shape gets a new `layout_schema` that reads the old one; nothing stored is rewritten.
