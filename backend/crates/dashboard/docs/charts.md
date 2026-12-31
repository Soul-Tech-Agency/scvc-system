# Ready-made charts

ADR 0030 D13, slices S2a, S2b and S2d: 16 charts of money, 15 of grain and 3 of the fields. The definitions are in `enterprise/value_objects/ready_chart.rs`, the permissions in `application/catalog.rs` and the drawing data in `application/evaluation/chart_evaluator.rs`.

## Stored card

`{ "id", "kind": "chart", "title", "width", "ready": { "chart", "options" }, "grid", "model", "phone" }`

- `width` is 1 to 3. `grid` (`w` 4 to 12, `h` 3 to 8), `model` and `phone` are optional and follow the rules of a number card (`layout-and-formula.md`, "Place, model and order on the phone"). The title follows the number card's rules and is personal data.
- `options` has only what the chart takes. `months` (6 or 12), `period` (`this_month`, `last_month`, `this_year`, `last_year`), `category_id` and `product_id` are required where they apply; without `account_id` the chart is of every account, and without `harvest` of every harvest and sem safra. `harvest` is an id: `current` is 422. No date is stored.
- An unknown chart, an unknown option name or any other field is 400. An option the chart does not take, a missing one or a bad value is 422 on `cards/3/ready/options/<name>`.
- An account, category, product or harvest that does not exist is accepted and answers `unavailable`.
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
| `paid_by_supplier` | `period` | `finance_report:read`, `title:read` | `payroll_left_out`, `grain_and_withheld_left_out`, `offsets_included` |
| `receivable_by_client` | none | `title:read` | none |
| `payable_by_supplier` | none | `title:read` | `payroll_left_out`, `card_bills_left_out` |
| `payable_by_category` | none | `title:read`, `category:read` | `payroll_left_out`, `card_bills_left_out` |

| `grain_trades_by_month` | `product_id`, `harvest`, `months` | `finance_report:read` | none |
| `own_stock_by_month` | `product_id`, `harvest`, `months` | `stock_balance:read` | `company_stock` |
| `stock_by_product` | none | `stock_balance:read` | `company_stock` |
| `grain_trade_values_by_month` | `product_id`, `harvest`, `months` | `finance_report:read` | `only_priced` |
| `grain_average_prices_by_month` | `product_id`, `harvest`, `months` | `finance_report:read` | `only_priced` |
| `board_price_by_month` | `product_id`, `months` | `board_price:read` | none |
| `third_party_stock_by_month` | `product_id`, `harvest`, `months` | `stock_balance:read` | `todays_shareholders` |
| `stock_by_harvest` | `product_id` | `stock_balance:read` | `company_stock` |
| `stock_at_board_price` | none | `stock_balance:read`, `board_price:read` | `company_stock` |
| `farm_sales_by_month` | `product_id`, `harvest`, `months` | `finance_report:read` | `farm_own_stock` |
| `purchases_by_producer` | `product_id`, `period` | `finance_report:read`, `purchase:read` | none |
| `sales_by_buyer` | `product_id`, `period` | `finance_report:read`, `sale:read` | `farm_own_stock` in a farm |
| `scale_movement_by_month` | `product_id`, `months` | `ticket:read` | none |
| `grain_losses_by_month` | `product_id`, `harvest`, `months` | `movement:read` | `company_stock` |
| `input_purchases_by_month` | `months` | `input_purchase:read` | none |
| `harvested_by_month` | `crop`, `harvest`, `months` | `field_harvest:read` | none |
| `field_cost_per_hectare` | `harvest` (required) | `field_cost:read` | `payroll_hidden` without `payroll:read` |
| `withdrawals_by_month` | `product_id`, `harvest`, `months` | `withdrawal:read` | none |
| `field_yield_per_hectare` | `harvest` (required) | `field_cost:read` | none |

