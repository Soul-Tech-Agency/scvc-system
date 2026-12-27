# Catalog, evaluation and suggestions

## Metrics

Defined in `enterprise/value_objects/metric.rs` (id, parameters, kinds) and `application/catalog.rs` (name, unit, permission).

| Metric | Parameters | Permission | Kinds |
|---|---|---|---|
| `finance.account_balance` | `account_id` | `account:read` | both |
| `finance.receivable_open`, `finance.payable_open` | `due_until` | `title:read` | both |
| `finance.receivable_overdue`, `finance.payable_overdue` | none | `title:read` | both |
| `finance.cards_owed` | none | `account:read` | both |
| `inventory.stock` | `product_id`, `owner`, `harvest`, `season`, `unit` | `stock_balance:read` | both |
| `inventory.negative_count` | none | `stock_balance:read` | both |
| `finance.contracts_to_deliver` | `product_id`, `harvest`, `season` | `contract:read` | both |
| `finance.contracts_to_receive` | the same | `contract:read` | `GrainMerchant` |
| `finance.unsigned_contracts` | none | `contract:read` | both |
| `finance.position_bought`, `_sold`, `_uncovered` | `product_id`, `harvest`, `season` | `finance_report:read` | `GrainMerchant` |
| `finance.average_purchase_price`, `finance.average_sale_price` | the same | `finance_report:read` | `GrainMerchant` |
| `finance.receiving_capacity` | `product_id` | `receiving_capacity:read` | `GrainMerchant` |
| `finance.board_price` | `product_id` | `board_price:read` | `GrainMerchant` |

- **Cards** (ADR 0053 D11): "Saldo das contas" leaves the credit cards out, and one named is `unavailable` with `card_has_bills`, never a number. "Total devido nos cartões" is what each card owes, never below zero; it is already in "A pagar em aberto", so a formula never adds or subtracts both.
- Grain is read in grams: 60 kg a sack, the default unit. A product that is not grain uses its own unit and has no harvest.
- **Stock of `third_parties`** adds only the balances above zero, and leaves the sócios out. If the sócios cannot be read, the card is `failed`; it never shows a figure with them in.
- **Uncovered** = to deliver − (own stock + to receive), of the same product and harvest.
- **Average price** = priced value ÷ priced quantity, exact. With nothing priced the card is `unavailable`, with `no_priced_purchase` or `no_priced_sale`, never `division_by_zero`.
- The catalog route offers only what the member reads and the kind has. `reads` is `now` for every metric, and `month_end` too for `inventory.stock`, `finance.board_price` and, with `transaction:read`, `finance.account_balance` (`charts.md`, "History of a number", which also says why the stock of `third_parties` has none). `accounts`, `products` and `harvests` are empty without `account:read`, `product:read` and `harvest:read`. `charts` has the ready-made charts the member may read, and `categories` is empty without `category:read`, leaves the payroll ones out without a payroll permission, and never has an inter-company one.

## Figures by month

What happened in a month, for a chart by month (ADR 0030, D13.9 and D15.4). **Nothing uses them yet:** no route offers or stores one. A number card with one, even inside a condition or a side not chosen, is refused with 422 on its formula, and `GET /dashboard/catalog` leaves them out of `metrics`.

| Metric | Parameters | Permission | Kinds |
|---|---|---|---|
| `finance.money_in`, `finance.money_out` | `account_id` | `transaction:read` | both |
| `finance.expenses_without_personnel` | none | `finance_report:read` | both |
| `finance.expenses_with_personnel` | none | the same, and `payroll_summary:read` or `payroll:read` | both |
| `finance.category_amount` | `category_id` (required) | `finance_report:read` and `category:read`; a payroll category, also a payroll permission | both |
| `finance.grain_sold` | `product_id` (required), `harvest` | `finance_report:read` | both |
| `finance.grain_bought`, `finance.grain_bought_value`, `finance.grain_sold_value`, `finance.month_purchase_price`, `finance.month_sale_price` | the same | `finance_report:read` | `GrainMerchant` |

