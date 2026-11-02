# ADR 0011: Contracts totals and situation (one aggregate read in `finance`)

**Status:** proposed (Software Architect, 2026-11-02), not approved, not built · **Spec:** [contracts-totals](../product/features/contracts-totals.md) (#70, AC-1 to AC-16) · **User decisions:** [decisions](../delivery/decisions.md), 2026-11-02 (Q-1 to Q-7) · **Related:** [harvest-position](../product/features/harvest-position.md) (#21, AC-6), [finance harvest-position](../../backend/crates/finance/docs/harvest-position.md), [contracts](../../backend/crates/finance/docs/contracts.md), `receiving_capacity` (`contracts_to_deliver`)

## Context

The owner wants, over **all** contracts (not the page on screen), per safra and per product: sale and purchase totals, open and closed apart, and the situation (more sale or more purchase) on three bases: contracted, still to deliver/receive, and R$ (partial where a price is missing). The "to deliver / to receive" figures must equal AC-6 of the harvest position.

What exists today:
- `GET /contracts` is paged; each row's `delivered`/`fixed`/`effective_price` come from `ContractRepository::totals(ids)` (4 grouped queries over `purchases`, `sales`, `fixations`, `contract_links`).
- The harvest position computes `to_deliver`/`to_receive` in Rust: loads the harvest's open contracts, calls `totals(ids)`, sums `max(quantity − delivered, 0)` per kind (`harvest_position.rs`).
- `receiving_capacity::contracts_to_deliver` is a **third** loop over contracts (and values the unfixed/fixed part by `Σ max(fixation − used, 0) × price`).
- `ContractFilter` and the SQL macro `filter_contracts!()` are shared by every list.

A client-side sum of the list is impossible (pages); a new Rust loop would be a second (fourth) definition of "remainder", which the spec forbids ("one definition, not two").

## Decision

1. **Module and layer.** `finance` owns it. A new read-only usecase `ContractsTotalsUseCase` (application) over a new port method `ContractRepository::aggregate(company_id, &ContractFilter) -> Vec<ContractGroupTotals>` (infra: one SQL). No new crate, table, event, port, cache, or job. Nothing is stored; opening it writes nothing (AC-16).
2. **One SQL aggregate is the single definition of the remainder.** Per contract (a subquery), the same inputs `totals()` uses: `quantity`, `delivered` (items of purchases/sales not `canceled`, as `totals()` does today), `priced_quantity` and `priced_amount = Σ quantity × price` (items with a price), `fixed_quantity`/`fixed_amount = Σ` over `fixations`. Then `GROUP BY harvest_id, product_id, kind, is_open`. Contracts are pre-aggregated by `contract_id` in separate subqueries and joined 1:1, so no row multiplication. It reuses `filter_contracts!()` for the WHERE, so **the totals follow exactly the contracts the list filters** (AC-8); `deleted_at IS NULL` always (removed never count).
3. **The harvest position adopts it** (its `to_deliver`/`to_receive` loop is replaced by `aggregate` with `harvest_id` and `open = true`). Its existing tests (`harvest_position.rs`, e.g. `a_closed_or_removed_contract_adds_nothing…`) are the regression guard, plus one equivalence test (same fixtures through both). `receiving_capacity` is **not** touched here (it values by fixation, a different question); a note in its doc says it is a candidate for the same aggregate later.
4. **Endpoint.** `GET /finance/reports/contracts-totals` (siblings of `harvest-position` under reports), query: the list's filters (`harvest_id`, `product_id`, `partner_id`, `status`, `broker_id`, `number`, `signed`; no `page`). `kind` is not a parameter (both kinds are the point). The same endpoint feeds the list panel (slice 1) and the home card (slice 2, called with `status=open`): one shape, no second route.
5. **Permission.** Owner or `contract:read`, the same as `GET /contracts` and `GET /contracts?signed=false&per_page=1` (the home already reads the list under it). **Not** `finance_report:read`: the figures are the contracts' own and the page already shows them row by row, so a stricter key would let a member see the rows but not their sum. Company isolation by `company_id` in every query; a `harvest_id`/`product_id` of another company answers 404 (`HarvestCatalog`/`ProductCatalog`), as the list.
6. **Company kind.** The usecase reads the company's kind (same source the module's gating uses). `Farm`: forces `kind = Sale`, answers `purchase = null` and `situation = null` (AC-14); the R$ and "encerrados" of sale stay. `GrainMerchant`: everything. The backend, not the screen, withholds the purchase side.
7. **Response (versioned, additive).** `{ groups: [{ harvest_id, harvest_name, products: [{ product_id, product_name, open: { sale, purchase }, closed: { sale, purchase }, situation }] }] }`. Each side (`sale`, `purchase`) has, in grams and cents: `contracted`, `to_settle` (to deliver or to receive), and per basis `value` + `unpriced_quantity`:
   - `contracted: { quantity, value, unpriced_quantity }`
   - `remaining: { quantity, value, unpriced_quantity }`
   - `closed` blocks carry `contracted` only (spec Q-3: quantity and value, outside the situation).
   - `situation` (grain merchant only): per basis `{ direction: sale_over | purchase_over | balanced, difference }`, with `partial: bool` on the R$ basis. Direction and difference are **computed server-side** so the list and the home card cannot disagree. Groups ordered by harvest `starts_on DESC` then name; products by name. Empty filter → `groups: []`, never an error (AC-13).