Every chart serves both company kinds, except: the two trades and average prices, the lousa, the third parties, the stock at the lousa, the purchases by producer, the scale and the withdrawals are only of a `GrainMerchant`, and `farm_sales_by_month` only of a `Farm`. Another kind gets `unavailable` with `not_served`, after the permissions and without a reading. `money_dated_ahead` goes on the first, second and fifth when a counted account has an entry or an opening after the window. Notes about payroll depend on the chart and on the permission, never on whether there was an amount.

## Credit cards

ADR 0053 D8 and D11. The accounts of these charts are without the credit cards: a purchase is an expense in the month it is made, and its money leaves once, when the bill is paid. An `account_id` of a credit card is `unavailable` with `card_has_bills`. The open bills count as payable in `open_by_due_month`, `overdue_by_delay` and `expected_cash`; `payable_by_supplier` and `payable_by_category` leave them out, since a bill has neither. Their note `card_bills_left_out` is there while the company has a credit card not removed, whether or not a bill is open. A refund lowers its category, its supplier and its plantio on its own date, so a bar or a month may be negative.

## Windows

- "Today" is the evaluation's, in Brasília. What happened: the current month, `in_progress`, and the ones before it. What falls due: the current month and the next five, then `later`, never `in_progress`.
- A period is whole calendar months; `this_year` is January to December, and `last_year` the January to December before it.
- **Release rule of `last_year`:** the version that offers it is published after the one that only reads it. A version from before refuses it in a save and shows a stored card with it as unsupported, kept whole. This server reads and accepts it; the screen offers it only with `LAST_YEAR_ACTIVE` on (`frontend/src/features/dashboard/lib/chart-choice.ts`).
- `expected_cash` starts from the balance of the accounts, puts what is overdue in the current month and adds up month by month. Its last column equals the "Caixa projetado" of the numbers.

## Payroll

- A payroll permission is `payroll_summary:read` or `payroll:read`.
- In `expenses_by_category` and `expenses_by_month` every payroll amount, of an inter-company category too, goes into one `personnel` bar or into the month, and the category is never named. Without the permission it is dropped before any sum, `total.kind` is `without_personnel` and the note `payroll_hidden` is always there.
- `category_by_month` of an ordinary category drops its payroll amounts for everyone. A payroll category without the permission is `no_permission`, without its name.

- `field_cost_per_hectare` drops the payroll expenses of the plantios before any sum for who lacks `payroll:read`, with the note `payroll_hidden`: the same rule as the plantio's costs (`crates/farming/docs/costs-and-yield.md`), where `payroll_summary:read` is not enough.
- The four charts by client, supplier and open category drop every payroll title and entry before any sum, for everyone, the owner included. `total.kind` is `without_personnel`, except in `receivable_by_client`, which has no payroll.

## People

- `paid_by_supplier` is the suppliers of the expense report, "Sem fornecedor" included: its bars and `rest` add up to that report's total less personnel. Inter-company categories are out.
- The three open charts count what `GET /titles` counts as open, inter-company titles included. The clients add up to the "a receber" of the numbers. The suppliers, and the categories, add up to the "a pagar" of the numbers less the open payroll titles.
- `PartnerNames` is asked once, after the ranking, only for the partners that may be drawn: those of the first bars and their ties. Nobody under `rest` is read. Partners with the same name are bars of their own.
- What has no partner is the bar `no_partner`, with that key. A partner removed or purged is `removed_partner`, with its id as the key, and its amount stays. A name that cannot be read fails the chart. No name is stored, logged, audited or exported.

## Grain

