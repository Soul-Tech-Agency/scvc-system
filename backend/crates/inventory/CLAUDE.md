# Module: inventory

Products, harvests, and the stock of each product per owner (and, for grain, per harvest), kept as a ledger of movements: entries, exits, transfers (also between companies), adjustments, and losses. It also records the entry or exit of every scale ticket, reverses it when the ticket is reverted, registers the entries of `finance`'s input purchases and the transfers of its grain purchases, keeps the average cost of every product outside grain, and tells `finance` about every movement.

**Not this module's responsibility:**
- Registering partners (the owners of the stock): `party` module
- Weighing trucks and deciding what a ticket moves: `weighing` module
- Prices, purchases, sales, and money: `finance` module, which follows the movements

## Topics

This file holds the rules every task here needs. The detailed rules are in `docs/`, one subject each: read only the ones the task touches.

| File | What it covers | Read it when |
|---|---|---|
| `docs/products-and-harvests.md` | `Product`, `Harvest`, `ProductCategory`, `MeasurementUnit`, how grain is kept per harvest, and their usecases, routes, errors, and tables | working on products or harvests, or on which harvest a movement or a ticket goes to |
| `docs/product-categories.md` | the sub-item lists of each category, `Crop` included | working on `ProductCategory` or its sub-items |
| `docs/movements.md` | `Movement`, `MovementLine`, `MovementKind`, `MovementOrigin`, `TransferPurpose`, and the movement usecases, routes, errors, audit, and tables | registering, listing, or showing movements |
| `docs/stock-balances.md` | `StockBalance`, the average cost, the balance list, and the names the stock responses embed | working on balances, on costs, or on what the stock responses carry |
| `docs/transfers-and-reversals.md` | transfer purposes, reversing a movement (estorno), and transfers between companies | working on transfers, estornos, or stock moved to another company |
| `docs/tickets-and-purchases.md` | the movements other modules ask for: tickets, grain purchases, input purchases, and field applications | working on what `weighing`, `finance`, or `farming` asks of the stock |
| `docs/integration.md` | ports, public queries, events published and consumed, concurrency, the errors of the answers to events, and the inbox | changing an event, a port, a public query, or how balances are written |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Produto | `Product` |
| Categoria | `ProductCategory` |
| Sub-item da categoria (ex.: milho, ureia, diesel S10) | `subcategory` |
| Cultura (milho, soja...) em grãos e sementes | `Crop` |
| Safra | `Harvest` |
| Tipo de safra (1ª safra ou verão, 2ª safra ou safrinha, 3ª safra) | `HarvestSeason` |
| Sem safra | `harvest_id` is `None` |
| Custo médio | a `StockBalance`'s `value` divided by its `quantity` |
| Modo de armazenagem (kg, L, unidade, unidade que aceita decimais) | `MeasurementUnit` |
| Movimento | `Movement` |
| Linha do movimento (cada saldo que ele muda) | `MovementLine` |
| Origem do movimento (manual, ticket, compra, compra de insumo, aplicação no talhão, estorno) | `MovementOrigin` |
| Entrada | `MovementKind::Entry` |
| Saída | `MovementKind::Exit` |
| Transferência | `MovementKind::Transfer` |
| Transferência entre companhias | a `Transfer` whose destination line is in another company |
| Objetivo da transferência (compra, venda, correção) | `TransferPurpose` |
| Ajuste | `MovementKind::Adjustment` |
| Sobra técnica (do fechamento da safra) | an `Adjustment` with origin `HarvestClosing` (see `docs/tickets-and-purchases.md`) |
| Perda | `MovementKind::Loss` |
| Estorno | `MovementKind::Reversal` |
| Local | the company (`company_id`) |
| Dono | `owner_id` (a `party` partner) |
| Saldo | `StockBalance` |
| Comprador (na saída de venda) | `counterparty_id` |

## Quantities

- Every quantity is an integer (`i64`, `BIGINT` in the database) in the smallest unit of the product's `MeasurementUnit`: grams for `Kilogram`, milliliters for `Liter`, units for `Unit`, thousandths of a unit for `FractionalUnit` (4,57 sacos = `4570`; user, 2026-12-17, #144). Nothing stored for a `Unit` product is ever rescaled.
- The API receives and returns quantities in that smallest unit (for `FractionalUnit`, see Pending 2). Converting to kg or L for display is the frontend's job.

## Stock and owners

- Stock is kept per company (the location), product, and owner, and grain also per harvest (see `docs/products-and-harvests.md`). A movement happens in the active company; only a transfer between companies also reaches another one (see `docs/transfers-and-reversals.md`).
- The owner is a `party` partner (`owner_id`). `None` means the company's own stock.
- `inventory` stores only partner ids and never reads `party`'s tables. A movement checks its owners through the `PartnerDirectory` port (see `docs/integration.md`), and the stock responses embed the partners' names through the same port (see Routes in `docs/stock-balances.md`).
- A balance is never negative, except a partner's balance of any product (ADR 0013 and ADR 0031, at the repository root): a ticket `Exit` and a `Purchase` transfer's origin line always may; a manual `Exit`, a manual `Correction` origin, and a manual decrease `Adjustment` only with `confirm_negative_balance` (otherwise `negative_balance_unconfirmed`). `enterprise::stock_policy::negative_policy` is the only place this is decided; the repository calls it for every line. Any other movement that would make a balance negative (the company's own stock, a loss, a `Sale` origin, any reversal) is rejected with `insufficient_stock`, and nothing is written. See `docs/stock-balances.md`.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
product:create  product:read  product:update  product:delete
harvest:create  harvest:read  harvest:update  harvest:delete
movement:create  movement:read
stock_balance:read
```

## Tables

All tables live in the `inventory` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

Each topic file lists the tables of its subject.

## Pending (do not implement until defined)

1. **Storage fee (taxa de armazenagem), a planned feature:** decided: not charged for now, but it will be, so nothing built now may block it. Implement nothing about it; for now, a producer pays only the drying and cleaning fee when he takes his grain out, in `finance`. Where it will plug in:
   - A fee taken in grain will be a `Transfer` with a purpose of its own (a new `TransferPurpose`, e.g. `StorageFee`: from the producer to the company's own stock, in the same harvest), so `finance` never reads it as a `Purchase`, whose lines look the same. A fee charged in money will be a receivable in `finance`, like the drying and cleaning fee.
   - Its base (how much grain each producer kept, and for how long) comes from the movements' lines and `occurred_at`, which never change.
   - What keeps the way open: movements stay immutable, with their real dates; `TransferPurpose` values are only ever added; and `finance` changes nothing for a transfer purpose it doesn't handle (step 6 of Applying a movement in `crates/finance/docs/stock-and-pricing.md`).
   - In the backlog: `docs/product/backlog.md` (at the repository root).
   - The technical loss (quebra técnica) on third parties' grain is deferred and will be decided with the storage fee (user, 2026-11-27).
2. **Fractional unit (#144), what is not decided yet** (spec `docs/product/features/fractional-unit-quantities.md`, at the repository root):
   - How the API receives and returns a `FractionalUnit` quantity: the user's request was cut off there (Q-0 (frac)).
   - The migration of an old `Unit` balance (see Changing whole to fractional in `docs/products-and-harvests.md`) waits for a read-only count in production of `Unit` products with movements and balances (SQL by the Architect, run by the user; Q-2 (frac)); with many products, a dedicated action may replace the manual pair (Q-6 (frac)). Also open: what "deactivated for new entries" refuses and who triggers it (Q-12), a pending application or a negative partner balance of the old product (Q-13), and how a migration adjustment is told apart to require the owner (Q-14).