8. **R$ rule: agree in principle, with three refinements** (below). Money is computed exact in `i128`/`numeric` and **rounded once, half up to the cent, per group/side/basis**, not per contract (as the position does); overflow gives `null` for that figure, as `margin_total`.

### The R$ rule: agreement and refinements

Agreed: value only where there is a price; the rest shown as "sc sem preço"; labeled partial; gross.

1. **Use the exact `Σ quantity × price`, not `quantity × effective_price`.** `effective_price` is the average rounded to the cent; times the quantity it can be off by cents per contract and would not sum to the real fixations/purchases. The aggregate uses `fixed_amount` and `priced_amount` directly; for a `Fixed` contract it is `quantity × price` (the contract's own price).
2. **"Priced" for a `ToBeFixed` purchase is the priced items, not all delivered.** A purchase can be `Pending` (item without price, awaiting the lousa); `delivered` counts it. Contracted-basis value = `priced_amount`, unpriced = `delivered − priced_quantity` plus the undelivered rest (PO's "nothing to receive is priced" stands). Contracted unpriced for a purchase contract = `quantity − priced_quantity`.
3. **Priced part of "still to deliver" for a `ToBeFixed` sale is `max(fixed − priced_quantity, 0)`, not `fixed − delivered`.** Delivered grain not yet priced (`unpriced_delivered`) is taken out of the *unfixed* part; `fixed − delivered` would shrink the fixed remainder wrongly (e.g. fixed 600, delivered 600 of which 100 not yet priced: 100 fixed sc are still to deliver, not 0). This equals `Σ max(fixation − used, 0)` that `receiving_capacity` already uses; a test must assert the equivalence. Its value is that remainder × the **fixations' average price** (`fixed_amount / fixed_quantity`), exact.

Also (AC-10): per contract `remaining = max(quantity − delivered, 0)`; an over-delivered contract never reduces another's, because the clamp is inside the per-contract subquery before grouping.

**Concern, not a blocker (for the PO/designer).** The R$ "difference" (AC-5: sale priced − purchase priced) subtracts values over **different priced quantities** (4.100 sc vs 1.500 sc in the example); the R$ 318.300,00 is mostly a quantity effect, and even marked partial it is easy to read as a margin. The API gives both sides' value and unpriced sacas plus the server-computed difference with `partial = true`; whether the screen shows the difference or only the two sides is the PO's/designer's call, and no backend change is needed either way.

## Options considered

| Option | Why not |
|---|---|
| Client sums the list's pages | wrong beyond one page (AC-8) |
| Rust loop over `contracts.list` + `totals(ids)` (like the position) | a second definition of the remainder; N pages × 4 queries over all safras and years |
| Extend `GET /contracts` meta with totals | couples a paged list to an unpaged aggregate; the home card would drag the list; different cache/limits |
| Materialized table or cache | no measured need; stale totals vs AC-9 ("recomputed from current data") |
| Aggregate in `app`/a new crate | `finance` owns contracts; DDD forbids the leak |
| Leave the position as is and only cross-check by test | keeps two definitions that can drift; the cross-check is kept anyway |

## Consequences

- **Performance.** One company-scoped read: `contracts` by `company_id` (`contracts_company_idx`), items by `contract_id` through `purchases_contract_idx`/`sales_contract_idx`/`fixations_contract_idx`. Cost grows with the contracts and their allocations of the company, not with pages. No scale is invented: expected tens of contracts per safra; if the home card is opened often and measured slow, restrict by `status=open` (already the card's call) before any cache. Re-measure with a realistic dataset before release (QA/SRE).
- **Position change.** The adoption touches a released feature; guarded by its tests, an equivalence test, and shipped in its own commit so it can be reverted alone. If the user prefers zero risk to #21, step 3 can be deferred and replaced by a parity test; the cost is the second definition.
- **Rounding.** A group's R$ may differ by cents from the sum of the rows' `effective_price × quantity`; documented as expected.
- **Coverage bar (#63).** Untouched; the aggregate never reads `contract_links` (AC-15).
- **Filters narrow everything, including "Encerrados"** (`status=open` hides them; `status=closed` empties the situation).
- **Reversibility.** Read-only, no migration, no data change; removable by deleting the route and restoring the position's loop.

## Adoption plan and sequencing

1. Docs (Tech Writer/PO): add the route and figures to `crates/finance/docs/contracts.md` (Routes) and a cross-reference in `harvest-position.md`.
2. Backend (one owner): `aggregate` + usecase + route + OpenAPI, then, in a **separate commit**, the position adopting it. Tests: the spec's example (partial R$ included), farm (no purchase/situation), `contract:read` 403, other company 404, empty filter, over-delivery, pending purchase, fixed-vs-priced equivalence with `receiving_capacity`, position parity, filter parity with the list's total.
3. Frontend (parallel after the response shape above is accepted): list panel (slice 1), home card (slice 2). They depend only on this contract; the designer's wording is independent.
4. QA: the example of the spec and the cross-check with the position; performance sanity.

## Decisions needed

- **PO/user:** keep the R$ difference line, or show only the two sides' R$ (concern above). Confirms AC-10 against `contracts.md` (code already clamps at 0: `harvest_position.rs`, `receiving_capacity.rs`).
- **User/Maestro:** approve adopting the aggregate in the harvest position (point 3) or defer it.
- **Assumption to verify at build:** the exact mechanism that already limits purchase contracts to grain merchants (point 6) is reused; not read in this pass.
