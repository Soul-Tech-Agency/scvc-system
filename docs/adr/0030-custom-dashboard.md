# ADR 0030: Custom home dashboard (each member's own cards and charts)

**Status:** proposed (2026-11-26). **Rebuilt.** The first ADR 0030 (Prancheta, 2026-11-18/19, accepted at 04a5cbaf, deltas at 083d7273 and cbc5a5e3) was never pushed and is lost. This text rebuilds it from `docs/delivery/decisions.md` (2026-11-18 ~12:45, ~16:50; 2026-11-19 ~00:57), the board rows of 2026-11-18 16:40 to 2026-11-19 01:50, and the code on `port/cameras-service-contracts` @ c418fad7. Where the board names a finding of the lost reviews (Ferrolho N-1, N-2, L-3, I-5..I-7; Alicerce N1..N3; Bússola negative_count, PO-4), the decision that answers it is marked. Everything else is decided again here and needs a new review round (Code Review, QA [Security], Database Architect).
**Spec:** `docs/product/features/custom-dashboard.md` (backlog #80), rebuilt in parallel by the Product Owner (`agent/w198`). Aligned on: see "Alignment with the spec".
**Contract fragment:** [0030-custom-dashboard.openapi.yaml](0030-custom-dashboard.openapi.yaml).
**Base:** `port/cameras-service-contracts` (production lineage `build/first-round`). **Related:** ADR 0011 (contracts totals), ADR 0013 (negative balances), ADR 0004 (assistant classes), `backend/docs/events-and-queries.md` (ports), `backend/docs/gateways-and-audit.md`, `backend/docs/production-data.md` (stored JSON).

## Context

- **User request (2026-11-18 ~12:45):** a home-screen dashboard each user builds: cards and charts from the data they choose, combined with sum, subtraction, multiplication, division and fixed numbers.
- **User decisions (2026-11-18 ~16:50, "Concordo com tudo"):** Q-1 **each member builds their own** (a company-wide model later); Q-2 **today's home cards stay on top as "Avisos"**; Q-3 **adding different units is allowed, with a warning**; Q-5 a **new member starts empty, with "Começar com sugestões"**; Q-6 the **current harvest is the one whose period contains today**; Q-7 the **assistant builds cards in a later slice**; Q-8 **one dashboard per company** (per member). Addition: later, **ready-made dashboards created by the assistant** that a member uses as a base (spec S8).
- **User decisions (2026-11-19 ~00:57, "faça o que foi recomendado por você"):** **num-rational accepted** on the conditions of D5, with a `cargo deny`/`cargo audit` gate (D9); **card titles are personal data in the audit trail**, erased on the user's or the company's purge; the **company export includes the dashboards of current members (layout and titles, never values)**; Q-4 the first cards are the **PO's AC-2 suggestion list**. Rejected: the `rust_decimal` fallback; titles out of the audit or kept unprotected; dashboards out of the export.

Facts on the code (c418fad7):
- The home (`frontend/src/app/(app)/page.tsx`) shows `ContractsSummaryHome` (`features/finance/components/unsigned-contracts-card.tsx`): "Resumo" and "Precisa de atenção" with "Contratos sem via assinada" (`finance_contract_list`, `meta.total`), `IncompletePartnersCard` (`party_partner_list?incomplete=true`) and `ContractsTotalsCard` (`finance_contracts_totals`, default harvest). These are the "Avisos" of Q-2. `/inicio` is the employee's time clock and is not touched.
- No table holds per-user preferences or layouts. There is no `dashboard` module.
- Money is `i64` cents (`MONEY_CAP_CENTS` = 10^13); grain quantities are `i64` grams; weighing's weights are decimal strings in kg. `rust_decimal` is in the workspace; `num-rational` is not.
- Aggregates that exist: `GET /accounts` (balances), `GET /titles` (`meta.totals.open_amount`, `overdue_amount`), `GET /finance/reports/receiving-capacity`, `GET /finance/reports/contracts-totals` (by harvest and product, grams and cents), `GET /finance/reports/harvest-position`, `GET /stock-balances` (rows; `negative=true` + `meta.total` counts negatives), `GET /drying/reports/cost`, `GET /farming/reports/harvest`. Weighing and fiscal have no sums.
- Harvests live in `inventory` (`starts_on`, `ends_on`); `app` already has `InventoryHarvestCatalog`.
- Events: `UserPurged`, `CompanyPurged` (and the purge requests). There is **no** `MemberRemoved` event.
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
        { "metric": "finance.cash_balance" },
        { "metric": "finance.payable_open" }
      ] }
    }
  ]
}
```

- `kind`: `number` (S1); `bars` (S2: up to 8 `series`, each `{ label, formula }`, one bar each, no time axis).
- `title`: 1 to 60 characters, trimmed, no control or bidi characters (the kernel's text rules). **Personal data** (D8).
- `width`: 1, 2 or 3 columns of a 3-column grid on a wide screen; one column on a phone. The order of `cards` is the order on screen.
- `format`: `auto` (from the unit), `number`, `percent` (the value × 100 with "%"), `integer`.
- At most **24 cards**; the whole layout at most **32 KB** (the route's body limit, and a `CHECK`).

**Formula** (a tree, not a text to parse; the editor builds it with chips):
- leaf `{ "metric": "<id>", "params": { … } }` (D3) or `{ "const": "<decimal>" }` (up to 13 integer digits and 6 decimals, sign allowed);
- node `{ "op": "add" | "sub" | "mul" | "div", "args": [a, b] }` (`add` and `mul` take 2 to 8 args);
- at most **depth 5** and **12 leaves** per formula. Anything else: 422 `invalid` with the card's index and `field` (`cards/3/formula`).

**Version** (Alicerce N1): the row has `version` (starts at 1, +1 on every write, the reset included). `PUT` carries the `version` it read; a stale one is 409 `conflict` ("O painel foi alterado em outra tela. Recarregue para ver a versão atual."). A member with no row reads `{ version: 0, cards: [] }`; the first `PUT` must send `version: 0`. The reset (`DELETE`) keeps the row with `cards: []` and a new version, and **`GET` returns that stored version**, so a tab that read before the reset gets 409 on its next save (round-trip test).

## D3. The metric catalog and its ports

A **metric** is a named number the member may put in a formula. Its definition lives in `dashboard` (`application/catalog.rs`): id, pt-BR name, unit, the parameters it takes, the source permission, and the port call. The **catalog route** returns only the metrics the caller may read and whose module the company's kind serves (`GET /dashboard/catalog`).

S1 catalog (the PO's AC-2 list decides which of them are the suggestions; the names are the Designer's):

| Metric id | Name (provisional) | Unit | Params | Permission | Source |
|---|---|---|---|---|---|
| `finance.cash_balance` | Saldo em contas | R$ | — | `account:read` | sum of the accounts' balances |
| `finance.receivable_open` / `finance.payable_open` | A receber / A pagar (em aberto) | R$ | — | `title:read` | `open_amount` of receivable / payable titles |
| `finance.receivable_overdue` / `finance.payable_overdue` | A receber / A pagar (vencido) | R$ | — | `title:read` | `overdue_amount` |
| `finance.receiving_capacity` | Capacidade de recebimento | R$ | — | `receiving_capacity:read` | `capacity` |
| `finance.contracts_open_quantity` | Contratos em aberto (quantidade) | kg / sc / t | `side` (purchase, sale), `product_id`, `harvest` | `contract:read` | contracts totals, open quantity |
| `finance.contracts_open_value` | Contratos em aberto (valor) | R$ | `side`, `product_id`, `harvest` | `contract:read` | contracts totals, open priced value |
| `finance.contracts_average_price` | Preço médio dos contratos (PO-4) | R$/sc | `side`, `product_id`, `harvest` | `contract:read` | priced value ÷ priced quantity in sacks |
| `inventory.company_stock` | Estoque próprio | kg / sc / t | `product_id`, `harvest` | `stock_balance:read` | company-stock balances |
| `inventory.partner_stock` | Grãos de terceiros | kg / sc / t | `product_id`, `harvest` | `stock_balance:read` | partners' balances |
| `inventory.negative_count` | Saldos negativos (quantidade) (Bússola) | count | — (company-wide) | `stock_balance:read` | count of negative partner balances |

- **Units of quantity:** the member picks `kg`, `sc` (60 kg) or `t` on the leaf (`params.unit`); the value is converted from grams exactly (rational).
- **`harvest`:** `current` (Q-6: the harvest whose period contains today in Brasília; none: the card shows "Sem safra atual"), or a harvest id. With several harvests containing today, the one that started last, then the smallest id.
- **Products are never added inside a metric** (ADR 0011): a quantity metric requires `product_id`. The member may add two products in a formula; the units warning (D5) applies only to different units, not to different products.
- **Ports** (in `dashboard/application/ports/`), one per source module, each taking the `company_id`, the member's needs and returning plain numbers: `FinanceFigures` (accounts, titles totals, receiving capacity, contracts totals), `StockFigures` (company and partner stock by product and harvest, negative count), `HarvestCalendar` (the current harvest). `app` implements them with adapters calling `finance::…`, `inventory::…` queries. Where a query that returns only the total does not exist (the title totals and the stock sums are inside list usecases today), the source module adds a **read-only query** returning the total, built from the same SQL its list route uses, with a test that both agree. These additions are listed per slice (D10).
- The **permission check is in `dashboard`**, on the member's `Actor`, before any port call (D4). The source queries are pool queries without an actor, as every port.
- S3 adds drying (received, dried, cost by period), farming (harvest comparison totals), the harvest position totals, and a weighing sum if the PO asks for it (weighing has no sum query today). A `period` parameter (`this_month`, `last_month`, `current_harvest`, `last_30_days`, or `from`/`to`) arrives with them.

## D4. Permissions and isolation

- **Editing one's own dashboard needs no permission**: every member of the company has one (Q-1). Nobody reads or writes another member's dashboard, the owner included; the routes have no user id.
- **Every leaf is checked** at evaluation with the metric's permission on the member's `Actor` in that company (an owner has every permission). A leaf without it makes the card `no_permission` ("Você não tem acesso a {fonte}.") and **no value or partial value is computed or sent** for that card. A lost permission shows on the next read; the stored card stays.
- **Saving** accepts a metric the member cannot read (the card shows `no_permission`), so a permission given later fills it. The catalog only offers readable ones.
- **Payroll and Folha** data are not in the catalog. Salaries never enter a metric until the user decides otherwise.
- **Company kind:** a metric of a module the company's kind does not serve is absent from the catalog and answers `unavailable` at evaluation.
- **Isolation:** every query filters `company_id` (from `X-Company-Id`) and `user_id` (from the session); a param id (`product_id`, `harvest`) of another company makes the leaf `unavailable` ("Produto ou safra não encontrado."), the same answer as a removed one.
- **Integration keys** get 403 on every dashboard route (it is a person's screen). **The assistant:** every route is `closed` in `assistant-operations.txt` until the assistant slice (Q-7).

## D5. Arithmetic: exact rationals with `num-rational`

Values are evaluated as **`num_rational::Ratio<i128>`**: cents, grams and constants are exact integers or decimals turned into ratios; `div` is exact; rounding happens **only once, at the answer**. `rust_decimal` was considered and rejected by the user (2026-11-19): its division rounds at 28 digits, so `(a ÷ b) × b` may differ from `a` and a formula's result depends on its shape.

**Conditions of the acceptance** (the user accepted on these):
1. `num-rational` with `default-features = false` (no `num-bigint`, no `serde`, no `rand`), only `std`; it brings `num-integer` and `num-traits` (MIT/Apache-2.0). Declared once in `[workspace.dependencies]`, used only by `dashboard`.
2. **Checked operations only** (`checked_add`, `checked_sub`, `checked_mul`, `checked_div`); any overflow makes the card `too_large` ("Valor grande demais para mostrar."). Inputs are bounded (money under 10^13 cents, constants under 10^13, 12 leaves), so overflow needs an absurd formula, never a real one.
3. **Division by zero** makes the card `division_by_zero` ("Divisão por zero."), never a panic.
4. **The answer** is a decimal string rounded half away from zero: 2 decimals for R$ and R$/sc, 3 for kg/sc/t, 0 for counts, 4 for unitless (so `percent` shows 2), with the full-precision string kept out of the answer.
5. The dependency passes the `cargo deny` and `cargo audit` gate (D9) before S1 merges, and on every later update.

**Units** (Q-3, PO-4). Each leaf has a unit; the result's unit follows:
- `add`/`sub` of the same unit keeps it; of **different units is allowed**, gives a unitless result and the warning `mixed_units` ("Esta conta soma unidades diferentes.");
- `mul` or `div` by a unitless value (a constant, a count) keeps the unit;
- R$ ÷ sc gives **R$/sc**, R$ ÷ kg gives R$/kg, R$ ÷ t gives R$/t; the same unit ÷ the same unit gives unitless (a ratio, shown well as `percent`);
- anything else gives unitless with the warning `unknown_unit` ("Não sei a unidade deste resultado.").

## D6. Routes (contract: the OpenAPI fragment)

| Route | operationId | What |
|---|---|---|
| `GET /dashboard` | `dashboard_get` | the member's layout and version (`version: 0, cards: []` without a row) |
| `PUT /dashboard` | `dashboard_put` | replaces the layout, with `version`; validates D2; 200 with the new version |
| `DELETE /dashboard` | `dashboard_reset` | empties the layout (keeps the row, new version) |
| `POST /dashboard/suggestions` | `dashboard_suggest` | Q-5: fills an **empty** dashboard with the AC-2 suggestions the member can read, with `version`; a dashboard with cards is 409 `dashboard_not_empty` |
| `GET /dashboard/catalog` | `dashboard_catalog` | the readable metrics with names, units, params, and the company's products and harvests to choose from (ids and names only) |
| `GET /dashboard/values` | `dashboard_values` | evaluates every stored card: `{ version, cards: [ { id, state, value, unit, warnings, harvest } ] }` |
| `POST /dashboard/preview` | `dashboard_preview` | evaluates one unsaved card from the editor (the same answer for one card); stores nothing |

- `state`: `ok`, `no_permission`, `unavailable`, `division_by_zero`, `too_large`, `no_current_harvest`. `value` is present only with `ok`.
- `harvest` (when a leaf used `current`): `{ id, name }` of the harvest used, so the card can say which.
- Body limit 32 KB on `PUT` and `POST /dashboard/preview`; unknown fields 400, as elsewhere.
- No route returns another member's data.

## D7. Bounded evaluation (Ferrolho N-1, N-2, I-5..I-7)

- **One evaluation** dedupes identical leaves (same metric and params) and calls each port at most once; the calls of one evaluation run one after the other on one connection, never in parallel.
- **Caps** (N-2): at most **2 evaluations at once per member and 2 per company** (`values` and `preview` both count). A request waits up to 3 s for a slot, then 503 `busy` ("O painel está ocupado. Tente de novo em instantes."); the frontend retries once after 2 s. Each `busy` writes a `WARN` "dashboard busy" with the company id and the cap that was hit (the alert to watch), never titles or values.
- **Statement timeout** (N-1): `app` sets `statement_timeout = '30s'` for every connection in the pool's `after_connect`. Jobs, migrations and repositories that already need longer set it per transaction (`set_config('statement_timeout', …, true)`, as some already do). **Check item for S1-A, with DevOps:** list every job and migration that can run longer than 30 s in production (the export, the audit partitions, the retention jobs, the fiscal snapshot replay) and confirm each sets its own value before the global one ships. A canceled statement maps to the kernel's contention error, so the card answers `busy`.
- **Timing log** (N-1): one `INFO` line per evaluation, `dashboard evaluated`, with the number of cards, of distinct leaves and the duration; every 15 minutes a line with p50, p95 and p99 of the window. No titles, ids of cards or values (I-5).
- **No cache** in S1: every read is live. A cache is decided only if the p95 shows a need.

## D8. Audit, personal data, purge and export

- **Audit** (L-3, decided 2026-11-19): `PUT`, `DELETE` and `POST /dashboard/suggestions` write `ActionPerformed` `dashboard.dashboard.update` / `.reset` / `.suggest`, subject the dashboard (with the member's user id as a second subject), `before`/`after` with the cards' ids, kinds, metric ids, params and **titles**; every title is listed in `personal_fields` (`/cards/{i}/title`, and `/cards/{i}/series/{j}/label` for a bar label). The constants and metric ids are not personal. The audit's existing erasure on the user's and the company's purge removes the titles; **S1 adds a test** that a `UserPurged` leaves no title of that user in the audit, and so for `CompanyPurged`.
- **Reads** (`GET`, `values`, `preview`, `catalog`) are not audited.
- **Purge:** `dashboard` subscribes to `UserPurged` (delete every row of that user, all companies) and `CompanyPurged` (delete every row of the company). Idempotent, inbox as every subscriber.
- **A member who leaves:** there is no `MemberRemoved` event today. The row is kept (a member who comes back finds it), is never exported (only current members, below), and goes at the user's or the company's purge. See Q-1.
- **Export** (decided 2026-11-19): a `DashboardCompanyData` adapter (`app/src/adapters/dashboard_company_data.rs`, folder `paineis`) writes one JSON per **current member** with a dashboard: the member's name, the layout (cards, titles, formulas, params) and `updated_at`; **never a value**. Current members come from `party::find_member_contacts`.
- **Logs:** never a title, a label or a value.

## D9. Dependency gate

Before S1 merges and on every update of the dependency tree:
- `cargo deny check` with `backend/deny.toml` (licenses: `num-rational`, `num-integer`, `num-traits` are MIT/Apache-2.0, already allowed if `num-traits` is in the tree; bans and sources);
- `cargo audit` with `backend/.cargo/audit.toml`: no advisory on the three crates.

S1-A runs both and puts their output in its report; QA [Security] checks it. The `statement_timeout` check item of D7 is part of the same gate.

## D10. Migrations outline (for the Database Architect)

`backend/crates/dashboard/migrations/`, its own history table, run by `app` as every module. New schema only.

```sql
CREATE SCHEMA dashboard;