- **Unit:** sacas of 60 kg, R$ or R$ per saca, exact and rounded once. Two products are never added in sacas: `stock_by_product` shows the 8 largest and the count of the others in `left_out`, with no `rest` and no `total`. By harvest (one product) and at the lousa (R$) there are both.
- **Product and harvest:** the product is a grain of the company, not removed, and the harvest is of its crop; anything else is `unavailable` with `not_found`. `chosen` has their names. A product's name needs `product:read` and a harvest's `harvest:read`; without it the name is the code `hidden` and the value stays, since the permission of the value is another one. The catalog offers a chart that takes a product only with `product:read`.
- **Trades:** by `purchased_on` and `sold_on`, with the purchases and sales the harvest position counts. The sacas include what has no price yet; R$ and the average only what has. In the average, a month without it is `no_priced_purchase` or `no_priced_sale`, never zero. In R$, a month traded and not priced yet shows zero, and the note `only_priced` says why.
- **Stock at a month's end:** today's balances less what moved after it. A reversal counts on the date of what it undoes, so a corrected month has only the correction. The month turns at midnight in Brasília, and the current month's point is the balance now.
- **Third parties:** each partner and harvest above zero, so who owes grain lowers nothing. Today's sócios are in no month. The last point is the "de terceiros" of the numbers.
- **Lousa:** the price in effect at the month's end, the current month's now; `no_board_price` before the first one. `stock_at_board_price` puts the products without a price in `without_price`, never as zero. With no priced product at all it is `empty` with `without_price` filled, and the screen still lists them.
- **By producer and by buyer:** the purchases and sales of **Trades** in the period, one product, unpriced included; both add up to the months of `grain_trades_by_month`. A sale without a buyer is the bar `no_partner`.
- **Scale:** the final weight by the second weighing, in and out, of the tickets the drying report counts: not removed, not a pesagem avulsa, with a final weight above zero and the product's code linked. A corrected ticket counts as corrected. It is not a purchase nor a sale.
- **Losses:** the movements `Loss` of the company's own stock, in the month they happened. One that was reversed is in no month.
- **Inputs:** the items' cost of the input purchases `Registered`, by `purchased_on`, those of a barter included, as in their list.
- **Harvested** (only a `Farm`): the peso final of the colheitas not removed, by `harvested_on`, of one crop (required: sacas of two crops are never added). Without a harvest it is every harvest of the crop, the removed ones too, since the list of colheitas still has them. A crop is one of `CROPS`, the list of `inventory`; `chosen` doesn't repeat it.
- **Cost per hectare** (only a `Farm`): one bar per plantio of the harvest, with the talhão's name (and, when it repeats among the bars drawn, its propriedade: "Talhão 1 · Paraúna", or "Talhão 1 · Sem propriedade"), in `brl_per_ha`: the figure `cost_per_hectare` of the harvest comparison (`crates/farming/docs/costs-and-yield.md`), rounded once to the cent. The 8 largest, the others counted in `left_out`; no `rest` and no `total`, as they don't add up. A plantio without a cost is 0,00. The names need only `field_cost:read`, as in the comparison. The catalog offers it only with `harvest:read`, since a harvest must be chosen.
- **Yield per hectare** (only a `Farm`): as the cost per hectare, with `sacks_per_hectare` of the comparison, in `sc_per_ha`. A plantio without a colheita has no yield: it is in no bar and not in `left_out` (user, 2026-12-25).
- **Withdrawals:** the grain that left, by `withdrawn_on`, charged or not (user, 2026-12-25): a withdrawal whose charge was canceled counts, and one whose exit was reversed doesn't. Both are `Canceled` in `finance`, so its movement tells them apart: `inventory` has a reversal of it or not. A `Reverted` one was reversed. This holds for the old withdrawals too, since every one has its movement.
- A balance of zero has no bar. What has no harvest is the bar `no_harvest`, with that key.

## Answer

- Columns: one point per column in every series. A point without a value has a reason: `no_account` before the first opening, those of the grain above, or `too_large`, which does not touch the other points. In the history of a number, `division_by_zero` too.
- Bars: ranked by size without the sign, ties by name. Up to 8; with more, the first 7 and `rest`. `rest` and `total` are summed exactly and rounded once.
- `empty` when every point is zero or missing. A balance is a value even at zero: the two balance charts are empty only without an account.
- Any other state than `ok` has no `chart` at all.

