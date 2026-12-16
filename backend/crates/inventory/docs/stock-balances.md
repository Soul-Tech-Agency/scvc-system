# Stock balances and average cost

## StockBalance

The current quantity of a product for an owner and, for grain, a harvest. It is maintained by the movement lines, in the same transaction, and never written any other way.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| product_id | `Uuid` | |
| owner_id | `Option<Uuid>` | `None` = the company's own stock |
| harvest_id | `Option<Uuid>` | only for `Grain` products: the harvest; `None` = sem safra, and always `None` for other products |
| quantity | `i64` | greater than or equal to 0, except a partner's balance of any product, which may be below zero (see Negative balances) |
| value | `i64` | only for products outside `Grain`: the stock's value in cents, for the average cost (see Average cost); always 0 for grain |

## Negative balances

ADR 0013 (`docs/adr/0013-negative-producer-balance.md` at the repository root; user decisions of 2026-11-04 in `docs/delivery/decisions.md`).

- A partner's (`owner_id` set) balance of any product may go below zero (ADR 0031 D1). `enterprise::stock_policy::negative_policy(movement, line)` is the only place this is decided; the repository calls it for each line, inside the transaction:
  - `Always`: a ticket `Exit` and the origin line of a `Purchase` transfer (a purchase or fixation from `finance`);
  - `OnConfirmation`: a manual `Exit` (a withdrawal), the origin line of a manual `Correction` transfer inside the company, and a manual decrease `Adjustment`. A confirmed line always uses the below-zero decrease (same cost and value as a normal decrease while it stays at 0 or above). An unconfirmed line uses the guarded decrease, so below zero it is refused with `negative_balance_unconfirmed`. The confirmation is `Movement::negative_balance_confirmed`, set from `confirm_negative_balance` and never stored. On a refusal the repository locks the balance row (`FOR UPDATE`) and reads it. If a concurrent increase made the locked balance cover the line, the decrease is retried under that lock; otherwise the refusal's numbers are the locked ones (`resulting` < 0). On `POST /movements`, an integration key's confirmation (ADR 0031 L-2, pending the user) and an assistant connection's (Ferrolho S1 M-1: its preview shows no balance) are not honoured on a `Correction` or a decrease. A refused line leaves `stock_balances` untouched (no zero row).
