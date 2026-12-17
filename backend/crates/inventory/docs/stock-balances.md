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
- `Never`, refusing with `insufficient_stock`: the company's own stock with or without the flag (the sobra técnica is the set of own-stock exits refused for lack of balance), losses, `Sale` origin lines, a transfer to another company, field applications, and every reversal except a manual one: the reversal of a manual exit, loss or adjustment takes a partner's balance below zero `OnConfirmation`, the company's own stock still `Never` (ADR 0032 D4). Decided, not built (#127 Q-13 (a), 2026-12-14): the reversal of a ticket's cleaning-residue entry may take the company's own residue balance below zero (Residue from cleaning in `docs/tickets-and-purchases.md`).
- Both refusals carry the balance key and the balance as the transaction read it (`current`) and as the line would leave it (`resulting`); see Errors in `docs/movements.md`.
- "Negative" is the predicate `quantity < 0`: nothing else is stored, and a balance stops being negative the moment a movement (a `Correction` from another partner or a `Sale` from the company's own stock) brings it to 0 or above. A negative balance always has `value` 0: an exit that crosses zero takes all the value that remained as its cost (the units beyond the balance leave at cost 0), and an entry into a negative balance keeps only the part of its cost that is above zero (the units that only cover the negative carry none); a reversal is the exception: the part above zero keeps the whole cost of the reversed line (ADR 0013, Amendment 1, A2 delta 1).
- The database keeps `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` and `CHECK (value >= 0)` as the safety net. There is no index for the negative list: a predicate column in an index would make every `quantity` update non-HOT on the most-updated table, for a list that reads the company's prefix of `stock_balances_key` anyway (revisit, with a dedicated count statement written with a literal `quantity < 0`, if a company passes about 50k balance rows). Rolling back: see Release rollback below.
- Every registration reports the balances each movement left below zero (`NegativeBalance`: the movement, the balance key, and the `quantity` after it). They go to the movement's audit record (`after.negative_balances`), to the `POST /movements` and `POST /movements/{id}/reverse` answers (the `quantity` only for the owner or a member with `stock_balance:read`, as for any balance; `null` otherwise), and to `TicketStockPosted.negative_balance` (see Tickets in `docs/tickets-and-purchases.md`).

## Grain debts (dívidas de grão)

Decided by the user 2026-12-10 (the debt and its statuses, the typed price), 2026-12-14 (#127 Q-3 to Q-6 and Q-8, as recommended) 2026-12-15 (R2-Q1, R2-Q2, R2-Q4, Q-1 (dívida)) and 2026-12-17 (P-1 (estoque/sócio) (a)); not built. Spec: `docs/product/features/inventory-reality.md` (at the repository root), AC-6 to AC-15.

- A partner's negative balance (owner × product × harvest) is a **grain debt** not yet charged; its open quantity is the negative quantity. Each part of it is `open`, `charged` ("Cobrada"), `waived` ("Perdoada"), or paid with grain ("Quitada com grão"). Physical stock must still add up.
- **Charge** ("Cobrar"): one `Sale` transfer from the company's own stock to the partner in the debt's harvest, at the price per saca the user types (`finance` prices it with no withdrawal markup; see step 3 in `crates/finance/docs/stock-and-pricing.md`); the lousa in effect today is shown as a suggestion, never prefilled. Quantity > 0 and ≤ the open quantity. Permission: owner or `movement:create` (Q-8 (a)); a price below the lousa in effect today, or any price with no lousa in effect, only the owner (R2-Q1, 403 `forbidden` otherwise). The receivable is due on a "Vencimento" the user picks: default today, at most 1 year ahead (Q-1 (dívida)). A sócio's debt is charged through his current account instead (#128 `partner-current-account.md`; D-7), never a `Sale` with a receivable. A residue (quirera) debt is never charged in money (see Residue from cleaning in `docs/tickets-and-purchases.md`). **S1's corn debt** (user, 2026-12-14 night, #127 Q-23 (a); figure 2026-12-15): the opening quantity the user informed is 0, so his whole negative corn balance is debt, at R$ 60,00 per saca, in his sócio current account. That conversion is refused, nothing written, while the company's own corn is short (Own stock short, below); the missing entries are posted first, then the conversion (P-1 (estoque/sócio) (a), user 2026-12-17; the read-only simulation is no longer a condition).
- **Waive** ("Deixar de cobrar" / "Não cobrar"): only the company's owner (Q-4 (a)), per balance, with a mandatory reason of 10 to 200 characters (R2-Q2, 2026-12-15); one transfer of that quantity from the company's own stock to the partner with purpose `DebtWaived` (see Transfer purposes in `docs/transfers-and-reversals.md`); the company's own stock goes down (the company's loss). The loss is valued only as the quantity plus the day's lousa recorded as a reference value, in a report; no expense entry in `finance` (Q-5 (a)). The general "Não cobrar" on any charge or debt (quirera, fees, a bill one company pays for another) is specified apart (spec on `agent/po-waive`, in progress); a grain debt's waiver follows it for the record and the screen, and keeps this stock movement.
- **Own stock short** (Q-6 (a); for a sócio's conversion, P-1 (estoque/sócio) (a), 2026-12-17): a charge, a waiver, or a sócio's conversion larger than the company's own balance of the product in that harvest is refused with `insufficient_stock`, nothing written; the company's own stock stays `Never` below zero (missing history is registered first).
- **Pay with grain** ("Abater com o saldo de {safra}", Q-3 (a)): the clerk confirms one `Correction` transfer of the same owner from a harvest (or sem safra) where he has a positive balance into the debt's harvest; never automatic. A delivery into the debt's own harvest nets it with no action. Permission: owner or `movement:create`, not owner only (#127 Q-31 (estoque) (a), 2026-12-15): the partner's own grain pays his own debt.
- **Manual increases into a negative balance are the owner's** (R2-Q4, 2026-12-15): any manual movement that adds to a partner's negative balance outside "Cobrar" and "Abater com o saldo" (a `Correction` from the company's own stock or from another partner, a manual `Entry`, an increase `Adjustment`) is refused with 403 `forbidden` for anyone but the owner, nothing written, so a debt is never cleared without a charge or a waiver. Tickets are not manual and are not affected. The check reads the balance inside the transaction (the Architect places it next to `negative_policy`).
- Each charge and waiver is audited (the waiver's reason in `personal_fields`) and undone only by reversing its transfer (a waiver's reversal by the owner only). A charge's receivable is never removed: its reversal marks it "Estornado" (settlements reversed first), so the charge ships after R2's reversal mechanism (#127 R4-Q1, 2026-12-15). A residue (quirera) debt's waiver takes the quantity from the company's own residue balance sem safra and is refused until residue is posted and counted (#127 R7-Q1 (a); Residue from cleaning in `docs/tickets-and-purchases.md`).
- **A purged partner's waivers** (#127 K-14, user 2026-12-15 night; spec AC-13a): when a partner is purged at the holder's request (LGPD), the reason of each of his grain or quirera waivers becomes "Removido a pedido do titular"; the quantity, date, who authorized it and the transfer stay.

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

How each line updates its balance, atomically, is in Concurrency in `docs/integration.md`.