## Route

`POST /dashboard/charts/preview` answers one chart, unsaved (`card`) or stored (`card_id`), with the `version` of the layout it was read from. A number card there answers its history (below). A chart in `POST /dashboard/preview` is 422, and so is any card in `uses` with a chart: it uses none. Each chart is one evaluation, in its own read-only transaction, and without the permission no transaction is opened.

## History of a number

ADR 0030 D14.5, slice G10, in `application/evaluation/history.rs`. `POST /dashboard/charts/preview` with a number card answers what `/dashboard/preview` does, plus:

- `chart`: columns of the last 6 months, the current one `in_progress`, in one series with key `value`, and at most the note `money_dated_ahead`, only of a balance;
- `comparison`: `{ month, value, difference }` with the end of last month, or `null` when it has no value. It is never taken as zero. `difference` is today less that month, subtracted exactly and rounded once, in the card's format.

Rules:

- **Which cards:** every figure, those of the cards it uses included, has a value at the end of a month, and there is at least one. They are `finance.account_balance`, `finance.board_price` and `inventory.stock` of the `company`; any other is 422 on `card/formula` or `card_id`. So is a stock that answers one line per harvest ("Escolha uma safra para ver os meses passados."), once its product is read. The catalog says it in `reads` (`now`, `month_end`). `model` is not checked against this: a save takes any, and the screen offers only those the card can answer.
- **Left out:** the stock of `third_parties`, because who is a sócio has no dates and a change today would change every past month (chart 18 says so in a note; a number has no room to); and what is open to receive or to pay, because a title keeps no date of its changes: its installments, its category and its removal change in place. The rest of the metrics have no past at all.
- **The past is the records of today, corrected** (C-3), not what the screen showed then: an entry or a movement registered now with an earlier date, a reversal (read on the date of what it undoes), an entry of money corrected or removed, and the removal of a lousa no purchase or sale used all change the past months.
- **Permissions:** those of each number, and `transaction:read` too for a balance, because the difference of two months tells what came in and went out. The stock asks only `stock_balance:read`, although its difference tells the same of the grain: that is ADR 0030 D14.5's table, and what the ready-made charts of each one ask (`account_balance_by_month` and `own_stock_by_month`). Without one of any figure, the state is `no_permission`, nothing is read and nothing is shown. `GET /dashboard/values` needs only the number's own and keeps today's number; the same when the past cannot be read (`failed`).
- **Each month** has the whole formula applied to its values, with functions and used cards. A month without a value in any figure, also of a side not chosen or inside `if_error`, is `no_account`, or `no_board_price` before the first lousa: the first of the formula wins. The stock always has a value, zero before the first movement. A division by zero or a value too large is of its month only.
- **The same balance** as `account_balance_by_month`: it is the same query. The current month's point is the balance at its end, and `value` is today's, which counts everything dated ahead: they differ by what is dated after the month, and the note says so. A removed account keeps its balance in the past months of the card of every account; a card of that account is `unavailable`, and a restored one has its months back.
- **The stock and the lousa** are the queries of `own_stock_by_month` and `board_price_by_month`, with their rules: a reversed movement is read on the date of what it undoes. The current month's point equals `value`, since neither accepts a future date. The months come from `evaluated_at`, and the balances from the snapshot opened right after it: a movement of the new month registered between the two, at the very turn of a month, is in `value` and not in that point until the next read. `harvest: current` with a `season` uses today's harvest in every month.
- **Calls:** two per distinct figure (today's and the months', once for one stock in two units) besides the products and the harvests, at most 24, in the charts' caps and log.
- `uses` works as in `/dashboard/preview`. Nothing is stored.

The charts of what was paid or received (categories, month series and suppliers) carry `encontro_amount`, the part of what they draw that was settled by encontro de contas; it is left out when zero (ADR 0048 D10.3).
