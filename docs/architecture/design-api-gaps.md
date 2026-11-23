# Design API gaps against main

Answers to the API questions of `frontend/docs/design/design-system.md` section 12 (Q19, Q23 to Q28, Q40 to Q51), checked against main `12f49275` (`backend/openapi.json`, the code, and the module docs). Most were settled by [frontend-api-gaps.md](frontend-api-gaps.md) (merged 2026-11-22, built in wave 3) and the user's answers U1 to U4 (`docs/delivery/decisions.md`, 2026-11-22); this file says what is on main now, and what is still missing.

Classes: **covered** (a route on main serves it; the designer updates the spec and removes the workaround), **delta** (a contract change, additive, ready for `backend-dev`), **user** (a business or screen decision; options and a recommendation in section 3).

Every delta is additive: a new optional parameter or a new read route. Nothing that exists changes shape, so none needs the user's approval under "Changing what is already in production" (`backend/CLAUDE.md`).

## 1. Summary

| Q | Gap | Class | What serves it |
|---|---|---|---|
| Q19 | names by ids | covered | `GET /partners?ids=`, `GET /products?ids=`, `GET /harvests?ids=` (comma-separated, at most 100), removed records included with `deleted_at` (U1). `useEntityNames` switches from per-id calls to one call per resource and page |
| Q23 | "Estoque próprio" filter | covered | `own_stock=true` on `GET /movements` and `GET /stock-balances` (with `owner_id` it is 422) |
| Q24 | reversed state per movement | covered | `MovementData.reversed_by` (id of the reversal, or `null`) |
| Q25 | cost on a manual non-grain entry | covered | decided by the user (2026-11-22): required, 0 allowed; built in wave 3 |
| Q26 | "Total do filtro" on balances | delta (2.1) | new `GET /stock-balances/totals` with the list's filters and a required `product_id` |
| Q27 | actor names in the audit | covered | `actor_name` in `ChangeRecordData` and `RequestRecordData`, resolved when read (U2); `null` for a purged user or `System` |
| Q28 | request record by `request_id` | covered | `request_id` filter on `GET /request-records` (and on `GET /change-records`) |
| Q40 | enums typed as free text | covered | every closed set is a `ToSchema` enum on main; `subcategory`, `RequestRecordData.method`, `ChangeRecordData.action`/`entity` stay `string` on purpose (open sets) |
| Q41 | `status=open` and installment status | covered | `TitleStatusFilter`: `open` includes partial and overdue titles; `InstallmentStatus` `open` / `partial` / `settled` plus the `overdue` boolean (wave-2-contract section 6) |
| Q42 | title data in settlements and transactions | covered in part; delta (2.2) | `SettlementData.direction` is on main. **`GET /titles?ids=` is not**: the delta of frontend-api-gaps 2.5 was never built |
| Q43 | category of a baixa's transaction | covered | `TransactionData.category_id` resolves the title's category for `origin = settlement`; the `category_id` filter matches them |
| Q44 | an operation's title | covered | `GET /titles?origin=&origin_id=` |
| Q45 | running balance per transaction | none now | a backlog feature (with reconciliation), not a gap |
| Q46 | a sale's `source` | covered | `SaleData.source` (`exit` / `transfer`) and `occurred_at` |
| Q47 | why a purchase was canceled | covered | `PurchaseData.rejection_code`; texts approved (U4, "any other": "A compra foi cancelada por uma regra do estoque. Confira o saldo do produtor."). Still out of `compras.csv` until the user lifts it (decisions 2026-11-22) |
| Q48 | default account in "Dar baixa" | decided (U-A (b), 2026-11-23) | browser-only "last used" account; nothing on the API |
| Q49 | purge of titles and accounts | covered (API); decided (U-B (b), 2026-11-23): accounts only on the screen | `POST /accounts/{id}/purge` (owner, account without transactions), `POST /titles/{id}/purge` (owner, manual title without settlements) |
| Q50 | freight period column | covered | `GET /freights?from&to` filters `created_at` (U3: no trip date for now) |
| Q51 | finance settings | covered | `GET /finance/settings` (any member), `PATCH /finance/settings` (owner). The owner flag for the menu: `role` in `GET /me/membership` (new, [dashboard-contract.md](dashboard-contract.md) section 3) or `owner` in `GET /companies` (exists) |

