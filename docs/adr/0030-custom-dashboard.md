# ADR 0030: Custom home dashboard (each member's own cards and charts)

**Status:** **accepted (user approval 2026-11-26)**, at the revision the reviewers (Code Review, QA [Security], Database Architect) approved, d78fb16f, with the round-3 wording of 01b84146. Proposed 2026-11-26. **Rebuilt.** The first ADR 0030 (Prancheta, 2026-11-18/19, accepted at 04a5cbaf, deltas at 083d7273 and cbc5a5e3) was never pushed and is lost. This text rebuilds it from `docs/delivery/decisions.md` (2026-11-18 ~12:45, ~16:50; 2026-11-19 ~00:57), the board rows of 2026-11-18 16:40 to 2026-11-19 01:50, and the code on `port/cameras-service-contracts` @ c418fad7. Where the board names a finding of the lost reviews (Ferrolho N-1, N-2, L-3, I-5..I-7; Alicerce N1..N3; Bússola negative_count, PO-4), the decision that answers it is marked. Everything else is decided again here and needs a new review round (Code Review, QA [Security], Database Architect).
- **Delta 1 (2026-11-26, review round 1):** the Database Architect's findings H1..H3, M1..M4, L1, L3..L5 and QA [Security]'s M-1, L-1..L-5, I-1. Each fix is marked where it lands ("DBA M3", "security L-4"). DBA M3 and security M-1 are folded together in D7.
- **Delta 2 (2026-11-26, review round 2: Code Review approved, Security and DBA changes requested; all three approved at d78fb16f, with the wording of round 3 folded: the events built by the usecases, one clock):** `MemberRemoved` is recorded by the `Company` aggregate on an **active → ended** membership only (DBA and security, high: the soft removals were missed and a purge after a soft removal published a second event): Context, D8, S1-P; each source query is one statement, so the evaluation's deadline holds inside a port call (security D-L-1, D7, S1-Q); aligned with the spec at `origin/agent/w198` @ e4c20bec.
- **Delta 3 (2026-11-26 night, after acceptance; additive, no user decision changed):** the designer's API questions on #80 (`origin/agent/ux80`, `frontend/docs/design/screens/dashboard/`). Q-H3: `POST /dashboard/preview` also takes a stored card by `card_id` (D6). Q-H5: the API applies the card's `format`; the client only localizes (D5 condition 4). Q-H6: `CardValue.reason` for `unavailable` and `failed` (D6). Q-H2: the editor is a page (D11). Q-H1: `/painel` always renders the page, `/` alone redirects (D11). **Re-check:** Code Review on D5 condition 4 and D6 (approved at 41b0f042; its four low notes folded: the `values` shape with `reason` in D6, the formats in D2, S1-FE's files in D12, and `/` in D11).
- **Delta 4 (2026-12-24, drift check on main @ 566c6b52; additive, no user decision changed):** the facts were checked again on `main`, and each change is marked "Delta 4" where it lands. **Formula depth:** the board's open item "formula depth (Architect)" is resolved: the design allows 5 levels of groups, and the tree depth goes to 12 counting the leaf (D2, fragment). The spec's AC-13 leaves this limit to the Architect. Also: the base and the facts (Context); D3's source queries take the evaluation's connection, which removes D3's clash with D7; grain is `category = grain`, own units convert exactly, and existing queries are reused (D3); the kernel's `contention` and the `upload_limit` gate pattern are named (D7); a fifth path that cannot end a membership is listed, and S1-P's party docs task changes (D8); the export is paged (D8); D9's feature flags and gate; the order in `migrate()` (D10); S1-D adds its own workspace lines, S1-K also edits `events/mod.rs` (D12); the redirect's catalog gate (D11). Nothing of #80, #88 or ADR 0029 is built on main: no `dashboard` crate, no `MemberRemoved`, no `num-rational`.
- **Delta 5 (2026-12-24, charts, S2; proposed; accepted in review on 2026-12-24 by the Database Architect, the screens and, for the figures, Code Review, whose text changes are folded in):** the design of the whole S2 is the new section D13, which answers the spec's 13 points for the Architect. It takes C-1 to C-7 as decided. It corrects the S2 row of D12, and marks in D2, D6, D7 and D8 what D13 changes. S1's cards, routes and values do not change. Nothing of S2 is built.
- **Delta 6 (2026-12-25, the new model; proposed, not reviewed):** the grid, the sizes, the typed formula, functions, and a card used in another, for [custom-dashboard-grid](../product/features/custom-dashboard-grid.md): the new section D14. It replaces D11's empty start, its 3-column grid and its editor page, and marks in D2, D5, D6, D11, D12 and D13 what changes. No migration. The user's answers D-1 to D-4 are awaited; each is marked in D14.
- **Delta 7 (2026-12-27, own charts, S2c; proposed; security and database review of 2026-12-27 folded in):** "Monte o seu gráfico" and "Personalizar", in the new section D15, on what G10 and S2d built since. It keeps D13's stored form, answer and formula by month, and **drops the migration of D13.6**, so S2c has a way back. It adds six figures to D13.9, lists the figures by month apart in the catalog, gives each member one chart at a time instead of two, and marks D12 and D13 where they change. Three questions for the user in D15.13.
**Spec:** `docs/product/features/custom-dashboard.md` (backlog #80), rebuilt in parallel by the Product Owner (`agent/w198`). Aligned with `origin/agent/w198` @ e4c20bec (U-1, U-2, AC-2's expansion, AC-8b) and the user's answers of 2026-11-26: see "Alignment with the spec".
**Contract fragment:** [0030-custom-dashboard.openapi.yaml](0030-custom-dashboard.openapi.yaml).
**Base:** `port/cameras-service-contracts` (production lineage `build/first-round`); since Delta 4, `main` @ 566c6b52, which holds that lineage. **Related:** ADR 0011 (contracts totals), ADR 0013 (negative balances), ADR 0004 (assistant classes), `backend/docs/events-and-queries.md` (ports), `backend/docs/gateways-and-audit.md`, `backend/docs/production-data.md` (stored JSON).

## Context

- **User request (2026-11-18 ~12:45):** a home-screen dashboard each user builds: cards and charts from the data they choose, combined with sum, subtraction, multiplication, division and fixed numbers.
- **User decisions (2026-11-18 ~16:50, "Concordo com tudo"):** Q-1 **each member builds their own** (a company-wide model later); Q-2 **today's home cards stay on top as "Avisos"**; Q-3 **adding different units is allowed, with a warning**; Q-5 a **new member starts empty, with "Começar com sugestões"**; Q-6 the **current harvest is the one whose period contains today**; Q-7 the **assistant builds cards in a later slice**; Q-8 **one dashboard per company** (per member). Addition: later, **ready-made dashboards created by the assistant** that a member uses as a base (spec S5; the lost version numbered it S8).
- **User decisions (2026-11-19 ~00:57, "faça o que foi recomendado por você"):** **num-rational accepted** on the conditions of D5, with a `cargo deny`/`cargo audit` gate (D9); **card titles are personal data in the audit trail**, erased on the user's or the company's purge; the **company export includes the dashboards of current members (layout and titles, never values)**; Q-4 the first cards are the **PO's AC-2 suggestion list**. Rejected: the `rust_decimal` fallback; titles out of the audit or kept unprotected; dashboards out of the export.
- **User answers (2026-11-26, relayed by the Maestro; spec Q-A to Q-D):** the suggested cards **depend on the company's modules** (a farm gets no "Contratos: a entregar / a receber" and no receiving capacity); "Saldos negativos" is **informational, not an alert**; the current harvest is **per crop**, overlapping harvests are normal, and a crop with none shows "nenhuma safra em andamento"; the home is for **whoever has a card or a notice**; a member's **dashboard is deleted when the member is removed**. Later the same day (spec Q-E and a note): the current harvest is **one line per harvest in progress, by crop and type**; a farm may still add "Contratos: a entregar" **by hand** from the catalog; #72's "Saldos negativos" alert card is **removed from the home** (only this dashboard's informational card remains). Later still (U-1 (a), U-2 (a)): **"Sem tipo" counts as a harvest type**, so a formula's "safra atual" measure always names the type and "Sem tipo" is one of the choices; a farm's **"Posição da safra" is not a dashboard measure in S1**. Rejected: (U-1 (b)) asking the type only when the crop has more than one harvest in progress, with a `season_required` card state when a second one starts later; (U-2) a farm's read-only position (#58) as a dashboard measure in S1.

Facts on the code (c418fad7; checked again on `main` @ 566c6b52 on 2026-12-24, Delta 4: they still hold, with the additions marked below):
- The home (`frontend/src/app/(app)/page.tsx`) shows `ContractsSummaryHome` (`features/finance/components/unsigned-contracts-card.tsx`): "Resumo" and "Precisa de atenção" with "Contratos sem via assinada" (`finance_contract_list`, `meta.total`), `IncompletePartnersCard` (`party_partner_list?incomplete=true`) and `ContractsTotalsCard` (`finance_contracts_totals`, default harvest). These are the "Avisos" of Q-2. `/inicio` is the employee's time clock and is not touched.
- No table holds per-user preferences or layouts. There is no `dashboard` module.
- Money is `i64` cents (`MONEY_CAP_CENTS` = 10^13); grain quantities are `i64` grams; weighing's weights are decimal strings in kg. `rust_decimal` is in the workspace; `num-rational` is not. **Delta 4:** `num-integer` 0.1.47 and `num-traits` 0.2.19 are already in `Cargo.lock`. A grain product is `category = grain`, and its crop is its sub-item (`subcategory`). A `Seed` product also carries a crop but is not kept per harvest, and a residue product (quirera, ADR 0046 R7.6) is never `Grain`. `Liter` is kept in mL and `Unit` in units.
- Aggregates that exist: `GET /accounts` (balances), `GET /titles` (`meta.totals.open_amount`, `overdue_amount`), `GET /finance/reports/receiving-capacity`, `GET /finance/reports/contracts-totals` (by harvest and product, grams and cents), `GET /finance/reports/harvest-position`, `GET /stock-balances` (rows; `negative=true` + `meta.total` counts negatives), `GET /drying/reports/cost`, `GET /farming/reports/harvest`. Weighing and fiscal have no sums. **Delta 4:** these public queries already exist and take a pool: `inventory::find_products`, `find_harvests_on` (a product and a date → the harvests of its crop containing it), `find_negative_partner_balances` (the rows, not a count), and `finance::find_board_prices_in_effect`.
- Harvests live in `inventory` (`starts_on`, `ends_on`); `app` already has `InventoryHarvestCatalog`. **`inventory.harvests.season` is nullable in production** (`20261026120000_add_harvest_season`), and most existing harvests have no type: the overlap exclusion uses `COALESCE(season, '')`, so two untyped harvests of a crop count as the same type and never overlap, while an untyped one may overlap a typed one.
- Events: `UserPurged`, `CompanyPurged` (and the purge requests). There is **no** `MemberRemoved` event. Four paths in `party` end a membership today, and none publishes a per-membership event: member `remove` (also a member leaving the company) and member purge (`ActionPerformed` only); user `remove` (a user removing their own account), which removes every membership and publishes only `UserRemoved`; and user purge, which publishes `UserPurged`. Member `remove`, a member leaving and user `remove` are **soft**: `Company::remove_member` / `remove_member_of` call `Member::remove()`, which only sets `deleted_at` (`enterprise/entities/company.rs`, `member.rs`), persisted by the upsert in the repository's `write_members` (`ON CONFLICT (id) DO UPDATE SET … deleted_at = EXCLUDED.deleted_at`). Only member purge and user purge (`purge_member`, `purge_members_of`) drop the row, which the save's `DELETE FROM party.members WHERE company_id = ANY($1) AND NOT (id = ANY($2))` removes; a purge may drop a row already soft-removed. A member added back gets a new row. **`remove_employee_access` and an `EmployeeTerminated` subscriber exist only in docs, not in the code** (security L-4): no staff termination ends a membership today. **Delta 4:** the paths are unchanged on `main`. There is a fifth path, user `purge_unconfirmed`, but it cannot end a membership: it deletes only an unconfirmed user, and `party.members.user_id` references `party.users` without cascade. `party`'s docs already describe `remove_employee_access` as "not built yet, backlog #88", publishing `MemberRemoved` (`docs/companies-and-members.md`, `docs/integration.md`).
- Export: `data_export::CompanyDataSource`, one adapter per module in `app/src/adapters/*_company_data.rs`. **Delta 4:** it is paged: `files(company_id, page) -> ExportBatch { entries, has_more }`.
- The pool (`app/src/main.rs` `connect`) has no `after_connect` and no global `statement_timeout`; a few repositories set it per transaction. **Delta 4:** the pool has 20 connections by default and at least 10 (`DATABASE_MAX_CONNECTIONS`); the route timeout is 30 s by default (`middleware/timeout.rs`). `shared_kernel::postgres::contention` (ADR 0031 D4) maps a canceled statement (57014) to `RepositoryError::Conflict("contention")`. `app/src/middleware/upload_limit.rs` caps uploads with a server-wide `Semaphore` plus per-caller and per-company counts, and answers 503 `busy`. There is no shared read gate: finance's `REPEATABLE READ` pages (ADR 0045) stay in that module, and `period_lock` is for writers only.
- `backend/deny.toml` and `backend/.cargo/audit.toml` exist. **Delta 4:** `audit.toml` does not carry the chrono advisories (RUSTSEC-2026-0543 and 0555) that `deny.toml` ignores (accepted by the user on 2026-12-16), so a plain `cargo audit` reports them on `main` whatever the dashboard does. Syncing the two files belongs to the #87 integration.
- **Delta 4:** the workspace's `members` is an explicit list; a new crate's slice adds its own workspace lines (precedent: monitoring S1-M, d694bab6).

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

- `kind`: `number` (S1). Charts are S2 (spec S2, "specified with the user after S1"). This layout leaves room for a `chart` kind with `series` (each `{ label, formula }`), whose labels are personal like titles (D8). **Delta 5:** D13.2 defines it.
- `title`: 1 to 60 characters, trimmed, no control or bidi characters (the kernel's text rules). **Personal data** (D8).
- `width`: 1, 2 or 3 columns of a 3-column grid on a wide screen; one column on a phone. The order of `cards` is the order on screen. **Delta 6:** replaced by the grid for a card with a place; still written and read (D14.1).
- `format` (Delta 3, Code Review lows): the API applies it (D5 condition 4); what the screen shows:
  - `auto`: the value rounded per unit, **with its unit** ("R$ 1.234,56", "1.234,56 sc");
  - `number`: the same rounding as `auto`, **without the unit** (the digits only); not an alias, it only hides the unit;
  - `integer`: 0 decimals, **with its unit**; accepted on any unit;
  - `percent`: the value × 100 with 2 decimals and " %", **no other unit**. Accepted **only on a unitless result** (a ratio of the same unit, a count, a constant, or a mix with the `mixed_units` warning). On a result with a unit (R$, R$/sc, sc, kg, t, a product's own unit) it is refused at save and preview with 422 `invalid`, `field` `cards/3/format` ("Use porcentagem só em uma divisão entre valores da mesma unidade.", text for the designer). A leaf whose product is unknown or of another company has no known unit, so no 422 is raised for it (D4, security L-2); the card answers `unavailable`.
- At most **24 cards**; the whole layout at most **32 KB** (the route's body limit, and a `CHECK`).

**Formula** (a tree, not a text to parse; the editor builds it with chips):
- leaf `{ "metric": "<id>", "params": { … } }` (D3) or `{ "const": "<decimal>" }` (up to 13 integer digits and 6 decimals, sign allowed);
- node `{ "op": "add" | "sub" | "mul" | "div", "args": [a, b] }` (`add` and `mul` take 2 to 8 args);
- at most **12 leaves** per formula and a depth of at most **12**, counting the leaf (Delta 4; it was "depth 5"). Every node takes 2 or more args, so any tree with 12 leaves meets the depth limit. The depth check stays as a guard, enforced while parsing, before recursion goes deeper. A tree depth of 5 would refuse formulas the editor allows: one pair of parentheses becomes up to four nodes (`sub` → `add` → `div` → `mul`). The screen has no limit of its own on parentheses since the typed formula (`frontend/docs/design/screens/dashboard/formula-bar.md`). Anything else: 422 `invalid` with the card's index and `field` (`cards/3/formula`). **Delta 6:** the tree stays; the screen writes it from typed text (D14.2), functions and the reference to a card are new nodes (D14.3, D14.4), and the depth goes to 24.

**Version** (Alicerce N1): the row has `version` (starts at 1, +1 on every write, the reset included). `PUT` carries the `version` it read; a stale one is 409 `conflict` ("O dashboard foi alterado em outra tela. Recarregue para ver a versão atual."). A member with no row reads `{ version: 0, cards: [] }`; the first `PUT` must send `version: 0`. The reset (`DELETE`) keeps the row with `cards: []` and a new version, and **`GET` returns that stored version**, so a tab that read before the reset gets 409 on its next save (round-trip test).

## D3. The metric catalog and its ports

A **metric** is a named number the member may put in a formula. Its definition lives in `dashboard` (`application/catalog.rs`): id, pt-BR name, unit, the parameters it takes, the source permission, and the port call. The **catalog route** returns only the metrics the caller may read and whose module the company's kind serves (`GET /dashboard/catalog`).

S1 catalog: the spec's table "The catalog (S1)", one metric per row. The names are the spec's; the Designer finalizes them.

| Metric id | Name | Unit | Params | Permission | Kinds | Source |
|---|---|---|---|---|---|---|
| `finance.account_balance` | Saldo das contas | R$ | `account_id` (optional; all by default) | `account:read` | with `finance` | the accounts' balances, summed |
| `finance.receivable_open` / `finance.payable_open` | A receber / A pagar em aberto | R$ | `due_until` (optional date) | `title:read` | with `finance` | the titles' `open_amount`; with `due_until`, as the titles list counts it: a title with an installment due in the period enters whole (user, 2026-12-24) |
| `finance.receivable_overdue` / `finance.payable_overdue` | Vencidos a receber / a pagar | R$ | — | `title:read` | with `finance` | `overdue_amount` |
| `finance.cards_owed` (ADR 0053 D11) | Total devido nos cartões | R$ | — | `account:read` | with `finance` | what each credit card owes, never below zero; already in "A pagar em aberto" |
| `inventory.stock` | Estoque | sc for grain, else the product's unit | `product_id`, `harvest`, `owner` (`company` or `third_parties`), `unit` (grain: `sc`, `kg`, `t`) | `stock_balance:read` | with `inventory` | the balances' sum; with `owner: third_parties`, only the balances above zero (user, 2026-12-23): a partner who owes grain never lowers the others' total. The sócios are left out, as in `third_party_total` of the harvest position (user, 2026-12-24): `finance` gives their ids in one port call per evaluation and `inventory` leaves those owners out of the sum |
| `inventory.negative_count` | Saldos negativos (quantidade) | count | — (company-wide, Bússola) | `stock_balance:read` | with `inventory` | count of negative partner balances. **Informational, not an alert** (decided 2026-11-26): shown as any number card, with no alert style |
| `finance.contracts_to_deliver` / `finance.contracts_to_receive` | Contratos: a entregar / a receber | sc | `product_id`, `harvest` | `contract:read` | as contracts-totals AC-14 (a farm: `to_deliver` only, never suggested, addable by hand, decided 2026-11-26) | contracts totals, open quantity of sale / purchase |
| `finance.unsigned_contracts` | Contratos sem via assinada | count | — | `contract:read` | with contracts | the count "Avisos" already shows |
| `finance.position_bought` / `finance.position_sold` / `finance.position_uncovered` | Posição da safra: comprado, vendido, descoberto | sc | `product_id`, `harvest` | owner or `finance_report:read` | `GrainMerchant` | harvest position |
| `finance.average_purchase_price` / `finance.average_sale_price` | Preço médio de compra / de venda (PO-4) | R$/sc | `product_id`, `harvest` | owner or `finance_report:read` | `GrainMerchant` | harvest position. With nothing priced in the harvest, the card is `unavailable` with `no_priced_purchase` or `no_priced_sale` (user, 2026-12-24), never `division_by_zero`; with several harvests, only the ones with a price are listed |
| `finance.receiving_capacity` | Capacidade de recebimento | R$, or sc with `product_id` | `product_id` (optional; gives the product's `per_product` quantity) | `receiving_capacity:read` | `GrainMerchant` | `capacity`, or `per_product[].quantity`. A missing lousa makes the card `unavailable` ("Falta a lousa de {produto}.") |
| `finance.board_price` | Preço da lousa em vigor | R$/sc | `product_id` | `board_price:read` (`docs/board-price-and-settings.md`) | `GrainMerchant` | the lousa in effect now |

- **Units of quantity:** for a grain product the member picks `sc` (60 kg, the default), `kg` or `t`, and the value is converted from grams exactly. Any other product uses its own unit (`unit_label`, e.g. "L"), also converted exactly (Delta 4): grams → kg, mL → L, units as they are. **A grain product is `category = grain`, and its crop is its sub-item** (Delta 4). A `Seed` product's crop never makes it a grain: the catalog answers `crop: null` for it, and its stock is read without a harvest. Two different products' own units count as different units (D5).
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
- **Ports** (in `dashboard/application/ports/`), one per source module, each taking the `company_id`, the member's needs and returning plain numbers: `FinanceFigures` (accounts, titles totals, receiving capacity, contracts totals), `StockFigures` (stock by product, harvest and owner; the negative count), `HarvestCalendar` (the harvests by crop with their periods), `ProductCatalog` (grain or not, crop, unit). The finance port also covers the harvest position totals and prices, the unsigned contracts count, the receiving capacity, and the lousa in effect. `app` implements them with adapters calling `finance::…`, `inventory::…` queries. Where a query that returns only the total does not exist (the title totals and the stock sums are inside list usecases today), the source module adds a **read-only query** returning the total, built from the same SQL its list route uses, with a test that both agree. These additions are listed per slice (D12, S1-Q). **Reused queries** (Delta 4): `inventory::find_harvests_on` (extended or joined by the `season` filter of the current-harvest query below), `inventory::find_products` and `finance::find_board_prices_in_effect`. The negative count is a new single statement with a literal `quantity < 0`, as `inventory/docs/stock-balances.md` asks, and not the rows of `find_negative_partner_balances`. Its set is a partner's balance below zero of any product, quirera included: the same set as ADR 0046's grain debts.
- The **permission check is in `dashboard`**, on the member's `Actor`, before any port call (D4). The source queries take no actor, as every port. **They run on the evaluation's connection, never on the pool** (Delta 4, replacing "pool queries", which contradicted D7):
  - S1-Q's new total queries take `&mut PgConnection` and run exactly one statement.
  - The existing single-statement queries the adapters reuse are generalized to `impl sqlx::PgExecutor<'_>`, so their pool callers do not change.
  - A provider never begins, commits, locks or writes on that connection. ADR 0045 D1 rejects a port inside the caller's transaction, but for writers under locks; that does not apply to this read-only snapshot.
  - S1-A writes this exception into `backend/docs/events-and-queries.md`, whose rule 2 says queries "take the pool".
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
1. `num-rational` with `default-features = false, features = ["std"]` (Delta 4: its default features pull in `num-bigint`; no `num-bigint`, no `serde`, no `rand`), only `std`; it brings `num-integer` and `num-traits` (MIT/Apache-2.0). Declared once in `[workspace.dependencies]`, used only by `dashboard`.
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
- **Delta 6:** the functions' units are in D14.3. `round` is the only rounding before the answer, because the member asked for it.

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
  - `unavailable`: `not_found` (a product or harvest removed, unknown or of another company: "Produto ou safra não encontrado."; never carries an id, D4 isolation), `no_board_price` (no lousa in effect: "Falta a lousa de {produto}.", with the `product_id` of the company's product that has no lousa: the leaf's when it is one of them, else the smallest id; the screen names it from the catalog's `products`, and when it is not there, because the member lacks `product:read` or the product was removed, says "Falta a lousa de um produto."), `no_priced_purchase` / `no_priced_sale` (an average price with nothing priced: "Nenhuma compra com preço nesta safra." / "Nenhuma venda com preço nesta safra.", no id; user, 2026-12-24), `not_served` (a metric of a module the company's kind does not serve).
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
- **Delta 5:** `GET /dashboard/values` leaves charts out, and the new `POST /dashboard/charts/preview` answers one chart (D13.3, D13.5).
- **Delta 6:** the bodies of `PUT` and of the preview go to 36 KB (D14.1), `POST /dashboard/suggestions` takes `replace` (every card replaced in one versioned write; nothing written when a source fails or nothing can be suggested), the preview takes `uses` (D14.4), the charts' preview also answers the history of a number (D14.5), and `reason` gains `card_removed` and `card_not_usable`.

## D7. Bounded evaluation (Ferrolho N-1, N-2, I-5..I-7)

DBA M3 and security M-1, folded together. The bounds, from the outside in:
- **One evaluation** dedupes identical leaves (same metric and params) and calls each port at most once; it also **dedupes the source calls**: leaves that one source query answers together are fetched by one call (one harvest position call per harvest, for every product and side; one titles-totals call per `due_until`; one stock call per harvest and owner). The calls of one evaluation run one after the other on one connection, never in parallel.
- **At most 48 distinct port calls per evaluation** (security M-1). A layout or a preview that would need more is refused at save and preview with 422 `invalid`, field `cards` ("O dashboard tem dados demais para calcular de uma vez. Remova alguns cards.", text for the designer); `POST /dashboard/suggestions` stops adding cards before the cap, with `meta.truncated: true`. **Delta 5:** at a save the 48 count the number cards together and each chart alone, as they are evaluated (D13.6).
- **Server-wide cap** (DBA M3 (b), security M-1): at most **`min(4, max_connections / 4)`** evaluations at once on the server (4 with the default pool of 20, 2 with the minimum of 10), so the dashboard never takes more than a quarter of the pool. **Pattern** (Delta 4): S1-A builds the caps like `app/src/middleware/upload_limit.rs` (a server-wide `Semaphore` plus per-member and per-company counts released on drop, `busy` through `shared_kernel::http::error_response`), at the same layer position, after `caller::identify`. The only addition is the 3 s wait for a slot.
- **Caps per member and company** (N-2): at most **2 evaluations at once per member and 2 per company**. `values`, `preview` and the value checks of `suggestions` count in all three caps. A request waits up to 3 s for a slot, then 503 `busy` ("O dashboard está ocupado. Tente de novo em instantes."); the frontend retries once after 2 s. Each `busy` writes a `WARN` "dashboard busy" with the company id and the cap that was hit (the alert to watch), never titles or values.
- **One snapshot** (DBA M3 (c)): each evaluation opens **one transaction, `BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY`**, on its connection, so every card of one answer reads the same moment. No global `statement_timeout` and no `after_connect` change, so no job, migration or other route changes behaviour.
- **A deadline for the whole evaluation** (DBA M3 (a), security M-1): **20 s**, under the route's 30 s timeout. Before each port call the evaluator opens a `SAVEPOINT` and runs `SELECT set_config('statement_timeout', $ms, true)` with **the smaller of 8 s and the time left to the deadline**; the setting ends with the transaction. A canceled statement rolls back to its savepoint, maps to the kernel's contention error (`shared_kernel::postgres::contention`, 57014 → `Conflict("contention")`, Delta 4), which the evaluator answers as `failed` with `reason` `source_failed`, never as 409, and only the cards that use that source answer `failed` (D6); the next port call still runs. When the deadline has passed, the port calls not yet made are skipped and **their cards answer `failed`**; the answer is still 200.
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
  | user `purge_unconfirmed` (Delta 4) | nothing: it deletes only an unconfirmed user, and `party.members.user_id` references `party.users` without cascade, so a user with a membership is never deleted here | none |

  **Clocks** (reviewers' info, round 3; the margin is the rule chosen): `removed_at` comes from `party`'s application clock (`Member::remove()`'s `Utc::now()`, unchanged), while the dashboard row's and the upload session's `created_at` are the database's `now()` (ADR 0029 D4, DBA L5). Both subscribers therefore compare with a **5-second margin**, `created_at <= removed_at + interval '5 seconds'`, which absorbs the skew between the API hosts and the database (kept in sync by NTP, well under a second). The margin's only cost is that a member removed, added back and starting a new dashboard or upload within 5 s of the removal would lose it, which a manager's two separate actions cannot do in practice.

  Why not the `DELETE`'s rows: the soft removals never reach that `DELETE`, and a purge after a soft removal would publish a second event with the purge's time as `removed_at`, which could delete the dashboard (and cancel the upload sessions, ADR 0029 D9) of the member added back in between.

  **Binding on future paths:** a staff termination that ends a membership (the `remove_employee_access` and `EmployeeTerminated` subscriber that `party`'s docs describe, not in the code today) must end it through the same save, or publish the same event in its transaction; S1-P writes this rule into `party`'s `docs/integration.md`, and the staff slice that builds it is held to it. (Delta 4: `party`'s docs already bind `remove_employee_access` to `MemberRemoved` and mark it "not built yet, backlog #88". S1-P adds `MemberRemoved` to the events `party` publishes in `docs/integration.md`, with the four paths above.) The company purge deletes the company with its members and publishes `CompanyPurged`, which `dashboard` handles; a company removed (soft) does not end its memberships. `dashboard` subscribes, idempotently through `dashboard.inbox`, and deletes the member's row **only when it was created at or before `removed_at`** (with the 5-second margin above) (DBA M2: a member added back who already started a new dashboard keeps it), writing `dashboard.dashboard.delete` by `System` with the titles as `personal_fields`. A member who comes back starts empty (spec AC-3). The event is additive: no consumer exists today. ADR 0029 D9 (S1-M) also subscribes, to cancel that member's upload sessions (#81 AC-19), so both AC-22 here and #81 AC-19 hold on every path above.
- **Export** (decided 2026-11-19): a `DashboardCompanyData` adapter (`app/src/adapters/dashboard_company_data.rs`, folder `paineis`) writes one JSON per **current member** with a dashboard, **`paineis/<user_id>.json`**: the member's `user_id`, the layout (cards, titles, formulas, params) and `updated_at`. The adapter pages by member, e.g. 200 per page (`CompanyDataSource::files(company_id, page)` answers `ExportBatch { entries, has_more }`, Delta 4). **Never a value, and no name** (security L-5): no file or folder name carries a person's name, and the reader matches the `user_id` with the members' file the export already has. Current members come from `party::find_current_member_ids`, because the export is built after the company is removed, when `find_member_contacts` answers nobody. With `MemberRemoved`, a former member's row no longer exists; the filter stays for the window before the event is handled. S1-A updates `crates/data_export/docs/contents-and-format.md` and the `LEIA-ME.txt` text (`data_export`'s readme value object) with the `paineis` folder: one file per member by `user_id`, the layout and titles, never values.
- **Logs:** never a title, a label or a value.

## D9. Dependency gate

Before S1 merges and on every update of the dependency tree:
- `cargo deny check` with `backend/deny.toml` (licenses: `num-rational`, `num-integer`, `num-traits` are MIT/Apache-2.0, already allowed if `num-traits` is in the tree; bans and sources);
- `cargo audit` with `backend/.cargo/audit.toml`: no advisory on the three crates.
- **Delta 4:**
  - The license check of record is the §10 license gate of `docs/ops/delivery-and-resources.md` (`cargo deny … check licenses` and `license-gate.mjs`).
  - `num-rational` is MIT OR Apache-2.0, and `num-integer` and `num-traits` are already in `Cargo.lock`.
  - The advisory database of 2026-12-23 has nothing on the three crates.
  - The gate passes when no advisory names the three crates. Advisories `deny.toml` already accepts (chrono and chrono-tz, until the #87 integration syncs `audit.toml`) are reported in the output, not blocking.
  - S1-D runs the gate early on its own branch; S1-A runs it again on the integrated tree.

S1-A runs both and puts their output in its report; QA [Security] checks it.

## D10. Migrations outline (for the Database Architect)

`backend/crates/dashboard/migrations/`, its own history table, run by `app` as every module. New schema only.

- **The schema** (DBA H1): `crates/dashboard/sqlx.toml` with `[migrate] create-schemas = ["dashboard"]` and `table-name = "dashboard._sqlx_migrations"`, as every module; the migration has **no `CREATE SCHEMA`**. `dashboard::migrate(pool)` is added to `app/src/main.rs`'s `migrate`, after the source modules. Delta 4: it goes last, after `monitoring` (and after `printable_forms` once #87 lands). The migration gate (`.github/scripts/migration-gate.sh`) reads that order and requires every migrations folder to be run there, every up to have its down, and `SET LOCAL lock_timeout` first. Its down/up check passes with a down that drops only the tables, because the schema stays in both runs. The down migration drops the two tables only (before production has used them; after that, forward only, `backend/docs/production-data.md`).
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
- `PUT`: `UPDATE … WHERE id, company_id, user_id and version = $sent` for `version ≥ 1` (an upsert would bring back a dashboard purged meanwhile, with its titles); `INSERT … ON CONFLICT DO NOTHING` for `version = 0`; no row changed is 409.
- The export and the company purge use `dashboards_member_key` (leading `company_id`); the user purge uses `dashboards_user_idx`.
- The source modules' new total queries (D3) use their list routes' indexes. **Each one is checked with `EXPLAIN (ANALYZE, BUFFERS)` on production-shaped data** before S1-Q merges (DBA L4); the titles totals by `due_until` are the known risk, since `finance.installments` has only `installments_due_idx` on `due_on` alone, without `company_id`. The DBA reviews the plans and asks for an index in S1-Q's own migration if one is needed.

## D11. The frontend

**Replaced on 2026-12-26 by the user:** the home has no "Avisos", only the cards. A member with a card or with `contract:read` lands on it.

**Delta 6:** the empty start, the name "Resumo", who sees the menu entry, the order and width of the cards and the editor page are replaced by the new model's file and D14. The explicit save and the card states stay.

- The home becomes: **"Avisos"** on top (today's `ContractsSummaryHome` cards as they are, Q-2; "Precisa de atenção" renamed "Avisos"; #72's "Saldos negativos" alert card is never added there, decided 2026-11-26), then **"Meu painel"** with the member's cards (`GET /dashboard` + `GET /dashboard/values`).
- **Who lands on the home** (decided 2026-11-26, spec Q-B (b)): a member with at least one card or one "Avisos" card the member may see. Everyone else keeps today's redirect to their first menu entry, **only from `/`** (Delta 3, designer Q-H1). **`/painel` always renders the page and never redirects**, and the menu entry "Resumo" is visible to every member and opens `/painel`, so a member with no card reaches the empty state and "Começar com sugestões". The redirect (`components/shared/home-redirect.tsx`) reads `GET /dashboard` (a `cards` length above 0) together with the "Avisos" permissions it already checks. It keeps its permission-catalog gate (`useNavCatalog`, added for the cameras; Delta 4), and "Resumo" stops being `requires: "contract:read"` (`SUMMARY_HREF` is `/` today). **For a member with a card or a notice, `/` renders the same page component as `/painel`, with no redirect** (Code Review low, Delta 3): both addresses show the one page, and the menu entry is current on both.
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
| S1-D | backend-dev (`Owns: dashboard`, new crate) | DBA | `backend/crates/dashboard/**` (with `sqlx.toml`). Its first commit also adds the crate's workspace lines (Delta 4, as monitoring S1-M did): `crates/dashboard` in `members`, `dashboard = { path = "crates/dashboard" }` and `num-rational` in `[workspace.dependencies]`, and `Cargo.lock`; S1-A resolves lock conflicts at integration. The `MemberRemoved` subscriber comes last, after S1-K is on `main`. The slice covers D2 validation, D3 catalog and ports with fakes, D4, D5 evaluator, D6 routes, D7 dedupe, D8 audit and subscribers, D10 migration; tests first (the arithmetic and units table, every state, the version round trip of the reset) |
| S1-Q | backend-dev (`Owns: finance`), backend-dev (`Owns: inventory`), in parallel | — | each adds its read-only total queries for D3 (taking `&mut PgConnection`, D3 Delta 4, in a new file of its own (`infra/database/dashboard_queries.rs`) plus appended `lib.rs` exports, so it merges cleanly with other work in the module, Delta 4; **each one SQL statement**, setting no `statement_timeout`, each with its `EXPLAIN` on production-shaped data for the DBA, D10; inventory's current-harvest query as D3 spells it) (finance: accounts sum, titles open/overdue totals by kind and `due_until`, contracts open quantity by side, product and harvest, unsigned contracts count, harvest position totals and average prices per product, receiving capacity total and per product, the lousa in effect; inventory: stock sums by product, harvest and owner, the negative partner balances count, harvests by crop with periods), with a test that each agrees with its list or report route |
| S1-K | backend-dev (Integration, kernel) | — (Delta 4: after the #87 integration, which edits `shared_kernel`, is merged) | `backend/crates/shared_kernel/src/events/party.rs`: `MemberRemoved` (D8), with its payload test; `events/mod.rs`: its re-export (Delta 4) |
| S1-P | backend-dev (`Owns: party`) | S1-K | `backend/crates/party/**`: `remove_member`, `remove_member_of`, `purge_member` and `purge_members_of` report the memberships that were still active; the usecases build one `MemberRemoved` envelope per such membership and pass them to the save they already call, in its transaction (D8); `MemberRemoved` added to the events `party` publishes in `docs/integration.md` (Delta 4: the docs already mark `remove_employee_access` as not built and bind it to the event, so there is nothing to correct). Delta 4: S1-P starts after the #87 integration merges, because that integration edits `party`'s queries, `lib.rs` and `docs/integration.md`; tests: a soft remove publishes one, a leave one, a user remove across two companies two, a purge after a soft remove none, and remove → re-add → purge of the old row leaves the re-added member's dashboard (and, with ADR 0029 S1-M, sessions) intact |
| S1-A | backend-dev (Integration) | S1-D, S1-Q, S1-K, S1-P | `backend/Cargo.toml` and `Cargo.lock` (`num-rational`, the new crate), `backend/app/**` (`dashboard::migrate` in `main.rs`, the port adapters on the evaluation's executor with their test, `DashboardCompanyData`, the mount, the caps of D7 (server-wide, member, company), the `REPEATABLE READ READ ONLY` evaluation transaction with its 20 s deadline, a savepoint per port call and its local `statement_timeout`, the subscriber registration (`UserPurged`, `CompanyPurged`, `MemberRemoved`), `NEVER_GRANTED`/catalog tests as needed), `assistant-operations.txt` (all seven `closed`), `backend/openapi.json`, `crates/data_export/docs/contents-and-format.md` and the `LEIA-ME.txt` text in `crates/data_export` (D8's `paineis` notes); the D9 gate output |
| S1-FE | frontend-dev (`Owns: dashboard`) + Integration for the home page | UX; MSW from the fragment at once; S1-A for the real API | `frontend/src/features/dashboard/**`, `frontend/src/app/(app)/painel/**` (`page.tsx`, `novo/`, `[card_id]/`); the integration task: `frontend/src/app/(app)/page.tsx`, `frontend/src/components/shared/home-redirect.tsx` (D11, who lands on the home), `frontend/src/lib/navigation.ts` and its tests ("Resumo" visible to every member, opening `/painel`), `src/lib/api/schema.ts` |
| S2 | see D13.11 | S1 released; the DBA and Code Review on D13; the spec's texts approved | charts, in S2-0 and S2a to S2d. **Corrected by Delta 5:** a chart over time reads the dated records and needs no value stored by day. Only these would need it, and none is in S2: contracts to deliver and to receive, the uncovered position and the receiving capacity in the past; any figure exactly as the screen showed it that day; and, to be exact, what was open or overdue at a past month's end |
| G1 to G14 | see D14.7 | Delta 6 reviewed; the user's D-1 to D-4; the texts approved. G1 and G2 wait for none of them | the new model, before S2b, S2c and S2d |
| S3 | after the user's go | S1 | the assistant builds and changes the member's cards with preview and confirmation (Q-7): the routes' classes and the MCP tools, an ADR delta |
| S4 | after the user's go | S1 | the company model: a dashboard the owner offers to members (Q-1, later); a new ADR |
| S5 | after the user's go | S3, S4 | ready-made dashboards by the assistant that a member uses as a base (the Addition); a new ADR |

**Order:** proposed ADR → reviews (Code Review, QA [Security], DBA) → S0, UX → S1-D and S1-Q in parallel → S1-A → backend-qa + Code Review → integrate → S1-FE → frontend-qa → QA [Security] on the whole → release.

## D13. Charts (S2, Delta 5)

The spec's S2 says what each chart shows; this section says how it is stored, read, answered and bounded. Point *n* is the *n*-th of the spec's "For the Architect".

### D13.1 Measured first (points 4 and 9)

PostgreSQL 16.16, default settings, invented data, 12-month window, JIT off, second run, database in memory (no disk read is measured; the API is not in the numbers). **Large** company: 84,000 transactions, 40,000 titles with 80,000 installments, 40,000 purchases, 40,000 sales, 208,000 stock movements in 1,300 days (70% of one product), 700 third parties. **Typical**: 2,100 transactions, 1,000 titles, 4,200 movements.

| Statement (D13.4) | Large, ms | Large, generic plan, ms | Typical, ms |
|---|---|---|---|
| `account_months` | 96 | 124 | 2 |
| `open_by_due` | 34 | 34 | 16 |
| `categories_by_month` | 48 | 198 | 6 |
| `trades_by_month` | 34 | 56 | 6 |
| `board_prices_by_month` | under 1 | under 1 | under 1 |
| `own_stock_by_month` | 318 | 679 | 10 |
| `third_party_stock_by_month` | 378 | 975 | 19 |
| `grain_stock` | under 1 | under 1 | under 1 |
| open amounts by partner and category (S2d) | 39 | 41 | 14 |

- **One product with 1,000,000 movements in ten years:** own stock 0.72 s with JIT off and 0.76 s with it on; third parties 0.82 s and 1.29 s. The limit of a call is 8 s.
- **24 charts,** chosen heavy (12 of them read the stock or the trades of four products): 2.0 s of database time for the large company, 0.3 s for the typical one. Two at a time, the large one finishes in 2.4 s; two large companies together, in 3.2 s with 4 evaluation slots and 3.3 s with 3. The slowest statement in the 4-slot run took 0.6 s.
- **Checked against independent sums,** for the typical company and a large one: each month's in, out and balance; balance = previous + in − out + opening balances; the open installments against the open totals by kind; stock on the last month against the lines, and past months against a sum with the reversal on its original's date; third parties against `stock_balances`; the expenses' total against the settlements and manual entries. The trades and the lousa were timed but not compared: their slice does it.
- **Size of a layout,** 24 cards, longest names: ready-made charts, 9 KB; own charts of two figures, 10 KB; own charts of 12 figures, 69 KB; number cards of 12 figures, 62 KB. So S1's 32 KB can already refuse 24 number cards, and binds for charts only in S2c.

**Conclusions.** No index and no stored value is needed. The generic plans are up to four times slower, so the statements marked **custom** in D13.4 run with `persistent(false)`, as the expense report does (ADR 0020 D3-2). The numbers hold for these volumes; each slice repeats the `EXPLAIN` for the DBA on the SQL it ships.
- **JIT is off for every evaluation** (DBA H1): `SET LOCAL jit = off` when the evaluation's transaction opens (D7), for numbers and charts. It ends with the transaction, and a test proves that the connection goes back to the pool with its own setting. S2a measures one number card before and after.
- **S2b measures own stock again with 1,000,000 movements on disk,** right after a restart of the database (DBA H3). Above 4 s it comes back to the DBA before merging.

### D13.2 How a chart is stored (point 2)

**Delta 6:** a chart is placed and sized by cells, and its derived `width` is 1 to 3 (D14.1).

A chart is a card of `kind: "chart"`. It has the card's `id` and `title`, a `width` of 2 ("Médio") or 3 ("Largo"), and **exactly one** of `ready` or `series`:

```json
{ "id": "…", "kind": "chart", "title": "Entradas e saídas", "width": 2,
  "ready": { "chart": "money_in_and_out", "options": { "months": 6 } } }

{ "id": "…", "kind": "chart", "title": "Meses de caixa", "width": 2, "months": 6, "format": "auto",
  "series": [ { "label": "Meses", "formula": { "op": "div", "args": [
    { "metric": "finance.account_balance" }, { "metric": "finance.money_out" } ] } } ] }
```

- **S2c adds `series` and changes nothing S2a stored.** S2a and S2b write only `ready`; S2c starts to accept the second form. "Personalizar" writes `series` over `ready` in the same card, only when the member saves, so the id, place and size stay.
- **`ready.chart`** is a permanent id (D13.9). A chart taken out of the list one day stops being offered but stays readable.
- **`options`** has only what the chart takes, among `months` (6 or 12), `period` (`this_month`, `last_month`, `this_year`), `account_id`, `category_id`, `product_id`, `harvest` (an id) and `crop`. What a chart takes and the member did not choose is not stored, except `months` and `period`, always stored: a new default never changes a saved chart. "All accounts" and "every harvest and sem safra" are the absence of the id. No date is stored: the window moves with the month.
- **`series`:** 1 to 3 of `{ label, formula }`. The label has 1 to 40 characters under the title's text rules. The formula is D2's. At most 12 leaves in the whole chart, constants included. `months` is 6 or 12 and `format` is D2's.
- **Validated at save and preview:** the shape above; `harvest: current`, `season` and `due_until` refused in a chart (AC-56); only figures with a monthly value (D13.9); the series in one unit (D13.8). Ids follow D4: an unknown, removed or another company's account, category, product or harvest is accepted and answers `unavailable`.
- **Errors:** an unknown field, `kind` or chart id is 400, as in S1. The rest is 422 `invalid`. `field` is the narrowest path: `cards/3/ready/options/product_id`, `cards/3/series/1/label`, `cards/3/series/1/formula`. What belongs to the whole chart (13 figures, two units, no figure) is `cards/3/series`; a preview uses `card/…` in place of `cards/3/…`.
- **A card never changes kind** (AC-27): for an id already stored, another `kind` is 422 on `cards/3/kind`, except `unsupported` (below).

**`layout_schema` stays 1.** The number separates two readings of the same bytes. Here every stored layout keeps its reading and a new one is added, so a 2 would protect nobody: the older binary does not look at the number, it fails on the unknown `kind` (`layout_json.rs`), with either value. There is no migration in S2a and S2b.

**Older builds and open tabs.** Today one unknown card makes the member's whole dashboard answer 500, the number cards included. **S2-0** fixes the reader before any chart exists:
- A **stored** card that this build does not fully know (an unknown `kind`; a known one with an unknown chart id, form, metric or field; no `formula` where one is due) is kept as it is and answered as `{ id, kind: "unsupported", title, width }`. It is not evaluated, and the other cards work.
- A `PUT` may carry `{ id, kind: "unsupported" }` for an id stored that way. The server puts the stored card back, unchanged, in the position sent. For an id stored as a card this build reads, it is 409 `conflict` with the text of a stale `version`: the tab stayed open across a rollback and a return, and reloading shows the card. For an id that is not stored it is 400. So an older build can reorder the card, never damage it.
- One that a `PUT` **leaves out is put back**, unchanged, after the card it followed (or first, when none of the cards before it stays). A client that does not know the card never deletes it by accident.
- **Only `remove_unsupported` takes it out:** an optional list of ids in the `PUT`, sent when the member removes the card on the screen. An id in it that is not stored is 400, one of a card this build reads is the same 409, and 400 also answers an ordinary card with the id of an unsupported one that stays. The reset empties the whole layout, these cards included.
- A card put back **counts in the 24**. When it does not fit, the save is 422 on `cards` and nothing is lost.
- **The screen does the same** with what it does not know in a card or an answer (kind, chart id, form, shape, note, reason, a card without `formula`): that one card shows the state, and the page never falls. At a save it sends the card back as received.
- What a member **sends** is read as strictly as today, that exception apart.
- **Release rule: the first chart goes out only in a publish later than S2-0's,** never in the same one, so the version before any chart already reads one. After that a rollback from S2a, which has no migration, to S2-0 loses nothing. S2c has one (D13.6), and a binary does not start on a database with a migration it does not have: there is no rollback from S2c to S2-0 (**Delta 7:** S2c has no migration, so there is one, D15.9). **A rollback to S1's own reader is not allowed once a chart was saved.** The delivery records of S2a and S2c say "só para a frente" (DBA H6).
- **An open tab** of an older frontend sends the `version` it read, so it gets 409 when a newer tab added a chart. If it reads the layout again, it receives a card it does not know: S2-0's frontend draws the unsupported card. How a tab loaded before S2-0 draws an unknown card was not tested; S2-0 tests it and, if it breaks, reloading fixes it.

**Rejected:** storing only `series` and expanding the ready-made charts into formulas (9 of the 21 charts of S2a and S2b have no formula, and a correction to a ready-made chart would not reach the saved ones); a table per chart.

**D8 for charts.** The title and each `/cards/{i}/series/{j}/label` are in `personal_fields`. Chart ids, options and formulas are not personal. The export carries the stored card as it is, never a value; an unsupported card goes as stored too, and the audit treats it as personal whole (`/cards/{i}`), since this build cannot tell what in it a member wrote. Purges, `MemberRemoved` and the assistant's exclusion do not change.

### D13.3 The answer (points 3 and 6)

`GET /dashboard/values` and S1's number answers do not change. `POST /dashboard/charts/preview` (D13.5) answers a `CardValue` with **`chart`**, and a `meta`:

```json
{ "data": { "id": "…", "state": "ok", "value": null, "unit": "brl", "warnings": [], "harvests": [], "lines": null,
    "chart": {
      "shape": "columns", "empty": false, "notes": ["transfers_left_out"], "chosen": { "product": null, "harvest": null },
      "columns": [ { "kind": "month", "month": "2026-10", "in_progress": false },
                   { "kind": "month", "month": "2026-11", "in_progress": true } ],
      "series": [ { "key": "money_in",  "label": null, "points": [ { "value": "120000.00" }, { "value": "10000.00" } ] },
                  { "key": "money_out", "label": null, "points": [ { "value": "45000.00" },  { "value": "0.00" } ] } ] } },
  "meta": { "version": 4, "evaluated_at": "2026-11-26T17:32:00Z" } }
```

- **Columns:** `kind` is `month`, `overdue`, `later` or `late` (with `days`: `30`, `60`, `90`, `over_90`). Every series has one point per column, in order. A series has a `key` (ready-made; the screen has the text) or a `label` (the member's).
- **A point** is `{ value }`, a string, or `{ value: null, reason }`, with `reason` one of `no_account`, `no_priced_purchase`, `no_priced_sale`, `no_board_price`, `division_by_zero`, `too_large`. Zero is `"0.00"` and never a missing point.
- **Bars:** `shape: "bars"`, with at most 8 bars, `bars: [{ key, name, value }]`, in drawing order, `period: { from, to }` (the dates read; `null` where the chart is about now), `rest: { count, value }` or `null`, `total: { value, kind }` or `null`, `left_out` (a count) and `without_price` (the products without a lousa). `key` is the id, or `personnel`, `no_harvest`, `no_partner`. Equal names stay separate by key.
- **A name** is `{ text }` or `{ code }`, never `null`. The codes are `personnel`, `no_harvest`, `no_partner`, `removed_partner` (a partner removed or purged) and `hidden`. **Names of products need `product:read`, and of harvests `harvest:read`,** as in S1 (D4); without it the bar keeps its value and its name is `hidden`.
- **`chosen`** has the product and the harvest the chart was saved with, `{ product, harvest }`, each a name under the same rule, or `null` when none was chosen.
- **`in_progress`** is true only in a chart of what happened. In charts 3 and 6 the current month is a due month, and it is false.
- **Rounding:** D5's, once per number, from the exact value. `rest` and `total` are summed exactly, then rounded; the client never adds, compares or parses strings to show them. To size the drawing it may turn them into numbers.
- **`empty`** is decided by the API: every point missing or zero, except for a balance when there is an account (AC-36).
- **The card's `state`** follows D6 and D4, over every figure of the chart: `no_permission`, `unavailable` or `failed` hides the whole chart (`chart: null`): no value, month, category or name goes out (AC-42, AC-57). Division by zero and a value too large belong to the point, never to the card.
- **`notes`** are codes for the lines under the chart (transfers, one account, the sócios' list of today, only priced, payroll left out, compensations included, which stock is counted, money dated ahead). Those about payroll depend on the chart and on the permission, never on whether there was an amount.

**A partial permission.** Without `payroll_summary:read` and `payroll:read`, charts 4 and 10 answer `ok`, with no `personnel` bar, `total.kind: "without_personnel"` and the note `payroll_hidden`, always, even with no payroll in the period. `dashboard` drops the payroll rows before any sum, and nothing says how much was left out. The two permissions are read in `dashboard`, as D4's.

### D13.4 One statement for every month (points 4, 5 and 12)

A port call answers the chart's **whole window** in one statement, never one per month, on the evaluation's connection and under D7. `dashboard` computes the window once from its "today" in Brasília: the first day of each month, and the instants where each month ends (`timestamptz[]`), which it passes in. A month with nothing is zero, filled by `dashboard`.

| Port call | Answers | Charts | |
|---|---|---|---|
| `FinanceFigures::account_months(account, window)` | per month: in, out, balance at the end or none | 1, 2, 5 | custom |
| `account_balances()` | each counted account now, with its name | 7 | |
| `open_by_due(window)` | open amount by kind: each delay band, each month, later | 3, 6, 8 | |
| `categories_by_month(kind, window)` | per month and category (with name): the amount, payroll or not, and whether the expense report leaves it outside | 4, 9, 10 | custom |
| `category_by_month(category, window)` | the same statement for one category, whose kind only its row tells; not found when removed or inter-company (`find_category_by_month` in `finance`) | 11 | custom |
| `trades_by_month(product, harvest, window)` | per month and side: quantity, priced quantity, priced value | 12, 15, 16, 21 | custom |
| `board_prices_by_month(product, ends)` | the lousa in effect at each month's end | 17 | |
| `StockFigures::own_stock_by_month(product, harvest, ends)` | quantity at each month's end | 13 | custom |
| `third_party_stock_by_month(product, harvest, ends, left_out)` | same, only balances above zero, without the sócios | 18 | custom |
| `grain_stock()` | the company's own balance now by grain product and harvest, with names | 14, 19, 20 | |

Rules these statements must keep, each one a test:

- **A transfer is internal only when both sides are in the set of accounts.** `account_months` looks for the other side (`origin = 'transfer'`, same `origin_id`) among the accounts counted. So one chosen account sees its transfers as money in or out, and a transfer to a card that left the set is money out, with no special case.
- **Accounts removed since are in the set** of the monthly statement. Their opening balance enters on `opening_on`. S1's card leaves them out, so: **last balance + later entries and openings − what is left on removed accounts = S1's card.** The test seeds, in SQL, a removed account with a balance other than zero. A month that ends before the first opening has no balance (`no_account`), not zero.
- **Balance = previous + in − out + openings** holds from the second month with a balance on. The first one is the sum of the openings and of every entry up to its end, earlier ones included.
- **A reversal is dated by the movement it reverses** (point 5): `COALESCE(undone.occurred_at, m.occurred_at)`, joining `undone` by `m.origin_id` when `m.kind = 'reversal'`.
- **The movement is joined by its id only, and the company is filtered on the line.** A transfer between companies has a line in each, and the movement carries only one company: filtering `m.company_id` would lose stock.
- **Third parties: the balance first, then "above zero", then the sum.** The filter applies to each owner and harvest at each month's end. The sócios of today are left out in the same statement.
- **The current month's own stock equals the sum of `stock_balances`,** which S1's card reads.
- **Money** is compared by date (`occurred_on`, `settled_on`, `due_on`); stock and lousa by instant, less than the start of the next month in Brasília.

- **Money dated ahead** (DBA H2). The balance stays at the end of the current month. S1's card counts every entry, so it may differ. `account_months` also answers, in the same statement, whether, after the window, the counted accounts have an entry or one of them opens; charts 1, 2 and 5 then carry the note `money_dated_ahead`, and so does a formula with one of their figures. The equality test, by the formula above, has such an entry and such an opening. "Caixa previsto" starts from S1's balance and is not affected.
- **What ships** (DBA H4). `own_stock_by_month` is the version that groups by `width_bucket` over the months' ends, with one plan of its own in the review material, not the first one tried. The statements were measured without the names (accounts, categories, products, harvests) and without the "outside" flag of `categories_by_month`; the slice adds them and measures that final text.

Reading the stock back from today's balance would read fewer lines, but it cannot find by index a transfer registered by another company. It was left out because the full read is fast enough. The SQL measured is in the review material with its plans; the slice's developer owns the final text.

### D13.5 Loading by view (point 10)

- **`GET /dashboard/values` leaves charts out**: `cards` has the number cards only. With no number card it evaluates nothing. The screen knows from `GET /dashboard` which cards are charts, and keeps their space.
- **Each chart is one `POST /dashboard/charts/preview`,** with the body of S1's preview (`card_id`, or an unsaved `card`). It is a route apart so that D7's gate, which decides by path, tells charts from numbers. A number card there, or a chart in `/dashboard/preview`, is 422 `invalid` (**Delta 6:** from G10 a number card there answers its history, D14.5). One request holds one chart, and "Tentar de novo" is the same call. The route is `closed` to the assistant, as the others.
- **At most two charts at once per person** (**Delta 7:** one, from S2c-2b, D15.7). The screen asks for the nearest to the view first. The second starts only when the first took more than 3 s and no `values` is running, so one slow chart does not hold the others. A chart waiting its turn leaves the queue when it goes out of view; one already asked is not canceled, and its answer is kept.
- **`meta.version`** is the version of the layout the chart was read from. When it is newer than the screen's, the screen reads the layout again and does not draw the values under an old title.
- **503 `busy`:** S1's rule, one retry after 2 s; then the card shows its error with "Tentar de novo".
- **Two charts may read two moments.** Each answer is one snapshot; `meta.evaluated_at` gives its time, and the screen shows the oldest (AC-60). Two charts may then differ by an entry recorded between them.

**The numbers never wait for charts.** Charts have caps of their own, inside the same budget of a quarter of the pool:

| Cap | Numbers (`PUT`, `values`, `preview`, `suggestions`) | Charts |
|---|---|---|
| per member | 2, as today | 2 (**Delta 7:** 1, D15.7) |
| per company | 2, as today | 2 |
| server, all evaluations | `min(4, pool / 4)`, shared by both, as today | also at most half of it: 2 with a pool of 20, 1 with the minimum of 10 |

A chart takes its own three slots first and then one of the server's, so at least half of the server's slots are never held by charts. Numbers wait only for numbers.

- The timing log counts a chart as an evaluation of one card, with no title, label or name. The numbers and the charts have a window of percentiles each (`of`), so many short charts do not hide a slow `GET /dashboard/values`.

### D13.6 The limits (point 9)

| Limit | Decision |
|---|---|
| Cards | **24, and every one may be a chart** (AC-59 confirmed by D13.1) |
| 48 source calls | per evaluation, as they run: at a save, the number cards together, as today, and each chart alone. A chart has at most 12 figures, so it needs at most 15 calls (12, the products, the harvests, the sócios) and **is never refused for this**. A member sees S1's message only when the number cards alone pass 48. **Delta 7:** at most 27 since S2d (D15.7) |
| Layout, 32 KB | unchanged in S2-0, S2a and S2b. **S2c raises the body of `PUT /dashboard` to 96 KB** and widens the table's backstop from 65,536 to 131,072 bytes. The preview's body stays 32 KB. **Delta 7:** 64 KB, and the backstop stays (D15.2) |
| 20 s per evaluation, 8 s per call, the caps of the numbers | unchanged; charts have their own caps (D13.5) |

- **What the member sees at a save:** with these numbers, 24 cards within the limits of D2 and D13.2 always fit, so size never stops a save made on the screen. Today it answers 400 without a useful text; between now and S2c, that remains possible only for number cards with very long formulas, as in S1. **Delta 7:** D15.2 changes this for 24 charts close to 12 figures each.
- **S2c's migration** (DBA): `SET LOCAL lock_timeout = '5s'`, then one `ALTER TABLE` that drops `dashboards_layout_size` and adds it wider. It narrows nothing. Its down is refused while a larger layout exists. S2-0's, S2a's and S2b's binaries do not start after it (D13.2). **Delta 7:** replaced, S2c has no migration (D15.2).

### D13.7 Definitions shared, not copied (point 7)

Each rule has one place in `finance`, used by the screen that owns it and by the chart:

| Rule | One definition for | Changed by #146 (ADR 0053) |
|---|---|---|
| **Which kinds of account count** in "Saldo das contas". Removed accounts are each reader's own rule: only `account_months` keeps them | S1's `ACCOUNT_BALANCE_TOTAL`, `account_months`, `account_balances` | leaves out the cards with bills (D11) |
| **What is open and when it falls due** | S1's title totals, `open_by_due` | adds the bills by due date |
| **What is an expense or an income, and in which month** | the expense report, the category report's `done`, `categories_by_month` | subtracts refunds; the bill's payment is in none |
| **Which purchases and sales count** (S2b) | S1's `HARVEST_TRADE_TOTALS`, `trades_by_month`: a purchase by its item line 1, a sale by its items, without `canceled` and `reverted` | nothing |

- They are SQL fragments in `finance`, private to the crate, with an equality test per pair on the same seed: sum of the due columns = S1's two cards; "Caixa previsto", last column = S1's "Caixa projetado"; chart 4 = the expense report's `Pago`; chart 9 = the category report, removed ones aside; chart 11 = the same category's line in chart 4 (an income one, in chart 9), **not** the category report, which counts the payroll titles this chart leaves out. The seed has a removed category, written in SQL.
- **Settled without money moving:** charts 4, 9, 10 and 11 count compensations, as "Pago" does: barter today, and what was paid by someone else's card with ADR 0053. Their note is `offsets_included`, always.
- An inter-company category in `category_id`, which the catalog never offers, answers `unavailable` with `not_found`.
- **The order of the two works does not matter.** Whichever comes second changes or uses the fragment. S2a extracts the first two and the third with no change of behaviour; #146 then edits one place. Until #146, every card account is in the set, as today.
- With one account chosen that is a card with bills, the chart answers what ADR 0053 D11 decides for the number card, `unavailable` with `card_has_bills`, already in the contract's enum.
- The receiving capacity keeps its own cash rule (ADR 0053 D11).

### D13.8 A formula by month (point 11)

- **A figure is read once for the whole window** and becomes a list with one entry per month: a value, or missing with a reason. Figures that one port call answers together (in and out; quantity, value and price) use one call.
- **D5's evaluator runs once per month,** unchanged, over that month's values. It never receives a missing value: the month is decided before.
- **Order inside a month:** a missing figure, in the formula's order, gives its reason; then `division_by_zero`; then `too_large`. The other months are not touched. A count or sum with nothing in the month is zero; an average, a lousa or a balance that does not exist is missing.
- **Averages** are value ÷ quantity of the priced items of that month, exact, before the formula.
- **The unit** comes from D5's table once per series. The series must agree; one of only constants takes the others' unit; at least one series has a figure. A unitless series and one in R$ are different units. `format` applies to all the series.
- **The `mixed_units` warning** is the chart's, once, with the units involved. Mixing "in the month" and "at the month's end" is shown by the screen from the catalog, not by a warning.

### D13.9 The catalog (points 6 and 12)

`GET /dashboard/catalog` gains `charts` (what the member may add: id, shape, each option with whether it is required, `customizable`, and from S2c the equivalent `series` and `format`), `categories` (id, name, kind, only with `category:read`; payroll ones only with a payroll permission; never the inter-company ones) and, on each metric, `reads`: a list of `now`, `month`, `month_end`. A number card takes only metrics that read `now`; a formula by month takes only the other two. **Delta 6:** `reads` comes with G10, for the history of a number (D14.5). **Delta 7:** the metrics that read only `month` come in `month_metrics`, apart (D15.4).

| Metric | Reads | Permission |
|---|---|---|
| `inventory.stock`, `finance.board_price` | `now` and `month_end`: **the same metric as S1** | S1's |
| `finance.account_balance` | the same | `now`: S1's, `account:read`. `month_end` (chart 2 and a formula by month): **also `transaction:read`**, because the difference of two months gives what was left in the month (chart 5) |
| `finance.money_in`, `finance.money_out` | `month` | `transaction:read` |
| `finance.expenses_without_personnel` | `month` | `finance_report:read` |
| `finance.expenses_with_personnel` | `month` | the same, and `payroll_summary:read` or `payroll:read` |
| `finance.category_amount` (`category_id`) | `month` | `finance_report:read` and `category:read`; for a payroll category, also a payroll permission |
| `finance.grain_bought`, `grain_sold`, `grain_bought_value`, `grain_sold_value`, `month_purchase_price`, `month_sale_price` | `month` | `finance_report:read` |
| S1's other metrics | `now` | S1's |

- In a chart, `inventory.stock` without `harvest` is **every harvest and sem safra**. In a number card S1's rule stays.
- The new grain metrics are not S1's `position_bought` and `average_purchase_price`: those are of a whole harvest, these of a month. The rows counted are the same, tested by adding every month of one harvest.
- `customizable` marks the charts of the spec's Σ from S2c on. Their equivalent `series` (`{ key, formula }`) and `format` come in the catalog, **already resolved for the member's permission** ("Despesas por mês" with or without personnel). The screen fills in the options and keeps no copy of a formula. They live in `dashboard` beside the chart ids, with a test that both give the same values.
- A chart that takes a product is not offered without `product:read`: the member could not choose one.
- **The screen owns** each chart's name, group, order in the list and empty text; the API owns its id, shape, options and permission. A suggested title over 60 characters is cut at 60 with "…", as S1's suggestions.
- **Chart ids,** the spec's 1 to 21 in order, are `ReadyChartId` in the contract fragment. S2d names its own.
- The kinds follow the spec's tables, checked at evaluation as in D4.

### D13.10 The drawing (point 8)

**Plain HTML and CSS, no library.** The shapes are two, with at most 14 columns of 3 series or 8 bars; there is no line, zoom or tooltip; and every value is already text on the card (AC-43). The expense report draws its bars this way. Recharts would add a dependency, and its SVG would still need the same table for a screen reader. The drawing is `aria-hidden` and the table is the content. The design system's mention of Recharts is the designer's to change. If a later slice brings lines, the choice is made again.

### D13.11 Slices and files (points 1 and 13)

| Slice | Owner | Delivers |
|---|---|---|
| **S2-0** | `dashboard`, then the frontend | the tolerant reader and the unsupported card (D13.2) |
| **S2a** money | `finance`: D13.7's fragments, `account_months`, `account_balances`, `open_by_due`, `categories_by_month`. `dashboard`: storage of `ready`, the answer, the save's count, charts 1 to 11. Integration: adapters, JIT off (D13.1), the charts' caps in `dashboard_limit.rs` and their route (D13.5), `assistant-operations.txt`, `openapi.json`, `schema.ts`. Frontend | charts 1 to 11, loading by view |
| **S2b** grain | `finance`: `trades_by_month`, `board_prices_by_month`. `inventory`: the three stock calls. The same others | charts 12 to 21 |
| **S2c** own charts | `dashboard`: `series`, D13.8, `reads`, Personalizar; the migration and the body limit of D13.6. Integration, frontend | "Monte o seu gráfico". **Delta 7:** the slices of D15.11, without the migration |
| **S2d** the rest | one module at a time | charts 22 to 34 |

- **The label waits for S2c.** S2a reads only `ready`, so a stored card with `series` is an unsupported card and personal data as a whole. `/cards/{i}/series/{j}/label` enters `personal_fields` in the commit that starts to read `series`.
- **`reads` on the catalog's metrics comes with S2c** (D13.9): only a formula by month uses it.
- **Publishing.** S2-0 goes on air in a publish of its own, before S2a. S2a's branch contains S2-0, so it is merged only after that publish, and its server and the charts' screens go out together.

Each slice goes through the whole track, with its `EXPLAIN` for the DBA and QA [Security] on the permissions.

**S2d's sources:**
- `finance`: open amounts by partner and category (measured), paid by supplier, trades by partner, withdrawals and input purchases by month.
- `inventory`: losses by month, dated as in D13.4.
- `WeighingFigures` (new port): the final weight by month and direction, with the filters of `find_inbound_totals`, in grams, without its rounding to kg.
- `FieldFigures` (new port): harvested by month; and, per plantio of one harvest, area, final weight and applications. The plantio's expenses come from `finance` in a second call. `dashboard` divides exactly, and a test compares with `GET /farming/reports/harvest`.
- `PartnerNames` (new port, `party`): one statement, called after the ranking, for the partners shown and those tied with the last one, because ties go by name.
- **Names (C-6):** only after both permissions of the chart pass, and only in that answer: never in a log, an error, the audit or the export. A purged or removed partner shows as `party` answers it on the other screens.
- These statements are not measured, except the one marked. They are not built before their `EXPLAIN`.

### D13.12 Validation of S2

- **Reader:** a layout with an unknown kind, chart, metric and field: the others answer, the unknown one survives a reorder with the same content, a forged `unsupported` id is 400, and that of a card this build reads is 409. One left out of the save is put back, only `remove_unsupported` takes it out, and with no room for it the save is 422 and the stored layout stays. A layout saved by S2a reads the same in S2c. A dashboard saved in S1 is not rewritten (AC-45).
- **Statements:** each one alone in its call (D7's counting executor); every rule of D13.4; the equalities of D13.7; another company's product, account and category.
- **Month's edges:** 23:30 on the last day in Brasília, the turn of the year, February.
- **Answer:** AC-30 to AC-37 and AC-46 to AC-50 with the spec's numbers; no value, month or name in `no_permission`; no trace of payroll without the permission, with and without payroll in the period.
- **Formula:** AC-53 to AC-57; the property test of D5 with missing months.
- **Load:** 24 charts on the screen; the second request only after 3 s; **four members of one company, three scrolling charts and one opening the home, whose numbers never wait for a chart**; 503 and its retry.
- **Names:** without `product:read` or `harvest:read`, no name in any field.

### D13.13 Rulings and texts

Settled in the review of 2026-12-24:
- **Payroll inside an ordinary category.** An employee's payment may carry any expense category. "Uma categoria por mês" and `finance.category_amount` leave payroll titles out of an ordinary category **for everyone**, with the note "Contas de pessoal não entram neste gráfico.", so two members see the same number.
- **Third parties.** An owner with 100 sc in one harvest and −30 sc in another counts 100: only the balances above zero, filtered before any sum.

Texts that wait for the user's approval, in the product owner's list:
1. the unsupported card;
2. a record not found in a chart, neutral: "Este registro não existe mais. Edite o card.";
3. a hidden name of a product and of a harvest;
4. the payroll note above, in chart 11;
5. the sentences for the screen reader of the bars, due and delay charts;
6. the note for money dated after the current month, an account's opening included;
7. the note for what was settled without money moving, in charts 4, 9, 10 and 11.

## D14. The new model: grid, sizes and typed formulas (Delta 6, proposed)

The rules are in [custom-dashboard-grid](../product/features/custom-dashboard-grid.md) (G1 to G14, AC-61 to AC-107); this section says how they are stored, evaluated, bounded and built. **Waiting for the user:** D-1 to D-4 of that file. Each one is marked where it lands, with the recommended option written in; none is decided.

Checked on 2026-12-25 against `main` @ f5592415, the tolerant reader @ 3b290483, S2a's server @ 7598e8ba and G2's work in progress. S2-0 and S2a are not on `main`.

### D14.1 The stored card

Three optional fields on a card of any kind. `layout_schema` stays 1 (D13.2's reasoning) and there is **no migration**.

```json
{ "id": "…", "kind": "number", "title": "Caixa", "width": 2, "format": "auto", "formula": { "…": "…" },
  "grid": { "x": 0, "y": 0, "w": 6, "h": 4 }, "model": "number_chart", "phone": 3 }
```

| Field | Value | Absent when stored |
|---|---|---|
| `grid` | whole cells on 12 columns: `x`, `y` from 0; `w`, `h` from 1; `x + w` at most 12; `y` at most 999 | the screen places the card (below) |
| `model` | the chosen model, a token `^[a-z_]{1,40}$` | automatic: the richest that fits |
| `phone` | the order on the phone, 0 to 999; ties follow the reading order | after the ones that have it, in reading order |

- **`width` is still written,** for older readers. With a `grid`, the server derives it and ignores the one sent: `w` up to 4 is 1, up to 8 is 2, more is 3. So 1, 2 and 3 come back from 4, 8 and 12. S2a's code refuses a chart of width 1, which a 4 × 3 chart derives: G8 accepts 1 to 3 before any chart is saved.
- **Old cards are placed by the screen, when it reads** (AC-70, AC-71), and written only by the member's save, every card at once. The height of 3 rows is decided from the formula alone (a bare figure with `harvest: current` and no `season`), so nothing moves when the values arrive. A card without a readable place, or whose place is taken, goes after the last row by the same rule. The server computes no placement.
- **In a `PUT`, an absent field keeps what is stored** under that id, so an older tab loses nothing. `model: null` goes back to automatic. A removed card takes its fields away.
- **The server refuses** (422 on `cards/3/grid`) a sent place out of the grid, a sent size out of the kind's bounds, and an overlap between two places **sent**. Bounds: number 3 to 12 by 2 to 6, chart 4 to 12 by 3 to 8. The narrower limits by model are the screen's, because "Número" or "Safras" may depend on the product.
- **Overlap is checked on the merged layout.** A place sent wins over one kept from the stored card, whose `grid` is dropped; of two kept ones, the first in the order of `cards` stays. The card without a place goes after the last row. It is never a 422: an older tab doesn't send places and couldn't correct them.
- **Empty rows are not refused**: closing them is the screen's rule. **D-3 (waiting):** (a), empty rows close by themselves. Option (b) would change only the screen.
- **Presentation never makes a card unreadable.** A stored `grid`, `model` or `phone` that this version doesn't accept is kept, takes no part in the overlap check, and is **never answered**, by the `GET` or by a save: the screen sees it as absent, and replaces it only by sending a new one. The server doesn't check `model` against the list, so a new model needs no server change; the screen treats a name it doesn't know as automatic.
- **An unsupported card** may be sent with `grid` and `phone`: only these two (and `width`) change in the stored card. Without this, a member couldn't move it out of another's way. The rest stays as stored. **Its kind's bounds don't apply,** since this version doesn't know them: only the grid's do (`x + w` at most 12, `h` 1 to 999), on reading and on saving, so a later version's tall card can still be moved.
- The screen sends the cards in reading order, which is what an older version shows.
- **Size.** The three fields add about 2 KB to 24 cards, so a dashboard near 32 KB could never save its first place. The body of `PUT /dashboard` goes to **36 KB**, in `dashboard` and in `dashboard_limit.rs`, **already in G2**: the version one may return to must accept a dashboard that G3 let grow. The table's 65,536 still covers it. The routes share one limit, so the preview's body goes to 36 KB too. Going back from G2 to the version before it, a dashboard above 32 KB is read as it is, but a save is refused until it fits.
- **Audit and export:** a field this version accepts is not personal. One that is kept without being accepted stays personal, as all three are in G2.
- **D-2 (waiting):** (a), the phone edits and has its own order. With (b), `phone` is never written.

**Release rule.** G2, which reads and keeps the three fields and accepts 36 KB, is **published before** G3, which writes them. After G2 no slice needs a publish of its own before it: a new kind, function or reference is an unsupported card to an older version (D13.2), kept whole. `api` and `web` go up and back together. After the first place is saved, going back to release 1 is not allowed.

### D14.2 The typed formula

**The tree stays the only contract.** One parser and one printer, both on the screen; the server receives and validates the tree and never sees text. A second parser would be a second definition of precedence.

- **Precedence:** unary minus, then × ÷, then + −, left to right. The decimal comma, `;` and the refused dot are the product's.
- **Trees written:** a run of + is one `add` and a run of × is one `mul` (up to 8, then nested), as today's editor writes them, so the units and the warning come out the same. The rest is nested to the left: `[A]/[B]*[C]` is `mul(div(A, B), C)`, which gives R$ from R$ ÷ sc × sc.
- **`-5` is the constant −5; `-x` is `mul(-1, x)`,** and prints as `-x`. The −1 counts as one of the 12 numbers.
- **Untouched text keeps the stored tree.** The editor holds the original and replaces it only when the text changes (AC-94). The printer writes the parentheses the tree needs, and a test proves parse(print(tree)) has the same value, unit and warning.
- **A figure is one token,** stored as `metric` and `params`. The text is printed from the current catalog, so no name is stored. A name typed or pasted becomes a token only when exactly one option has it.
- **The field uses ProseMirror,** already installed and already used for chips in `printable_forms`: a plain text input can't hold a token with an id. It has the role of a text box. No new dependency.
- **Names the screen can't print:** with `product:read`, `harvest:read` or `account:read`, an id out of the catalog is "não encontrado"; without it, the token says only that the name can't be seen, never that the record was removed. The name of an unreadable metric is in the screen's own list (`metrics.ts`).
- **Live result:** `POST /dashboard/preview`, half a second after the last key, one at a time; an answer to an older text is dropped.

### D14.3 Functions (G11)

New nodes, beside `op`:

```json
{ "fn": "sum" | "avg" | "min" | "max" | "if" | "if_error" | "abs" | "round", "args": [ … ] }
{ "cmp": "eq" | "ne" | "lt" | "le" | "gt" | "ge", "args": [a, b] }
```

`cmp` is accepted only as the first argument of `if`; anywhere else, and any unknown name or wrong number of arguments, is refused at save and preview. The names are kept, so a formula reopens as written (AC-102).

| Function | `args` | Value | Unit |
|---|---|---|---|
| SOMA `sum` | 2 to 12 | as `add` | as `add` |
| MÉDIA `avg` | 2 to 12 | the sum ÷ how many; the count is not a number of the formula | as `add` |
| MÍNIMO `min`, MÁXIMO `max` | 2 to 12 | exact comparison | one unit, below |
| SE `if` | `[cmp, a, b]` | evaluates `cmp`, then **only the chosen side** | one unit for `a` and `b`; the comparison adds its own warning |
| SEERRO `if_error` | `[a, b]` | `a`; `b` **only** when `a` is a division by zero | one unit |
| ABS `abs` | 1 | without the sign | kept |
| ARRED `round` | `[a, {"const": "0".."6"}]` | half away from zero, by quotient and remainder as `Amount` already does | kept |

- **Comparisons are exact,** before any rounding: two numbers that look equal on the screen may differ. ARRED on both sides compares what is seen. `Ratio`'s ordering doesn't multiply, so it can't overflow.
- **Units come from the shape, never from the side chosen;** otherwise the warning would come and go with the values.
- **A side made only of constants takes the other side's unit** in `min`, `max`, `if`, `if_error` and `cmp` (as the series of D13.8). `sum` and `avg` keep the rule of `+`. Without this, `MÁXIMO([Saldo];0)`, a `SEERRO` of R$ ÷ sc with 0 and the product's own example `SE([Estoque]>1000;1;0)` would warn of mixed units, and the first two would lose their unit. AC-104 says the same. Only the values decide it: an `if` between two constants is made only of constants whatever its condition compares, also inside another function, and a condition that mixes units keeps its own warning.
- **Permission and missing values come before the arithmetic.** Every figure of every branch, the condition included, is checked and then read, as `card_value` does today. One that is `no_permission`, `unavailable`, `failed` or `no_current_harvest` gives the whole card that state, also in the side not chosen. So the state never tells which way the condition went.
- **For the developer of G11 and G13:** that check rests on `Formula::metrics()`. It must walk every argument of `fn` and both sides of `cmp`, and be called on the **resolved** formula (D14.4) in all its callers: `evaluate`, `without_permission`, `card_value`, `needs.rs`, `product_rules.rs` and `distinct_leaves`. An unresolved `card` leaf has no metric, so a caller that skips this would let a hidden figure pass as permitted. On the screen, `leaves.ts` walks only `op` and has the same need in G12 and G14.
- **SEERRO catches `division_by_zero` and nothing else.** Not `too_large`, not a missing price, not a permission.
- **Lazy evaluation is only about arithmetic:** a division by zero or a value too large in the side not chosen doesn't matter.
- **By month (D13.8)** the same rule holds inside each month: a figure missing in any branch makes that month missing.
- **Limits.** 12 numbers, every constant included, ARRED's places too. **Depth goes from 12 to 24 for every formula:** with one-argument functions, 12 numbers no longer bound it (`ABS` over a chain of 12 is 13). A tree of 24 stays far from the JSON reader's own limit of 128. A formula with a function is never "a bare figure", so a current-harvest leaf in it names its `season`, and it never answers `lines`.

### D14.4 A card used in another (G13)

A new leaf, `{ "card": "<id>" }`, alone in its object, for a card of the same dashboard.

- **Resolved first.** The server replaces the leaf with the other card's formula before the permission check, the product rules, the 48 calls and the evaluation. So permissions, states, units and "same snapshot" need no rule of their own. The value is the exact one, before rounding and before that card's `format`.
- **Limits, without building the tree.** Numbers and depth of each card are computed once per card, from those of the cards it uses, with saturating sums. A card over 12 numbers or depth 24 is never expanded: a chain of cards that each use the previous one twice doubles at every step.
- **What breaks a rule:** a circle, itself included; more than 12 numbers or depth 24; using a chart or a card that answers `lines`.
- **A save refuses only what it introduces.** The whole merged layout is checked, and a card that breaks a rule is 422 on its formula when that card, or one it uses directly or not, **is new or has another formula** in this save. So enlarging a card that pushes another over the limit is refused, and renaming or moving one is not. Today `update.rs` checks before the merge; G13 checks after it.
- **A violation already stored never blocks a save.** It can exist: a version that can't read card A accepts a B that closes the circle, and a used card starts to answer `lines` when its product becomes a grain. The card is kept and answers `unavailable` with `card_not_usable`, and so does every card that uses it. It is not expanded, reads nothing and counts nothing in the 48 calls, at a save and at a read. The resolver marks what it visits, so a circle ends.
- **Also accepted, and `unavailable`:** a card not in the layout, `card_removed`; an unsupported card, `card_not_usable`.
- **Preview.** Since nothing is saved until "Salvar", a formula may use a card that is new or changed on the screen. `POST /dashboard/preview` gains `uses`: the unsaved cards it needs, directly or not. They win over the stored ones, and nothing of them is stored or logged. **From G13 `POST /dashboard/charts/preview` takes `uses` too,** with a number card, or its history would come from the stored version of the cards used. In a preview, a broken rule is 422 for an unsaved `card` and `card_not_usable` for a `card_id`.

**Wiring the screens to it (G14, still to do).** The parts are ready in `frontend/src/features/dashboard/` and no page uses them yet:

- `FormulaBar` receives `board`: the cards as they are on the screen, unsaved changes included, the ids of the unsaved ones, and the values.
- `RemoveCardDialog` replaces the removal dialog of `dashboard-section.tsx`, the only one today, and serves any removal added to the organize panel (`organize-panel.tsx`), whose dialog now only discards a new order.
- `lib/known-card.ts` must accept `fn` and `card` in a formula, or the page shows those cards as unsupported.
- A preview that reaches a card removed on the screen and not saved yet would get its stored value, because `uses` can't say that a card was removed. The screen says "O card usado nesta conta foi removido." instead of the answer.
- A save refused because of `percent` on a result with a unit is 422 on the card's format, also when the change was in a card that it uses. The message goes to the format field when that card is open, and names the card when it isn't.

### D14.5 Sizes and past values (G8 to G10)

**No answer depends on the size.** The server doesn't know which model is drawn. The screen picks it, and asks for nothing when an element changes size, unless the new model needs the history below and it wasn't read yet.

**History of a number.** `POST /dashboard/charts/preview` also takes a number card, and always answers the same: `chart`, with the last 6 months (the current one `in_progress`) in one series with the key `value`; `value`, today's; and `comparison: { month, value, difference }` with the end of last month, or `null`. The server subtracts, exactly. `GET /dashboard/values` doesn't change, so the number never waits for its history. The history **loads by view, as a chart (D13.5):** asked only for a card on the screen whose model needs it, after `values` has answered, in the same queue of at most two. While it loads, or if it fails, the number stays. It uses the charts' caps and counts alone in the 48 calls, where 12 figures always fit.

Offered only when **every** figure has a past value and there is at least one figure:

| Figure | Past value | Available |
|---|---|---|
| `finance.account_balance` | month's end; also asks for `transaction:read` | G10, with S2a's `account_months` |
| `inventory.stock` of the company, `finance.board_price` | month's end, with S2b's statements | after S2b, with the permission of each number. A stock with one line per harvest has several values, and no history |
| `inventory.stock` of third parties | none: the sócios left out are today's, and the list has no dates, so making a partner a sócio would change every past month | not in this version, because the list of sócios has no dates. **Amended 2026-12-25:** it was planned with S2b. Chart 18 keeps showing it by month, with the note `todays_shareholders`, which a number has no room for |
| the totals to receive and to pay, overdue, contracts, position, average prices, capacity, the counts | none: only today's is known | never |

- The catalog's `reads` (D13.9) says this to the screen. It comes with **G10**, not S2c, and leaves out `month_end` when the member lacks the extra permission.
- A figure without a past value is 422 there; without the permission, `no_permission` for the history only.
- `harvest: current` with a `season` uses **today's** harvest in every month. A bare one, "Safras", has several values and no history.
- Today's balance counts entries dated ahead and a month's end doesn't, so the difference may include them: the note `money_dated_ahead` goes with the answer.

**Where the product's size table doesn't fit the answers:**
- "Resumido" shows "the current month's value". `overdue_by_delay` has delay bands and no month, and `open_by_due_month` also has "Vencidos" and "Depois". Proposed: the current month where there is one, else the first column.
- "Número e comparação" and "Número e gráfico" were offered in G10 for the balance alone; since then, also for the own stock and the lousa (the table above).
- "Maiores" works as written: `{n}` is the bars not shown plus `rest.count`, a count and not a sum of money.

**Models** (`model`): `number`, `number_details`, `number_comparison`, `number_chart`, `harvest_list`, `chart_small`, `chart`, `chart_table`, `bars_top`, `bars`.

### D14.6 Dragging

**Our own, with pointer events.** `react-grid-layout` is the fallback.

| | `react-grid-layout` 3.1.0 | Ours |
|---|---|---|
| Registry, 2026-12-25 | MIT; peer React ≥ 16.3; depends on `react-draggable` and `react-resizable` 5.0.0, both MIT. 3.0.0, a rewrite, is of 2026-12-16 and 3.1.0 of the day after | no dependency |
| Making room (AC-75) | each step starts from the layout the last step left. With only empty rows closing, whoever was pushed doesn't return when the element goes back. It needs a compactor of ours that recomputes from the start of the drag | the same function G3 already needs for buttons, keyboard and undo, called from the layout at the start |
| Keyboard | resizing on its default handle, with labels in English; no moving | G3's |
| What it saves | pointer to cell, the mark, scrolling at the edges, dropping from outside | to be written in G4 |

G3 must write the rule of the grid as a pure function, `arrange(start, id, place)`, before any dragging exists. The library would then bring only the pointer handling, and would have to be kept from applying its own rule. If G4 doesn't fit in its day, it takes the library with that function as its compactor and our own handle, loaded only in "Editar". **The license gate runs in the slice that adds it.**

**D-1 (replaced on 2026-12-26 by the user: the page has no "Avisos"):** until then, (a), "Avisos" stays a fixed strip, outside the grid and the stored layout. Option (b) would add a kind of card, after G2.

### D14.7 Slices, owners and order

At most two developers at once on this: one owner of `backend/crates/dashboard/**` and one of `frontend/src/features/dashboard/**` with `src/app/(app)/painel/**`. Two instances never share a module, so the screens go one after the other. **Integration** alone edits `backend/app/**`, `openapi.json`, `schema.ts`, `package.json`, the navigation and the home page.

| Slice | Server | Screen | Integration |
|---|---|---|---|
| **G1** | none | the ready-made dashboard by itself | navigation, home |
| **G2** | S2-0, keeping the three fields, 36 KB | S2-0 and passing them back | 36 KB in `dashboard_limit.rs` |
| **G3** | **accepts `grid`, `phone` and `model` together:** one change to the same merge and validation | `arrange`, placing old cards, the grid; then "Editar". Two branches, published together | contract |
| **G4**, **G5** | none | dragging; the gallery | none |
| **G6** | done in G3 | the phone | none |
| **G7** | none | parser, printer, the bar | none |
| **G8** | S2a's server on top of G2 and G3: chart width 1 to 3, the three fields on a chart card | the charts' sizes | S2a's adapters, caps and route; contract |
| **G9** | none | bars | none |
| **G10** | the history of a number, `reads` | choosing the model, comparison, small chart | contract |
| **G11**, **G12** | D14.3 (G11) | the functions in the bar (G12) | contract |
| **G13**, **G14** | D14.4 (G13) | the same in the bar, and removing a card in use (G14) | contract |

- **Server:** G2 → G3 → G8 → G10 → G11 → G13. **Screen:** G1 → G3 → G4 → G5 → G6 → G7 → G8 → G9 → G10 → G12 → G14. The two run in parallel; a screen whose slice changes the contract (G3, G8, G10, G12, G14) waits for its server slice **and for the integration's `schema.ts`**. G11 and G13 don't depend on G8 and may go first.
- **D-4 (waiting):** (a), G7 before G8 and G9. Option (b) swaps them on the screen's side and changes nothing here.
- **S2a's server doesn't enter `main` before G8.** Not publishing it isn't enough: everything on `main` goes out in the next publish, and S2a as it is saves charts of width 2 or 3 with no place. G8 merges it with its corrections.
- **Publishes:** G1 and G2 first; everything else after, in any grouping that keeps a server slice with or before its screen.
- **S2b and S2c after.** S2b brings the history of the stock and the lousa. S2c keeps its migration and its one-way release (D13.6), and `reads` is already there. **Delta 7:** S2c has no migration and is not one-way (D15.9).
- **Track:** Full for G2, G3, G8, G10, G11 and G13 (stored data, permissions, money); QA [Security] on G11 and G13 checks D14.3's states.

### D14.8 Validation

- **Layout:** AC-70's example; a dashboard of release 1 read, not written, then saved whole; every `w` against its `width`; an absent field kept, `model: null` cleared; an overlap, a place out of the grid and a size out of bounds refused; an unknown model and a malformed stored place kept; neither of them answered; a place sent over a kept one, and an older tab's save, never a 422; an unsupported card taller than any known kind moved with the rest intact; 24 cards at the old limit still save with places.
- **`arrange`:** never an overlap nor a column past 12; going back to the start gives the start; random sequences.
- **Text:** AC-88 to AC-95; the round trip of random trees, those of today's editor included.
- **Functions:** AC-101 to AC-104; D14.3's units row by row; the property test of D5 with every function; for each state and each function, a hidden or missing figure in the condition, in the chosen side and in the other; SEERRO over each state.
- **References:** AC-105 to AC-107; circles of 1, 2 and 24 cards, refused when introduced; a stored circle, a stored card over the limit and a used card that became `lines`: another card is still saved, and they answer `card_not_usable`; a doubling chain never expanded; an edit that breaks another card; `uses` over the stored card, in both previews; a hidden figure two cards away, in each side of a `cmp` and of an `if`.
- **History:** AC-100; the month's end equals chart 2's; without `transaction:read`; an entry dated ahead; the number answers while its history is slow.

### D14.9 Texts that wait for the user

Beyond the product file's list: a place or size refused; another card pushed over 12 numbers by this edit; a card that can't be used in this version; a name the member can't see inside a figure; a function typed before G12, when there is no list to show; the depth message, now reachable in the bar.

## D15. Own charts: "Monte o seu gráfico" and "Personalizar" (S2c, Delta 7, proposed)

The spec is [Monte o seu gráfico](../product/features/custom-dashboard.md#monte-o-seu-gráfico) (AC-53 to AC-58). D13.2, D13.3, D13.8 and D13.9 already decided the stored form, the answer and the formula by month. This section checks them against `main` @ 26a9d3fb and closes what they left open. **It changes one accepted decision: S2c has no migration** (D15.2).

### D15.1 What exists and is reused

| Need | Already there |
|---|---|
| A formula applied month by month, with missing months | `evaluation/history.rs` (G10): one reading per figure for the window, D5's evaluator per month |
| Every figure by month | the ports of the ready-made charts (S2a, S2b, S2d). **No new SQL and no new port** |
| One chart, unsaved or stored | `POST /dashboard/charts/preview` |
| Limits, waiting and `busy` | `dashboard_limit.rs`, charts' caps (D13.5) |
| Drawing, queue, table, notes | `chart-card.tsx`, `use-chart-queue.ts` |
| Writing a formula | `FormulaBar`, functions included. The page of chips is not built again |
| Seeing a chart before adding it | the preview of G15 (AC-108 to AC-113 of [custom-dashboard-grid](../product/features/custom-dashboard-grid.md)). Its spec is approved; its code is not on `main` |

No new dependency, table, column, route, permission or event.

### D15.2 Storage

D13.2's second form, as it is written there: `kind: "chart"` with `months`, `format` and `series`, in the member's `layout`, plus D14.1's `grid`, `model` and `phone`. In the code, `ChartCard` holds **either** a `ReadyChart` or a `SeriesChart`; a card with both, or with neither, is 400.

- **Nothing stored is rewritten.** `layout_schema` stays 1. "Personalizar" replaces `ready` by `series` in one card, under the same id, only in the member's own save. Both are `chart`, so D13.2's rule on `kind` allows it.
- **No migration (replaces D13.6's).** It would only widen a `CHECK`, and it would cost the way back: a binary does not start on a database with a migration it does not have. Measured on generated JSON, longest names, as the table counts it (limit 65,536 bytes):

  | Dashboard | Size |
  |---|---|
  | 24 own charts of 2 figures | 16 KB |
  | 24 own charts of 6 figures, every filter filled | 45 KB |
  | 20 own charts of 12 figures, every filter filled | 60 KB |
  | 24 own charts of 12 figures, every filter filled | 72 KB: **does not fit** |

- **The body goes from 36 KB to 64 KB**, in the two places that hold it, changed together: `LAYOUT_BODY_LIMIT` (`infra/http/mod.rs`) and `BODY_LIMIT` (`dashboard_limit.rs`). The preview shares the limit. What fits the table always fits the body.
- **A layout over the table's limit is 422 on `cards`,** not today's 500, and changes nothing. The repository recognizes the constraint `dashboards_layout_size` in its own `insert` and `update` and answers it as a conflict of that name, so `shared_kernel` does not change. **In `write`, that branch comes before the generic `Conflict`,** which means a stale version: in the other order the member would be told to reload, for nothing. If members ever reach it, the `CHECK` is widened then, in a release of its own.
- **D13.6's promise changes:** "24 cards always fit" no longer holds for 24 charts close to 12 figures each with every filter.

**Rejected:** a table per chart or per series (the version, the order, the place, the purge, the export and the audit are the layout's, and a save would write two places); storing the text of the formula (D14.2); D13.6's migration.

### D15.3 Limits and validation

Checked by the server at a save and at a preview, whatever the screen did. A stored card is read by the same rules (D13.2).

| Rule | Refused with 422 on |
|---|---|
| 1 to 3 series; at most 12 numbers in the whole chart, constants included; at least one figure | `cards/3/series` |
| one unit for all the series; one made only of fixed numbers takes the others' | `cards/3/series` |
| `months` 6 or 12 | `cards/3/months` |
| label of 1 to 40 characters, under the title's text rules | `cards/3/series/1/label` |
| depth 24 (D14.3); only figures that read `month` or `month_end`; no `season`, `due_until` or `harvest: current`; a harvest only for grain; no `{ "card" }` leaf (question 1) | `cards/3/series/1/formula` |
| `percent` only when the result has no unit | `cards/3/format` |

- **An absent `harvest` means every harvest and sem safra** in a series, and the current one in a number (D13.9). So a series never goes through `reads_current_harvest`, `select_harvest` or `needs.rs`: it has its own reading of the filters.
- The rules that need the product (unit, grain) load it in the save's reading, as `product_rules.rs` does for numbers, and are **not raised for a product that is not found** (D4).
- **A number card refuses a figure that reads only `month`** (422 on its formula): the ids below enter the same `Metric::parse`.
- Two series may have the same label.
- **Functions are accepted** (D14.3). A figure missing in any branch makes that month missing, SEERRO included.

### D15.4 The figures

D13.9's eleven, and six more for S2d's charts, **which come last, in S2c-5**. Each has the permission, the kinds and the statement of its ready-made chart.

| Metric | Reads | Filters | Permission | Kinds |
|---|---|---|---|---|
| `finance.withdrawn` | `month` | product, harvest | `withdrawal:read` | `GrainMerchant` |
| `weighing.weighed_in`, `weighing.weighed_out` | `month` | product | `ticket:read` | `GrainMerchant` |
| `inventory.grain_lost` | `month` | product, harvest | `movement:read` | both |
| `finance.input_purchases` | `month` | — | `input_purchase:read` | both |
| `farming.harvested` | `month` | `crop` (required), harvest | `field_harvest:read` | `Farm` |

- **Kinds of D13.9's:** the money figures are for both. `finance.grain_sold` is for both, because of chart 21; the other five of trades are `GrainMerchant`'s. The stock of `third_parties` in a series is `not_served` to a `Farm` (AC-52).
- **The stock of third parties is accepted in a series,** with the note `todays_shareholders`; in the history of a number it stays out (D14.5).
- `category_id` and `crop` are new filters, taken only by `finance.category_amount` and `farming.harvested`. `crop` comes with S2c-5.
- **The catalog lists the figures that read only `month` apart, in `month_metrics`.** Everything on the screen that reads `metrics` takes them as figures of a number card, so an open tab, or the screen of the version before, would offer "Entradas" as a number that can't be saved. The bar of a series receives `month_metrics` plus the `metrics` that read `month_end`. `FormulaBar` already receives its catalog, so it does not know the difference. `GET /dashboard/catalog` goes through `Metric::ALL`, the list `Metric::parse` reads, so **the commit that adds the ids also keeps them out of `metrics`**: until S2c-2b its answer is identical to today's.
- **One definition per figure.** The functions that turn a source's answer into months (payroll left out, a canceled withdrawal, the average) leave `chart_evaluator.rs` and `history.rs` for one file, `evaluation/month_figures.rs`, used by the ready-made charts, the history and the series. The rule that drops payroll exists once.
- **The products and the harvests of the whole chart are loaded once, in one call each, before any figure.** The reader loads products only the first time and replaces its harvests at each load, so `chosen_grain`, which loads for one product, is not reused per figure: the second product would be `not_found`. Each figure then only checks its product and harvest against what was loaded.

### D15.5 Permission and isolation

- **Who sees it.** Only its owner: no route takes a user id (D4). What can change after a save is the owner's own permission.
- **Every figure of every series is checked at every read, before a transaction is opened,** constants and the side not chosen of a function included. Without one of them the whole chart is `no_permission`: no value, month, unit, note or label goes out.
- **One function decides, over the whole leaf:** `month_refusal(leaf, actor, kind)` answers `no_permission`, `not_served` or nothing, in that order. The evaluation, `month_metrics` and the `series` of the catalog all use it. Its `match` names every metric, **with no `_`**: a figure that reads only `now` is refused, and a new one does not compile until someone decides. It takes the leaf, not the metric, because the answer depends on the filters:

  | Leaf | Needs |
  |---|---|
  | most figures | one permission, D13.9's or D15.4's |
  | `finance.account_balance` | `account:read` **and** `transaction:read` |
  | `finance.expenses_with_personnel` | `finance_report:read` **and** (`payroll_summary:read` **or** `payroll:read`) |
  | `finance.category_amount` | `finance_report:read` **and** `category:read`; a payroll category, also a payroll permission, known after the reading |
  | `inventory.stock` of `third_parties` | `stock_balance:read`, and never in a `Farm` |

  `Metric::readable_by`, `month_end_readable_by` and `served_to` **never decide a series**: a `Definition` has one permission, and `served_to` ends in `_ => true` and does not see the owner. They stay for the numbers.
- **By month, a figure asks what its chart asks,** not what the number asks: a balance also needs `transaction:read` (D13.9).
- **Payroll.** `finance.expenses_with_personnel` needs a payroll permission before anything is read. `finance.expenses_without_personnel` is the same number for everyone. `finance.category_amount` learns that a category is payroll only from its row, inside the snapshot: then the answer is `no_permission`, and it **wins over any other state of the chart**, as D6's order says, even when that figure was not the first to be read. So **every `category_amount` of the chart is read before any other figure,** and the evaluation does not stop at the first error (the history does). One payroll category refused makes the chart `no_permission`; without one, a category that could not be read makes it `failed`, since nobody knows what it is.
- **What can be deduced.** Money out less the expenses without personnel comes near the payroll, for who has `transaction:read` and `finance_report:read`. Charts 1 and 10 already give this member both numbers, so a series widens nothing. Declared, not closed.
- **A save accepts a figure the member can't read** (D4). The catalog and the bar offer only the readable ones.
- **Company.** Each reading filters `company_id`; an account, category, product or harvest of another company answers `not_found`, the same as a removed one, and never a 422 that tells them apart.
- **`chosen` is `null`** in an own chart, which may have several products: no name comes in the answer. The screen writes the names from the catalog, under `product:read`, `harvest:read`, `account:read` and `category:read`.

### D15.6 Routes

No new route. All stay `closed` to the assistant and refuse integration keys.

| Route | Change |
|---|---|
| `GET` and `PUT /dashboard` | the card with `series`; body of 64 KB |
| `POST /dashboard/charts/preview` | takes that card, unsaved or by `card_id`. `uses` with it is 422 |
| `GET /dashboard/catalog` | `month_metrics`; `customizable`, `series` and `format` on the charts marked Σ, already resolved for the member's permission (D13.9): 12 from S2c-2b, and 28 to 32 from S2c-5 |

**The answer** is D13.3's with `key: null` and the member's `label` in each series. Notes are the union of the figures' notes, each once; `not_profit` belongs to chart 5 and not to its figures, so it leaves with "Personalizar" (question 2). `empty` is D13.3's rule over every series: a goal of fixed numbers is a value, and a balance is one even at zero. The `mixed_units` warning is one for the chart.

`series` in the catalog is a template: the leaves have no account, category, product, harvest or crop, and the screen writes the chart's options into each leaf that takes them.

### D15.7 Cost

- **Calls.** At most 12 figures of two calls (withdrawals and harvested), plus the products, the harvests and the sócios: **27, under the 48** (15 until S2c-5), so a chart is never refused for this. It corrects the 15 of D13.6, written before S2d.
- **One reading per source call.** Today only the stock and the lousa are remembered by month. `account_months`, `trades_by_month`, `categories_by_month` and `category_by_month` must be too, and S2c-5 adds the S2d readings, or six figures of the same trades would run the same statement six times.
- **Time,** from D13.1's table, for the heaviest chart possible (12 different figures of the third parties' stock), at one reading each:

  | Company | One chart |
  |---|---|
  | typical | 0.2 s |
  | large | 4.5 s |
  | one product with 1,000,000 movements | 10 s, under the 20 s of the evaluation; each call under its 8 s |

  An ordinary chart (balance ÷ money out) is one statement: 2 ms and 96 ms. D13.1 has no measure of the withdrawals, scale, losses, inputs and harvested statements: S2c-5 measures them on the large seed, for the DBA, before they enter a series.
- **The numbers never wait** (D13.5).
- **One chart at a time per member,** instead of two, for every chart, from S2c-2b:
  - the server: the charts' cap per member in `dashboard_limit.rs` becomes a constant of its own, 1. The numbers' stays 2;
  - the screen, in the same slice: `isFull` in `use-chart-queue.ts` is one request. A preview goes first in the queue, but waits for the answer before it;
  - **the price:** a slow chart now holds the member's others, which D13.5 avoided after 3 s. A second tab, or a screen reopened during a heavy chart, may show "Tentar de novo".
- **The load** (S2c-2b): the large seed, with the screen's rule (3 s of waiting, one retry after 2 s), before S2c-4 is published.
- **While writing,** one request half a second after the last key, never at each key. Names and titles ask for nothing: the preview sends fixed labels and the screen draws its own.

### D15.8 When something disappears

The card is never changed or removed by the system.

| What | The chart | Comes back |
|---|---|---|
| the member loses a permission of any figure | `no_permission`, whole | alone, with the permission |
| an account, category, product or harvest removed, or never of this company | `unavailable`, `not_found`; the rest of the formula stays editable | with the record, or by editing |
| an account that became a credit card | `unavailable`, `card_has_bills` | by editing |
| the company changes kind | `unavailable`, `not_served` | with the kind |
| a figure is taken out of the catalog by us | it stops being offered. **Its id stays readable forever,** as a chart's (D13.2) | — |
| a source fails, or the time ends | `failed`, whole, with "Tentar de novo" | next reading |
| the member leaves, or the user or the company is purged | the row is deleted (D8) | no |

`finance`'s preview of the card accounts already counts these charts: `find_cards_naming_accounts` looks for `account_id` at any depth. S2c-2a adds the test.

**Audit and export.** `/cards/{i}/title` and each `/cards/{i}/series/{j}/label` are `personal_fields`, from the commit that starts to read `series`. The export carries the card as stored: `contents-and-format.md` names the series' names among the personal data. Logs never have a label.

### D15.9 Going back

**There is a way back,** to any version that has the tolerant reader (S2-0), 26a9d3fb included:

- The version before reads a card with `series` as **unsupported**: kept with the same content, not evaluated, movable, and the other cards work. Its save puts the card back. This holds for the new figures too, since they live only inside these cards.
- A chart that was customized does not go back to its ready-made form there. It returns as it was with the new version.
- That version accepts a body of 36 KB. A dashboard over it is read, and its own charts are sent only by id, so it usually still saves; when it doesn't, nothing is lost.
- The audit and the export of that version treat the card as personal whole (D8).
- **An open tab of the screen before** draws it as unsupported and sends it back as received.
- **Three actions of the member delete such a card there,** and it does not return with the new version: starting again from the suggestions ("restaurar o pronto", which replaces the whole layout), the reset, and removing the card. The same is true of any unsupported card. The delivery record says it.
- `api` and `web` go back together. A return to S1's own reader stays forbidden (D13.2).

Before S2c-4 nobody can create such a chart from the screen. The slices before it, published first, leave a version to go back to that still draws the charts. Recommended, not required.

### D15.10 On the screen

- **"Personalizar"** is in the panel of a chart on the grid, only for a `customizable` one. The preview is the element itself (AC-84). It is a change of the draft: "Desfazer", "Cancelar" and leaving without saving bring the ready-made chart back. The names of the series start as those the chart shows. On the others, the panel shows the sentence of the fixed calculation.
- **"Monte o seu gráfico"** is an entry of the gallery, beside "Conta". It opens **G15's preview**, with the panel's fields under it. Until there is a figure, the preview says "Escolha pelo menos um número do sistema."; then it shows the real chart. **Only "Adicionar" puts it on the grid;** "Voltar" adds nothing. It has nothing to show before that, so it can't be dragged from the gallery.
- **One panel for both:** months, format, and for each series its name and a `FormulaBar`; "Adicionar série" up to 3. The formula enters the draft when it settles, half a second after the last key; "Adicionar" and "Salvar" wait for it, and an unreadable formula blocks both with its message.
- **The bar by month** differs in three places only: the words "(no mês)" and "(no fim do mês)", the harvest's default ("Todas as safras", with no "Safra atual" and no type), and the sentence about the figures not listed.
- **Drawing:** a third filling for the third series, told apart by more than color (`--chart-3` exists; the design is the designer's). "Ver tudo" shows the formula of each series in words (AC-54).

### D15.11 Slices

Track: **Full** for all (stored data, permissions, money). One branch each, at most one day, in this order. The review of a slice can run while the next one is written.

**S2c-1a: one place for the calculations (server; no answer changes)**
- `backend/crates/dashboard/`: `evaluation/month_figures.rs` (new), `chart_evaluator.rs`, `history.rs`, `reader.rs`.
- Accepted when:
  - the tests of the ready-made charts and of the history pass **unchanged**;
  - the same reading asked twice in one evaluation runs one statement (the counting executor); with another account, product, harvest, category or window it runs again.

**S2c-1b: D13.9's eleven figures and their permission (server; nothing visible, nothing stored)**
- `dashboard`: `metric.rs`, `formula.rs` (`category_id`), `application/catalog.rs` (`month_refusal`), `month_figures.rs`, `reader.rs`, `layout_json.rs` (the filter, and the refusal in a number), `usecases/dashboard/catalog.rs`; `docs/catalog-and-evaluation.md`.
- Accepted when:
  - **the answer of `GET /dashboard/catalog` is identical to the one before,** for each kind, with every permission and with none;
  - `month_refusal` is tested for every metric, each permission taken away alone, both kinds and both owners of the stock;
  - figures of two products and two harvests are all right in one evaluation, with one call for the products and one for the harvests; another company's id is `not_found`;
  - a number card refuses a figure that reads only `month`.

**S2c-2a: the card is stored (server)**
- `dashboard`: `chart_card.rs`, `series_chart.rs` (new), `card_field.rs`, `layout_json.rs`, `layout_state.rs`, `update.rs`, `product_rules.rs`, `dashboard_repository.rs`, `usecases/dashboard/mod.rs`, `infra/http/`; `docs/layout-and-formula.md`. Integration: `BODY_LIMIT` in `dashboard_limit.rs`, `openapi.json`, `schema.ts`, `data_export/docs/contents-and-format.md`.
- **Not published without S2c-2b:** until then the preview of such a card answers `failed`.
- Accepted when:
  - every row of D15.3;
  - `ready` → `series` keeps id, place, model and order on the phone; a dashboard saved by 26a9d3fb is read the same and not rewritten;
  - **going back:** a layout with `series`, read and saved by the code of 26a9d3fb (run once, in the integration), comes back with the same content;
  - over the table's limit it is 422 on `cards`, not the 409 of a stale version, and the stored layout stays; a stale version is still 409;
  - labels are in `personal_fields`, a purge erases them, and no log has one; `finance`'s preview of the card accounts counts the chart.

**S2c-2b: the chart is drawn by the server (server, integration, one line of the screen)**
- `dashboard`: `evaluation/series_chart.rs` (new), `chart.rs`, `preview_chart.rs`, `application/catalog.rs`, `usecases/dashboard/catalog.rs`, `infra/http/`; `docs/charts.md`, `integration.md`, and item 1 of "Pending". Integration: the cap in `dashboard_limit.rs`, `openapi.json`, `schema.ts`. Screen: `lib/use-chart-queue.ts` and its tests; `frontend/docs/design/screens/dashboard/home.md` ("never more than two at a time").
- Accepted when:
  - AC-53 to AC-57 pass with the spec's numbers, over HTTP;
  - **for each of the 12 charts marked Σ among 1 to 21, the catalog's `series` gives the same points as the chart,** with and without payroll permission;
  - each permission taken away in turn, in each series, in a condition and in the side not chosen, leaves no value, month, note or label in the answer;
  - a payroll category is `no_permission` inside SEERRO, in the side not chosen of SE, and beside a figure that is `unavailable` or failed; a category whose reading fails is `failed`;
  - every row of D15.8;
  - a member's second chart waits and gets `busy`, in the same company or in another one; a company's third does too; the screen never has two requests of charts at once, a preview included;
  - the load of D15.7.

**S2c-3: reading it and writing it (screen; no entry yet)**
- `frontend/src/features/dashboard/`: `api/chart-types.ts`, `api/dashboard.ts`, `api/keys.ts`, `lib/known-chart.ts`, `chart-model.ts`, `chart-text.ts`, `chart-requests.ts`, `chart-card.tsx`, `chart-plot.tsx`, `chart-table.tsx`; the bar by month: `lib/month-catalog.ts` (new), `formula-text/figure-words.ts`, `formula-text/suggestions.ts`, `lib/validation.ts`, `measure-filters.tsx`. Before it, the designer: `frontend/docs/design/screens/dashboard/charts.md` and `formula-bar.md`.
- Accepted when:
  - a stored chart of 1, 2 and 3 series, of 6 and 12 months, draws in the three models, in both themes, at 360 px and with 200% text, with its table for a screen reader;
  - a missing month shows "—" and its reason, never 0;
  - `no_permission` shows no name, unit or month;
  - the bar by month offers only `month` and `month_end`, never "Safra atual", and the bar of a number is unchanged;
  - an answer it does not know is the unsupported card, and the page stays.

**S2c-4: "Personalizar" and "Monte o seu gráfico" (screen)**
- **Waits for G15's code on `main`:** both edit the same files.
- `card-panel.tsx`, `series-fields.tsx` (new), `gallery.tsx`, G15's preview, `edit-grid.tsx`, `card-controls.tsx`, `lib/gallery.ts`, `lib/chart-choice.ts`, `lib/texts.ts`; `frontend/docs/design/screens/dashboard/home.md`; `frontend/e2e/`.
- Accepted when:
  - AC-58 as D15.10 says it, and leaving without saving changes nothing;
  - AC-109 to AC-111 and AC-113 hold for an own chart: **nothing reaches the grid before "Adicionar",** and "Voltar" returns the focus to the entry;
  - typing asks once when it settles, and renaming asks nothing;
  - the 13th number, the 4th series, two units and a chart of only fixed numbers are refused at their place;
  - on the phone, by keyboard, with a screen reader and with axe;
  - end to end on the real server: build "Meses de caixa", see it, add, save, reload; then take `account:read` away and see no value.

**S2c-5: the six figures of S2d, and "Personalizar" of charts 28 to 32 (server and screen)**
- **The last one, and nothing waits for it.** Leaving it out is the user's decision (question 3): these charts would then stay ready-made only, which postpones part of AC-58.
- `dashboard`: `metric.rs`, `formula.rs` and `layout_json.rs` (`crop`), `application/catalog.rs`, `month_figures.rs`, `chart_evaluator.rs`, `reader.rs`; `docs/catalog-and-evaluation.md`. Integration: `openapi.json`, `schema.ts`. Screen: `formula-text/figure-words.ts`, `formula-text/suggestions.ts`, `measure-filters.tsx`, `lib/validation.ts`; `formula-bar.md`.
- Accepted when:
  - the tests of charts 28 to 32 pass **unchanged**, and their `series` gives the same points;
  - `month_refusal` covers the six, and the catalog's `metrics` stays identical;
  - `farming.harvested` without `crop`, or with a harvest of another crop, is refused as D15.3 and D15.8 say;
  - the DBA has the `EXPLAIN` and the time of the five statements not measured, and the load of D15.7 runs again if one is heavier than the stock's.

### D15.12 For the reviewers

- **Database Architect:** the load of D15.7 (S2c-2b) and the five statements not measured (S2c-5).
- **QA [Security]:** `month_refusal` row by row, and the payroll category found out only after the reading.
- **Texts to write** (they do not hold the work): the dashboard too large to save, a figure by month in a number card, and the words of each new figure in the bar.

### D15.13 Questions for the user

None holds S2c-1a to S2c-2b.

1. **Usar outro card na conta do gráfico?** Num card de número, a fórmula já pode usar o resultado de outro card. No gráfico isso também pode ser feito, mas só com cards que têm valor em cada mês. **Recomendação: não agora.** Você escolhe os números direto no gráfico, e nada fica impedido para depois.
2. **O aviso "não é lucro" ao personalizar "Sobra do mês".** O gráfico pronto avisa que a sobra não é lucro. Depois de personalizado, a conta passa a ser sua e pode ser outra. **Recomendação: tirar o aviso do gráfico personalizado** e manter no pronto.
3. **Personalizar também retiradas, balança, quebras, insumos e colheita?** Esses cinco gráficos (28 a 32) já existem prontos. Poder mudar a conta deles, e usar esses números nos seus gráficos, custa mais um dia de trabalho. **Recomendação: fazer, mas por último.** O resto sai antes e não depende disso. Se você preferir não fazer, eles continuam como estão hoje.

## Validation expectations

- **dashboard:** the formula limits (depth, leaves, card count, size); the units table of D5 row by row; exact division (`(a ÷ 3) × 3 = a`), overflow → `too_large`, zero → `division_by_zero`, rounding per unit; each `format` applied once by the API (`integer`, `percent` of a ratio, on `value` and on `lines`); `percent` on a result with a unit is 422 at save and preview, and not for an unknown product; each `reason` code and `product_id` only with `no_board_price` and never for another company's id; preview by `card_id` (the stored card, 404 for one not in the layout, both or neither 422, counted in the caps); each state; a leaf without permission never computes the card; the version rules (0 then 1, stale 409, reset keeps the row and `GET` returns its version, a tab before the reset gets 409); suggestions only on an empty dashboard, only readable metrics and only the company's kind and modules (a farm gets no contracts to deliver or receive and no capacity, but may add `contracts_to_deliver` by hand), the expansion of 5 to 8 per product with no empty card, the cap of 24 with `meta.truncated`, a stale `version` is 409; `DELETE` with a stale `version` is 409; the current harvest per crop and type (one crop, several crops in a formula, none; a corn verão and a corn safrinha both current: two `lines` on a one-leaf card, a formula leaf without `season` is 422, with `season` one value; an untyped harvest in progress is its own line; `harvest` on a non-grain product is 422; a formula with one leaf at `no_current_harvest` is that state; the state precedence of D6; `lines` present means `ok`, `value` null); a failing source makes only its cards `failed`; `MemberRemoved` deletes the row once (a replayed event changes nothing) and leaves a row created after `removed_at`; the evaluator's zero-divisor check, the 10^36 clamp, checked rounding and percent, and the property test (D5); the catalog's empty `products` without `product:read` and `harvests` without `harvest:read`; another company's product and harvest ids at save and preview (accepted, `unavailable`, no product-dependent 422, no name); the 48-call cap (422); the audit's `personal_fields` for titles and labels; the purges; another member's row unreachable.
- **finance, inventory:** each new total query agrees with its list or report route on the same seed.
- **party:** each path of D8's table publishes `MemberRemoved` once per active membership it ends, built by the usecase and written by the save in the same transaction (a soft remove one, with `removed_at` = `deleted_at`; a leave one; a user remove with two companies two beside `UserRemoved`; a purge after a soft remove none; a purge of an active member one; user purge one per active membership); remove → re-add → purge of the old row publishes nothing and leaves the re-added member's dashboard; a rolled-back transaction publishes nothing.
- **app:** the adapters, each on the evaluation's transaction and never the pool, none changing `statement_timeout`; the caps (the server-wide cap, a third concurrent evaluation of a member or company waits, then 503; the `WARN` line); the evaluation's bounds (a fake source issuing two statements in one port call fails the adapter test; a slow source query is canceled at its statement timeout and fails only its cards, the next port call still answers; past the 20 s deadline the remaining cards are `failed` and the answer is 200; one snapshot for every card; the connection returned to the pool has no `statement_timeout` left); the export JSON (`paineis/<user_id>.json`) has no value, no name and only current members; the operations coverage; integration keys get 403.
- **frontend:** Avisos unchanged on top; who lands on the home (a card or a notice, else the redirect); empty state and suggestions; the editor's preview; every card state; the warning.
- **Charts (Delta 5):** D13.12. **The new model (Delta 6):** D14.8. **Own charts (Delta 7):** D15.11.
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
- **Limits the spec leaves to the Architect** (AC-4, AC-13, AC-18): 24 cards, titles of 1 to 60 characters, 12 leaves and a depth of at most 12 counting the leaf (Delta 4; the editor's 5 levels of groups is a screen limit), constants of up to 13 integer digits and 6 decimals, 2 evaluations at once per member and per company.
- **For the PO:** the spec's module line names `party` for "member removed". This is the new event of D8, the only change in `party`. ADR 0029 D9 also subscribes to it.
- **AC-2's expansion per grain product** (cards 5 to 8) and the 24-card stop match D6's table (spec e4c20bec).
- **A farm's "Posição da safra" is not a dashboard measure in S1** (U-2 (a), decided 2026-11-26): D3 offers the position and average-price metrics to `GrainMerchant` only. The spec's catalog row says the same (e4c20bec).

## Questions for the user

**Delta 7:** three, in D15.13.

**Delta 6:** D-1 to D-4 of [custom-dashboard-grid](../product/features/custom-dashboard-grid.md#open-questions) are open. Before it, none: U-1 and U-2 were decided on 2026-11-26 (Context).

The 2026-11-26 answers closed the spec's Q-A to Q-E and U-1, U-2; a removed member's dashboard is deleted, and charts over time belong to the spec's S2.
