# Integration

What other modules see of `inventory`, and how balances are written safely when several requests and events run at once.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)`, `names(company_id, ids)` | `party::find_partners` |
| `MembershipDirectory` | `allows(company_id, user_id, permission)`: whether the user is the owner of that company, or a member with that permission | `party::find_membership` |
| `CompanyDirectory` | `documents(ids)`: the document of each company that exists and isn't removed | `party::find_companies` |
| `HarvestClosingDirectory` | `in_force(company_id, harvest_ids)`: the harvests among them with a closing in force (not reopened, partial included), for a manual reversal (ADR 0032 D3.4) | `finance::find_harvests_with_closing_in_force` |
| `ShareholderDirectory` | `shareholder_ids(company_id)`: the partners that are sócios of the company, for `owner_is_shareholder` and `actions.charge` on `GET /grain-debts` (ADR 0046 D3.10) | `finance::find_shareholder_ids` (ADR 0046 G3; not built yet) |
| `BoardPriceDirectory` | `in_effect(company_id, product_ids, at)`: per product, the lousa in effect at `at` (`board_price_id`, `price_per_sack`), for the reference price of a charge or a waiver (ADR 0046 D3.10, R2.1); defined in G1, used from G2 | `finance::find_board_prices_in_effect` (G3; not built yet) |
| `SaleDirectory` | `titles_by_movement(company_id, movement_ids)`: the title of the sale `finance` created from each charge's movement, for `title_id` on `GET /grain-debts/history` (ADR 0046 D3.9) | `finance::find_sale_titles_by_movement` (G3; not built yet) |
| `UserDirectory` | `names(company_id, user_ids)`: the names of the users who are members of that company, for `user_name` and `reversed.by_name` on `GET /grain-debts/history`; a user who is not (or no longer) a member has no name (`null`, "Usuário removido"); never an unscoped user lookup (ADR 0046 R14) | a company-scoped members query of `party` (e.g. `party::find_member_contacts(company_id, ids)`) (INT) |
| `CompanyLinkDirectory` | `links_of_farm(farm_company_id)`: the farm's links to cerealistas (`link_id`, `grain_merchant_company_id`, `grain_merchant_name`, `partner_id`, `partner_removed`), for the balance at a linked cerealista (`docs/stock-balances.md`; ADR 0002, not built) | `party::find_company_links_of_farm` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_products(company_id, ids)` | `Vec<ProductSummary>` (`id`, `name`, and `category`, `subcategory`, and `unit` as stored, e.g., `grain`, `corn`, `kilogram`) of the products that exist and are not removed | `weighing`, `finance`, `fiscal`, `procurement`, `farming`, and `drying`, through their `ProductCatalog` ports |
| `find_harvests(company_id, ids)` | `Vec<HarvestSummary>` (`id`, `name`, `crop` and `season` as stored, `starts_on`, `ends_on`) of the harvests that exist and are not removed | `weighing`, `finance`, and `farming`, through their `HarvestCatalog` ports |
| `find_entry_harvest_at(company_id, product_id, at)` | the harvest a ticket entry of the product at `at` lands on when it names none (the rule of Tickets in `docs/tickets-and-purchases.md`: `at`, or now if later, in Brasília time, inside the harvest of the product's crop, the latest start first): `Some(Some(id))`; `Some(None)` sem safra (no harvest holds the date, or the product is not `Grain`); `None` when the product does not exist or is removed. Read-only | `weighing`, through its `HarvestCatalog::harvest_at` (ADR 0008 §R2: a change of the weighing date) |
| `find_harvests_on(company_id, product_id, on)` | `Vec<HarvestSummary>` of the company's harvests, not removed, of the crop of the product (a `Grain` product; empty for any other category or an unknown product) whose period contains `on` (`starts_on <= on <= ends_on`), ordered by `starts_on DESC, id DESC` | `app`, for `weighing`'s `ClosedHarvests` port (manual ticket, ADR 0049 D8) |
| `search_product_ids(company_id, term, limit)` | `Vec<Uuid>` of the company's products whose `normalized_name` contains the term normalized with `normalize_for_search`; the name only; removed products included; `[]` without querying when the normalized term is empty; `%`, `_` and `\` escaped (`LIKE ... ESCAPE '\'`); `ORDER BY normalized_name, id LIMIT limit` | `weighing`, through its `ProductCatalog::search_ids` port (manual tickets' search by name, ADR 0049 D9) |
| `find_balances(company_id, keys)` | the `quantity` of each balance asked for, by `(product_id, owner_id, harvest_id)`; 0 when there is none | `finance` and `farming`, through their `StockDirectory` ports |
| `find_grain_balances(company_id, harvest_id)` | `Vec<GrainBalanceSummary>` (`product_id`, `owner_id`, `harvest_id`, `quantity`) of the balances other than 0 of the company's `Grain` products (a partner's or the company's own balance may be below zero, #145; `owner_id` null for the company): of that harvest when `harvest_id` is given, of every harvest and sem safra otherwise | `finance`, through its `StockDirectory` port (the harvest position and the receiving capacity) |
| `find_negative_partner_balances(company_id, owner_ids)` | `Vec<PartnerBalanceSummary>` (`product_id`, `category` as stored, `owner_id`, `harvest_id`, `quantity`) of the balances below 0 (`quantity < 0`) owned by a partner, of the company's products of any category (a grain's residue, such as quirera, included), of every harvest and sem safra, ordered by product, harvest (sem safra last) and owner; of every partner when `owner_ids` is `None`, of those partners otherwise, and empty when an empty list is asked. It reads the company prefix of `stock_balances_key`, with no index of its own (see Negative balances in `docs/stock-balances.md`) | not called yet; `finance`'s "Dívidas de grão" and the sócio's position switch to it through a `StockDirectory` method (ADR 0042 amendment #140, A5) |
| `find_negative_grain_balances(company_id, owner_ids)` | `Vec<GrainBalanceSummary>`: the rows of `find_negative_partner_balances` for those partners whose product is `Grain`, in the same order; empty when no owner is asked | `finance`, through its `StockDirectory` port (the sócio's position, ADR 0042 D8.6) |
| `export_company(company_id)` | the company's files for its data export, in `estoque/`: `produtos.csv`, `safras.csv` (with the type, empty when not said), `movimentos.csv` (a field application's origin as `field_application`, with the application's id), `linhas_dos_movimentos.csv` (with each line's cost), and `saldos.csv` (on the day of the export, with the value and the average cost), `acoes_dividas_de_grao.csv` (each grain-debt action: kind, partner, product, harvest and source harvest ids, the unit and quantity in the product's unit, price per sack, due date, board price, reason, who and when, its movement and its reversal), in the format of `crates/data_export/docs/contents-and-format.md`; it reads a removed company. It carries what the company sees on its own screens: the line of a transfer between companies that is in the other company keeps that company's id, its quantity, and its cost (the company's own line's, with the opposite sign), and leaves the other company's product, owner, and harvest ids empty | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `ProductPurged` | after product `purge` | `product_id`, `company_id` | `weighing` (unlinks product aliases) |
| `MovementRegistered` | every movement, in the same transaction: `register`, `post_ticket_stock`, `reverse_ticket_stock`, `reverse`, `register_input_purchase_entries`, `register_purchase_transfer`, `post_field_application_stock`, `reverse_field_application_stock`, and `register_harvest_surplus` | `movement_id`, `company_id`, `product_id` (the first line's), `category` (the product's, as stored, e.g., `grain`), `kind`, `transfer_purpose`, `counterparty_id`, `source_ticket_id`, `input_purchase_id`, `purchase_id`, `reverses_id`, `occurred_at`, and `changes`: its lines, with `company_id`, `product_id`, `owner_id`, `harvest_id`, and the signed `delta`. The ids come from `origin`; for a `Reversal`, `reverses_id` is its origin, and `source_ticket_id`, `input_purchase_id`, and `purchase_id` are those of the movement it reverses. A grain-debt charge also carries `grain_debt_action_id`, `origin: "grain_debt"`, `price_per_sack`, `due_on` (when given) and `actor_user_id` | `finance` (purchases, sales, and withdrawals) |
| `TicketStockPosted` | a ticket's movement exists (see Tickets in `docs/tickets-and-purchases.md`) | `ticket_id`, `company_id`, `movement_id`, `negative_balance`, `harvest_id` (the harvest the line landed on, `null` for sem safra; ADR 0008 §R2) | `weighing` (marks the ticket `Posted`) |
| `TicketStockRejected` | a ticket's movement was refused (see Tickets in `docs/tickets-and-purchases.md`) | `ticket_id`, `company_id`, `code` | `weighing` (marks the ticket `Rejected`) |
| `TicketStockReversed` | a ticket's movement was reversed (see Tickets in `docs/tickets-and-purchases.md`) | `ticket_id`, `company_id`, `movement_id` (the reversal) | `weighing` (marks the ticket `Reverted`) |
| `TicketStockReversalRejected` | a ticket's reversal was refused (see Tickets in `docs/tickets-and-purchases.md`) | `ticket_id`, `company_id`, `code` | `weighing` (puts the ticket back in `Posted`) |
| `PurchaseRejected` | a purchase's transfer was refused (see Purchases in `docs/tickets-and-purchases.md`) | `purchase_id`, `company_id`, `code` | `finance` (cancels the purchase) |
| `FieldApplicationStockPosted` | an application's exits exist (see Field applications in `docs/tickets-and-purchases.md`) | `application_id`, `company_id`, `items` (`product_id`, `movement_id`, `cost`) | `farming` (marks the application `Posted`, with each item's cost) |
| `FieldApplicationStockRejected` | an application's exits were refused | `application_id`, `company_id`, `code`, `product_id` (the item it is about, or `None`) | `farming` (marks it `Rejected`) |
| `FieldApplicationStockReversed` | an application's exits were reversed | `application_id`, `company_id` | `farming` (marks it `Canceled`) |
| `FieldApplicationReversalRejected` | an application's reversal was refused | `application_id`, `company_id`, `code` | `farming` (puts it back in `Posted`) |
| `HarvestSurplusRecorded` | a closing's sobra was recorded, or there was none to record (see A harvest's sobra técnica in `docs/tickets-and-purchases.md`) | `closing_id`, `company_id`, `harvest_id`, `movements` (`product_id`, `movement_id`), and `ticket_ids` (all the closing's tickets, as they came) | `finance` (marks the sobra `Recorded`), `weighing` (reposts the tickets in the harvest) |
| `HarvestSurplusRejected` | a closing's sobra was refused | `closing_id`, `company_id`, `code` | `finance` (marks the sobra `Rejected`) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `TicketStockRequested` | `weighing` | records the ticket's entry or exit (see Tickets in `docs/tickets-and-purchases.md`); payload: `ticket_id`, `company_id`, `kind` (`Entry` or `Exit`), `product_id`, `owner_id`, `counterparty_id`, `harvest_id` (the harvest a user chose for the ticket, if any), `quantity_grams`, `occurred_at` |
| `TicketStockReversalRequested` | `weighing` | reverses the ticket's movement (see Tickets in `docs/tickets-and-purchases.md`); payload: `ticket_id`, `company_id`, `movement_id` |
| `InputPurchaseRegistered` | `finance` | registers the purchase's entries (see Input purchases in `docs/tickets-and-purchases.md`); payload: `input_purchase_id`, `company_id`, `occurred_at`, and `items` (`product_id`, `quantity`, `cost`) |
| `PurchaseRegistered` | `finance` | moves the purchased grain (see Purchases in `docs/tickets-and-purchases.md`); payload: `purchase_id`, `company_id`, `producer_id`, `product_id`, `harvest_id`, `quantity`, `occurred_at` |
| `FieldApplicationStockRequested` | `farming` | registers the application's exits (see Field applications in `docs/tickets-and-purchases.md`); payload: `application_id`, `company_id`, `harvest_id`, `occurred_at`, and `items` (`product_id`, `quantity`) |
| `FieldApplicationReversalRequested` | `farming` | reverses the application's exits (see Field applications in `docs/tickets-and-purchases.md`); payload: `application_id`, `company_id` |
| `HarvestClosed` | `finance` | records the closing's sobra técnica (see A harvest's sobra técnica in `docs/tickets-and-purchases.md`); payload: `closing_id`, `company_id`, `harvest_id`, `occurred_at`, and `surplus` (`product_id`, `quantity`, `ticket_ids`) |
| `CompanyPurged` | `party` | purges the company's products, harvests, balances, and movements (already in its data export); a transfer to or from another company stays unchanged while that company exists, and is deleted with all its lines by the purge of the last of its companies (see Transfer between companies in `docs/transfers-and-reversals.md`) |

