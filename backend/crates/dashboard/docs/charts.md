# Ready-made charts

ADR 0030 D13, slice S2a: the 11 charts of money. The definitions are in `enterprise/value_objects/ready_chart.rs`, the permissions in `application/catalog.rs` and the drawing data in `application/evaluation/chart_evaluator.rs`.

## Stored card

`{ "id", "kind": "chart", "title", "width", "ready": { "chart", "options" }, "grid", "model", "phone" }`

- `width` is 1 to 3. `grid` (`w` 4 to 12, `h` 3 to 8), `model` and `phone` are optional and follow the rules of a number card (`layout-and-formula.md`, "Place, model and order on the phone"). The title follows the number card's rules and is personal data.
- `options` has only what the chart takes. `months` (6 or 12), `period` (`this_month`, `last_month`, `this_year`) and `category_id` are required where they apply; without `account_id` the chart is of every account. No date is stored.
- An unknown chart, an unknown option name or any other field is 400. An option the chart does not take, a missing one or a bad value is 422 on `cards/3/ready/options/<name>`.
- An account or category that does not exist is accepted and answers `unavailable`.
- A chart with `series` or of a later slice is an unsupported card (`layout-and-formula.md`).

## Charts

| Chart | Options | Permissions | Notes |
|---|---|---|---|
| `money_in_and_out` | `months`, `account_id` | `transaction:read` | `transfers_left_out`, or `one_account` |
| `account_balance_by_month` | `months`, `account_id` | `account:read`, `transaction:read` | `one_account` with one |
| `open_by_due_month` | none | `title:read` | none |
| `expenses_by_category` | `period` | `finance_report:read` | `payroll_hidden`, `grain_and_withheld_left_out`, `offsets_included` |
| `money_left_by_month` | `months`, `account_id` | `transaction:read` | `not_profit`, and those of `money_in_and_out` |
| `expected_cash` | none | `account:read`, `title:read` | `expected_cash` |
| `balance_by_account` | none | `account:read` | none |
| `overdue_by_delay` | none | `title:read` | none |
| `income_by_category` | `period` | `finance_report:read` | `offsets_included` |
| `expenses_by_month` | `months` | `finance_report:read` | those of `expenses_by_category` |
| `category_by_month` | `category_id`, `months` | `finance_report:read`, `category:read` | `payroll_left_out` for an ordinary category, `offsets_included` |

Every chart serves both company kinds. `money_dated_ahead` goes on the first, second and fifth when a counted account has an entry or an opening after the window. Notes about payroll depend on the chart and on the permission, never on whether there was an amount.

## Windows

- "Today" is the evaluation's, in Brasília. What happened: the current month, `in_progress`, and the ones before it. What falls due: the current month and the next five, then `later`, never `in_progress`.
- A period is whole calendar months; `this_year` is January to December.
- `expected_cash` starts from the balance of the accounts, puts what is overdue in the current month and adds up month by month. Its last column equals the "Caixa projetado" of the numbers.

## Payroll

- A payroll permission is `payroll_summary:read` or `payroll:read`.
- In `expenses_by_category` and `expenses_by_month` every payroll amount, of an inter-company category too, goes into one `personnel` bar or into the month, and the category is never named. Without the permission it is dropped before any sum, `total.kind` is `without_personnel` and the note `payroll_hidden` is always there.
- `category_by_month` of an ordinary category drops its payroll amounts for everyone. A payroll category without the permission is `no_permission`, without its name.

## Answer

- Columns: one point per column in every series. A point without a value has a reason: `no_account` before the first opening, or `too_large`, which does not touch the other points.
- Bars: ranked by size without the sign, ties by name. Up to 8; with more, the first 7 and `rest`. `rest` and `total` are summed exactly and rounded once.
- `empty` when every point is zero or missing. A balance is a value even at zero: the two balance charts are empty only without an account.
- Any other state than `ok` has no `chart` at all.

## Route

`POST /dashboard/charts/preview` answers one chart, unsaved (`card`) or stored (`card_id`), with the `version` of the layout it was read from. A number there, or a chart in `POST /dashboard/preview`, is 422, and so is any card in `uses`: a chart uses none, and the field is for the history of a number (G10). Each chart is one evaluation, in its own read-only transaction, and without the permission no transaction is opened.
