# Stock balances and average cost

## StockBalance

The current quantity of a product for an owner and, for grain, a harvest. It is maintained by the movement lines, in the same transaction, and never written any other way.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| product_id | `Uuid` | |
| owner_id | `Option<Uuid>` | `None` = the company's own stock |
| harvest_id | `Option<Uuid>` | only for `Grain` products: the harvest; `None` = sem safra, and always `None` for other products |
| quantity | `i64` | greater than or equal to 0, except a partner's balance of any product and the company's own balance of a `Grain` product, which may be below zero (see Negative balances) |
| value | `i64` | only for products outside `Grain`: the stock's value in cents, for the average cost (see Average cost); always 0 for grain |

## Negative balances

ADR 0013 (`docs/adr/0013-negative-producer-balance.md` at the repository root; user decisions of 2026-11-04 and 2026-12-17 (#145) in `docs/delivery/decisions.md`; spec `docs/product/features/company-negative-grain-balance.md`).

- A partner's (`owner_id` set) balance of any product may go below zero (ADR 0031 D1), and so may the company's own (`owner_id` `None`) balance of a `Grain` product, only by a confirmed manual movement (user, 2026-12-17, #145; all grains, never quirera or other residues, which are not `Grain`). `enterprise::stock_policy::negative_policy(movement, line)` is the only place this is decided; the repository calls it for each line, inside the transaction:
  - `Always`: for a partner only, a ticket `Exit` and the origin line of a `Purchase` transfer (a purchase or fixation from `finance`);
  - `OnConfirmation`, for a partner's balance and for the company's own `Grain` balance: a manual `Exit` (a withdrawal; from the company's stock, a sale to its buyer), the origin line of a manual `Correction` transfer inside the company, a manual decrease `Adjustment`, and the reversal of a manual increase `Adjustment` (see Manual reversals in `docs/transfers-and-reversals.md`). A confirmed line always uses the below-zero decrease (same cost and value as a normal decrease while it stays at 0 or above). An unconfirmed line uses the guarded decrease, so below zero it is refused with `negative_balance_unconfirmed`. The confirmation is `Movement::negative_balance_confirmed`, set from `confirm_negative_balance` and never stored. On a refusal the repository locks the balance row (`FOR UPDATE`) and reads it. If a concurrent increase made the locked balance cover the line, the decrease is retried under that lock; otherwise the refusal's numbers are the locked ones (`resulting` < 0). On `POST /movements`, an integration key's confirmation (ADR 0031 L-2, pending the user) and an assistant connection's (Ferrolho S1 M-1: its preview shows no balance) are not honoured on a `Correction` or a decrease. A refused line leaves `stock_balances` untouched (no zero row).
- `Never`, refusing with `insufficient_stock` with or without the flag: the company's own stock outside `Grain` (its average cost has no meaning below zero); a ticket `Exit` of the company's own stock (it stays refused and is the sobra técnica, see A harvest's sobra técnica in `docs/tickets-and-purchases.md`; a later item may change it, #145 S3); losses; `Sale` origin lines (the "Venda" transfer, and the conversion of a sócio's grain debt into reais, user 2026-12-17, P-1 (estoque/sócio) (a)); a transfer to another company; field applications; and every reversal except a manual one (ADR 0032 D4): the reversal of an inbound ticket, of a purchase, a sale or an input purchase.
- **Reversed 2026-12-17 for manual grain movements, see #145:** "the company's own stock is never negative, with or without the flag". The company's grain stock now follows the partner's `OnConfirmation` above; the refusal stays outside `Grain` and for every flow in `Never`.
- Who may confirm a company grain balance below zero: whoever may register the movement (`movement:create`, or the owner), the same as for a partner (user, 2026-12-17, #145 Q-4 (negco) (c)); the same channels (the screen; the assistant only through its preview's token), the same audit. **For the company's own stock (user, 2026-12-18, B4):** the assistant may leave it negative only with the user's confirmation on its preview; an integration key never: its `confirm_negative_balance` (and an assistant connection's direct one on `POST /movements`) is not honoured on any movement that takes from the company's own stock, whatever its kind.
- A negative company balance is covered by any increase (a purchase, an inbound own-stock ticket, a `Correction` from a partner, an increase `Adjustment`, the harvest closing's sobra técnica). At the closing it is shown apart and the owner chooses "Sobra técnica" (the closing's adjustment brings it to 0) or "Cobrir com entrada" (it stays until an entry covers it); it never joins the sobra by itself (user, 2026-12-18; ~~"at the closing it joins the sobra"~~ of 2026-12-17 reversed; see The sobra técnica in `crates/finance/docs/harvest-position.md`). Only the owner may choose "Sobra técnica" (user, 2026-12-19). After a close with "Cobrir com entrada", the missing entry may be posted into the closed harvest, for that product, up to the remaining negative, and no closed-harvest guard (`harvest_closing_in_force` included) refuses it (user, 2026-12-19, #145 AC-23; mechanism: Architect, ADR 0052 amendment pending; an entry above the remaining negative: Pending in `crates/finance/CLAUDE.md`).
- Both refusals carry the balance key and the balance as the transaction read it (`current`) and as the line would leave it (`resulting`); see Errors in `docs/movements.md`.
- "Negative" is the predicate `quantity < 0`: nothing else is stored, and a balance stops being negative the moment a movement (a `Correction` from another partner or a `Sale` from the company's own stock) brings it to 0 or above. A negative balance always has `value` 0: an exit that crosses zero takes all the value that remained as its cost (the units beyond the balance leave at cost 0), and an entry into a negative balance keeps only the part of its cost that is above zero (the units that only cover the negative carry none); a reversal is the exception: the part above zero keeps the whole cost of the reversed line (ADR 0013, Amendment 1, A2 delta 1).
- The database keeps `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` and `CHECK (value >= 0)` as the safety net. For #145 the first one widens so the company's own grain balance may be below zero (sketched as `quantity >= 0 OR value = 0`, ADR 0013:311; the exact form is the Architect's amendment of ADR 0013/0031/0046): a widening, no row rewritten; "only `Grain`" for the company's stock is enforced by `negative_policy`, with a repository test per refused case. There is no index for the negative list: a predicate column in an index would make every `quantity` update non-HOT on the most-updated table, for a list that reads the company's prefix of `stock_balances_key` anyway (revisit, with a dedicated count statement written with a literal `quantity < 0`, if a company passes about 50k balance rows). Rolling back: see Release rollback below.
- Every registration reports the balances each movement left below zero (`NegativeBalance`: the movement, the balance key, and the `quantity` after it). They go to the movement's audit record (`after.negative_balances`), to the `POST /movements` and `POST /movements/{id}/reverse` answers (the `quantity` only for the owner or a member with `stock_balance:read`, as for any balance; `null` otherwise), and to `TicketStockPosted.negative_balance` (see Tickets in `docs/tickets-and-purchases.md`).

### Release rollback

- Before the first negative balance exists, the release rolls back normally (code and the down migration).
- Once a negative balance exists, roll forward only. The down migration locks `inventory.stock_balances` and refuses while any balance is negative. Rolling back the code alone is not safe either: the previous build's `StockBalance::restore` rejects a negative row and answers a corrupt-row error (500) on any read that restores one (for example `GET /stock-balances?include_zero=true`).
- To make a rollback possible again, resolve every negative balance in the application, with a `Correction` from another partner or a `Sale` from the company's own stock (`GET /stock-balances?negative=true` lists them), never by SQL. A negative company grain balance (#145) is resolved with an increase (an increase `Adjustment`, a purchase, a `Correction` from a partner); once one exists, the #145 release (the widened `CHECK`) rolls forward only.

## Average cost

Products outside `Grain` (fuel, fertilizer, seeds, parts...) are valued at the weighted average cost (custo médio): each balance keeps its `value` in cents next to its `quantity`, and the average cost is `value / quantity`. Grain isn't valued here: its prices are in `finance`.

- A positive line of an `Entry` adds its `cost` to the value: its item's cost, for an input purchase's entry (see Input purchases in `docs/tickets-and-purchases.md`); the cost the user types, for a manual one (e.g., the opening stock; it can be 0). An `Adjustment` increase does the same, with the cost the user types.
- A negative line (an `Exit`, a `Loss`, an `Adjustment` decrease, a `Transfer`'s origin) takes `round(value × moved quantity / quantity)` out of its balance (half up, computed in `i128`); that is the line's `cost`, and a `Transfer`'s destination line adds the same amount to its balance.
- A `Reversal`'s lines carry the reversed lines' costs with their signs flipped: the reversal of an `Entry` takes the entry's cost out, and that of an `Exit` puts its cost back.
- When a balance's quantity reaches 0, its value becomes 0, so rounding leftovers don't pile up. The value is never negative: a reversal that would take out more than there is leaves it at 0.
- The cost of an `Exit` or a `Loss` with a `used_in_harvest_id` is what that harvest spent on the item (see the harvest `costs` usecase in `docs/products-and-harvests.md`).

Example: the company buys 2,000 L of diesel for R$ 12.000,00, then 1,000 L for R$ 6.300,00: 3,000 L worth R$ 18.300,00, an average of R$ 6,10 per liter. An exit of 1,200 L used in Soja 2025/26 costs R$ 7.320,00, which goes to that harvest, and 1,800 L worth R$ 10.980,00 remain.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| list | owner or `stock_balance:read` | each balance with its `value` and average cost; filters: `product_id`, `owner_id`, `harvest_id`, and the product's `category` and `subcategory` |
| get / register / update / remove / purge | — | not exposed |

## Routes

- Stock responses embed what the screens show: each movement line and each balance carries its product's `product_name`, `category`, `subcategory`, and `unit`, the owner's `owner_name` (`PartnerDirectory.names`), and the `harvest_name`; a movement also carries `counterparty_name` and `used_in_harvest_name`. Names come only for the lines of the active company: a line in another company carries only its ids. The API keeps those ids for now, while the data export leaves out the other company's product, owner, and harvest ids (see `export_company` in Public queries in `docs/integration.md`); hiding them in the API too is an open question (see Pending in `CLAUDE.md`). A removed product or harvest keeps its name; a partner `party` no longer finds has `owner_name` `null`.
- Balances at zero are hidden unless `include_zero=true`; negative balances always show. `negative=true` keeps only the balances below zero, the company's own grain balances included (#145); with `company_stock=true` it keeps only the company's; each balance carries `negative` (`quantity < 0`). The home card "Saldos negativos" counts them with `?negative=true&per_page=1` and `meta.total`, the company's stock included (user, 2026-12-17, #145 Q-4 (negco) (b)). A balance shows whatever the removal of its product or harvest (e.g., the stock an input purchase puts into a product removed since), with their names. Each balance has its `value` in cents and its `average_cost` in cents per kilogram, liter, or unit (rounded half up), `null` for grain and for an empty or negative balance. They are ordered by product name, then product, owner, and harvest (`None` first). Quantities are answered in the smallest unit (grams for grain); the Saldos screen shows every grain balance, the company's and the partners', in sacas of 60 kg on top and kg below (user, 2026-12-19, #145).

The filters `GET /stock-balances` shares with `GET /movements` (`company_stock`, `without_harvest`) are in Routes in `docs/movements.md`.

## Balance at a linked cerealista

Backlog #61 slice 2, accepted in `docs/adr/0002-company-links.md` (at the repository root), not built: a farm reads its partner record's grain balance in each cerealista linked to it (see `crates/party/docs/company-links.md`).

- `GET /stock-balances/at-grain-merchants?harvest_id=` (a harvest of the active company, the farm; `NotFound` otherwise), owner or `stock_balance:read` in the farm (user, 2026-10-27). Read only: nothing is written and no `ActionPerformed` is recorded.
- The links come from the `CompanyLinkDirectory` port. Per link, the line's `status` is the first that applies: `forbidden` (the caller isn't a user, or `MembershipDirectory.allows(cerealista, user, "stock_balance:read")` is false; nothing else read), `partner_removed`, `no_matching_harvest` (no harvest of the cerealista, not removed, of the farm harvest's crop, with overlapping dates, and the same season when both have one), or `ok`.
- For `ok`, after the membership check, from this module's own tables with the cerealista's `company_id` and the link's `partner_id` as `owner_id` (never one from the request): per matching harvest, the sum of the partner's balances of the cerealista's `Grain` products of that crop.
- A line carries only `link_id`, the cerealista's `id` and `name` (from the link), its matching harvests' `id`, `name`, and `quantity`, and its `quantity` (grams; `null` unless `ok`); the answer's `quantity` sums the `ok` lines. No product, movement, ticket, value, or other partner of the cerealista.

## Tables

| Table | Description |
|---|---|
| `inventory.stock_balances` | current balances; unique `(company_id, product_id, owner_id, harvest_id)` with `NULLS NOT DISTINCT` (PostgreSQL 15+), because `owner_id` is `NULL` for the company's own stock and `harvest_id` for stock without harvest; `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` (to widen for #145, see Negative balances), `CHECK (value >= 0)` |

How each line updates its balance, atomically, is in Concurrency in `docs/integration.md`.
