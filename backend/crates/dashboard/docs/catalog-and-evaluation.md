# Catalog, evaluation and suggestions

## Metrics

Defined in `enterprise/value_objects/metric.rs` (id, parameters, kinds) and `application/catalog.rs` (name, unit, permission).

| Metric | Parameters | Permission | Kinds |
|---|---|---|---|
| `finance.account_balance` | `account_id` | `account:read` | both |
| `finance.receivable_open`, `finance.payable_open` | `due_until` | `title:read` | both |
| `finance.receivable_overdue`, `finance.payable_overdue` | none | `title:read` | both |
| `finance.cards_owed` | none | `account:read` | both |
| `finance.interest_paid`, `finance.interest_received`, `finance.discount_obtained`, `finance.discount_given` | none | `finance_report:read` | both |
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
- **Interest and discounts** are those of the current month in Brasília, by the day of the payment (`settled_on`), of payments and bills not removed: paid and obtained on payables, received and given on receivables. One query answers the four. The interest paid and the discounts obtained leave the payroll titles out for who has neither `payroll_summary:read` nor `payroll:read`, and the card has the warning `payroll_hidden`, always there without the permission, as in the charts (`charts.md`, "Payroll"). The bill keeps its interest in its own category, so the reports by category already have it: a formula never adds both. The interest of a credit card's bill is a transaction of its own and is not in these figures.
- Grain is read in grams: 60 kg a sack, the default unit. A product that is not grain uses its own unit and has no harvest.
- **Stock of `third_parties`** adds only the balances above zero, and leaves the sócios out. If the sócios cannot be read, the card is `failed`; it never shows a figure with them in.
- **Uncovered** = to deliver − (own stock + to receive), of the same product and harvest.
- **Contracts by value** (`crates/finance/docs/contracts.md`) are agreed in reais and have no sacks: to deliver, to receive, and uncovered leave them out, and while one is open in the figure's harvest and product the card has the warning `contracts_by_value_left_out` (user, 2026-12-31).
- **Average price** = priced value ÷ priced quantity, exact. With nothing priced the card is `unavailable`, with `no_priced_purchase` or `no_priced_sale`, never `division_by_zero`.
- The catalog route offers only what the member reads and the kind has. `reads` is `now` for every metric, and `month_end` too for `inventory.stock`, `finance.board_price` and, with `transaction:read`, `finance.account_balance` (`charts.md`, "History of a number", which also says why the stock of `third_parties` has none). `accounts`, `products` and `harvests` are empty without `account:read`, `product:read` and `harvest:read`. `charts` has the ready-made charts the member may read, and `categories` is empty without `category:read`, leaves the payroll ones out without a payroll permission, and never has an inter-company one.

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

- `SourceReader` remembers every answer: leaves that one query answers share one call.
- At most 48 calls. `needs.rs` counts the worst case at a save, a preview and in the suggestions; a current leaf without `season` counts four harvests, each with its own stock call. The negative balances are two calls: the closed harvests, then the count without them. The contracts and the positions of every harvest are one call each, and so are the sócios, only when a card reads the stock of `third_parties`.
- 20 s for the whole evaluation. Each call gets the smaller of 8 s and the time left, in `SourceCall::time_limit`; the adapter applies it to the statement. Past the deadline no other call is made.
- One `INFO` line per evaluation with the number of cards, of distinct leaves and the duration, and p50, p95 and p99 in the first evaluation after each window of 15 minutes. Number cards and charts have a window each, named in `of` (`numbers` or `charts`).
- `GET /dashboard/values`, the suggestions and the count of calls look at the number cards only. A chart is an evaluation of its own (`charts.md`), counted as one card in the log.
- The caps on evaluations at once, the 503 `busy` and the read-only transaction are `app`'s.

## Suggestions

Only for a dashboard without cards (409 `dashboard_not_empty`), unless the member asks to replace them (below), in this order, each only when the member reads the metric, the kind has it, and it has a value today: accounts' balance, receivable, payable, "Caixa projetado", then per grain product by name own stock, contracts to deliver and to receive, receiving capacity and average purchase price, and last the negative balances. A farm gets no contracts.

The list stops at 24 cards, or before it needs more than 48 calls, with `meta.truncated`. When nothing applies, nothing is written. A source that fails is a 500 and nothing is written.

**`replace: true`** puts the suggestions in the place of every stored card, the unsupported ones included, in one write and one version step. The list is ready before the write, so a failure leaves the cards as they were. When nothing applies, the answer is the stored layout with the same version. The audit's `.suggest` has the cards removed in `before`.
