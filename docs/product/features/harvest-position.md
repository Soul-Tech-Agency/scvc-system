# Position per harvest

**Status:** ready · **Modules:** `finance` (purchases, sales, contracts, prices); reads `inventory` through `StockDirectory` (slice 1: the existing `quantity`; slice 2: the new `grain_balances`, shared with #31) · **Company kinds:** `Farm`, `GrainMerchant` (as `finance` and `inventory`) · **Backlog:** #21, the base of #32 ([harvest-close](harvest-close.md))

Rules: [finance, Harvest position and closing](../../../backend/crates/finance/docs/harvest-position.md) (The position, Usecases, Routes), [Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings) (the sócios), [finance Ports](../../../backend/crates/finance/docs/integration.md#ports) (`StockDirectory.grain_balances`), [Contract](../../../backend/crates/finance/docs/contracts.md#contract), [ContractLink](../../../backend/crates/finance/docs/contracts.md#contractlink); [inventory Public queries](../../../backend/crates/inventory/docs/integration.md#public-queries) (`find_grain_balances`).

## Problem

The owners follow each harvest in a spreadsheet: how much the company bought from producers and sold, at what average prices, the gain per saca, how much of what was sold is still uncovered, and whose grain is in the silo (Marco's, Carlito's, the company's, the third-party producers'). The system already has every piece (purchases, sales, contracts, fixations, and the stock per owner and harvest), but no screen puts them together, and the harvest's gain is still computed by hand.

Their closing sheet of Soja 2025/26: 6.016,61 sacas bought at an average of R$ 115,25, sold at an average of R$ 119,95, a difference of R$ 4,70 per saca, a gross result of R$ 28.278,07 (6.016,61 × 4,70), and in the silo Marco 20.210 sc, Carlito 15.351 sc, total 35.562 sc. The user wants these figures at any moment of the harvest; at its end, they make the closing (#32).

## Decisions

All by the user.

| Topic | Decision |
|---|---|
| What it is | the company's trading result of one harvest and the harvest's stock per owner, live (not as of a past date) |
| Base of the closing | #32 takes these figures at the harvest's end; two features |
| Per harvest and product | the figures per product of the harvest's crop, with the harvest's totals |
| Bought, sold | purchases and sales of the harvest not canceled or reverted, those without a price counted and shown apart; sales to producers (grain they buy to withdraw) are sales; a sócio's or producer's exit from his own balance is a withdrawal, never a sale |
| Average prices | only what was delivered and priced; gross (before the Funrural, without freight, drying, or commissions), as the contracts' margin |
| Gross result | the sacas both bought and sold (the smaller of the two priced quantities) × the gain per saca; at the end, when all that was bought was sold, it is the sheet's figure |
| Uncovered | the sale contracts still to deliver − (the company's own stock in the harvest + the purchase contracts still to receive): "Faltam X sc para cobrir as vendas" or "X sc sem destino" |
| Owners | each owner's balance, grouped as "da casa" (the company and the sócios of the finance settings, decided in #31) and "terceiros" |
| Rounding | averages shown rounded to the cent; the result computed from the exact values |
| Permission | `finance_report:read`; the list per owner only for members who also have `stock_balance:read` |

## Slices

| Slice | Delivers | Needs |
|---|---|---|
| 1 | bought, sold, the unpriced quantities, the average prices, the gain per saca, the gross result, the contracts still to deliver and to receive, the company's own stock in the harvest, and the uncovered | `finance` only |
| 2 | the balance of every owner in the harvest, "da casa" and "terceiros", and the total in the silo | `StockDirectory.grain_balances` (`inventory::find_grain_balances` and its adapter in `app`: one integration task, shared with #31) and the sócios of #31 |

## User stories

- As an owner, I want to see, for a harvest, how much we bought and sold and at what average prices, so that I know the gain per saca without my spreadsheet.
- As an owner, I want to see how much of what we sold isn't covered yet by grain we have or have contracted, so that I know how much I still must buy, or how much grain has no destination.
- As an owner, I want each owner's grain in the harvest (Marco's, Carlito's, the company's, and the third parties'), so that I know whose grain is in the silo (slice 2).
- As a grain trader, I want the purchases and sales still without a price shown apart, so that I know when the averages are partial.

## Acceptance criteria

Example used below: harvest Soja 2025/26, product Soja.
- Purchases: 1.000 sc at R$ 114,00 (fixations of João's purchase contract a fixar C1, of 1.500 sc, so 500 sc are still to fix) and 3.000 sc at R$ 116,00 from Pedro, at the lousa.
- Sales: 1.500 sc at R$ 119,00, a typed price; 1.500 sc under sale contract V1 (`Fixed`, 3.500 sc at R$ 121,00, so 2.000 sc are still to deliver).
- Balances of Soja 2025/26: the company 1.000 sc, Marco 20.210 sc, Carlito 15.351 sc, João 800 sc, Pedro 1.200 sc. Marco and Carlito are the company's sócios.

- **AC-1** Given the example, when the owner opens the position of Soja 2025/26, then it shows "Comprado: 4.000,00 sc", "Preço médio de compra: R$ 115,50", "Vendido: 3.000,00 sc", "Preço médio de venda: R$ 120,00", and "Ganho por saca: R$ 4,50" ([The position](../../../backend/crates/finance/docs/harvest-position.md#the-position)).
- **AC-2** Given the example, then "Resultado bruto: R$ 13.500,00" (the 3.000 sc both bought and sold × R$ 4,50).
- **AC-3** Given a purchase of 200 sc registered without a price, then "Comprado: 4.200,00 sc", with "200,00 sc sem preço", and the average purchase price stays R$ 115,50; given a sale of 300 sc under a contract a fixar with no fixation, then "Vendido: 3.300,00 sc", with "300,00 sc sem preço", and the average sale price stays R$ 120,00.
- **AC-4** Given a purchase `Canceled` (its transfer reversed or rejected) or `Reverted`, then it counts in no figure; the same for a sale.
- **AC-5** Given Pedro's purchase with the Funrural withheld, then it counts at R$ 116,00 per saca; commissions, freights, and drying fees change no figure.
- **AC-6** Given the example, then "A entregar em contratos de venda: 2.000,00 sc" (V1) and "A receber em contratos de compra: 500,00 sc" (C1); a contract closed or removed adds nothing to them ([Contract](../../../backend/crates/finance/docs/contracts.md#contract)).
- **AC-7** Given the example, then "Estoque da companhia na safra: 1.000,00 sc" and "Faltam 500,00 sc para cobrir as vendas" (2.000 − (1.000 + 500)); with 2.000 sc in the company's stock, "500,00 sc sem destino"; with exactly enough, "Coberto".
- **AC-8** Given a harvest with purchases and no priced sale, then the average sale price, the gain per saca, and the result show "sem vendas com preço"; given sales and no purchase (a farm selling its own grain), the average purchase price, the gain, and the result show "sem compras com preço", and the sold figures are shown.
- **AC-9** Given purchases and sales of Soja 2024/25 or sem safra, then they never enter the position of Soja 2025/26.
- **AC-10** Given Soja 2025/26 with two products, Soja convencional and Soja transgênica, then each has its own figures, and the harvest shows the total sacas bought and sold.
- **AC-11** Given a sale whose gain is negative (average sale R$ 110,00, purchase R$ 115,50), then "Ganho por saca: −R$ 5,50" and the result is a loss.
- **AC-12** (slice 2) Given the example, then the position lists "Da casa": the company 1.000,00 sc, Marco 20.210,00 sc, Carlito 15.351,00 sc (36.561,00 sc); "Terceiros": João 800,00 sc, Pedro 1.200,00 sc (2.000,00 sc); and "Total no silo: 38.561,00 sc" ([inventory Public queries](../../../backend/crates/inventory/docs/integration.md#public-queries)).
- **AC-13** (slice 2) Given a member with `finance_report:read` but without `stock_balance:read`, then the position comes without the list per owner and its totals.
- **AC-14** Given a member without `finance_report:read`, then 403; a harvest of another company, removed, or that doesn't exist answers 404 `not_found`; without `harvest_id`, the request is refused as `invalid`.
- **AC-15** Given the harvest closed (#32), then the position still shows the live figures, with "Safra fechada em {dd/mm/aaaa}" and the way to the closing.
- **AC-16** Opening the position writes nothing; the release adds no table and changes no record in production ([production data](../../../backend/docs/production-data.md)).

## Out of scope

- The position as of a past date; the closing (#32) keeps the end of the harvest.
- The averages and margin with the prices of contracts still to deliver.
- The result after commissions, freight, drying, taxes, or the cost of the terms.
- Grain sem safra.
- Exporting the position (CSV, PDF).

## Notes for the team

- Slice 1 reads only `finance`'s tables, plus the company's own stock per product and harvest through `StockDirectory.quantity(company_id, product_id, None, harvest_id)`.
- Slice 2 needs `StockDirectory.grain_balances`, `inventory::find_grain_balances`, and the adapter in `app` (one integration task, before slice 2 and #31), and the sócios of the finance settings (built with #31's slice 1, or with this slice if it comes first).
- A contract's `delivered` counts its `Reverted` deliveries, while "bought" and "sold" leave them out: the remainder is the contracts screen's, on purpose, so both screens agree.
