# ADR 0039: Sócio withdrawals fee-free (#123)

**Status:** **proposed (2026-12-02)**, Software Architect (arch123). Track **Full** (money: receivables; migrations on `finance.settings` and `finance.withdrawals`).
**Spec:** `docs/product/features/shareholder-withdrawals-fee-free.md` (ready; the user's answers Q-1..Q-6 of 2026-12-02 in `docs/delivery/decisions.md`). **Rules:** `backend/crates/finance/docs/purchases-sales-withdrawals.md` ("Sócios fee-free", the `fee_exemption` field), `board-price-and-settings.md` (`shareholder_withdrawals_fee_free`), `stock-and-pricing.md` step 4, `service-contracts.md` (the waiver).
**Builds on:** ADR 0034 D15 (the service-contract waiver, #84 release A, built on `agent/wv1`, not on `main` yet); ADR 0019 (partner contracts; sócios are Settings `shareholder_ids`, table `finance.settings_shareholders`).
**Amends:** ADR 0034 D15.1 (the sócio exemption comes first, Delta 15 there) and ADR 0019's context (a sócio's load is fee-free while the switch is on).

> **Amended (user, 2026-12-29): there is no switch any more.** A shareholder's withdrawal has no fee by default, whatever `shareholder_withdrawals_fee_free` says. One withdrawal may still have a fee set or taken out by who has `withdrawal:update`, with the history in the audit (D3). The switch left the screen; its column, its API field and its export column stay with the stored values and decide nothing. Withdrawals registered before are unchanged, and who isn't a shareholder pays as before. Everywhere below, "the switch is on" reads as "always"; D4 and the switch's cases in D8 are history.

## Context

Every exit from a producer's balance becomes a `Withdrawal` in `finance` (`application/usecases/movement/apply.rs`, `exit`, the `Some(producer_id)` branch): today on `main` it asks `service_contracts.waiving(...)`, else charges the Settings `drying_cleaning_fee_per_sack` and creates the receivable; with no Settings fee it stays `Pending` and is priced later by `settings/update.rs` (`withdrawals.pending`). On `agent/wv1` (D15) the same branch reads `waiver_balances`, calls `withdrawal.waive(&balances)` (allocations, `waived_quantity`) and charges only `charged_quantity`. The company's policy (user, 2026-12-01) is that its sócios pay no fee to take their own grain out.

## Decisions

### D1 Where the check runs (Q-4, Q-3, AC-1..AC-3, AC-5)

- In `exit`, the producer branch, **once, when the withdrawal is created**, in the same transaction as today. The Settings read moves up, before the waiver:
  1. `settings = repositories.settings.get(company)`;
  2. if `settings.exempts_shareholder(producer_id)` (`producer_id ∈ shareholder_ids`; the switch is no longer read, 2026-12-29): `withdrawal.exempt_as_shareholder()?`; **skip** `waiver_balances` (and with it D15.6's lock step 1: the withdrawal moves no remaining) and skip the fee; no title;
  3. else exactly as D15 (waiver, then the fee on `charged_quantity`, or `Pending` without a Settings fee).
- `exempt_as_shareholder()` (domain, `Withdrawal`): refuses an undone withdrawal (`check_chargeable`) and one already charged or waived (`withdrawal_waiver_written`, as `waive`); sets `fee_exemption = Some(FeeExemption::Shareholder)` and `charge_fee(0)`, so it is `Priced`, `fee_per_sack` 0, value 0, **also with no Settings fee** (Q-3: never `Pending`).
- **Frozen at creation.** `fee_exemption` is written only by `exempt_as_shareholder` at creation and never changes afterwards; no use case reads Settings to revalue an existing withdrawal for this rule. A Settings change (the switch, `shareholder_ids`) recalculates nothing (AC-5). The Settings fee repricing (`settings/update.rs`) touches only `Pending` withdrawals, which an exempt one never is; a sócio's `Pending` withdrawal created before the switch was on is not exempt and is priced as today.
- **Concurrency.** A Settings `PATCH` committing while an exit is applied: the exit uses the Settings it read in its transaction (READ COMMITTED), before or after the change; either is a valid "at creation". Accepted, no lock on Settings.
- **Redelivery.** The inbox and `withdrawals.by_movement` make a redelivered event change nothing, as today.

### D2 Precedence over the D15 waiver (Q-2, AC-4) — amends ADR 0034 D15.1

- The sócio exemption is decided **before** the waiver; an exempt withdrawal has **no** `withdrawal_waiver_allocations`, `waived_quantity` 0, `waived_by_service_contract_id` `NULL`, so it consumes no contract's remaining (D15.6's `waived(c)` never sees it), and its cancel or reversal runs no leveling and creates or cancels no `WaiverShortfallCharge` (it never moved `waived`).
- `waive` refuses a withdrawal with `fee_exemption` set (same `withdrawal_waiver_written`), so the order is enforced in the domain, not only in the use case.
- Database guard (D6): `fee_exemption IS NULL OR (waived_quantity = 0 AND waived_by_service_contract_id IS NULL)`.
- ADR 0034 D15.1 gains a bullet citing this exception (Delta 15 there).

### D3 A fee typed by hand (Q-5, AC-6, AC-7, AC-8)

- `PATCH /withdrawals/{id}` with `fee_per_sack` is unchanged and allowed on an exempt withdrawal (`withdrawal:update`): `charge_fee(fee)` values the quantity his balance covered (it has no waived part; all of it when nothing says otherwise, [ADR 0034](0034-service-contracts.md) Delta 17) and creates, updates or (at 0) removes the receivable while it has no settlement, as today. `fee_exemption` stays `Shareholder` as history.
- "Fee set by hand" is **derived**, not stored: `fee_exemption = shareholder` and `fee_per_sack > 0`. The screen shows AC-10's second text from it. No new column or field.
- Audit as today: `finance.withdrawal.update`, before and after (both carry `fee_exemption`, D7), `subject_ids` the producer.
- Cancel and reversal: unchanged; an exempt withdrawal without a manual fee has no title, so it ends `Canceled`/`Reverted` with nothing to remove (AC-7). Partner contract link (ADR 0019): unchanged, creates no title (AC-8).

### D4 The switch `shareholder_withdrawals_fee_free` (Q-6, AC-0, AC-11): decides nothing since 2026-12-29

- `finance.settings.shareholder_withdrawals_fee_free BOOLEAN NOT NULL DEFAULT false` (D6). The repository answers `false` for a company with no Settings row (as it defaults the other fields), so a new company starts off.
- Entity `Settings`: the field, `set_shareholder_withdrawals_fee_free(bool)`, and `exempts_shareholder(partner_id) -> bool`.
- `GET /finance/settings` and `PATCH /finance/settings` gain `shareholder_withdrawals_fee_free: boolean` (`PATCH`: optional; absent or `null` = unchanged, like the sibling Settings fields; a non-boolean value is the JSON extractor's 400). **L1 decided:** `null` is treated as absent (200, field unchanged), aligned with the siblings: plain `Option<bool>` with `#[serde(default)]`, no present-deserializer and no 422; the field can't be cleared (it is `NOT NULL`), so `null` has no other meaning to carry. **Owner only**, as every Settings write (`require_owner`). Turning it changes no withdrawal (D1).
- Audit: `settings_json` gains the field, so `finance.settings.update` carries it before and after.
- Export: the Settings file of `export_company` gains the column "Retiradas de sócios sem taxa" (`Sim`/`Não`) at the end.
- **Turning it on is not a migration:** the owner does it by hand in Settings, only in the grain-merchant company SCVC, after the deploy that carries #123 (user, 2026-12-02). DevOps's release notes say so.

### D5 Reads and the read-only list (Q-1 (c), AC-9a, AC-10)

No new route. `GET /withdrawals` and `GET /withdrawals/{id}` (permission `withdrawal:read`, as today):

- answer `fee_exemption: "shareholder" | null` (required, nullable);
- `GET /withdrawals` gains two filters, combined with the others by AND:
  - `fee_exemption=shareholder` (absent = no filter): `w.fee_exemption = 'shareholder'`;
  - `shareholder_with_fee=true` ("Sócios com taxa"; `false` or absent = no filter): `w.status NOT IN ('canceled', 'reverted') AND EXISTS (SELECT 1 FROM finance.settings_shareholders s WHERE s.company_id = w.company_id AND s.partner_id = w.producer_id) AND EXISTS (SELECT 1 FROM finance.withdrawal_charges c WHERE c.withdrawal_id = w.id AND c.value > 0)`. "Sócio" is the list **now**, whatever the switch (Q-1 (c): it is the office's worklist of the existing fees). The list holds only live withdrawals: a **canceled** one and a **reverted** one (its stock movement reversed) are both left out, even when their charge row still carries a value (Q26 (b), user 2026-12-02), so a row means a fee the office may still have to remove by hand.
- **Invalid values (N1):** any `fee_exemption` value other than `shareholder` (including an empty string) and any `shareholder_with_fee` value that is not `true`/`false` answer **400** from the `Query` extractor (axum's query rejection, before the handler), as the list's other typed filters; no `ApiError` code of its own. Both are typed in the query struct (`fee_exemption: Option<FeeExemptionFilter>` with the one variant `shareholder`, `shareholder_with_fee: Option<bool>`), so no hand parsing.
- The receivable's situation per row is the list's existing title summary (`title_status`, `title_overdue`, `title_next_due_on`); no new field. The list only reads: no bulk action, no new write.
- Company isolation: both filters run inside the list's `company_id` filter; the `EXISTS` joins on `company_id` too.
- No new index: `settings_shareholders`' key `(company_id, partner_id)` serves the `EXISTS`, `withdrawal_charges`' primary key the other; the status test is a filter on rows the list's `company_id` scan already reads (a partial index on live withdrawals isn't worth it at a few thousand rows per company); a company's withdrawals are few thousand at most.

### D6 Migrations (Database Architect view)

After `20261202100400` (D15). `SET LOCAL lock_timeout = '5s'` at the top of each.

1. **`20261203100000_add_shareholder_withdrawal_fee_exemption`**:
   - `LOCK TABLE finance.settings, finance.withdrawals IN ACCESS EXCLUSIVE MODE` (the app's order: Settings before the rows);
   - `ALTER TABLE finance.settings ADD COLUMN shareholder_withdrawals_fee_free BOOLEAN NOT NULL DEFAULT false` (catalog only; every company off);
   - `ALTER TABLE finance.withdrawals ADD COLUMN fee_exemption TEXT` (nullable, catalog only; existing rows `NULL` = no exemption);
   - `ADD CONSTRAINT withdrawals_fee_exemption_check CHECK (fee_exemption IN ('shareholder')) NOT VALID`;
   - `ADD CONSTRAINT withdrawals_fee_exemption_waiver_check CHECK (fee_exemption IS NULL OR (waived_quantity = 0 AND waived_by_service_contract_id IS NULL)) NOT VALID`;
   - `ADD CONSTRAINT withdrawals_fee_exemption_status_check CHECK (fee_exemption IS NULL OR status <> 'pending') NOT VALID`;
   - **Down:** refuses (raises) while any withdrawal has `fee_exemption` set or any company has the switch on; then drops the three constraints and the two columns.
2. **`20261203100100_validate_shareholder_fee_exemption`**: `VALIDATE` the three constraints. Down: nothing.

- **No row changes** (AC-9, `backend/docs/production-data.md`): no backfill, no update of any withdrawal, charge, title or settlement. A test runs the migrations over a sócio withdrawal with a fee and its receivable and checks them unchanged.
- Purge: no new table; `export`/purge orders unchanged.
- **Depends on D15's `waived_quantity`** (release A of #84, migration `20261202100000`): this release can't go out before #84 release A (D9).

### D7 Audit, export, assistant

- **Audit:** `withdrawal_json` gains `fee_exemption`, so `finance.withdrawal.register` (AC-13), `.update`, `.cancel` and `.price` carry it; `subject_ids` unchanged (the producer).
- **Export:** `retiradas.csv` gains the column "Isenção da taxa" (`Sócio` or empty) as its **last** column, after D15's columns, following the export rule (pt-BR header and label values; the spec's AC-12 wording `isencao_taxa`/`socio` goes to the PO). `backend/crates/data_export/docs/contents-and-format.md` by the integration task.
- **Assistant** (`backend/mcp`, integration): the reads follow `openapi.json` (`fee_exemption`, the two filters). The preview of a manual exit (`inventory_movement_register`, `inventory_movement_batch_register`), for each taking line on a producer's balance, reads `GET /finance/settings` once per preview (any member may read it) and, when the switch is on and the owner is in `shareholders`, adds "Retirada de sócio: sem taxa de secagem e limpeza." (AC-14). If Settings can't be read, the line is left out (the preview never promises an exemption it didn't check); the withdrawal follows D1 at creation anyway. The `finance_settings_update` enricher shows the new field as "Retiradas de sócios sem taxa: Ligado/Desligado".

### D8 Tests

- **Domain (`withdrawal.rs`):** `exempt_as_shareholder` gives `Priced`, fee 0, value 0, the mark; refuses an undone, a charged or a waived withdrawal; `waive` refuses an exempt one; `charge_fee(150)` on an exempt one values the quantity his balance covered and keeps the mark; back to 0.
- **Use case (`movement/apply.rs`, fakes):** AC-0 (switch off: a sócio pays; on: exempt; off again: pays); AC-1 (sócio, fee set: no title, mark, audit carries `fee_exemption`); AC-2 (not a sócio, switch on: the fee, as today); AC-3 (sócio, no Settings fee: `Priced` 0, not `Pending`); AC-4 (sócio who is a service client inside the window with remaining: no allocation, `waived_quantity` 0, the contract's remaining unchanged); AC-5 (added later: earlier withdrawal untouched; removed later: the next pays); a Settings fee set afterwards prices only non-exempt `Pending` ones.
- **Use case (`withdrawal/update.rs`, `cancel.rs`):** AC-6 (manual fee creates the receivable, audit, mark kept; back to 0 removes it); AC-7 (cancel and reversal of an exempt one: nothing to remove, no leveling).
- **Settings:** `GET`/`PATCH` the field, owner only (403 otherwise), `null` leaves it unchanged, a non-boolean 400, audit before and after, a company without a row answers `false`.
- **Postgres (repository and API):** the three `CHECK`s; the list filters `fee_exemption=shareholder` and `shareholder_with_fee=true` (sócio now with fee > 0 listed; canceled, reverted, fee 0, non-sócio, another company's sócio left out); an invalid filter value answers 400 (`fee_exemption=foo`, `fee_exemption=`, `shareholder_with_fee=sim`); isolation between companies; AC-9 migration test (D6).
- **Export:** the two new columns.
- **MCP:** the preview line for a sócio's exit with the switch on, none with it off or for a non-sócio, none when Settings can't be read.

### D9 Slices and order

| Slice | Owner | Size | Files |
|---|---|---|---|
| UX-123 | ux-ui-designer | ½ day | the badge "Sócio · sem taxa", the two texts of AC-10, the switch of AC-11, the filter "Sócios com taxa" in the withdrawals screen specs |
| S1-F | backend-dev (`Owns: finance`) | 1 day | D1–D6, D7's audit and finance export, D8 except the MCP; migrations 1 and 2 |
| S1-A | backend-dev (Integration) | ½ day | `openapi.json`, `backend/mcp` (D7's preview line and the Settings enricher label), `data_export/docs/contents-and-format.md` |
| S1-FE | frontend-dev | 1 day | UX-123's screens; `schema.ts` regenerated by the integration task |

Order: UX-123 can run now (no code). **S1-F starts only after #84 release A (S3-F1..S3-F3, S3-A, S3-FE on `agent/wv1`) is merged to `main`**: both own `finance` and edit the same files (`movement/apply.rs` `exit`, `withdrawal.rs`, `settings`, the withdrawal reads and export), and D6 needs `waived_quantity`. One `finance` owner at a time (`docs/ops/delivery-and-resources.md`, root `CLAUDE.md`). Then S1-F → backend-qa + Code Review → S1-A → S1-FE → frontend-qa → QA [Security] → release. The Database Architect reviews D6 with this ADR.

Release notes (DevOps): migrations add two defaulted or nullable columns and three constraints, no data change; after the deploy the owner turns "Retiradas de sócios sem taxa" on in SCVC's Settings by hand (no other company).

## Rejected

- Storing the exemption only as "fee 0 and producer is a sócio": can't tell a sócio's exemption from a forgotten or hand-zeroed fee (US-2), and a later change of the sócio list would rewrite history (Q-4).
- A `bool` instead of `fee_exemption TEXT`: the spec names a kind (`Shareholder`); a text with a `CHECK` lets another kind come later without a new column.
- Running the sócio rule after the waiver (Q-2: rejected by the user).
- A new route for the office's list: a filter on `GET /withdrawals` reuses its title summary, permission and screen.
- A stored "fee set by hand" flag: derived from the mark and `fee_per_sack > 0` (D3).

## Risks

- **Ordering with #84:** #123 waits for release A; if release A slips, so does #123 (UX-123 isn't blocked).
- **The sócio list is the source of truth:** a producer wrongly added to `shareholder_ids` while the switch is on gets fee-free withdrawals; Settings is owner-only and audited, and D5's filter and the mark make them visible.
- **Preview vs creation:** the assistant's line is a forecast; a Settings change between preview and confirm makes the withdrawal follow D1.

## Deltas

### Delta 1 (2026-12-02, arch123b): reverted withdrawals leave "Sócios com taxa"; N1; L1

- **Q26 (b)** (user, 2026-12-02 16:02): D5's `shareholder_with_fee=true` now excludes **reverted** withdrawals as well as canceled ones: `w.status NOT IN ('canceled', 'reverted')` (was `<> 'canceled'`, CR N2). The CSV of the list and AC-9a/AC-12 follow (PO). No index change. D8's list test adds a reverted sócio withdrawal with a fee, left out.
- **N1:** D5 states that invalid `fee_exemption` / `shareholder_with_fee` values answer 400 from the `Query` extractor (typed query fields), with D8's cases.
- **L1:** D4 decides `PATCH /finance/settings` with `shareholder_withdrawals_fee_free: null` = unchanged (200), as the sibling fields; no explicit present-deserializer, no 422. D8's "`null` leaves it unchanged" stands.