- A chart by month also takes `finance.account_balance` (`account:read` and `transaction:read`), `inventory.stock` (of `third_parties` never in a `Farm`) and `finance.board_price`. The other metrics have only today's value: `not_served`.
- `month_refusal` (`application/catalog.rs`) alone decides who reads a figure by month, over the whole leaf and before a transaction is opened. `readable_by`, `month_end_readable_by` and `served_to` are of the number cards.
- `month_figures::figures` reads the figures of one chart: the products and the harvests in one call each, then every category, then the rest. A payroll category refused makes the chart `no_permission`, and a category that could not be read makes it `failed`, whatever the other figures are.
- Without `harvest` a figure by month is of every harvest and sem safra. The harvest in progress is not served by month.
- A product that is not grain is `not_found` in the trades and in the board price; the stock takes any product.

## Harvest

- `current` (the default) is the harvest of the product's crop whose period contains today in Brasília, per crop and type; an untyped harvest is a type of its own (`none`). It never falls back to another harvest.
- A one-leaf card without `season` answers `lines`, one per harvest in progress, by start date and then name. A line with no average is left out; when every line is, the card has the average's reason.
- A fixed harvest must exist in the company and be of the product's crop; otherwise the card is `unavailable`, before any figure is read.

## Card states

The first that applies to any leaf, in this order:

| State | When |
|---|---|
| `no_permission` | a metric the member cannot read; no source is called for the card |
| `unavailable` | `not_found`, `no_board_price` (with the `product_id` of the product without a price: the leaf's own when it is one of them, else the first by id), `no_priced_purchase` or `no_priced_sale` (an average with nothing priced, without an id) `not_served` (the kind does not have the metric), `card_removed` or `card_not_usable` (a card used in the formula, `layout-and-formula.md`), `card_has_bills` (the account of a credit card) |
| `failed` | `source_failed` or `deadline`; only the cards that use the source |
| `no_current_harvest` | no harvest of the crop and type in progress |
| `division_by_zero`, `too_large` | the arithmetic |
| `ok` | `value`, or `lines` with `value` null |

## Limits of an evaluation

- `SourceReader` remembers the answers of the number cards and of the accounts, categories, trades, stock and board prices by month: figures that one query answers share one call.
- At most 48 calls. `needs.rs` counts the worst case at a save, a preview and in the suggestions; a current leaf without `season` counts four harvests, each with its own stock call. The contracts and the positions of every harvest are one call each, and so are the sócios, only when a card reads the stock of `third_parties`.
- 20 s for the whole evaluation. Each call gets the smaller of 8 s and the time left, in `SourceCall::time_limit`; the adapter applies it to the statement. Past the deadline no other call is made.
- One `INFO` line per evaluation with the number of cards, of distinct leaves and the duration, and p50, p95 and p99 in the first evaluation after each window of 15 minutes. Number cards and charts have a window each, named in `of` (`numbers` or `charts`).
- `GET /dashboard/values`, the suggestions and the count of calls look at the number cards only. A chart is an evaluation of its own (`charts.md`), counted as one card in the log.
- The caps on evaluations at once, the 503 `busy` and the read-only transaction are `app`'s.

## Suggestions

Only for a dashboard without cards (409 `dashboard_not_empty`), unless the member asks to replace them (below), in this order, each only when the member reads the metric, the kind has it, and it has a value today: accounts' balance, receivable, payable, "Caixa projetado", then per grain product by name own stock, contracts to deliver and to receive, receiving capacity and average purchase price, and last the negative balances. A farm gets no contracts.

The list stops at 24 cards, or before it needs more than 48 calls, with `meta.truncated`. When nothing applies, nothing is written. A source that fails is a 500 and nothing is written.

**`replace: true`** puts the suggestions in the place of every stored card, the unsupported ones included, in one write and one version step. The list is ready before the write, so a failure leaves the cards as they were. When nothing applies, the answer is the stored layout with the same version. The audit's `.suggest` has the cards removed in `before`.