`PartnerPurged` is not consumed: movements and balances keep the partner id as history.

### Errors in the answers

The answers to `weighing`, `finance`, and `farming` (`TicketStockRejected`, `TicketStockReversalRejected`, `PurchaseRejected`, `FieldApplicationStockRejected`, `FieldApplicationReversalRejected`) carry the codes of Tickets, Purchases, and Field applications (in `docs/tickets-and-purchases.md`), plus `invalid` for an event whose quantity isn't positive or would take a balance past that limit. An input purchase that would take a balance past it fails with its fixed error (see Input purchases in `docs/tickets-and-purchases.md`). Two requests at the same time can still get the kernel's generic 409 `conflict` from a unique index, the harvests' exclusion constraint (also when writers of the same crop deadlock on it), a removal that finds the stock a movement just put in, or a purge that finds a movement that just used the product or harvest (instead of `product_in_use` or `harvest_in_use`, which the usecase answers before; see Concurrency).

For that limit, see Errors in `docs/movements.md`.

## Concurrency

Each line updates its balance with a single atomic SQL statement, never read and then written:

- Increase: `INSERT ... ON CONFLICT (company_id, product_id, owner_id, harvest_id) DO UPDATE SET quantity = stock_balances.quantity + EXCLUDED.quantity`, with a `WHERE` that writes only while the new quantity and value fit in a `BIGINT`. If no row is affected, roll back the whole movement and answer `invalid` (see Errors in `docs/movements.md`).
- Decrease: `UPDATE ... SET quantity = quantity - $q WHERE ... AND quantity >= $q`. If no row is affected, the stock is insufficient: return `DomainError::Rule` with code `insufficient_stock` and roll back the whole movement.
- Decrease of a line that may go negative (see Negative balances in `docs/stock-balances.md`): first `INSERT ... VALUES (..., 0, 0) ON CONFLICT DO NOTHING` (so a partner with no row at all can also go negative and the row can be locked), then one `UPDATE` that locks the row (`FOR UPDATE`) and sets `quantity = quantity - $q` and `value` to the remaining value minus `round(value × $q / quantity)` while the balance covers the exit, or to 0 when it does not (a negative row never carries value), `WHERE quantity::numeric - $q >= -9223372036854775808 RETURNING quantity, <value taken>`; no row affected is an overflow (`invalid`). The value taken is the line's cost. A returned quantity below zero is reported as a `NegativeBalance` of that movement. An increase into a negative balance (`increase`, and `add_value` for a destination line with `LineCost::FromOrigin`) keeps only the part of its cost that is above zero: `value` is 0 while the result is `<= 0`, and `round(cost × result / entry quantity)` when it crosses zero.
- To match the company's own stock (`owner_id` is `NULL`), compare with `owner_id IS NOT DISTINCT FROM $n`, never with `=`, which is never true for `NULL`. The same goes for `harvest_id`, which is `NULL` for grain without harvest and for every other product.
- A movement with two lines touches two balances. Update them in a consistent order, by `(company_id, product_id, owner_id, harvest_id)` with `None` first, so that two opposite transfers can't deadlock.
- For a product outside `Grain`, the same statements update `value`: an increase adds the cost; a decrease computes the cost from the row's `quantity` and `value` before the update, takes it out (setting `value` to 0 when the quantity reaches 0), and returns it.
- `stock_balances` also has `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` and `CHECK (value >= 0)` as a safety net.
- Removing a product or a harvest locks its row (`FOR UPDATE`) and checks its balances in the same transaction. Purging one locks its row the same way, then checks in a separate statement that no movement uses it, and only then deletes it. A movement locks the rows of its lines' products and harvests, and of its `used_in_harvest_id` (`FOR SHARE`, in id order), before touching the balances. A product is locked by the pair `(company_id, id)` of the line, and its category (whether the line may go negative) comes from that row, so a line never uses, or is classified by, another company's product; a pair that does not exist answers as a missing product. It writes nothing when one of them was purged meanwhile, or, unless it is an input purchase's entry or a reversal, removed: a request answers `not_found`; a ticket, a purchase, or a field application answers `product_not_found` or `harvest_not_found` (a ticket's reversal, `product_not_found`); an input purchase fails the event as for a product that doesn't exist. So a product or harvest with stock is never removed, one a movement uses is never purged by the product or harvest `purge`, and no movement points to a purged one, whatever runs at the same time. The company purge is the exception: a transfer between companies kept as the other company's history keeps its line in the purged company, pointing to that company's purged product and harvest (see Transfer between companies in `docs/transfers-and-reversals.md`). A removed product can still gain stock afterwards from an input purchase's entry or a reversal (see Input purchases in `docs/tickets-and-purchases.md`).
- Purging a company first locks its movements that have a line in another company (`FOR UPDATE`, in id order), then deletes, in a separate statement, the movements whose other companies were all purged, with the company's balances, harvests, and products, and counts what that statement deleted. So when the two ends of a transfer are purged at the same time, the second waits for the first and deletes the transfer, instead of both keeping it, and the counts in the purge's audit record are the rows actually deleted.

The advisory lock on harvests of the same crop is in Concurrency in `docs/products-and-harvests.md`.

## Tables

| Table | Description |
|---|---|
| `inventory.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