- `Never`, refusing with `insufficient_stock`: the company's own stock with or without the flag (the sobra técnica is the set of own-stock exits refused for lack of balance), losses, `Sale` origin lines, a transfer to another company, field applications, and every reversal except a manual one: the reversal of a manual exit, loss or adjustment takes a partner's balance below zero `OnConfirmation`, the company's own stock still `Never` (ADR 0032 D4).
- ADR 0046 D3.8 and R2.10 (slice G1): the origin line of a `grain_debt` transfer (the company's own stock of a charge or a waiver, the source harvest of an offset) is `Never`; the reversal of a `grain_debt` transfer takes the partner's balance below zero `Always` (it recreates the debt the action settled); the reversal of a `ticket_residue` entry takes the company's own stock below zero `Always`, checked before the own-stock `Never` and the only path where own stock goes negative (its database side, the `stock_balances` CHECK and guard, comes with M-I5 in slice R3). The destination line of a grain-debt action is an increase bounded at zero, not a policy (G2).
- Both refusals carry the balance key and the balance as the transaction read it (`current`) and as the line would leave it (`resulting`); see Errors in `docs/movements.md`.
- "Negative" is the predicate `quantity < 0`: nothing else is stored, and a balance stops being negative the moment a movement (a `Correction` from another partner or a `Sale` from the company's own stock) brings it to 0 or above. A negative balance always has `value` 0: an exit that crosses zero takes all the value that remained as its cost (the units beyond the balance leave at cost 0), and an entry into a negative balance keeps only the part of its cost that is above zero (the units that only cover the negative carry none); a reversal is the exception: the part above zero keeps the whole cost of the reversed line (ADR 0013, Amendment 1, A2 delta 1).
- The database keeps `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` and `CHECK (value >= 0)` as the safety net. There is no index for the negative list: a predicate column in an index would make every `quantity` update non-HOT on the most-updated table, for a list that reads the company's prefix of `stock_balances_key` anyway (revisit, with a dedicated count statement written with a literal `quantity < 0`, if a company passes about 50k balance rows). Rolling back: see Release rollback below.
- Every registration reports the balances each movement left below zero (`NegativeBalance`: the movement, the balance key, and the `quantity` after it). They go to the movement's audit record (`after.negative_balances`), to the `POST /movements` and `POST /movements/{id}/reverse` answers (the `quantity` only for the owner or a member with `stock_balance:read`, as for any balance; `null` otherwise), and to `TicketStockPosted.negative_balance` (see Tickets in `docs/tickets-and-purchases.md`).

### Release rollback

- Before the first negative balance exists, the release rolls back normally (code and the down migration).
- Once a negative balance exists, roll forward only. The down migration locks `inventory.stock_balances` and refuses while any balance is negative. Rolling back the code alone is not safe either: the previous build's `StockBalance::restore` rejects a negative row and answers a corrupt-row error (500) on any read that restores one (for example `GET /stock-balances?include_zero=true`).
- To make a rollback possible again, resolve every negative balance in the application, with a `Correction` from another partner or a `Sale` from the company's own stock (`GET /stock-balances?negative=true` lists them), never by SQL.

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
- Balances at zero are hidden unless `include_zero=true`; negative balances always show. `negative=true` keeps only the balances below zero (with `company_stock=true` it is empty); each balance carries `negative` (`quantity < 0`). The home card counts them with `?negative=true&per_page=1` and `meta.total`. A balance shows whatever the removal of its product or harvest (e.g., the stock an input purchase puts into a product removed since), with their names. Each balance has its `value` in cents and its `average_cost` in cents per kilogram, liter, or unit (rounded half up), `null` for grain and for an empty or negative balance. They are ordered by product name, then product, owner, and harvest (`None` first).

The filters `GET /stock-balances` shares with `GET /movements` (`company_stock`, `without_harvest`) are in Routes in `docs/movements.md`.

## Grain debts (Dívidas de grão)

ADR 0046 (`docs/adr/0046-inventory-reality.md` at the repository root, D3 and R2 to R12; spec `docs/product/features/inventory-reality.md`, AC-6 and AC-7). A grain debt is a partner's balance `(owner_id, product_id, harvest_id)` below zero, of any product; its open quantity is `−quantity`. It has no table of its own: it is read live from `stock_balances` through `find_negative_partner_balances`. Each decision on it (charge, waive, offset) is an action: one row of `inventory.grain_debt_actions` and one transfer with origin `GrainDebtAction`. Slice G1 builds the table and the reads; the actions' usecases come in G2 (charge), G4 (waive) and G5 (offset, and the history of the deliveries that covered a debt).

| Usecase | Who can | Rules |
|---|---|---|
| list (`GET /grain-debts`) | owner or `stock_balance:read` | the open debts of the active company, filters `product_id`, `owner_id`, `harvest_id`; ordered by `open_quantity` from the largest, then owner name (`PartnerDirectory`; a name `party` no longer finds goes last), then owner, product and harvest; paginated after ordering (`per_page` ≤ 100). Each row: the owner and `owner_is_shareholder` (`ShareholderDirectory`), the product with `category`, `unit` and `is_residue` (see Tables in `docs/products-and-harvests.md`), the harvest (`null` is "Sem safra"), `open_quantity`, `status: open`, and `actions`: `charge` when the product is `Grain`, not residue, the owner not a sócio and the caller the owner or a member with `movement:create`; `offset` when `Grain`, by the same callers; `waive` only for the owner. All three are false for an integration key and an assistant connection (their writes are refused, ADR 0046 D8.3). The server still checks every write |
| summary (`GET /grain-debts/summary`) | owner or `stock_balance:read` | per product with an open debt or a company-wide total below zero, ignoring the list's filters, by product name: `open_quantity` (the partners' balances below zero) and `system_total_quantity` (the signed sum of every balance of the product: own and partners, every harvest; AC-7's "Estoque total no sistema"). The warning when it is below zero is the screen's |
| history (`GET /grain-debts/history`) | owner or `stock_balance:read` | the actions of the active company, newest first (`created_at DESC, id DESC`), filters `from` and `to` (both included), `product_id`, `owner_id` and `action`: `charged` (a charge), `waived` (a waiver), `paid_with_grain` (an offset, `source: offset`), `covered` (none until G5 lists the deliveries). Each entry: who registered it (`UserDirectory`), the owner, product, harvest and, for an offset, the source harvest; the quantity; a charge's `price_per_sack`, `value` (its receivable: `round_half_up(quantity × price / 60 000)`) and `title_id` (`SaleDirectory`; `null` until `finance` applies the charge), all three `null` unless the caller is the owner or has `title:read`; a waiver's `reason` (shown to the people who read the history, ADR 0046 D8.2); `reference_price_per_sack` (the lousa read when the action was registered) and, for a grain waiver, `reference_value` at it, both `null` unless the caller is the owner or has `board_price:read` or `title:read` (Security L-1 on G1); `reversed` (`at`, `by_name`, a waiver reversal's `reason`, `reversal_movement_id`) or `null`. A user who is no longer a member of the company has a `null` name. For an integration key, `user_name`, `reason`, `reversed.by_name` and `reversed.reason` are always `null`: only people see them (user decision R14-Q1 (b), 2026-12-16) |

Confirmed by the Architect (ADR 0046 R14, items 3a to 3d): every `actions` flag is false for an integration key and an assistant connection; `reference_value` is answered only for a grain waiver; a summary row exists when `open_quantity > 0` or the company-wide total is below zero; owners whose name is not found sort after the named ones of the same quantity, then by owner, product and harvest.

## Balance at a linked cerealista

Backlog #61 slice 2, accepted in `docs/adr/0002-company-links.md` (at the repository root), not built: a farm reads its partner record's grain balance in each cerealista linked to it (see `crates/party/docs/company-links.md`).

- `GET /stock-balances/at-grain-merchants?harvest_id=` (a harvest of the active company, the farm; `NotFound` otherwise), owner or `stock_balance:read` in the farm (user, 2026-10-27). Read only: nothing is written and no `ActionPerformed` is recorded.
- The links come from the `CompanyLinkDirectory` port. Per link, the line's `status` is the first that applies: `forbidden` (the caller isn't a user, or `MembershipDirectory.allows(cerealista, user, "stock_balance:read")` is false; nothing else read), `partner_removed`, `no_matching_harvest` (no harvest of the cerealista, not removed, of the farm harvest's crop, with overlapping dates, and the same season when both have one), or `ok`.
- For `ok`, after the membership check, from this module's own tables with the cerealista's `company_id` and the link's `partner_id` as `owner_id` (never one from the request): per matching harvest, the sum of the partner's balances of the cerealista's `Grain` products of that crop.
- A line carries only `link_id`, the cerealista's `id` and `name` (from the link), its matching harvests' `id`, `name`, and `quantity`, and its `quantity` (grams; `null` unless `ok`); the answer's `quantity` sums the `ok` lines. No product, movement, ticket, value, or other partner of the cerealista.

## Tables

| Table | Description |
|---|---|
| `inventory.stock_balances` | current balances; unique `(company_id, product_id, owner_id, harvest_id)` with `NULLS NOT DISTINCT` (PostgreSQL 15+), because `owner_id` is `NULL` for the company's own stock and `harvest_id` for stock without harvest; `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))`, `CHECK (value >= 0)` |
| `inventory.grain_debt_actions` | ADR 0046 D3.2 with R2.9 and R3.5 (migration M-I1): one row per grain-debt action, inserted only, updated only to record its reversal; `kind` (`charge`, `waive`, `offset`), `owner_id`, `product_id`, `harvest_id`, `from_harvest_id` (offset), `quantity > 0`, `price_per_sack` and `due_on` (charge), `reference_board_price_id` and `reference_price_per_sack` (charge and waive), `reason` (waive), `movement_id` (unique), `created_by`, `created_at`, and the reversal's `reversal_movement_id`, `reversed_by`, `reversed_at`, `reversal_reason` (waive). Composite FKs `(company_id, …)` to products, harvests (`harvest_id`, `from_harvest_id`) and movements (`movement_id`, `reversal_movement_id`). CHECKs: the shapes per kind as implications (`gda_charge_shape`, `gda_waive_shape`, `gda_offset_shape`, `gda_price_only_charge`, `gda_due_only_charge`, `gda_reversal_shape`, `gda_reversal_reason`), prices 1 to R$ 100 bilhões, and `reason`/`reversal_reason` at most 200 characters, at least 10 after trimming the Unicode spaces and with no control, bidi or invisible character (the same character sets as `finance`'s `offsets_not_charged_reason_check`, #140). `CHECK ((reference_board_price_id IS NULL) = (reference_price_per_sack IS NULL))` (the lousa reference is recorded as a pair; migration `20261216100500`). Indexes `(company_id, created_at DESC, id DESC)`, `(company_id, owner_id, product_id, harvest_id)` and `(company_id, reversal_movement_id) WHERE reversal_movement_id IS NOT NULL` (`20261216100500`). The company purge deletes its rows with the movements |

How each line updates its balance, atomically, is in Concurrency in `docs/integration.md`.
