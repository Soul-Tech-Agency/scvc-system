# Integration

## Ports

`EvaluationSources::open()` gives one `EvaluationSession` per evaluation, which is the four figure ports over one connection. `app` implements them.

| Port | Methods | Source |
|---|---|---|
| `FinanceFigures` | `account_balance`, `titles_totals`, `open_contracts`, `unsigned_contracts`, `positions`, `shareholder_ids`, `receiving_capacity`, `board_prices` | `finance` |
| `StockFigures` | `stock`, `negative_balances`, `third_party_grain` | `inventory` |
| `HarvestCalendar` | `harvests`, `harvests_in_progress` | `inventory` |
| `ProductCatalog` | `products`, `grain_products` | `inventory` |
| `CatalogOptions` | `accounts`, `products`, `harvests` | `finance` and `inventory`, on the pool |

What an implementation must keep:

- One SQL statement per method, inside the session's `REPEATABLE READ READ ONLY` transaction, with a savepoint and a local `statement_timeout` of `SourceCall::time_limit`. A failed call leaves the session usable.
- Every method filters `SourceCall::company_id`. Removed products and harvests are not returned, with one exception: `third_party_grain` keeps a removed grain product that still has a balance above zero, as the receiving capacity route does. `account_balance` answers `None` for an account that is not in the company.
- Money is in cents and quantities in the smallest unit (grams, milliliters, units). A product or harvest missing from a map is zero, except in `board_prices` and `per_product`, where it means no board price.
- `Product::crop` is present only for the grain category.
- `receiving_capacity` receives the answer of `third_party_grain`, because `finance` does not read `inventory`'s tables; that answer has one line per product and owner, adding only the balances above zero of every harvest and of no harvest. The filter comes before the sum, so a negative balance never reduces a positive one. It includes every owner: `finance` is the one that leaves out the sócios and the service clients.
- `open_contracts` and `positions` take every harvest of the evaluation at once and answer by harvest, then by product. A harvest missing from the answer has no figure.
- `shareholder_ids` answers the company's sócios. `stock` with `ThirdParties` receives them as the owners to leave out, in the same statement as the sum; with `Company` it receives none.
- `Traded::priced_value` and `priced_quantity` cover only what has a price, without rounding.

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_company_dashboards(pool, company_id, page)` | 200 `CompanyDashboard` per page (`user_id`, layout, `updated_at`) and whether there are more | the company export |

It also returns the dashboards of people who already left the company, until their row is deleted. The export must keep only the current members.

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

A stored `layout_schema` must stay readable. A stored layout is read with the same rules as a save, and one that breaks them makes the member's routes answer 500. So a change that makes a rule stricter, or takes a metric out of the catalog, applies only to new saves and keeps reading what is already stored.