Related, outside the list: **Q1/Q10** (the member's own permissions) is answered by `GET /me/membership` in [dashboard-contract.md](dashboard-contract.md) section 3: the frontend filters menus and buttons by its effective `permissions` and never by company kind. The permission **catalog** endpoint of Q10 (`GET /permissions`) is not part of this task.

## 2. Deltas

### 2.1 Q26: `GET /stock-balances/totals` (inventory)

A balance list mixes units across products (grams, litres, units), so a total only makes sense for one product. Instead of a sum in `meta` (which would change the shared `PageMeta`), a separate read:

```
GET /stock-balances/totals?product_id=…&owner_id=…&harvest_id=…&own_stock=…&negative=…&include_hidden=…
```

```json
{ "data": { "product_id": "0193…", "quantity": 147000000, "value": 0, "count": 212 } }
```

- `TotalStockBalancesUseCase` (`usecases/stock_balance/totals.rs`), owner or `stock_balance:read`. `product_id` is **required** (absent: 422 `invalid`, field `product_id`); the other filters are exactly the list's (`stock_balance_filter!`), with the same meanings, defaults (zero balances and removed products and harvests hidden unless `include_hidden`), and errors (`own_stock` with `owner_id` is 422). `category` and `subcategory` are not accepted (one product already fixes them).
- `quantity` and `value` are the sums over the rows the list would return (`::BIGINT`), in the product's smallest unit and in cents; `count` is the list's `meta.total`. A negative grain balance lowers `quantity` (#32).
- One aggregate query on `stock_balances_key (company_id, product_id, …)`; no new index. Changes nothing, no `ActionPerformed`.
- The balances screen calls it only when the product filter is set, and shows "Total do filtro"; without a product it keeps "Total da página" hidden as today.
- Finance lists ("Total do filtro" for titles): not asked yet; when the designer needs it, the same pattern (`GET /titles/totals` with the list's filters, one currency so no required filter).

Owner: slice A1 of [dashboard-contract.md](dashboard-contract.md) section 9 (inventory).

### 2.2 Q42: `GET /titles?ids=` (finance)

As frontend-api-gaps 2.1 and 2.5 specified and was not built: `ids`, a comma-separated list of at most 100 UUIDs, parsed by the kernel's shared helper (more, or a value that isn't a UUID, is 422 `invalid`, field `ids`, "Requisição inválida."), combined with the other filters by AND, in the list's order, still paginated. It returns only titles **not removed**: a title with settlements can't be removed (`title_has_settlements`), so a settlement's or a baixa transaction's title is always found; U1's "removed records too" was decided for partners, products, and harvests only and isn't extended here. Permission unchanged (`title:read` or owner), so a member without it doesn't read titles through settlements. Finance doc: add `ids` to the Title `list` filters.

Owner: slice A2 of [dashboard-contract.md](dashboard-contract.md) section 9 (finance).

### 2.3 Ticket list filter by several statuses (from #27)

`GET /tickets?stock_status=awaiting_links,rejected`: [dashboard-contract.md](dashboard-contract.md) section 4.5. Also useful for the tickets screen's "Precisam de atenção" quick filter.

## 3. Questions for the user

**U-A (Q48). Default account when giving a baixa ("Dar baixa").**
- (a) No default: the clerk picks the account every time.
- (b) The browser remembers the last account used on that computer (no API change; lost when the browser data is cleared).
- (c) A per-user default account kept by the API (a new preference to store, per user and company).

Recommendation: **(b)**. It saves the clicks that (c) would, without a new stored preference or route; (a) if the user prefers the clerk to choose deliberately each time.

**Decided (b), 2026-11-23** ([decisions.md](../delivery/decisions.md), "Design U-A (Q48) and U-B (Q49)"): no API change; specified in `frontend/docs/design/screens/finance/settlements.md`.

**U-B (Q49). Offer "Apagar definitivamente" for accounts and titles on the screens?** The API already allows both, owner only: an account without transactions (the only way to get rid of one with a non-zero opening balance and no movement, since `remove` needs a zero balance), and a manual title without settlements.
- (a) Both, owner only, typed confirmation.
- (b) Accounts only; titles keep only "Excluir" (remove).
- (c) Neither.

Recommendation: **(b)**, the designer's: an account created by mistake with an opening balance has no other way out, while a manual title's removal already hides it and holds partner data that the partner's purge covers.

**Decided (b), 2026-11-23** ([decisions.md](../delivery/decisions.md), "Design U-A (Q48) and U-B (Q49)"): accounts only, owner only, typed confirmation; titles keep "Excluir". Specified in `frontend/docs/design/screens/finance/accounts.md`.

## 4. Who does what

| Delta | Module | Slice ([dashboard-contract.md](dashboard-contract.md) section 9) |
|---|---|---|
| 2.1 `GET /stock-balances/totals` | inventory | A1 |
| 2.2 `GET /titles?ids=` | finance | A2 |
| 2.3 `stock_status` list | weighing | A1 |
| `openapi.json` regeneration | app | A2, last |

The designer updates the specs named in each Q (remove the per-id workaround of Q19, show "Estornado" from `reversed_by`, "Total do filtro" with 2.1, and so on) and closes the covered items in section 12.