CREATE TABLE dashboard.dashboards (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    user_id UUID NOT NULL,
    version INTEGER NOT NULL CONSTRAINT dashboards_version_positive CHECK (version >= 1),
    layout_schema SMALLINT NOT NULL CONSTRAINT dashboards_layout_schema_known CHECK (layout_schema = 1),
    layout JSONB NOT NULL CONSTRAINT dashboards_layout_object CHECK (jsonb_typeof(layout) = 'object'),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT dashboards_layout_size CHECK (octet_length(layout::text) <= 32768),
    CONSTRAINT dashboards_member_key UNIQUE (company_id, user_id)
);

CREATE INDEX dashboards_user_idx ON dashboard.dashboards (user_id);
```

- `PUT`: `INSERT … ON CONFLICT (company_id, user_id) DO UPDATE … WHERE dashboards.version = $sent` for `version ≥ 1`; `INSERT … ON CONFLICT DO NOTHING` for `version = 0`; no row changed is 409.
- The export and the company purge use `dashboards_member_key` (leading `company_id`); the user purge uses `dashboards_user_idx`.
- The source modules' new total queries (D3) use their list routes' indexes; the DBA checks each query plan in S1-A.

## D11. The frontend

- The home becomes: **"Avisos"** on top (today's `ContractsSummaryHome` cards as they are, Q-2), then **"Meu painel"** with the member's cards (`GET /dashboard` + `GET /dashboard/values`).
- Empty dashboard: the empty state with **"Começar com sugestões"** (`POST /dashboard/suggestions`) and "Adicionar card" (Q-5).
- The editor (a dialog): title, kind, width, format, and the formula built with chips (metric, number, operator), with the live result from `POST /dashboard/preview` and the warnings of D5.
- Card states (D6) each have a text and no value. The units warning is an icon with its text on the card.
- Files: `frontend/src/features/dashboard/**`, the home page `frontend/src/app/(app)/page.tsx` (shared: the integration task), `schema.ts` regenerated.

## D12. Slices and file ownership

One writer per file. `backend-qa` and Code Review on each backend merge; QA [Security] on the whole of each slice.

| Slice | Owner | Depends on | Files |
|---|---|---|---|
| S0 | product-owner | this ADR | the spec's ACs aligned with D2–D8 (AC-2's suggestion list with metric ids); `crates/dashboard/CLAUDE.md` and its `docs/` written by the dev with the rules here |
| DBA | Database Architect | this ADR | review of D10 and of the source total queries (D3) |
| UX | ux-ui-designer | S0 | `frontend/docs/design/**`: "Meu painel", the editor and its chips, the card states and warnings, the metric names |
| S1-D | backend-dev (`Owns: dashboard`, new crate) | DBA | `backend/crates/dashboard/**`: D2 validation, D3 catalog and ports with fakes, D4, D5 evaluator, D6 routes, D7 dedupe, D8 audit and subscribers, D10 migration; tests first (the arithmetic and units table, every state, the version round trip of the reset) |
| S1-Q | backend-dev (`Owns: finance`), backend-dev (`Owns: inventory`), in parallel | — | each adds its read-only total queries for D3 (finance: accounts sum, titles open/overdue totals by kind, receiving capacity, contracts totals by side/product/harvest; inventory: company and partner stock sums by product and harvest, negative partner balances count, current harvest), with a test that each agrees with its list route |
| S1-A | backend-dev (Integration) | S1-D, S1-Q | `backend/Cargo.toml` and `Cargo.lock` (`num-rational`, the new crate), `backend/app/**` (the port adapters, `DashboardCompanyData`, the mount, the caps of D7, `after_connect` with the check item, the subscriber registration, `NEVER_GRANTED`/catalog tests as needed), `assistant-operations.txt` (all seven `closed`), `backend/openapi.json`, `crates/data_export/docs/contents-and-format.md`; the D9 gate output |
| S1-FE | frontend-dev (`Owns: dashboard`) + Integration for the home page | UX; MSW from the fragment at once; S1-A for the real API | `frontend/src/features/dashboard/**`; the integration task: `frontend/src/app/(app)/page.tsx`, `src/lib/api/schema.ts` |
| S2 | backend-dev + frontend-dev | S1 released | `bars` cards (D2) |
| S3 | backend-dev (sources) + Integration | S1 released | drying, farming, harvest position metrics and the `period` parameter (D3) |
| S7 | after the user's go | S1 | the assistant builds cards (Q-7): the routes' classes and the MCP tools, a new ADR delta |
| S8 | after the user's go | S7 | ready-made dashboards by the assistant that a member copies as a base; with the company model of Q-1, a new ADR |

**Order:** proposed ADR → reviews (Code Review, QA [Security], DBA) → S0, UX → S1-D and S1-Q in parallel → S1-A → backend-qa + Code Review → integrate → S1-FE → frontend-qa → QA [Security] on the whole → release.

## Validation expectations

- **dashboard:** the formula limits (depth, leaves, card count, size); the units table of D5 row by row; exact division (`(a ÷ 3) × 3 = a`), overflow → `too_large`, zero → `division_by_zero`, rounding per unit; each state; a leaf without permission never computes the card; the version rules (0 then 1, stale 409, reset keeps the row and `GET` returns its version, a tab before the reset gets 409); suggestions only on an empty dashboard and only readable metrics; the audit's `personal_fields` for titles and labels; the purges; another member's row unreachable.
- **finance, inventory:** each new total query agrees with its list route on the same seed.
- **app:** the adapters; the caps (third concurrent evaluation waits, then 503; the `WARN` line); the `after_connect` timeout and the check item list; the export JSON has no value and only current members; the operations coverage; integration keys get 403.
- **frontend:** Avisos unchanged on top; empty state and suggestions; the editor's preview; every card state; the warning.
- **E2E:** a member builds "Saldo em contas − A pagar (em aberto)" and sees it after a reload; a member without `account:read` sees `no_permission` on that card.

## Consequences

- One new module, one table, seven routes, one small dependency (`num-rational`, gated).
- The source modules gain read-only total queries; their rules do not change.
- Values are always live and exact; the cost is bounded per member and company.
- A global `statement_timeout` protects every route, at the cost of checking the long jobs first.

## Alignment with the spec

The PO's rebuilt spec was not on `origin/agent/w198` when this ADR was written. Points the spec must carry, or tell me where it differs: the S1 metric list of D3 against AC-2's suggestions; the card limits (24 cards, 60-character titles, depth 5, 12 leaves); `bars` in S2 and no time-series chart; the slice numbers S7 and S8; the kept row of a member who left (Q-1).

## Questions for the user

- **Q-1.** When a member leaves the company, their dashboard is kept (they find it if they come back), never exported, and deleted when the user or the company is purged. Recommendation: keep, as described. The alternative is deleting it when the member leaves, which needs a new "member removed" event in `party`.
- **Q-2.** Charts over time (a line by month) need the values stored day by day, which the system does not do today. Recommendation: S2 brings bar charts comparing several values now; charts over time wait for a separate decision.
