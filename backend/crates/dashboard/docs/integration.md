# Integration

## Ports

`EvaluationSources::open(at)` gives one `EvaluationSession` per evaluation, which is the four figure ports over one connection. `at` is the usecase's one moment: the session reads the board prices and the capacity at it, and the "today" of the other figures is its date in Brasília. `app` implements them.

| Port | Methods | Source |
|---|---|---|
| `FinanceFigures` | `account_balance`, `cards_owed`, `interest_and_discounts`, `titles_totals`, `open_contracts`, `unsigned_contracts`, `closed_harvests`, `positions`, `shareholder_ids`, `receiving_capacity`, `board_prices`; for the charts, `account_months`, `account_balances`, `open_by_due`, `categories_by_month`, `category_by_month`, `paid_by_partner`, `open_by_partner`, `payable_by_category`, `trades_by_month`, `board_prices_by_month`, `bought_by_producer`, `sold_by_buyer`, `input_purchases_by_month`, `planting_expenses`, `withdrawn_by_month` | `finance` |
| `PartnerNames` | `partner_names`: the names of the partners not removed; one missing from the answer was removed | `party` |
| `WeighingFigures` | `weighed_by_month`, for the charts | `weighing` |
| `FieldFigures` | `harvested_by_month`, `planting_costs`, `planting_yields`, for the charts | `farming` |
| `StockFigures` | `stock`, `negative_balances`, `third_party_grain`; for the charts, `own_stock_by_month`, `third_party_stock_by_month`, `grain_stock`, `losses_by_month`, `reversed_movements` | `inventory` |
| `HarvestCalendar` | `harvests`, `harvests_in_progress`; for the charts, `harvests_of_crop`, with the removed ones | `inventory` |
| `ProductCatalog` | `products`, `grain_products` | `inventory` |
| `CatalogOptions` | `accounts`, `categories`, `products`, `harvests` | `finance` and `inventory`, on the pool |

What an implementation must keep:

- One SQL statement per method, inside the session's `REPEATABLE READ READ ONLY` transaction, with a savepoint and a local `statement_timeout` of `SourceCall::time_limit`. A failed call leaves the session usable.
- Every method filters `SourceCall::company_id`. Removed products and harvests are not returned, except by `harvests_of_crop`, and with one more exception: `third_party_grain` keeps a removed grain product that still has a balance above zero, as the receiving capacity route does. `account_balance` answers `None` for an account that is not in the company.
- Money is in cents and quantities in the smallest unit (grams, milliliters, units). A product or harvest missing from a map is zero, except in `board_prices` and `per_product`, where it means no board price.
- `Product::crop` is present only for the grain category.
- `receiving_capacity` receives the answer of `third_party_grain`, because `finance` does not read `inventory`'s tables; that answer has one line per product and owner, adding only the balances above zero of every harvest and of no harvest. The filter comes before the sum, so a negative balance never reduces a positive one. It includes every owner: `finance` is the one that leaves out the sócios and the service clients.
- `negative_balances` receives the answer of `closed_harvests` (the harvests with a closing in force), because `inventory` does not read `finance`'s tables, and leaves their balances out: a closed harvest raises no warning (user, 2026-12-27). The balances without harvest always count.
- `open_contracts` and `positions` take every harvest of the evaluation at once and answer by harvest, then by product. A harvest missing from the answer has no figure.
- `shareholder_ids` answers the company's sócios. `stock` with `ThirdParties` receives them as the owners to leave out, in the same statement as the sum; with `Company` it receives none.
- A chart's method answers its whole window (`MonthWindow`, from the first day of a month up to the first day of another, not included) in one statement. A month missing from the answer is zero, or has no balance. `account_months` answers `None` for a chosen account that is removed or not in the company, and `category_by_month` for a category removed, inter-company or not in the company.
- `CategoryAmount::payroll` marks what is payroll, whatever the category, and `outside` a category the expense report leaves out. `finance` checks no permission: this module drops the payroll.
- `Traded::priced_value` and `priced_quantity` cover only what has a price, without rounding.

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_cards_naming_accounts(pool, company_id, account_ids)` | per member and account, how many saved cards name it, in a formula or a chart | `finance`'s preview of the card accounts, which counts current members only |
| `find_company_dashboards(pool, company_id)` | every `CompanyDashboard` (`user_id`, layout, `updated_at`) in one reading, so one removed during the build leaves no other out | the company export |

It also returns the dashboards of people who already left the company, until their row is deleted. `app`'s `DashboardCompanyData` keeps only the current members (`party::find_current_member_ids`, which also answers for a company already removed, as it is when the export is built) and writes `paineis/<user_id>.json` with `user_id`, `layout` and `updated_at`, never a value or a name.

## Events

Publishes only `ActionPerformed`.

| Event consumed | What it does |
|---|---|
| `UserPurged` | deletes the user's dashboards in every company |
| `CompanyPurged` | deletes the company's dashboards |
| `MemberRemoved` | deletes that member's dashboard in that company, only when it was created up to 5 seconds after the event's `removed_at` |

`removed_at` comes from the event's payload, never from `occurred_at` or the time of delivery: an event may arrive late, and a member added back keeps the dashboard started after the removal. The 5 seconds absorb the difference between `party`'s clock and the database's (ADR 0030 D8). A dashboard saved between the read and the deletion makes the event fail and be delivered again.

All are idempotent through `dashboard.inbox`, in the same transaction as the deletion.

Accepted case: when a save already authorized finishes after `MemberRemoved` was handled, the dashboard stays stored until the user's or the company's purge. Nobody reads it and the export leaves it out, but the person finds it again if they become a member again.

## Audit

| Action | When |
|---|---|
| `dashboard.dashboard.update`, `.reset`, `.suggest` | each write, with the cards before and after, `/cards/{i}/title` and each `/cards/{i}/grid`, `model` or `phone` that is stored but not accepted in `personal_fields`, and the dashboard and the member as subjects |
| `dashboard.dashboard.delete` | `MemberRemoved` deleted a dashboard, by `System`: the cards in `before`, the same `personal_fields`, and the dashboard and the member as subjects |
| `dashboard.user_purged`, `dashboard.company_purged` | a purge that deleted something, with the count only |

A place, a model and an order this build accepts (`layout-and-formula.md`) are not personal, nor are a chart's id and options. One of the three kept without being accepted is, because nothing checks what is in it. An unsupported card is recorded as it is stored and is personal whole (`/cards/{i}`), since this build cannot tell what in it the member wrote (a chart with `series` is one of them, so its labels are covered; the build that reads `series` replaces that by `/cards/{i}/title` and each `/cards/{i}/series/{j}/label`); so is every field of a layout that cannot be read. Reads are not audited.

## Tables

| Table | Description |
|---|---|
| `dashboard.dashboards` | one row per member and company; `layout` is JSON with its number in `layout_schema` (1). The 65 536-byte check is a backstop of the route's 36 KB |
| `dashboard.inbox` | events already processed |

A new layout shape gets a new `layout_schema` that reads the old one; nothing stored is rewritten.

A stored `layout_schema` must stay readable. A stored card is read with the same rules as a save, and one that breaks them is an unsupported card (`layout-and-formula.md`), without its value. So a change that makes a rule stricter, or takes a metric out of the catalog, applies only to new saves and keeps reading what is already stored. The export carries every card as it is stored.
