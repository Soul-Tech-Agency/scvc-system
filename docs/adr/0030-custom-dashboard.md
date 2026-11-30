# ADR 0030: Custom home dashboard (each member's own cards and charts)

**Status:** **accepted (user approval 2026-11-26)**, at the revision the reviewers (Code Review, QA [Security], Database Architect) approved, d78fb16f, with the round-3 wording of 01b84146. Proposed 2026-11-26. **Rebuilt.** The first ADR 0030 (Prancheta, 2026-11-18/19, accepted at 04a5cbaf, deltas at 083d7273 and cbc5a5e3) was never pushed and is lost. This text rebuilds it from `docs/delivery/decisions.md` (2026-11-18 ~12:45, ~16:50; 2026-11-19 ~00:57), the board rows of 2026-11-18 16:40 to 2026-11-19 01:50, and the code on `port/cameras-service-contracts` @ c418fad7. Where the board names a finding of the lost reviews (Ferrolho N-1, N-2, L-3, I-5..I-7; Alicerce N1..N3; Bússola negative_count, PO-4), the decision that answers it is marked. Everything else is decided again here and needs a new review round (Code Review, QA [Security], Database Architect).
- **Delta 1 (2026-11-26, review round 1):** the Database Architect's findings H1..H3, M1..M4, L1, L3..L5 and QA [Security]'s M-1, L-1..L-5, I-1. Each fix is marked where it lands ("DBA M3", "security L-4"). DBA M3 and security M-1 are folded together in D7.
- **Delta 2 (2026-11-26, review round 2: Code Review approved, Security and DBA changes requested; all three approved at d78fb16f, with the wording of round 3 folded: the events built by the usecases, one clock):** `MemberRemoved` is recorded by the `Company` aggregate on an **active → ended** membership only (DBA and security, high: the soft removals were missed and a purge after a soft removal published a second event): Context, D8, S1-P; each source query is one statement, so the evaluation's deadline holds inside a port call (security D-L-1, D7, S1-Q); aligned with the spec at `origin/agent/w198` @ e4c20bec.
- **Delta 3 (2026-11-26 night, after acceptance; additive, no user decision changed):** the designer's API questions on #80 (`origin/agent/ux80`, `frontend/docs/design/screens/dashboard/`). Q-H3: `POST /dashboard/preview` also takes a stored card by `card_id` (D6). Q-H5: the API applies the card's `format`; the client only localizes (D5 condition 4). Q-H6: `CardValue.reason` for `unavailable` and `failed` (D6). Q-H2: the editor is a page (D11). Q-H1: `/painel` always renders the page, `/` alone redirects (D11). **Re-check:** Code Review on D5 condition 4 and D6 (approved at 41b0f042; its four low notes folded: the `values` shape with `reason` in D6, the formats in D2, S1-FE's files in D12, and `/` in D11).
**Spec:** `docs/product/features/custom-dashboard.md` (backlog #80), rebuilt in parallel by the Product Owner (`agent/w198`). Aligned with `origin/agent/w198` @ e4c20bec (U-1, U-2, AC-2's expansion, AC-8b) and the user's answers of 2026-11-26: see "Alignment with the spec".
**Contract fragment:** [0030-custom-dashboard.openapi.yaml](0030-custom-dashboard.openapi.yaml).
**Base:** `port/cameras-service-contracts` (production lineage `build/first-round`). **Related:** ADR 0011 (contracts totals), ADR 0013 (negative balances), ADR 0004 (assistant classes), `backend/docs/events-and-queries.md` (ports), `backend/docs/gateways-and-audit.md`, `backend/docs/production-data.md` (stored JSON).

## Context

- **User request (2026-11-18 ~12:45):** a home-screen dashboard each user builds: cards and charts from the data they choose, combined with sum, subtraction, multiplication, division and fixed numbers.
- **User decisions (2026-11-18 ~16:50, "Concordo com tudo"):** Q-1 **each member builds their own** (a company-wide model later); Q-2 **today's home cards stay on top as "Avisos"**; Q-3 **adding different units is allowed, with a warning**; Q-5 a **new member starts empty, with "Começar com sugestões"**; Q-6 the **current harvest is the one whose period contains today**; Q-7 the **assistant builds cards in a later slice**; Q-8 **one dashboard per company** (per member). Addition: later, **ready-made dashboards created by the assistant** that a member uses as a base (spec S5; the lost version numbered it S8).
- **User decisions (2026-11-19 ~00:57, "faça o que foi recomendado por você"):** **num-rational accepted** on the conditions of D5, with a `cargo deny`/`cargo audit` gate (D9); **card titles are personal data in the audit trail**, erased on the user's or the company's purge; the **company export includes the dashboards of current members (layout and titles, never values)**; Q-4 the first cards are the **PO's AC-2 suggestion list**. Rejected: the `rust_decimal` fallback; titles out of the audit or kept unprotected; dashboards out of the export.
- **User answers (2026-11-26, relayed by the Maestro; spec Q-A to Q-D):** the suggested cards **depend on the company's modules** (a farm gets no "Contratos: a entregar / a receber" and no receiving capacity); "Saldos negativos" is **informational, not an alert**; the current harvest is **per crop**, overlapping harvests are normal, and a crop with none shows "nenhuma safra em andamento"; the home is for **whoever has a card or a notice**; a member's **dashboard is deleted when the member is removed**. Later the same day (spec Q-E and a note): the current harvest is **one line per harvest in progress, by crop and type**; a farm may still add "Contratos: a entregar" **by hand** from the catalog; #72's "Saldos negativos" alert card is **removed from the home** (only this dashboard's informational card remains). Later still (U-1 (a), U-2 (a)): **"Sem tipo" counts as a harvest type**, so a formula's "safra atual" measure always names the type and "Sem tipo" is one of the choices; a farm's **"Posição da safra" is not a dashboard measure in S1**. Rejected: (U-1 (b)) asking the type only when the crop has more than one harvest in progress, with a `season_required` card state when a second one starts later; (U-2) a farm's read-only position (#58) as a dashboard measure in S1.

Facts on the code (c418fad7):
- The home (`frontend/src/app/(app)/page.tsx`) shows `ContractsSummaryHome` (`features/finance/components/unsigned-contracts-card.tsx`): "Resumo" and "Precisa de atenção" with "Contratos sem via assinada" (`finance_contract_list`, `meta.total`), `IncompletePartnersCard` (`party_partner_list?incomplete=true`) and `ContractsTotalsCard` (`finance_contracts_totals`, default harvest). These are the "Avisos" of Q-2. `/inicio` is the employee's time clock and is not touched.
- No table holds per-user preferences or layouts. There is no `dashboard` module.
- Money is `i64` cents (`MONEY_CAP_CENTS` = 10^13); grain quantities are `i64` grams; weighing's weights are decimal strings in kg. `rust_decimal` is in the workspace; `num-rational` is not.
- Aggregates that exist: `GET /accounts` (balances), `GET /titles` (`meta.totals.open_amount`, `overdue_amount`), `GET /finance/reports/receiving-capacity`, `GET /finance/reports/contracts-totals` (by harvest and product, grams and cents), `GET /finance/reports/harvest-position`, `GET /stock-balances` (rows; `negative=true` + `meta.total` counts negatives), `GET /drying/reports/cost`, `GET /farming/reports/harvest`. Weighing and fiscal have no sums.
- Harvests live in `inventory` (`starts_on`, `ends_on`); `app` already has `InventoryHarvestCatalog`. **`inventory.harvests.season` is nullable in production** (`20261026120000_add_harvest_season`), and most existing harvests have no type: the overlap exclusion uses `COALESCE(season, '')`, so two untyped harvests of a crop count as the same type and never overlap, while an untyped one may overlap a typed one.
- Events: `UserPurged`, `CompanyPurged` (and the purge requests). There is **no** `MemberRemoved` event. Four paths in `party` end a membership today, and none publishes a per-membership event: member `remove` (also a member leaving the company) and member purge (`ActionPerformed` only); user `remove` (a user removing their own account), which removes every membership and publishes only `UserRemoved`; and user purge, which publishes `UserPurged`. Member `remove`, a member leaving and user `remove` are **soft**: `Company::remove_member` / `remove_member_of` call `Member::remove()`, which only sets `deleted_at` (`enterprise/entities/company.rs`, `member.rs`), persisted by the upsert in the repository's `write_members` (`ON CONFLICT (id) DO UPDATE SET … deleted_at = EXCLUDED.deleted_at`). Only member purge and user purge (`purge_member`, `purge_members_of`) drop the row, which the save's `DELETE FROM party.members WHERE company_id = ANY($1) AND NOT (id = ANY($2))` removes; a purge may drop a row already soft-removed. A member added back gets a new row. **`remove_employee_access` and an `EmployeeTerminated` subscriber exist only in docs, not in the code** (security L-4): no staff termination ends a membership today.
- Export: `data_export::CompanyDataSource`, one adapter per module in `app/src/adapters/*_company_data.rs`.
- The pool (`app/src/main.rs` `connect`) has no `after_connect` and no global `statement_timeout`; a few repositories set it per transaction.
- `backend/deny.toml` and `backend/.cargo/audit.toml` exist.

## D1. A new module `dashboard`

A new crate `backend/crates/dashboard` (schema `dashboard`) owns the members' dashboards, the formula language, the evaluation and the metric catalog's definitions. It reads every number through **ports** (D3), implemented by `app` adapters that call the source modules' public queries. No source module changes its rules; some gain a query (D3).

Why a module and not a frontend-only composition of existing routes:
- **Exact, consistent arithmetic** in one place (D5); the browser would add JavaScript floats and every screen would differ.
- **Permissions per source** checked by the API with the member's `Actor` (D4), never by hiding a card in the browser.
- **One request** for the whole dashboard, bounded on the server (D7), instead of N list calls per card.

## D2. The dashboard and its cards (stored JSON)

One row per member and company (Q-1, Q-8): `dashboard.dashboards (company_id, user_id)` unique. The layout is stored JSON with its own schema number (`layout_schema = 1`), following `backend/docs/production-data.md` (a later shape is read forward; nothing stored is rewritten silently).

```json
{
  "cards": [
    {
      "id": "uuid (client-made, unique in the dashboard)",
      "kind": "number",
      "title": "Caixa menos contas a pagar",
      "width": 1,
      "format": "auto",
      "formula": { "op": "sub", "args": [
        { "metric": "finance.account_balance" },
        { "metric": "finance.payable_open" }
      ] }
    }
  ]
}
```

- `kind`: `number` (S1). Charts are S2 (spec S2, "specified with the user after S1"). This layout leaves room for a `chart` kind with `series` (each `{ label, formula }`), whose labels are personal like titles (D8).
- `title`: 1 to 60 characters, trimmed, no control or bidi characters (the kernel's text rules). **Personal data** (D8).
- `width`: 1, 2 or 3 columns of a 3-column grid on a wide screen; one column on a phone. The order of `cards` is the order on screen.
- `format` (Delta 3, Code Review lows): the API applies it (D5 condition 4); what the screen shows:
  - `auto`: the value rounded per unit, **with its unit** ("R$ 1.234,56", "1.234,56 sc");
  - `number`: the same rounding as `auto`, **without the unit** (the digits only); not an alias, it only hides the unit;
  - `integer`: 0 decimals, **with its unit**; accepted on any unit;
  - `percent`: the value × 100 with 2 decimals and " %", **no other unit**. Accepted **only on a unitless result** (a ratio of the same unit, a count, a constant, or a mix with the `mixed_units` warning). On a result with a unit (R$, R$/sc, sc, kg, t, a product's own unit) it is refused at save and preview with 422 `invalid`, `field` `cards/3/format` ("Use porcentagem só em uma divisão entre valores da mesma unidade.", text for the designer). A leaf whose product is unknown or of another company has no known unit, so no 422 is raised for it (D4, security L-2); the card answers `unavailable`.
- At most **24 cards**; the whole layout at most **32 KB** (the route's body limit, and a `CHECK`).

**Formula** (a tree, not a text to parse; the editor builds it with chips):
- leaf `{ "metric": "<id>", "params": { … } }` (D3) or `{ "const": "<decimal>" }` (up to 13 integer digits and 6 decimals, sign allowed);
- node `{ "op": "add" | "sub" | "mul" | "div", "args": [a, b] }` (`add` and `mul` take 2 to 8 args);
- at most **depth 5** and **12 leaves** per formula. Anything else: 422 `invalid` with the card's index and `field` (`cards/3/formula`).

**Version** (Alicerce N1): the row has `version` (starts at 1, +1 on every write, the reset included). `PUT` carries the `version` it read; a stale one is 409 `conflict` ("O painel foi alterado em outra tela. Recarregue para ver a versão atual."). A member with no row reads `{ version: 0, cards: [] }`; the first `PUT` must send `version: 0`. The reset (`DELETE`) keeps the row with `cards: []` and a new version, and **`GET` returns that stored version**, so a tab that read before the reset gets 409 on its next save (round-trip test).

## D3. The metric catalog and its ports

A **metric** is a named number the member may put in a formula. Its definition lives in `dashboard` (`application/catalog.rs`): id, pt-BR name, unit, the parameters it takes, the source permission, and the port call. The **catalog route** returns only the metrics the caller may read and whose module the company's kind serves (`GET /dashboard/catalog`).

S1 catalog: the spec's table "The catalog (S1)", one metric per row. The names are the spec's; the Designer finalizes them.

| Metric id | Name | Unit | Params | Permission | Kinds | Source |
|---|---|---|---|---|---|---|
| `finance.account_balance` | Saldo das contas | R$ | `account_id` (optional; all by default) | `account:read` | with `finance` | the accounts' balances, summed |
| `finance.receivable_open` / `finance.payable_open` | A receber / A pagar em aberto | R$ | `due_until` (optional date) | `title:read` | with `finance` | the titles' `open_amount` |
| `finance.receivable_overdue` / `finance.payable_overdue` | Vencidos a receber / a pagar | R$ | — | `title:read` | with `finance` | `overdue_amount` |
| `inventory.stock` | Estoque | sc for grain, else the product's unit | `product_id`, `harvest`, `owner` (`company` or `third_parties`), `unit` (grain: `sc`, `kg`, `t`) | `stock_balance:read` | with `inventory` | the balances' sum |
| `inventory.negative_count` | Saldos negativos (quantidade) | count | — (company-wide, Bússola) | `stock_balance:read` | with `inventory` | count of negative partner balances. **Informational, not an alert** (decided 2026-11-26): shown as any number card, with no alert style |
| `finance.contracts_to_deliver` / `finance.contracts_to_receive` | Contratos: a entregar / a receber | sc | `product_id`, `harvest` | `contract:read` | as contracts-totals AC-14 (a farm: `to_deliver` only, never suggested, addable by hand, decided 2026-11-26) | contracts totals, open quantity of sale / purchase |
| `finance.unsigned_contracts` | Contratos sem via assinada | count | — | `contract:read` | with contracts | the count "Avisos" already shows |
| `finance.position_bought` / `finance.position_sold` / `finance.position_uncovered` | Posição da safra: comprado, vendido, descoberto | sc | `product_id`, `harvest` | owner or `finance_report:read` | `GrainMerchant` | harvest position |
| `finance.average_purchase_price` / `finance.average_sale_price` | Preço médio de compra / de venda (PO-4) | R$/sc | `product_id`, `harvest` | owner or `finance_report:read` | `GrainMerchant` | harvest position |
| `finance.receiving_capacity` | Capacidade de recebimento | R$, or sc with `product_id` | `product_id` (optional; gives the product's `per_product` quantity) | `receiving_capacity:read` | `GrainMerchant` | `capacity`, or `per_product[].quantity`. A missing lousa makes the card `unavailable` ("Falta a lousa de {produto}.") |
| `finance.board_price` | Preço da lousa em vigor | R$/sc | `product_id` | `board_price:read` (`docs/board-price-and-settings.md`) | `GrainMerchant` | the lousa in effect now |

- **Units of quantity:** for a grain product the member picks `sc` (60 kg, the default), `kg` or `t`, and the value is converted from grams exactly. Any other product uses its own unit (`unit_label`, e.g. "L"). Two different products' own units count as different units (D5).
- **`harvest`** is `current` or a harvest id. **`current` is per crop** (decided 2026-11-26, Q-6, spec Q-C, AC-8a). It is the harvest of the **leaf's product's crop** whose period contains today in Brasília. Harvests of different crops overlap normally, and each leaf resolves its own crop. A formula whose leaves are of different crops lists every harvest it used ("Safra atual: Soja 2026/27 · Milho safrinha 2027"). When **none** contains today, the leaf is `no_current_harvest`, and the card shows "Nenhuma safra em andamento" with no value. It never falls back to another harvest.
- **`harvest` and `season` apply only to a grain product.** A leaf with `harvest` or `season` on a product whose crop is null (fuel, fertilizer, …) is refused at save and preview with 422 `invalid` ("Este produto não tem safra.", `field` `cards/3/formula`); its stock is read without a harvest.
- **The harvest's type is optional in `inventory`** (production fact above). The dashboard treats **"sem tipo" as a type of its own** wherever it lists harvests: the catalog returns `season: null` for an untyped harvest, and the current harvests of a crop are grouped by `(crop, season)` with `null` as its own group.
- **Two harvests of the same crop containing today** (a corn verão and a corn safrinha; or a typed and an untyped one, which `inventory` allows to overlap): **resolved per crop and type** (spec Q-E, decided 2026-11-26).
  - The leaf takes an optional `season` param (the harvest's type, `inventory`'s `HarvestSeason`: `first`, `second`, `third`; and `none` for an untyped harvest, U-1 (a), decided 2026-11-26). With it, `current` is the harvest of that crop and type containing today.
  - A **one-leaf card** without `season` answers **one line per harvest in progress** of the crop: `lines` (D6), each naming its harvest with its value. **An untyped harvest in progress is its own line**, named by the harvest's name. A type with none is not listed; no harvest at all is `no_current_harvest`.
  - **Inside a formula** (two or more leaves) a leaf with `harvest: current` on a grain product must read one value (U-1 (a), decided 2026-11-26): "sem tipo" is a type like the others. A current-harvest grain leaf in a formula **always names `season`**, and the editor offers "Sem tipo" (`season: none`) beside the three types. Without `season`: 422 `invalid` ("Escolha o tipo de safra para {produto}.", `field` `cards/3/formula`) at save and preview. No card state is needed: a saved card never breaks when a new harvest starts. `season: none` with harvest current reads the crop's untyped harvest containing today, or `no_current_harvest`.
  - **The current-harvest query** (DBA M4), in `inventory`'s read-only harvests query (S1-Q), with `$today` the date in `America/Sao_Paulo` computed once per evaluation and `$season` `NULL` for `none`:
    `SELECT … FROM inventory.harvests WHERE company_id = $1 AND crop = $2 AND deleted_at IS NULL AND daterange(starts_on, ends_on, '[]') @> $today AND COALESCE(season, '') = COALESCE($season, '')`. Without `season` (a one-leaf card's `lines`) the last condition is left out. The `COALESCE` matches the overlap exclusion's, so "sem tipo" is exactly the `NULL` season.
- **Products are never added inside a metric** (ADR 0011). A quantity metric requires `product_id`. The member may add two products in a formula. The units warning (D5) applies only to different units, not to different products.
- **The catalog follows the company kind** (spec AC-17): a farm never gets the `GrainMerchant` rows or the purchase side.
- **Ports** (in `dashboard/application/ports/`), one per source module, each taking the `company_id`, the member's needs and returning plain numbers: `FinanceFigures` (accounts, titles totals, receiving capacity, contracts totals), `StockFigures` (stock by product, harvest and owner; the negative count), `HarvestCalendar` (the harvests by crop with their periods), `ProductCatalog` (grain or not, crop, unit). The finance port also covers the harvest position totals and prices, the unsigned contracts count, the receiving capacity, and the lousa in effect. `app` implements them with adapters calling `finance::…`, `inventory::…` queries. Where a query that returns only the total does not exist (the title totals and the stock sums are inside list usecases today), the source module adds a **read-only query** returning the total, built from the same SQL its list route uses, with a test that both agree. These additions are listed per slice (D12, S1-Q).
- The **permission check is in `dashboard`**, on the member's `Actor`, before any port call (D4). The source queries are pool queries without an actor, as every port.
- **Later metrics** (drying, farming, weighing, a `period` parameter) are a change to the spec's catalog table and to this one, not a slice of their own.

## D4. Permissions and isolation

- **Editing one's own dashboard needs no permission**: every member of the company has one (Q-1). Nobody reads or writes another member's dashboard through these routes, the owner included; the routes have no user id. **The only exception is the company export** (D8, spec AC-15/AC-21): it carries every current member's layout and titles to whoever may export the company (security L-5). The designer's editor says that card titles go into the company export.
- **Every leaf is checked** at evaluation with the metric's permission on the member's `Actor` in that company (an owner has every permission). A leaf without it makes the card `no_permission` ("Sem permissão para ver este dado." for a one-leaf card, "Sem permissão para ver um dos dados deste card." for a formula, spec AC-14, AC-16) and **no value or partial value is computed or sent** for that card. A lost permission shows on the next read; the stored card stays.
- **Saving** accepts a metric the member cannot read (the card shows `no_permission`), so a permission given later fills it. The catalog only offers readable ones.
- **Payroll and Folha** data are not in the catalog: no metric reads `payroll`. The payable totals (`finance.payable_open`) do include the titles payroll creates in `finance`, as `GET /titles` already shows them to whoever has `title:read`; this is no new exposure (security I-1).
- **Company kind:** a metric of a module the company's kind does not serve is absent from the catalog and answers `unavailable` at evaluation.
- **Isolation:** every query filters `company_id` (from `X-Company-Id`) and `user_id` (from the session); a param id (`product_id`, `harvest`) of another company makes the leaf `unavailable` ("Produto ou safra não encontrado."), the same answer as a removed one.
- **Product and harvest ids at save and preview** (security L-2): every lookup is by `(company_id, id)`. An unknown or another company's id is treated **like a removed one**: the save is accepted and the card answers `unavailable`; none of the product-dependent 422s (`harvest` on a non-grain product, a formula leaf without `season`) is raised for it, so the answer never tells a foreign id from a missing one. A product's name appears in an error text ("Escolha o tipo de safra para {produto}.") only when the member has `product:read`; otherwise the text says "este produto". Tests use another company's product and harvest ids.
- **The catalog's lists** (security L-1): `products` only with `product:read` and `harvests` only with `harvest:read`; without it the list is empty (as `accounts` without `account:read`).
- **Integration keys** get 403 on every dashboard route (it is a person's screen). **The assistant:** every route is `closed` in `assistant-operations.txt` until the assistant slice (Q-7).

## D5. Arithmetic: exact rationals with `num-rational`

Values are evaluated as **`num_rational::Ratio<i128>`**: cents, grams and constants are exact integers or decimals turned into ratios; `div` is exact; rounding happens **only once, at the answer**. `rust_decimal` was considered and rejected by the user (2026-11-19): its division rounds at 28 digits, so `(a ÷ b) × b` may differ from `a` and a formula's result depends on its shape.

**Conditions of the acceptance** (the user accepted on these):
1. `num-rational` with `default-features = false` (no `num-bigint`, no `serde`, no `rand`), only `std`; it brings `num-integer` and `num-traits` (MIT/Apache-2.0). Declared once in `[workspace.dependencies]`, used only by `dashboard`.
2. **Checked operations only** (`checked_add`, `checked_sub`, `checked_mul`, `checked_div`); any overflow makes the card `too_large` ("Valor grande demais para mostrar."). Inputs are bounded (money under 10^13 cents, constants under 10^13, 12 leaves), so overflow needs an absurd formula, never a real one.
3. **Division by zero** makes the card `division_by_zero` ("Divisão por zero."), never a panic. The evaluator tests the divisor for zero **before** `checked_div`, and never calls `Ratio::new` (which panics on a zero denominator) on a denominator it has not checked; it builds ratios with `Ratio::new_raw` only from checked parts, or with checked constructors (security L-3).
4. **The answer** is a decimal string rounded half away from zero (half up for the positive values of the spec's AC-10), once. It has 2 decimals for R$, R$/sc, sc, t and a product's own unit, 0 for kg and counts, and 4 for unitless values (so `percent` shows 2). The full precision never leaves the evaluator (spec AC-7). **The API applies the card's `format`** (Delta 3, designer Q-H5), in that same single rounding of the exact value, so the client never rounds again: `auto` and `number` round per unit as above; `integer` rounds to 0 decimals; `percent` multiplies the exact value by 100 and rounds to 2 decimals. `value` and each line's `value` are already in the card's format. **The client only** groups the digits, uses the pt-BR decimal comma, and adds the unit (D11) or " %" for `percent`; it never parses the string into a float.
5. The dependency passes the `cargo deny` and `cargo audit` gate (D9) before S1 merges, and on every later update.
6. **Magnitudes** (security L-3): any intermediate or final value whose numerator or denominator exceeds 10^36 in absolute value is `too_large` at once, well inside `i128`, so later steps never approach the type's edge. The rounding of the answer and the `percent` scaling (× 100) use checked operations too.
7. **Lints and tests** (security L-3): the evaluator's module carries `#![deny(clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::panic)]`, and a property test runs random formulas within D2's limits and asserts that the evaluator never panics and that `(a ÷ b) × b = a` whenever `b ≠ 0`.

**Units** (Q-3, PO-4). Each leaf has a unit; the result's unit follows:
- `add`/`sub` of the same unit keeps it;
- `mul` or `div` by a unitless value (a constant, a count) keeps the unit;
- R$ ÷ sc gives **R$/sc** (likewise R$/kg and R$/t). **sc × R$/sc gives R$** (spec AC-11), likewise kg × R$/kg and t × R$/t. The same unit ÷ the same unit gives a unitless ratio, shown well as `percent`.
- **Any other mix is allowed** (Q-3) and gives a unitless result with the warning `mixed_units`, which carries the units involved, e.g. `["brl", "sc"]`. The text is "Atenção: este card combina unidades diferentes (R$ e sc)." (spec AC-11), shown both in the editor and on the card.
- `add`/`sub` of different units gives the same warning (it is one of those mixes).

## D6. Routes (contract: the OpenAPI fragment)

| Route | operationId | What |
|---|---|---|
| `GET /dashboard` | `dashboard_get` | the member's layout and version (`version: 0, cards: []` without a row) |
| `PUT /dashboard` | `dashboard_put` | replaces the layout, with `version`; validates D2; 200 with the new version |
| `DELETE /dashboard` | `dashboard_reset` | empties the layout (keeps the row, new version); takes the `version` it read, with the same conflict check as `PUT` (stale is 409 `conflict`; `version: 0` with no row is 200 with version 0) |
| `POST /dashboard/suggestions` | `dashboard_suggest` | Q-5: fills an **empty** dashboard with the AC-2 suggestions the member can read, with `version` (conflict check as `PUT`); a dashboard with cards is 409 `dashboard_not_empty`; expansion below |
| `GET /dashboard/catalog` | `dashboard_catalog` | the readable metrics with names, units, params, and the company's `accounts` (only with `account:read`), `products` (`crop` null for a non-grain product) and `harvests` (`season` null for an untyped harvest) to choose from (ids and names only) |
| `GET /dashboard/values` | `dashboard_values` | evaluates every stored card: `{ version, evaluated_at, cards: [ { id, state, value, unit, warnings, harvests, lines, reason } ] }` (`reason` below) |
| `POST /dashboard/preview` | `dashboard_preview` | evaluates **one card**: an unsaved `card` from the editor, or **a stored card by `card_id`** (Delta 3, designer Q-H3: the card's "Tentar de novo" re-evaluates only that card); exactly one of the two, else 422 `invalid`; a `card_id` not in the member's layout is 404 `not_found`. The same answer for one card, counted in D7's caps and its 48-call bound like any evaluation; stores nothing |

- `state`: `ok`, `no_permission`, `unavailable`, `division_by_zero` ("—" and "Divisão por zero"), `too_large`, `no_current_harvest`, `failed`. `value` is present only with `ok` and without `lines`.
- **`reason`** (Delta 3, designer Q-H6), optional, only with `unavailable` or `failed` (else `null`), from the first leaf that gave the state: `{ code, product_id }`.
  - `unavailable`: `not_found` (a product or harvest removed, unknown or of another company: "Produto ou safra não encontrado."; never carries an id, D4 isolation), `no_board_price` (no lousa in effect: "Falta a lousa de {produto}.", with the leaf's `product_id`, a product of the company; the screen names it from the catalog's `products` when the member has `product:read`, else says "deste produto"), `not_served` (a metric of a module the company's kind does not serve).
  - `failed`: `source_failed` (the source erred or its statement was canceled) or `deadline` (the evaluation's 20 s ran out before this card, D7). The screen's text may be the same for both.
  - `product_id` is present only with `no_board_price`.
- **A card's state comes from its leaves, in this order:** any leaf `no_permission` makes the card `no_permission` (nothing is computed); else any leaf `unavailable` → `unavailable`; else any leaf whose source failed → `failed`; else **any leaf at `no_current_harvest` → the whole card `no_current_harvest`**, a formula included (no partial value); else the arithmetic: `division_by_zero` or `too_large`; else `ok`.
- **`failed`** (spec AC-6): a source that errs or times out fails only the cards that use it, shown with "Não foi possível calcular." and "Tentar de novo". The other cards still answer, and the answer is 200. The answer carries `evaluated_at` for "Atualizado às 14:32"; "Atualizar" calls `GET /dashboard/values` again.
- `POST /dashboard/suggestions` adds only the suggestions whose metric the member may read and the **company's kind and modules have** (decided 2026-11-26). A farm gets neither the contracts to deliver or receive nor the receiving capacity, nor the average purchase price (all `GrainMerchant`).
- `harvests`: every harvest a `current` leaf used, `{ id, name, crop }`, so the card can say which (AC-8, AC-8a).
- `lines` (only for a one-leaf card with `harvest: current` and no `season`, D3, spec Q-E): `[ { harvest, value, unit } ]`, one per harvest in progress of the crop, **an untyped harvest as its own line**, ordered by `starts_on` then name; otherwise `null`. **When `lines` is present:** the card's `state` is `ok`, its `value` is `null`, its `unit` is the lines' unit (all lines share it), each line's `value` is a decimal string rounded by D5 and shown with the card's `format`, and `harvests` lists the same harvests. A card that would have no line is `no_current_harvest` with `lines: null`; a card in any other non-`ok` state has `lines: null`.
- **Suggestions expand** (AC-2, Q-A). `POST /dashboard/suggestions` walks the spec's list in order and adds, for each suggestion that the member may read and the company's kind and modules have, the cards below. Card ids are made by the server; the cards are ordinary cards (D2) and the call is audited as `.suggest` (D8). **None is added as an empty card:** a suggestion or a product that would give no value today is skipped.

  | # | Cards added | Leaf (params) | Title | Skipped when |
  |---|---|---|---|---|
  | 1 | one | `finance.account_balance` | "Saldo das contas" | — |
  | 2 | one | `finance.receivable_open` | "A receber em aberto" | — |
  | 3 | one | `finance.payable_open` | "A pagar em aberto" | — |
  | 4 | one, a formula `sub(add(account_balance, receivable_open), payable_open)` | — | "Caixa projetado" | any of its three metrics is unreadable |
  | 5 | **one per grain product** with a positive own balance (`owner: company`) in a harvest in progress of its crop, ordered by product name | `inventory.stock` (`product_id`, `harvest: current`, `owner: company`, `unit: sc`), no `season`, so the card has `lines` | "Estoque · {produto}" | no such product |
  | 6 | **per grain product, two cards**: "a entregar" then "a receber", each only when its side has an open quantity in a harvest in progress of the product's crop; products ordered by name | `finance.contracts_to_deliver` / `finance.contracts_to_receive` (`product_id`, `harvest: current`), no `season` (`lines`) | "Contratos: a entregar · {produto}", "Contratos: a receber · {produto}" | not a grain merchant; for a product and side: no harvest of its crop in progress, or zero open quantity in every one |
  | 7 | **one per grain product with a lousa in effect**, ordered by name | `finance.receiving_capacity` (`product_id`), sc | "Capacidade de recebimento · {produto}" | not a grain merchant; no lousa in effect (the card would be `unavailable`) |
  | 8 | **one per grain product** with purchases in a harvest in progress of its crop | `finance.average_purchase_price` (`product_id`, `harvest: current`), no `season` (`lines`) | "Preço médio de compra · {produto}" | not a grain merchant; no harvest in progress, or no purchase in any (no average) |
  | 9 | one | `inventory.negative_count` | "Saldos negativos (quantidade)" | — |

  - A title longer than 60 characters (a long product name) is cut at 60 with "…". Width 1, format `auto`.
  - **The 24-card cap (D2):** the expansion stops at 24 cards, in the order above; later cards are not added, and the answer carries `meta.truncated: true` so the screen can say that not every suggestion fit. Below the cap, `meta.truncated` is `false`.
  - "Has a value today" is read once, at the call, through the same ports as an evaluation (counted in the caps of D7); a card added then may later read zero or `no_current_harvest`, as any card.
- Body limit 32 KB on `PUT` and `POST /dashboard/preview`; unknown fields 400, as elsewhere.
- No route returns another member's data.

## D7. Bounded evaluation (Ferrolho N-1, N-2, I-5..I-7)

DBA M3 and security M-1, folded together. The bounds, from the outside in:
- **One evaluation** dedupes identical leaves (same metric and params) and calls each port at most once; it also **dedupes the source calls**: leaves that one source query answers together are fetched by one call (one harvest position call per harvest, for every product and side; one titles-totals call per `due_until`; one stock call per harvest and owner). The calls of one evaluation run one after the other on one connection, never in parallel.
- **At most 48 distinct port calls per evaluation** (security M-1). A layout or a preview that would need more is refused at save and preview with 422 `invalid`, field `cards` ("O painel tem dados demais para calcular de uma vez. Remova alguns cards.", text for the designer); `POST /dashboard/suggestions` stops adding cards before the cap, with `meta.truncated: true`.
- **Server-wide cap** (DBA M3 (b), security M-1): at most **`min(4, max_connections / 4)`** evaluations at once on the server (4 with the default pool of 20), so the dashboard never takes more than a quarter of the pool.
- **Caps per member and company** (N-2): at most **2 evaluations at once per member and 2 per company**. `values`, `preview` and the value checks of `suggestions` count in all three caps. A request waits up to 3 s for a slot, then 503 `busy` ("O painel está ocupado. Tente de novo em instantes."); the frontend retries once after 2 s. Each `busy` writes a `WARN` "dashboard busy" with the company id and the cap that was hit (the alert to watch), never titles or values.
- **One snapshot** (DBA M3 (c)): each evaluation opens **one transaction, `BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY`**, on its connection, so every card of one answer reads the same moment. No global `statement_timeout` and no `after_connect` change, so no job, migration or other route changes behaviour.
- **A deadline for the whole evaluation** (DBA M3 (a), security M-1): **20 s**, under the route's 30 s timeout. Before each port call the evaluator opens a `SAVEPOINT` and runs `SELECT set_config('statement_timeout', $ms, true)` with **the smaller of 8 s and the time left to the deadline**; the setting ends with the transaction. A canceled statement rolls back to its savepoint, maps to the kernel's contention error, and only the cards that use that source answer `failed` (D6); the next port call still runs. When the deadline has passed, the port calls not yet made are skipped and **their cards answer `failed`**; the answer is still 200.
- **Adapters run on the evaluation's transaction, never on the pool** (DBA M3 (d), security M-1): every port adapter takes the evaluation's executor, and **must not call code that sets its own `statement_timeout`** (for example `inventory`'s `movement_repository` sets `'0'` in its batch path). S1-Q's total queries are new read-only queries that set none, and **each port call is one SQL statement** (security D-L-1): the deadline is checked between port calls, so a port call of several statements could each take the full statement timeout and run past it. With one statement per call, the call ends within the `statement_timeout` set before it, which is never more than the time left. S1-Q states it for each query and tests it with a counting executor; `app`'s adapter test fails on a fake source that issues a second statement in one call. `app` has a test that every adapter runs on the transaction it is given (a test executor that fails on any pool use) and that none changes `statement_timeout`.
- **Timing log** (N-1): one `INFO` line per evaluation, `dashboard evaluated`, with the number of cards, of distinct leaves and the duration; every 15 minutes a line with p50, p95 and p99 of the window. No titles, ids of cards or values (I-5).
- **No cache** in S1: every read is live. A cache is decided only if the p95 shows a need.

## D8. Audit, personal data, purge and export

- **Audit** (L-3, decided 2026-11-19): `PUT`, `DELETE` and `POST /dashboard/suggestions` write `ActionPerformed` `dashboard.dashboard.update` / `.reset` / `.suggest`, subject the dashboard (with the member's user id as a second subject), `before`/`after` with the cards' ids, kinds, metric ids, params and **titles**; every title is listed in `personal_fields` (`/cards/{i}/title`, and `/cards/{i}/series/{j}/label` for a bar label). The constants and metric ids are not personal. The audit's existing erasure on the user's and the company's purge removes the titles; **S1 adds a test** that a `UserPurged` leaves no title of that user in the audit, and so for `CompanyPurged`.
- **Reads** (`GET`, `values`, `preview`, `catalog`) are not audited.
- **Purge:** `dashboard` subscribes to `UserPurged` (delete every row of that user, all companies) and `CompanyPurged` (delete every row of the company). Idempotent, inbox as every subscriber.
- **A member who is removed** (decided 2026-11-26, spec Q-D (a)): the dashboard of that member in that company is **deleted**. A new kernel event **`MemberRemoved { company_id, user_id, removed_at }`** (`shared_kernel/src/events/party.rs`) is published by `party` through its outbox. **Rule: every transaction that ends a membership publishes one `MemberRemoved` per membership it ends, in that same transaction.**

  **Where it is built** (Delta 2, worded as `party` works on `build/first-round`; security L-4, DBA L3, Code Review round 3): on the **transition from an active to an ended membership**, never from the rows a `DELETE` returns. `party`'s aggregates keep no pending events: its usecases build `EventEnvelope::new(caller, …)` and pass them to the repository save they call (as `user/remove.rs` does with `UserRemoved`). So `Company::remove_member`, `remove_member_of`, `purge_member` and `purge_members_of` **report which memberships were still active** before the call (`Member::remove()` sets `deleted_at` only on an active member); the usecase builds **one `MemberRemoved` envelope per such membership** and passes them to the save it already calls, which writes them to the outbox **in the same transaction** as the members' rows. `removed_at` is the member's new `deleted_at` for a soft removal, and the purge's time for a purge of a member still active. A membership already ended reports nothing, so no event:

  | Path in `party` | Ends | Publishes |
  |---|---|---|
  | member `remove` by a manager (soft, `deleted_at`) | one membership | one `MemberRemoved`, `removed_at` = `deleted_at` |
  | a member leaving the company (soft) | one membership | one `MemberRemoved`, `removed_at` = `deleted_at` |
  | user `remove` (the user removes their own account; soft, `remove_member_of` per company) | every active membership of the user | one `MemberRemoved` per company, in the same transaction as `UserRemoved`; `UserRemoved` is unchanged |
  | member purge | the row | one `MemberRemoved` only if the member was still active; **none after a soft removal** |
  | user purge (`purge_members_of`) | every row of the user | one `MemberRemoved` per membership still active; none for rows already removed (redundant for `dashboard`, which also handles `UserPurged`, but it keeps the rule without exceptions) |

  **Clocks** (reviewers' info, round 3; the margin is the rule chosen): `removed_at` comes from `party`'s application clock (`Member::remove()`'s `Utc::now()`, unchanged), while the dashboard row's and the upload session's `created_at` are the database's `now()` (ADR 0029 D4, DBA L5). Both subscribers therefore compare with a **5-second margin**, `created_at <= removed_at + interval '5 seconds'`, which absorbs the skew between the API hosts and the database (kept in sync by NTP, well under a second). The margin's only cost is that a member removed, added back and starting a new dashboard or upload within 5 s of the removal would lose it, which a manager's two separate actions cannot do in practice.

  Why not the `DELETE`'s rows: the soft removals never reach that `DELETE`, and a purge after a soft removal would publish a second event with the purge's time as `removed_at`, which could delete the dashboard (and cancel the upload sessions, ADR 0029 D9) of the member added back in between.

  **Binding on future paths:** a staff termination that ends a membership (the `remove_employee_access` and `EmployeeTerminated` subscriber that `party`'s docs describe, not in the code today) must end it through the same save, or publish the same event in its transaction; S1-P writes this rule into `party`'s `docs/integration.md`, and the staff slice that builds it is held to it. The company purge deletes the company with its members and publishes `CompanyPurged`, which `dashboard` handles; a company removed (soft) does not end its memberships. `dashboard` subscribes, idempotently through `dashboard.inbox`, and deletes the member's row **only when it was created at or before `removed_at`** (with the 5-second margin above) (DBA M2: a member added back who already started a new dashboard keeps it), writing `dashboard.dashboard.delete` by `System` with the titles as `personal_fields`. A member who comes back starts empty (spec AC-3). The event is additive: no consumer exists today. ADR 0029 D9 (S1-M) also subscribes, to cancel that member's upload sessions (#81 AC-19), so both AC-22 here and #81 AC-19 hold on every path above.
- **Export** (decided 2026-11-19): a `DashboardCompanyData` adapter (`app/src/adapters/dashboard_company_data.rs`, folder `paineis`) writes one JSON per **current member** with a dashboard, **`paineis/<user_id>.json`**: the member's `user_id`, the layout (cards, titles, formulas, params) and `updated_at`; **never a value, and no name** (security L-5): no file or folder name carries a person's name, and the reader matches the `user_id` with the members' file the export already has. Current members come from `party::find_member_contacts`. With `MemberRemoved`, a former member's row no longer exists; the filter stays for the window before the event is handled. S1-A updates `crates/data_export/docs/contents-and-format.md` and the `LEIA-ME.txt` text (`data_export`'s readme value object) with the `paineis` folder: one file per member by `user_id`, the layout and titles, never values.
- **Logs:** never a title, a label or a value.

## D9. Dependency gate

Before S1 merges and on every update of the dependency tree:
- `cargo deny check` with `backend/deny.toml` (licenses: `num-rational`, `num-integer`, `num-traits` are MIT/Apache-2.0, already allowed if `num-traits` is in the tree; bans and sources);
- `cargo audit` with `backend/.cargo/audit.toml`: no advisory on the three crates.

S1-A runs both and puts their output in its report; QA [Security] checks it.

## D10. Migrations outline (for the Database Architect)

`backend/crates/dashboard/migrations/`, its own history table, run by `app` as every module. New schema only.

- **The schema** (DBA H1): `crates/dashboard/sqlx.toml` with `[migrate] create-schemas = ["dashboard"]` and `table-name = "dashboard._sqlx_migrations"`, as every module; the migration has **no `CREATE SCHEMA`**. `dashboard::migrate(pool)` is added to `app/src/main.rs`'s `migrate`, after the source modules. The down migration drops the two tables only (before production has used them; after that, forward only, `backend/docs/production-data.md`).
- **Every migration starts with `SET LOCAL lock_timeout = '5s';`** (DBA H2), this one and any later one.

```sql
SET LOCAL lock_timeout = '5s';

CREATE TABLE dashboard.dashboards (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    user_id UUID NOT NULL,
    version INTEGER NOT NULL CONSTRAINT dashboards_version_positive CHECK (version >= 1),
    layout_schema SMALLINT NOT NULL CONSTRAINT dashboards_layout_schema_known CHECK (layout_schema = 1),
    layout JSONB NOT NULL CONSTRAINT dashboards_layout_object CHECK (jsonb_typeof(layout) = 'object'),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT dashboards_layout_size CHECK (octet_length(layout::text) <= 65536),
    CONSTRAINT dashboards_member_key UNIQUE (company_id, user_id)
);

CREATE INDEX dashboards_user_idx ON dashboard.dashboards (user_id);

CREATE TABLE dashboard.inbox (
    event_id UUID NOT NULL,
    subscriber TEXT NOT NULL,
    processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (event_id, subscriber)
);
```

- **The 32 KB rule is the route's body limit** (D2, D6). `jsonb::text` adds spacing the request body did not have, so the `CHECK` is a **backstop at 65 536** bytes that a body within 32 KB never reaches (DBA M1).
- `dashboard.inbox` is the standard inbox (as `audit.inbox`) for `UserPurged`, `CompanyPurged` and `MemberRemoved` (DBA H3).
- **A later `layout_schema`** (DBA L5) widens `dashboards_layout_schema_known` in its own migration under `SET LOCAL lock_timeout = '5s'`, in one statement (`ALTER TABLE … DROP CONSTRAINT …, ADD CONSTRAINT … CHECK (layout_schema IN (1, 2))`), wider only.
- `PUT`: `INSERT … ON CONFLICT (company_id, user_id) DO UPDATE … WHERE dashboards.version = $sent` for `version ≥ 1`; `INSERT … ON CONFLICT DO NOTHING` for `version = 0`; no row changed is 409.
- The export and the company purge use `dashboards_member_key` (leading `company_id`); the user purge uses `dashboards_user_idx`.
- The source modules' new total queries (D3) use their list routes' indexes. **Each one is checked with `EXPLAIN (ANALYZE, BUFFERS)` on production-shaped data** before S1-Q merges (DBA L4); the titles totals by `due_until` are the known risk, since `finance.installments` has only `installments_due_idx` on `due_on` alone, without `company_id`. The DBA reviews the plans and asks for an index in S1-Q's own migration if one is needed.

## D11. The frontend

- The home becomes: **"Avisos"** on top (today's `ContractsSummaryHome` cards as they are, Q-2; "Precisa de atenção" renamed "Avisos"; #72's "Saldos negativos" alert card is never added there, decided 2026-11-26), then **"Meu painel"** with the member's cards (`GET /dashboard` + `GET /dashboard/values`).
- **Who lands on the home** (decided 2026-11-26, spec Q-B (b)): a member with at least one card or one "Avisos" card the member may see. Everyone else keeps today's redirect to their first menu entry, **only from `/`** (Delta 3, designer Q-H1). **`/painel` always renders the page and never redirects**, and the menu entry "Resumo" is visible to every member and opens `/painel`, so a member with no card reaches the empty state and "Começar com sugestões". The redirect (`components/shared/home-redirect.tsx`) reads `GET /dashboard` (a `cards` length above 0) together with the "Avisos" permissions it already checks. **For a member with a card or a notice, `/` renders the same page component as `/painel`, with no redirect** (Code Review low, Delta 3): both addresses show the one page, and the menu entry is current on both.
- Empty dashboard: the empty state with **"Começar com sugestões"** (`POST /dashboard/suggestions`) and "Adicionar card" (Q-5).
- The editor is **a page** (Delta 3, designer Q-H2; the design system keeps dialogs to 4 fields): `/painel/novo` and `/painel/{card_id}`, with title, kind, width, format, and the formula built with chips (metric, number, operator), with the live result from `POST /dashboard/preview` and the warnings of D5. **The layout is saved only on an explicit action** ("Salvar" in the editor, a card removed, a reorder confirmed), never on each keystroke or drag step, because every `PUT` writes an audit record with the titles (DBA L1).
- Card states (D6) each have a text and no value. The units warning is an icon with its text on the card.
- Files: `frontend/src/features/dashboard/**`, the pages `frontend/src/app/(app)/painel/**` (`page.tsx`, `novo/`, `[card_id]/`), the home page `frontend/src/app/(app)/page.tsx` (shared: the integration task), the navigation (`frontend/src/lib/navigation.ts` and its tests: "Resumo" visible to every member, opening `/painel`; shared: the integration task), `schema.ts` regenerated.

## D12. Slices and file ownership

One writer per file. `backend-qa` and Code Review on each backend merge; QA [Security] on the whole of each slice.

| Slice | Owner | Depends on | Files |
|---|---|---|---|
| S0 | product-owner | this ADR | the spec's notes in "Alignment with the spec" (AC-2's suggestion list with metric ids); `crates/dashboard/CLAUDE.md` and its `docs/` are written by the dev with the rules here |
| DBA | Database Architect | this ADR | review of D10 and of the source total queries (D3) |
| UX | ux-ui-designer | S0 | `frontend/docs/design/**`: "Meu painel", the editor and its chips, the card states and warnings, the metric names |
| S1-D | backend-dev (`Owns: dashboard`, new crate) | DBA | `backend/crates/dashboard/**` (with `sqlx.toml`): D2 validation, D3 catalog and ports with fakes, D4, D5 evaluator, D6 routes, D7 dedupe, D8 audit and subscribers, D10 migration; tests first (the arithmetic and units table, every state, the version round trip of the reset) |
| S1-Q | backend-dev (`Owns: finance`), backend-dev (`Owns: inventory`), in parallel | — | each adds its read-only total queries for D3 (taking an executor, **each one SQL statement**, setting no `statement_timeout`, each with its `EXPLAIN` on production-shaped data for the DBA, D10; inventory's current-harvest query as D3 spells it) (finance: accounts sum, titles open/overdue totals by kind and `due_until`, contracts open quantity by side, product and harvest, unsigned contracts count, harvest position totals and average prices per product, receiving capacity total and per product, the lousa in effect; inventory: stock sums by product, harvest and owner, the negative partner balances count, harvests by crop with periods), with a test that each agrees with its list or report route |
| S1-K | backend-dev (Integration, kernel) | — | `backend/crates/shared_kernel/src/events/party.rs`: `MemberRemoved` (D8), with its payload test |
| S1-P | backend-dev (`Owns: party`) | S1-K | `backend/crates/party/**`: `remove_member`, `remove_member_of`, `purge_member` and `purge_members_of` report the memberships that were still active; the usecases build one `MemberRemoved` envelope per such membership and pass them to the save they already call, in its transaction (D8); the rule in `docs/integration.md`, binding on a future staff termination (and correcting the docs that describe `remove_employee_access` as built); tests: a soft remove publishes one, a leave one, a user remove across two companies two, a purge after a soft remove none, and remove → re-add → purge of the old row leaves the re-added member's dashboard (and, with ADR 0029 S1-M, sessions) intact |
| S1-A | backend-dev (Integration) | S1-D, S1-Q, S1-K, S1-P | `backend/Cargo.toml` and `Cargo.lock` (`num-rational`, the new crate), `backend/app/**` (`dashboard::migrate` in `main.rs`, the port adapters on the evaluation's executor with their test, `DashboardCompanyData`, the mount, the caps of D7 (server-wide, member, company), the `REPEATABLE READ READ ONLY` evaluation transaction with its 20 s deadline, a savepoint per port call and its local `statement_timeout`, the subscriber registration (`UserPurged`, `CompanyPurged`, `MemberRemoved`), `NEVER_GRANTED`/catalog tests as needed), `assistant-operations.txt` (all seven `closed`), `backend/openapi.json`, `crates/data_export/docs/contents-and-format.md` and the `LEIA-ME.txt` text in `crates/data_export` (D8's `paineis` notes); the D9 gate output |
| S1-FE | frontend-dev (`Owns: dashboard`) + Integration for the home page | UX; MSW from the fragment at once; S1-A for the real API | `frontend/src/features/dashboard/**`, `frontend/src/app/(app)/painel/**` (`page.tsx`, `novo/`, `[card_id]/`); the integration task: `frontend/src/app/(app)/page.tsx`, `frontend/src/components/shared/home-redirect.tsx` (D11, who lands on the home), `frontend/src/lib/navigation.ts` and its tests ("Resumo" visible to every member, opening `/painel`), `src/lib/api/schema.ts` |
| S2 | backend-dev + frontend-dev | S1 released; the spec's S2 specified with the user | charts (a measure over time, or split by product or harvest). A chart over time needs values stored by day, which S1 never does: it comes back to the user as its own decision |
| S3 | after the user's go | S1 | the assistant builds and changes the member's cards with preview and confirmation (Q-7): the routes' classes and the MCP tools, an ADR delta |
| S4 | after the user's go | S1 | the company model: a dashboard the owner offers to members (Q-1, later); a new ADR |
| S5 | after the user's go | S3, S4 | ready-made dashboards by the assistant that a member uses as a base (the Addition); a new ADR |

**Order:** proposed ADR → reviews (Code Review, QA [Security], DBA) → S0, UX → S1-D and S1-Q in parallel → S1-A → backend-qa + Code Review → integrate → S1-FE → frontend-qa → QA [Security] on the whole → release.

## Validation expectations

- **dashboard:** the formula limits (depth, leaves, card count, size); the units table of D5 row by row; exact division (`(a ÷ 3) × 3 = a`), overflow → `too_large`, zero → `division_by_zero`, rounding per unit; each `format` applied once by the API (`integer`, `percent` of a ratio, on `value` and on `lines`); `percent` on a result with a unit is 422 at save and preview, and not for an unknown product; each `reason` code and `product_id` only with `no_board_price` and never for another company's id; preview by `card_id` (the stored card, 404 for one not in the layout, both or neither 422, counted in the caps); each state; a leaf without permission never computes the card; the version rules (0 then 1, stale 409, reset keeps the row and `GET` returns its version, a tab before the reset gets 409); suggestions only on an empty dashboard, only readable metrics and only the company's kind and modules (a farm gets no contracts to deliver or receive and no capacity, but may add `contracts_to_deliver` by hand), the expansion of 5 to 8 per product with no empty card, the cap of 24 with `meta.truncated`, a stale `version` is 409; `DELETE` with a stale `version` is 409; the current harvest per crop and type (one crop, several crops in a formula, none; a corn verão and a corn safrinha both current: two `lines` on a one-leaf card, a formula leaf without `season` is 422, with `season` one value; an untyped harvest in progress is its own line; `harvest` on a non-grain product is 422; a formula with one leaf at `no_current_harvest` is that state; the state precedence of D6; `lines` present means `ok`, `value` null); a failing source makes only its cards `failed`; `MemberRemoved` deletes the row once (a replayed event changes nothing) and leaves a row created after `removed_at`; the evaluator's zero-divisor check, the 10^36 clamp, checked rounding and percent, and the property test (D5); the catalog's empty `products` without `product:read` and `harvests` without `harvest:read`; another company's product and harvest ids at save and preview (accepted, `unavailable`, no product-dependent 422, no name); the 48-call cap (422); the audit's `personal_fields` for titles and labels; the purges; another member's row unreachable.
- **finance, inventory:** each new total query agrees with its list or report route on the same seed.
- **party:** each path of D8's table publishes `MemberRemoved` once per active membership it ends, built by the usecase and written by the save in the same transaction (a soft remove one, with `removed_at` = `deleted_at`; a leave one; a user remove with two companies two beside `UserRemoved`; a purge after a soft remove none; a purge of an active member one; user purge one per active membership); remove → re-add → purge of the old row publishes nothing and leaves the re-added member's dashboard; a rolled-back transaction publishes nothing.
- **app:** the adapters, each on the evaluation's transaction and never the pool, none changing `statement_timeout`; the caps (the server-wide cap, a third concurrent evaluation of a member or company waits, then 503; the `WARN` line); the evaluation's bounds (a fake source issuing two statements in one port call fails the adapter test; a slow source query is canceled at its statement timeout and fails only its cards, the next port call still answers; past the 20 s deadline the remaining cards are `failed` and the answer is 200; one snapshot for every card; the connection returned to the pool has no `statement_timeout` left); the export JSON (`paineis/<user_id>.json`) has no value, no name and only current members; the operations coverage; integration keys get 403.
- **frontend:** Avisos unchanged on top; who lands on the home (a card or a notice, else the redirect); empty state and suggestions; the editor's preview; every card state; the warning.
- **E2E:** a member builds "Saldo das contas − A pagar em aberto" and sees it after a reload; a member without `account:read` sees `no_permission` on that card.

## Consequences

- One new module, one table, seven routes, one small dependency (`num-rational`, gated).
- The source modules gain read-only total queries; their rules do not change.
- Values are always live and exact; the cost is bounded per member and company.
- A deadline and a `statement_timeout` local to each evaluation, a server-wide cap and a cap on port calls bound the dashboard's load without touching any other route, job or migration.

## Alignment with the spec

Aligned with the PO's rebuilt spec (`origin/agent/w198` @ e4c20bec, `docs/product/features/custom-dashboard.md`, with the user's answers of 2026-11-26 folded in, U-1 and U-2 included):
- **Catalog:** D3 maps the spec's S1 catalog row by row to metric ids, sources, permissions and kinds.
- **Suggestions** (AC-2, Q-A): the order is the spec's. Each one is added only when its metric is readable and **the company's modules and kind have it** (decided 2026-11-26): D6.
- **"Saldos negativos" is informational** (decided 2026-11-26): D3.
- **Current harvest per crop**, with none giving "Nenhuma safra em andamento" (Q-6, Q-C, AC-8a, decided 2026-11-26): D3 and D6 `harvests`. **Q-E** (decided 2026-11-26, one line per harvest in progress by crop and type; a formula names the product and the type): D3 `season`, D6 `lines`. **Untyped harvests** (most of production's): their own line on a card; in a formula, "Sem tipo" (`season: none`) is a type like the others and a current-harvest leaf always names its type (U-1 (a), decided 2026-11-26): D3.
- **A farm's "A entregar nas vendas"** is never suggested but may be added by hand (decided 2026-11-26): D3, D6.
- **#72's "Saldos negativos" home card is removed** (decided 2026-11-26, negative-producer-balance AC-7): "Avisos" (D11) shows only today's cards, none for negative balances; the count is only the informational `inventory.negative_count` card.
- **Who lands on the home** (Q-B (b), decided): D11.
- **A removed member's dashboard is deleted** (Q-D (a), decided, AC-22): D8, with the new `MemberRemoved` event (S1-K, S1-P), built by `party`'s usecases on **every** active → ended membership: a manager's removal, leaving, the user removing their account, and a purge of a member still active; binding on a future staff termination.
- **The spec's "Check for the Architect (AC-22)"** (e4c20bec): the user removing their own account publishes `MemberRemoved` per company (D8's table). `remove_employee_access` and the `EmployeeTerminated` subscriber are described in `party`'s docs but **do not exist in the code**; the rule binds them when the staff slice builds them, and S1-P corrects those docs. The PO may close the check.
- **Slices** follow the spec: S2 charts, S3 the assistant, S4 the company model, S5 ready-made dashboards. The lost ADR's S7 and S8 are not used.
- **Formats** (AC-7) and the **unit rules** (AC-11, including sc × R$/sc = R$): D5. **Per-card failure** (AC-6): D6 `failed`. **Texts** of AC-12, AC-14 and AC-16: D4, D6.
- **Limits the spec leaves to the Architect** (AC-4, AC-13, AC-18): 24 cards, titles of 1 to 60 characters, depth 5, 12 leaves, constants of up to 13 integer digits and 6 decimals, 2 evaluations at once per member and per company.
- **For the PO:** the spec's module line names `party` for "member removed". This is the new event of D8, the only change in `party`. ADR 0029 D9 also subscribes to it.
- **AC-2's expansion per grain product** (cards 5 to 8) and the 24-card stop match D6's table (spec e4c20bec).
- **A farm's "Posição da safra" is not a dashboard measure in S1** (U-2 (a), decided 2026-11-26): D3 offers the position and average-price metrics to `GrainMerchant` only. The spec's catalog row says the same (e4c20bec).

## Questions for the user

None open. U-1 and U-2 were decided on 2026-11-26 (Context).

The 2026-11-26 answers closed the spec's Q-A to Q-E and U-1, U-2; a removed member's dashboard is deleted, and charts over time belong to the spec's S2.
