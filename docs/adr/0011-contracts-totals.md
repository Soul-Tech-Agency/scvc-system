# ADR 0011: Contracts totals and situation (one aggregate read in `finance`)

**Status:** accepted (2026-11-03, user: A, B, C below; technical parameters by the Software Architect), not built · **Spec:** [contracts-totals](../product/features/contracts-totals.md) (#70, AC-1 to AC-16) · **User decisions:** [decisions](../delivery/decisions.md), 2026-11-02 (Q-1 to Q-7) and 2026-11-03 (A, B, C) · **Design:** `frontend/docs/design/screens/finance/contracts-totals.md` (branch `build/contracts-totals-design`, premises P-1 to P-7 answered below) · **Related:** [harvest-position](../product/features/harvest-position.md) (#21, AC-6), [finance harvest-position](../../backend/crates/finance/docs/harvest-position.md), [contracts](../../backend/crates/finance/docs/contracts.md), `receiving_capacity` (`contracts_to_deliver`)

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
2. **One SQL aggregate is the single definition of the remainder.** Per contract (a subquery), the same inputs `totals()` uses: `quantity`, `delivered` (items of purchases/sales not `canceled`, as `totals()` does today), `priced_quantity` and `priced_amount = Σ quantity × price` (items with a price), `fixed_quantity`/`fixed_amount = Σ` over `fixations`. Then `GROUP BY harvest_id, product_id, kind, is_open`. Contracts are pre-aggregated by `contract_id` in separate subqueries and joined 1:1, so no row multiplication. It reuses the **whole** `filter_contracts!()` for the WHERE (decision C: safra, product, partner, status, broker, number, signed, **kind and payment modality** too), so **the totals follow exactly the contracts the list filters** (AC-8); `deleted_at IS NULL` always (removed never count).
3. **The harvest position adopts it (decision B, approved)** (its `to_deliver`/`to_receive` loop is replaced by `aggregate` with `harvest_id` and `open = true`). Its existing tests (`harvest_position.rs`, e.g. `a_closed_or_removed_contract_adds_nothing…`) are the regression guard, plus one equivalence test (same fixtures through both). `receiving_capacity` is **not** touched here (it values by fixation, a different question); a note in its doc says it is a candidate for the same aggregate later.
4. **Endpoint.** `GET /finance/reports/contracts-totals` (siblings of `harvest-position` under reports), query: **exactly the list's filters** (`kind`, `partner_id`, `product_id`, `harvest_id`, `payment_modality`, `status`, `number`, `broker_id`, `signed`), parsed by the same code as `GET /contracts` (one helper, so they cannot drift); no `page`/`per_page`. The same endpoint feeds the list panel (slice 1) and the home card (slice 2, called with `status=open`): one shape, no second route.
5. **Permission.** Owner or `contract:read`, the same as `GET /contracts` and `GET /contracts?signed=false&per_page=1` (the home already reads the list under it). **Not** `finance_report:read`: the figures are the contracts' own and the page already shows them row by row, so a stricter key would let a member see the rows but not their sum. Company isolation by `company_id` in every query; a `harvest_id`/`product_id` of another company answers 404 (`HarvestCatalog`/`ProductCatalog`), as the list.
6. **Company kind.** The usecase reads the company's kind (same source the module's gating uses). `Farm`: forces `kind = Sale`, answers `purchase = null` and `situation = null` (AC-14); the R$ and "encerrados" of sale stay. `GrainMerchant`: everything. The backend, not the screen, withholds the purchase side.
7. **Response** — exact shape in [The response](#the-response) below (decision A: no R$ difference anywhere).
8. **R$ rule: agree in principle, with three refinements** (below). Money is computed exact in `i128`/`numeric` and **rounded once, half up to the cent, per group/side/basis**, not per contract (as the position does); overflow gives `null` for that figure, as `margin_total`.

### The R$ rule: agreement and refinements

Agreed: value only where there is a price; the rest shown as "sc sem preço"; labeled partial; gross.

1. **Use the exact `Σ quantity × price`, not `quantity × effective_price`.** `effective_price` is the average rounded to the cent; times the quantity it can be off by cents per contract and would not sum to the real fixations/purchases. The aggregate uses `fixed_amount` and `priced_amount` directly; for a `Fixed` contract it is `quantity × price` (the contract's own price).
2. **"Priced" for a `ToBeFixed` purchase is the priced items, not all delivered.** A purchase can be `Pending` (item without price, awaiting the lousa); `delivered` counts it. Contracted-basis value = `priced_amount`, unpriced = `delivered − priced_quantity` plus the undelivered rest (PO's "nothing to receive is priced" stands). Contracted unpriced for a purchase contract = `quantity − priced_quantity`.
3. **Priced part of "still to deliver" for a `ToBeFixed` sale is `max(fixed − priced_quantity, 0)`, not `fixed − delivered`.** Delivered grain not yet priced (`unpriced_delivered`) is taken out of the *unfixed* part; `fixed − delivered` would shrink the fixed remainder wrongly (e.g. fixed 600, delivered 600 of which 100 not yet priced: 100 fixed sc are still to deliver, not 0). This equals `Σ max(fixation − used, 0)` that `receiving_capacity` already uses; a test must assert the equivalence. Its value is that remainder × the **fixations' average price** (`fixed_amount / fixed_quantity`), exact.

Also (AC-10): per contract `remaining = max(quantity − delivered, 0)`; an over-delivered contract never reduces another's, because the clamp is inside the per-contract subquery before grouping.

**Decision A (user, 2026-11-03):** in R$ the sale value and the purchase value are shown side by side, **with no difference**: the two sides cover different priced quantities. The response therefore carries no R$ difference field; the situation is computed in sacas only (contracted, to move). The screen shows no "Mais venda/Mais compra em R$" line.

## The response

`GET /finance/reports/contracts-totals` answers 200 `{ groups, applied }`. Plain JSON numbers like the rest of the module (quantities in grams, money in cents, `i64`); `null` where a figure does not fit `i64` (screen: "Valor muito grande").

```
{
  "company_kind": "grain_merchant" | "farm",
  "groups": [                                  // harvest.starts_on DESC, then harvest name, id
    {
      "harvest_id": uuid, "harvest_name": string,
      "products": [                            // product_name ASC, id
        {
          "product_id": uuid, "product_name": string,
          "open":   { "sale": Side | null, "purchase": Side | null },
          "closed": { "sale": ClosedSide | null, "purchase": ClosedSide | null },
          "situation": Situation | null,
          "has_closed": bool,                  // amendment 1 (P-8)
          "situation_unavailable": null | "farm" | "kind_filter" | "closed_only"
        }
      ]
    }
  ]
}
Side        = { "contracted": Figure, "to_move": Figure }   // to_move = to deliver (sale) / to receive (purchase)
ClosedSide  = Figure                                         // contracted only (Q-3)
Figure      = { "quantity": i64, "value": i64 | null, "unpriced_quantity": i64 }
              // value = R$ of the priced part only; unpriced_quantity = grams without price;
              // partial <=> unpriced_quantity > 0 (the screen derives it; value null = too large)
Situation   = { "contracted": Basis, "to_move": Basis }
Basis       = { "direction": "sale_over" | "purchase_over" | "balanced", "difference": i64 }
              // grams, >= 0, |sale − purchase|; the screen only chooses words
```

Rules:
- A **group exists** for each (safra, product) with at least one contract that survives the filters, open or closed (so a closed-only product still shows "Encerrados"). No contract: `groups: []` (AC-13), never an error.
- `open.sale` / `open.purchase` / `closed.*` are **`null` only when the side cannot exist for this answer**: farm (purchase), or `kind` filter on the other kind. Otherwise they are present, zeros when the product has no contract of that kind.
- `situation` is computed from the **open** contracts' `contracted` and `to_move` quantities of the two sides (never closed ones). It is `null`, with `situation_unavailable`, when it would be meaningless: `farm` (AC-14), `kind_filter` (one kind filtered out; the screen should say it, replacing the design's D-1 alert), or `closed_only` (`status=closed`).
- `applied` is not part of the shape (no echo of the filters); the screen already knows them.
- Over-delivered contracts count 0 in `to_move` (AC-10). `to_move` of a purchase `ToBeFixed` contract is all unpriced (see R$ rule). Field names are stable; additions are non-breaking, removals need a versioned delta through the Maestro.
- Errors: 403 without `contract:read` (not owner); 404 `harvest_id`/`product_id`/`partner_id`/`broker_id` of another company; 422 `invalid` on a malformed filter, with the list's messages.

Check against the spec's example (Soja 2025/26): `open.sale.contracted = {4.500 sc, R$ 490.800,00, unpriced 400 sc}`, `to_move = {3.000 sc, R$ 310.800,00, 400 sc}`; `open.purchase.contracted = {3.500 sc, R$ 172.500,00, 2.000 sc}`, `to_move = {2.500 sc, R$ 57.500,00, 2.000 sc}`; `closed.purchase = {800 sc, R$ 91.200,00, 0}`, `closed.sale = {0, 0, 0}`; `situation.contracted = sale_over 1.000 sc`, `situation.to_move = sale_over 500 sc`. (The R$ values for to-move follow refinement 3: V1 2.000 × 120 + V2's 600 fixed × 118 = 310.800; C1 500 × 115 = 57.500.)

## Answers to the design's premises (P-1 to P-7)

| # | Answer |
|---|---|
| P-1 | Agreed, its own route (above). **Divergence:** it takes **all** the list's filters, `kind` and `payment_modality` included (user decision C), so the design's D-1 ("Tipo and Pagamento do not narrow", with the info `Alert`) is **overruled**: they narrow, and with `kind` set the answer has no situation (`situation_unavailable = kind_filter`); the screen shows the one side and says why. |
| P-2 | Agreed with renamed/regrouped fields: per kind, `contracted` and `to_move` carry `quantity`, `value`, `unpriced_quantity` (design: `contracted_value`, `to_move_value`, `*_unpriced`); closed carries one Figure. Grams and cents, as JSON **numbers** (the module does not use strings; design said "strings"). `null` value when too large. |
| P-3 | Agreed in sacas, with a **divergence**: `direction` + non-negative `difference` instead of a signed number (same information, no sign convention to mis-read), and **no R$ situation** (decision A). Design lines "Situação" in the R$ column (R$ 318.300,00 / R$ 253.300,00) and the "Mais venda do que compra" badge in R$ **are removed**; the R$ column shows only the two sides' values. "Parcial" = `unpriced_quantity > 0` of that figure, as the design says. |
| P-4 | Agreed: safras `starts_on DESC` then name, id; products by name, id. |
| P-5 | Agreed: closed contracts follow the same R$ rule, so "Encerrados" may be partial (`unpriced_quantity`). For a closed contract not fully delivered, the quantity is its contracted `quantity` and the unpriced part is what has no price (e.g. a `ToBeFixed` purchase: `quantity − priced_quantity`). |
| P-6 | Not built: no contract counts in slice 1. A later `count` per side is additive (non-breaking). |
| P-7 | Agreed (reads on load, filter change and focus; no polling): a plain read, no cache headers beyond `Cache-Control: no-store`. |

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
- **Position change (decision B).** The adoption touches a released feature; guarded by its tests and an equivalence test (same fixtures, old loop's result vs the aggregate's `to_move`), shipped in its own commit so it can be reverted alone.
- **Rounding.** A group's R$ may differ by cents from the sum of the rows' `effective_price × quantity`; documented as expected.
- **Coverage bar (#63).** Untouched; the aggregate never reads `contract_links` (AC-15).
- **Filters narrow everything, including "Encerrados"** (`status=open` hides them; `status=closed` has no situation). With a `kind` filter the situation is unavailable by design.
- **Reversibility.** Read-only, no migration, no data change; removable by deleting the route and restoring the position's loop.

## Adoption plan and sequencing

1. Docs (Tech Writer/PO): add the route and figures to `crates/finance/docs/contracts.md` (Routes) and a cross-reference in `harvest-position.md`.
2. Backend (one owner): `aggregate` + usecase + route + OpenAPI, then, in a **separate commit**, the position adopting it. Tests: the spec's example (partial R$ included), farm (no purchase/situation), `contract:read` 403, other company 404, empty filter, over-delivery, pending purchase, fixed-vs-priced equivalence with `receiving_capacity`, position parity, filter parity with the list's total.
3. Frontend (parallel; the response shape above is the contract): list panel (slice 1), home card (slice 2). They depend only on this contract; the designer's wording is independent.
4. QA: the example of the spec and the cross-check with the position; performance sanity.

## Decisions needed

- **Closed by the user (2026-11-03):** A (no R$ difference), B (position adopts the aggregate), C (all filters narrow). Still for the PO: update the spec's AC-5 (remove the R$ difference line) and AC-8 (kind and payment modality narrow); Designer: update D-1, the Situação row, and the `Alert`. AC-10 confirmed against `contracts.md` (code already clamps at 0: `harvest_position.rs`, `receiving_capacity.rs`).
- **Assumption to verify at build:** the exact mechanism that already limits purchase contracts to grain merchants (point 6) is reused; not read in this pass.

## Amendment 1 (2026-11-03): the Situação filter sections (AC-17) and `has_closed` (P-8)

Spec AC-17: the **Situação** filter (`status`) decides the sections: `open` shows the open figures and the situation only; `closed` only the closed figures, no situation; no filter ("Todos") both. AC-5 (two R$ values per side, contracted and to move, no difference) is already the `Figure` pairs above; nothing changes for it. For AC-17 the shape needed two precisions, no new endpoint:

1. **Sections the filter excludes are `null`, not zeros.** `status=open`: every `closed.*` is `null`. `status=closed`: every `open.*` is `null` and `situation` is `null` with `situation_unavailable = "closed_only"`. No `status`: both present. (Supersedes "`null` only when the side cannot exist": a side is also `null` when its section is filtered out.)
2. **Groups ignore `status`.** A (safra, product) appears when any contract of it survives the *other* filters, open or closed, so `status=open` over a product with only closed contracts still answers the group with open figures at zero ("Nenhum contrato aberto", AC-17) and `has_closed = true`. The figures themselves do respect `status`.
3. **`has_closed: bool` per product (P-8, agreed).** True when at least one closed (not removed) contract of that safra and product survives every filter **except `status`** (so `kind`, `payment_modality`, partner, broker, number and `signed` still narrow it). It is also true when `status=closed` or none (closed figures then show anyway); the screen uses it only with `status=open` for the line "Os contratos encerrados aparecem em «Situação: Todos» ou «Situação: Encerrados»." No `has_open` is added (not asked).

Cost: none beyond the query already grouping by open/closed: the WHERE drops `status`, the grouped rows are masked in the usecase, and `has_closed` is `count(closed) > 0` of the same groups. The aggregate and the list still share one filter parser; `status` is the only parameter the aggregate reads differently (it masks instead of filtering).

## Note 2 (2026-11-03): where decision 6 reads the company kind

Implementation of decision 6 (set by the Maestro): the `app` middleware, which already inserts `ActiveCompanyKind`, also inserts `shared_kernel`'s `CompanyKind` into the request extensions; `finance`'s handler reads `Extension<CompanyKind>` and passes it to the usecase. No new port and no extra query. This resolves the "assumption to verify at build" in Decisions needed. Dependency direction holds: `finance` depends on `shared_kernel`, and the wiring stays in `app`. Note for the build: the usecase must receive the kind as an argument (not read extensions itself), so it stays testable without HTTP.

## Erratum 3 (2026-11-03): foreign filter ids and the response envelope

Source: Code Reviewer report `inbox/reports/cr-contracts-totals-api.md`; both points decided by the Maestro.

1. **Foreign filter ids: 404 here, empty page on the list.** Decision 5 says a `harvest_id`/`product_id` of another company answers 404 "as the list". That is wrong: `GET /contracts` answers an **empty page** (200) for a foreign `harvest_id`, `product_id`, `partner_id` or `broker_id`. The totals route answers **404** (AC-12) and keeps it, so a mistyped or foreign id is not silently shown as "no contracts". Read "as the list" in decision 5 as "unlike the list". `broker_id` is validated through `partners.exists`, as the list's partner semantics.
2. **No `{data}` wrapper.** The response stays top-level `{ company_kind, groups }` (see "The response"), not `{ "data": { ... } }`. Decided by the Maestro, 2026-11-03.
