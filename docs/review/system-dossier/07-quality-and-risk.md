# 07 — Quality and risk

Scope: the production lineage `origin/main` = `build/first-round` at `ed520ad6` (worktree `/home/dev/projects/scvc-system.wt/dossier`). Branches that are not in production are marked **IN PROGRESS — branch X**.

Method: a static read only. Nothing was built, tested, migrated or run. Test counts come from grepping test attributes, so they count attribute lines, not executed tests. Paths are relative to the repository root unless stated otherwise.

---

## 1. Test coverage

### 1.1 Backend (Rust workspace `backend/`)

Counts of attribute lines per crate, including the `src/**/ *_tests.rs` files and the `crates/*/tests/` folders:

| Crate | .rs files | LOC | `#[test]` | `#[tokio::test]` | `#[sqlx::test]` (DB) | Usecase files | Usecase files with no inline or sibling test |
|---|---|---|---|---|---|---|---|
| audit | 61 | 12.9k | 79 | 101 | 88 | 9 | 0 |
| auth | 117 | 36.5k | 141 | 347 | 185 | 36 | 0 |
| data_export | 40 | 9.5k | 71 | 122 | 44 | 7 | 0 |
| drying | 74 | 12.0k | 35 | 57 | 26 | 26 | 0 |
| farming | 107 | 17.1k | 38 | 69 | 34 | 35 | 4 |
| finance | 492 | 172.7k | 415 | 973 | 599 | 162 | 11 |
| fiscal | 195 | 53.0k | 277 | 270 | 153 | 60 | 0 (import/ has `tests.rs`) |
| inventory | 109 | 33.8k | 127 | 264 | 168 | 27 | 0 |
| notification | 63 | 11.9k | 90 | 174 | 20 | 12 | 0 |
| party | 136 | 49.6k | 292 | 584 | 324 | 42 | 0 |
| payroll | 167 | 40.8k | 100 | 78 | 115 | 47 | 6 |
| procurement | 83 | 17.8k | 98 | 195 | 64 | 21 | 0 |
| shared_kernel | 62 | 19.3k | 480 | 52 | 52 | — | — |
| staff | 116 | 36.2k | 139 | 338 | 134 | 32 | 0 |
| tasks | 108 | 29.7k | 125 | 232 | 101 | 33 | 0 |
| weighing | 128 | 39.8k | 155 | 288 | 140 | 35 | 0 |
| app (composition, router, adapters, jobs) | 118 | 53.8k | 293 | 150 | 541 | — | — |
| mcp (assistant server) | 31 | 19.5k | 141 | 219 | 0 | — | — |
| **Total** | | ≈ 666k | **3,096** | **4,513** | **2,788** | | |

Notes:
- The crates write DB tests as `#[sqlx::test(migrations = false)]` (2,247). `app` writes them as `#[sqlx::test]` with migrations (541).
- `backend/docs/testing.md` asks for migration tests in a `backend/tests/` crate. That crate does **NOT EXIST**. Migration tests sit inside the crates instead, for example `backend/crates/finance/src/infra/database/intercompany_migration_tests.rs` and `card_account_migration_tests.rs`.
- The production lint config is strict: `backend/Cargo.toml` `[workspace.lints.clippy] unwrap_used = "deny"`, `expect_used = "deny"`, and `unsafe_code = "forbid"`. `backend/clippy.toml` allows unwrap and expect only in tests.

**Usecase files with no test of their own.** None of these has a `#[test]` in the file or a `tests*.rs` file next to it:

- farming: `backend/crates/farming/src/application/usecases/application/{register,cancel,resend,list}.rs`
- finance:
  - `backend/crates/finance/src/application/usecases/withholding.rs`
  - `brokerage.rs` (925 lines)
  - `partner_contract/reopen.rs`
  - `document/{create (714 lines), replace, link, purge, read, preview, summary, fields, fiscal_note}.rs`
  - withholding and brokerage are exercised indirectly by `infra/http/tests.rs`, `infra/database/tests.rs` and `contract/buyers_tests.rs`.
  - `document/*` has HTTP and DB tests in `infra/http/document_tests.rs` (5) and `infra/database/document_tests.rs` (69).
- payroll: `backend/crates/payroll/src/application/usecases/{document/detach, provision_opening/list, allocation/set, allocation/clear, revenue_code/register, revenue_code/list}.rs`

**Repositories that no test names directly.** The `Pg*Repository` struct is never referenced from a test file:

- finance: `PgSettlementRepository`, `PgTitleRepository` (`title_repository.rs`), `PgTransactionRepository`, `PgAccountRepository`, `PgHarvestClosingRepository`, `PgContractRepository`, `PgPartnerContractRepository`, `PgPurchaseRepository`, `PgSaleRepository`, `PgWithdrawalRepository`, `PgBoardPriceRepository`, `PgCommissionRepository`, `PgWithholdingTaxRepository`, `PgMonthlyWithholdingRepository`, `PgPurchaseWithholdingRepository`, `PgEmployeePaymentRepository`, `PgSharingRepository`, `PgBrokerageRepository`, `PgFreightRepository` and others in `backend/crates/finance/src/infra/database/`.
  - Finance writes go through `unit_of_work.rs` (`PgUnitOfWork`), which is covered by `infra/database/tests.rs` (98 sqlx tests) and the HTTP suites (`infra/http/tests.rs` has 84).
  - So the read side of these repositories is covered only through HTTP, if at all.
- payroll: `PgImportRepository` and `PgDocumentRepository`.
- procurement: `PgCompanyDataRepository`.
- The concurrency-critical code is well tested:
  - Inventory `movement_repository.rs` has 72 sqlx tests, about 26 of them concurrency tests: `simultaneous_exits_never_take_the_balance_below_zero…`, `simultaneous_reversals_of_one_movement_register_one_and_conflict_the_others`, `the_same_event_delivered_at_once_registers_the_movement_once` and others.
  - The outbox has its own sqlx tests (`backend/crates/shared_kernel/src/postgres/outbox.rs`).

**Untested integrity paths** (from the read):
- Two distinct events for the same `application_id` or `closing_id` processed at once.
- The harvest-closing vs manual-reversal race.
- Reconciling `inventory.stock_balances` against `movement_lines`.
- Reconciling `finance.installments.settled` against `finance.settlements`.

### 1.2 Frontend (`frontend/`, Next.js)

- **Vitest:** 676 `*.test.ts(x)` files under `frontend/src`:
  - features: 466; components: 126; lib: 69; app: 10; plus convention and config tests.
  - About 8,600 `it(` / `test(` call sites across `src` and `e2e`.
  - Script: `frontend/package.json` `"test": "vitest run"`.
- **Playwright:** 176 `*.spec.ts(x)` in `frontend/e2e/`, with configs `playwright.config.ts` and `playwright.qa.config.ts`. They cover screens, keyboard, responsive, a11y (axe) and states, plus a `real-backend*.spec.ts` set (6 files).
- Test files vs non-test source files per feature:

| Feature | Tests | Source files |
|---|---|---|
| finance | 184 | 284 |
| party | 70 | 52 |
| inventory | 38 | 41 |
| fiscal | 31 | 81 |
| weighing | 23 | 44 |
| auth | 22 | 22 |
| tasks | 18 | 39 |
| audit | 16 | 28 |
| drying | 13 | 29 |
| payroll | 13 | 51 |
| farming | 12 | 28 |
| staff | 12 | 40 |
| procurement | 6 | 20 |
| data_export | 6 | 8 |

  The thinnest are payroll (13 tests for 51 source files), fiscal (31/81) and staff (12/40).
- Money and quantities are integer cents and grams in the client too (`frontend/src/lib/units.ts:167-170`, `features/finance/lib/contracts.ts:270`). The only rounding is for display.

### 1.3 Desktop scale app (`desktop/scale-app/`, Tauri + Rust)

- 148 `#[test]` and 79 `#[tokio::test]` (227 in total) across 20 Rust files: crates `core`, `shell`, `source-bj`, `secrets`, `app/src-tauri` and `tests/`.
- 1 TS test file.

### 1.4 CI (`.github/workflows/`)

- Production has **one workflow: `.github/workflows/scale-app.yml`.** It runs only on changes to `desktop/scale-app/**`, `backend/openapi.json` or the release scripts. Its jobs:
  - `linux-tests`: the release-script unittest, then `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test` of the desktop workspace against a SQL Server service, then UI lint, typecheck and test.
  - `windows-build`: an unsigned NSIS installer.
  - `windows-install-smoke`.
  - `release`: the signed updater package.
  - `publish`.
- **There is no CI for `backend/` (no fmt, clippy, `cargo test` or `sqlx` check) and none for `frontend/`** (no lint, typecheck, vitest or Playwright). Backend and frontend validation is manual, run by agents per `backend/docs/testing.md`.
- The delivery logs show full suites that did not complete under host load:
  - `docs/delivery/log/2026-11-11-weighing-hotfix.md`: "The full vitest suite never completed in one run under host load".
  - `2026-11-16-hotfix-negative-any-product.md`: "The full Playwright was not repeated", and 10 real-backend failures "not confirmed by an agent".
  - `origin/agent/w192:docs/delivery/log/2026-11-26-85-s1m-monitoring.md`: "full test suite not run at integration".
- IN PROGRESS — branch `origin/port/cameras-service-contracts` adds `.github/workflows/license-gate.yml` (dependency licence gate, #85 S1-G). It still has no backend or frontend test job.
- GitHub branch protection is unavailable on the plan (`origin/agent/w192:docs/delivery/board.md`, "Open with the user").

---

## 2. Known bugs and code smells

### 2.1 Known limitations recorded in the delivery logs (`docs/delivery/log/`)

| Log | Item |
|---|---|
| 2026-11-09-int-1107 | Flaky e2e (finance-brokerage:400, forms:432, weighing-keyboard focus timing). ACCESS EXCLUSIVE migrations on finance/fiscal tables need a low-traffic window. |
| 2026-11-10-release-1110-docs | Company purge failed: `PURGE_ORDER` never deleted `finance.installments`, and the composite FK from `20261107130300` blocked the titles delete. It had been in `build/first-round` since int-1107 and was fixed in that release. The CSP sandbox was lost in `fiscal/import.rs` `byte_headers` (Low, follow-up). The S3/RustFS real path and `expired_documents` were not exercised end to end. |
| 2026-11-11-weighing-hotfix | The own-stock status/counter split (AC-2a) was not delivered. |
| 2026-11-16-hotfix-negative-any-product | The migration gate's seed does not fit the production schema, so production v0.1.0 → hotfix was not gate-tested. Average cost after reversing an exit that crossed zero is asymmetric (accepted, ADR 0013 A2.3). H4: the grain purchase form has no negative-balance confirmation (decision open). |
| 2026-11-19-82-negative-manual | Integration keys and the assistant cannot confirm a negative balance (ADR 0031 L-2, pending). The pool semaphore for batch previews (L-2) is not done. Production data correction is pending the user's "pode aplicar". |
| 2026-11-19-manual-reversal | The closing vs reversal race at the same instant is **accepted by the user** (ADR 0032, Q-8). The assistant cannot confirm a negative reversal. Production corrections are pending (adjustment `01a1f139-…`, and a correction transfer of 75.926,04 kg). |
| 2026-11-19-withholding-competence | Q2 (a paid month is never emptied) awaits the user. Per memory notes this work was not pushed and is being redone: IN PROGRESS — branch `origin/agent/whf1`. |
| w192 2026-11-26-85-s1m-monitoring | The monitoring crate is inert until S1-A and S1-I land (IN PROGRESS — `origin/port/cameras-service-contracts`). The list byte budget and the 4 MiB body cap have no test. |

Recorded open product gaps that behave like defects:
- `backend/crates/fiscal/docs/pending.md` item 5: a cancellation whose SEFAZ answer was lost leaves the note `Authorized` locally while it is cancelled at SEFAZ.
- `backend/crates/fiscal/docs/pending.md` item 2: no inutilização (voiding unused numbers) flow, and no CC-e.
- `backend/crates/inventory/CLAUDE.md` Pending 2: movement responses expose the other company's `product_id`, `owner_id` and `harvest_id`.

The backlog (`docs/product/backlog.md`) has no items tagged as bugs.

### 2.2 TODO / FIXME / HACK / XXX / `todo!()` / `unimplemented!()`

- Exactly one in production code: `backend/app/src/adapters/finance_document_directory.rs:33`, `// TODO: the titles a document is linked to need a finance query (ADR 0018 AC-33 "Já anexada")`. The invoice import therefore shows an already-attached NF-e without its titles (`titles: Vec::new()`).
- None in `frontend/src` or `desktop/`.

### 2.3 `unwrap()` / `expect()` / `panic!` in non-test paths

- **Backend:** no panic reachable from user input was found.
  - Every `unwrap`/`panic` hit is in `#[cfg(test)]` modules, `fakes/`, `fixtures.rs` or `qa_*.rs` test modules. For example, `backend/crates/party/src/infra/http/qa_phone.rs` is declared `mod qa_phone;` inside the test section of `infra/http/mod.rs:4885`. `backend/crates/fiscal/src/application/gateways/mod.rs:4` `#[allow(clippy::unwrap_used…)]` covers the fakes module.
  - The only production occurrences are constant-seed guards: `backend/crates/payroll/src/enterprise/entities/charge_profile.rs:55,73,92,198`, `unwrap_or_else(|_| unreachable!("seed …"))` on literal values.
- **Desktop:**
  - `desktop/scale-app/crates/shell/src/settings.rs:487-507`: `.expect("checked")` after `errors.is_empty()`, so it is guarded.
  - `desktop/scale-app/app/src-tauri/src/main.rs:158`: `.expect("LOCALAPPDATA must point…")` panics at start-up if the environment variable is missing (Windows only, not user input).
  - `crates/core/src/api.rs:152`: `.expect("relative path joins the base url")`, where the URL comes from settings that were validated earlier.

### 2.4 Floating point

- `backend/crates/fiscal/src/infra/gateways/nfe_xml.rs:26,175`: `quantity_kg: f64 = grams as f64 / 1000.0` goes into the NF-e engine's `qCom`. It is exact for realistic quantities (below 2^53 grams). Values stay `Cents(i64)`.
- `backend/crates/finance/src/infra/http/employee_payment.rs:86`: `days.to_f64()`, a display field only.
- No f32/f64 in the money or quantity domain code or in the migrations. Money is i64 cents and quantities are i64 grams, ml or units:
  - finance: `backend/crates/finance/src/enterprise/value_objects/money.rs`, where `round_div` uses i128 and rounds half away from zero, and `GRAMS_PER_SACK = 60_000`.
  - inventory: `inventory.stock_balances.quantity/value BIGINT`.
- Decimal appears only in:
  - weighing discounts (`DiscountWeight::from_kg`, exact to grams);
  - procurement `NUMERIC(15,3)` quantities (`procurement/src/enterprise/value_objects/quantity.rs:40`, `MidpointAwayFromZero`);
  - finance freight (`freight.rs:77-79`).

---

## 3. Data-integrity risks

### 3.1 Event delivery (outbox / inbox)

- **Dispatcher:** `backend/app/src/dispatcher.rs:136-162`. It claims up to 20 events `FOR UPDATE SKIP LOCKED` (`shared_kernel/src/postgres/outbox.rs:29-43`) inside one transaction. Each subscriber runs in a spawned task with a 30 s timeout, on its own connection.
- **Dedupe:** subscribers pass an `InboxEntry { event_id, subscriber }`. It is recorded with `INSERT … ON CONFLICT DO NOTHING` (`shared_kernel/src/postgres/inbox.rs:6-22`) in the same transaction as the effect. Examples: `backend/crates/inventory/src/infra/events/ticket_stock_requested.rs`; `PgUnitOfWork::apply` records the inbox first (`finance/src/infra/database/unit_of_work.rs` ~1902).
  - 71 subscriber implementations were checked; all use the inbox except `finance/src/infra/events/fiscal_note_changed.rs`, which is "idempotent by the note's version".
  - Redelivery after a timeout, an abort or a lost commit is therefore safe.
- **Dead letter:** after 10 attempts, with backoff `min(2^n·5 s, 1 h)` (about 85 minutes in total), `failed_at` is set (`outbox.rs:69-76`). The effect is then never applied unless an operator runs `app requeue-failed --id|--type` (`backend/app/src/main.rs:93,313`). The only signal is `tracing::error!("outbox event failed for good")`. This affects stock postings, titles and surplus answers.
- **Long claim transaction:** the claim transaction stays open while up to 20 handlers run, each up to 30 s. That is up to about 10 minutes holding row locks and a pool connection.
- **Dedupe is by event id, not by business key.** Inventory has partial unique indexes only for `origin = 'purchase'` and `origin = 'reversal'` (`backend/crates/inventory/migrations/20261015103029_create_inventory_tables.up.sql:119-120`). There is none for `ticket`, `field_application`, `harvest_closing` or `input_purchase`.
  - `register_harvest_surplus.rs:73-82` and `post_field_application_stock.rs:78-91` call `find_by_origin` outside the write transaction.
  - Ticket posting relies on the weighing ticket state machine plus the optimistic `version` (`weighing/src/infra/database/ticket_repository.rs:483-512`).
  - In finance, `purchases.stock_movement_id` has no unique constraint; it is guarded only in Rust (`finance/src/application/usecases/movement/apply.rs:152`).
  - Finance does have business-key uniques: `titles_origin_key`, `sales_movement_key`, `withdrawals_movement_key`, `employee_payments_origin_key` and `commissions_origin_key`.

### 3.2 Stock (inventory)

- **Running totals.** `inventory.stock_balances` holds running totals: `quantity BIGINT, value BIGINT`, unique `NULLS NOT DISTINCT (company_id, product_id, owner_id, harvest_id)`. Every write goes through `backend/crates/inventory/src/infra/database/movement_repository.rs` (`decrease` :153, `decrease_below_zero` :193, `increase` :241, `add_value` :277), all inside one READ COMMITTED transaction (`stage` :674):
  - products and harvests are locked `FOR SHARE`, sorted;
  - lines are sorted by balance key (:553);
  - a decrease is one statement, `SELECT … AND quantity >= $5 FOR UPDATE` then `UPDATE`;
  - an increase is an atomic upsert.
  - Concurrent exits cannot overdraw. The DB backstop is `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` (`20261104100000_allow_negative_partner_grain.up.sql`). This is sound.
- **Value drift.** `value` is not guaranteed to equal the sum of `movement_lines.cost`:
  - `decrease` (:171) sets `value = CASE WHEN b.quantity = $5 THEN 0 ELSE GREATEST(b.value - c.cost, 0) END` but records `c.cost` on the line.
  - `increase` and `add_value` (:255-258, :286-288) prorate or zero the value going into a negative balance, while the line keeps the full cost.
  - Nothing reconciles the two. See the risk list in section 4, item 3.
- **Reversal.** A movement cannot be reversed twice: the unique `movements_reversal_key` enforces it, and it is tested.
- **Closing vs reversal race.** `refuse_a_closed_harvest` (`usecases/movement/reverse.rs:203-230`) reads finance before the inventory transaction. The race is accepted (ADR `docs/adr/0032-manual-movement-reversal.md` D8).
- **Surplus.** A harvest-closing surplus adjustment is not reversible (`movement_not_reversible`; test `a_harvest_closing_adjustment_is_not_reversible` in `reverse.rs`), yet finance allows reopening a closing.
- **Cross-module references.** There are no FKs from `movement_lines` or `stock_balances` to products or harvests beyond the cascade from `movement_lines` to `movements`. Removal re-checks under `FOR SHARE` instead. Module rule: "There are no foreign keys between modules" (`backend/CLAUDE.md` rule 3).

### 3.3 Money (finance)

- **Settlement (baixa)** (`finance/src/application/usecases/settlement/register.rs`):
  - The write is optimistic: `UPDATE finance.titles … WHERE version = $3` (`unit_of_work.rs:537-559`), then all installments are deleted and re-inserted (:477-490, :555-558).
  - DB checks: `installments CHECK (settled >= 0)` and `CHECK (settled <= amount)`; settlements `amount > 0`. Concurrent over-payment of one installment is blocked.
  - **But `RegisterSettlementRequest.version: Option<i64>` (:18), and `check_version` (`usecases/title/mod.rs:49-55`) skips the check when it is `None`.** There is no `Idempotency-Key` except on document upload. A retried POST therefore creates a second settlement, up to the open amount.
  - The web dialog does send `version` (`frontend/src/features/finance/components/settlement-dialog.tsx:313,376`). The MCP binds the title's version per title and uses single-use confirmation tokens (`backend/mcp/CLAUDE.md`, Writes and Finance corrections). API clients with integration keys are not forced to.
- **`installments.settled` is a denormalized total.** No constraint ties it to `SUM(settlements.amount)`, and settlements have no FK to an installment. `Title::unsettle` (`finance/src/enterprise/entities/title.rs:520-524`) clamps silently: `(settled - amount).max(0)`.
- **Account balances** are computed (`opening_balance + SUM(transactions)`, `infra/database/account_repository.rs:18-23`), so there is no running-total drift.
  - A transfer writes both legs in one commit (`usecases/account/transfer.rs:96-98`).
  - The DB does not enforce the pairing (two rows, opposite directions, equal amounts), nor one transaction per settlement.
- **Installment splitting.** No automatic N-way split exists. `grow`/`shrink` put the delta on the **last** installment (`title.rs:539-562`). A shrink larger than the last installment is refused, even when earlier installments are open.
- **Rounding.** Withholding is rounded once per tax per purchase (`withholding_rate.rs:53`). Percentage and per-saca commissions are rounded per delivery (`commission_rate.rs:115-158`). A fixed commission is a single row. No path loses cents in a split.
- **Harvest closing.** Double closing is blocked by `harvest_closings_in_force_key (company_id, harvest_id) WHERE reopened_at IS NULL` (`finance/migrations/20261026160044_add_harvest_closings.up.sql:19`). Reopen uses the version and refuses while the surplus is `Requested` (`entities/harvest_closing.rs:296-302`).
- `release_fixation_items` (`usecases/commercial.rs:274-279`) ignores any excess over the title amount without saying so.

### 3.4 Weighing, fiscal, staff

- **Weighing:**
  - The DB computes net weight: `net_weight_kg INTEGER GENERATED ALWAYS AS (gross - tare)` with CHECKs (`weighing/migrations/20261015180000_create_weighing_tables.up.sql:70-89`).
  - `final_weight_grams` = net·1000 − `discount_weight_grams` (`20261017190000_add_discount_weight_grams.up.sql`).
  - The backend does not compute moisture or impurity discounts; the scale sends them.
  - Ingestion is idempotent through `UNIQUE (scale_id, external_id)`, the `weighing.scale_events PK (scale_id, event_id)` and a fingerprint check (`usecases/ticket/register.rs:527-640`). A stock-affecting resend while the stock is posted is refused with `ticket_in_stock` (`entities/ticket.rs:1006`).
  - `tickets_external_id_key` is not partial on `deleted_at`.
- **Fiscal numbering:**
  - Compare-and-set `UPDATE fiscal.profiles SET next_number = next_number + 1 WHERE … AND next_number = $2` (`fiscal/src/infra/database/invoice_repository.rs:743-753`), plus `invoices_number_key (company_id, series, number) WHERE direction='issued'`. No duplicates.
  - **`series` can change after notes were issued, while `next_number` is kept** (`fiscal_profile_repository.rs:186-193`). Neither the counter nor the unique key includes `environment`.
  - Import dedupe: `invoices_access_key_key (company_id, access_key) WHERE deleted_at IS NULL`.
- **Staff:**
  - Punches are `punched_at TIMESTAMPTZ` with **no UNIQUE (employee_id, punched_at)** (`staff/migrations/20261017220000_create_staff_tables.up.sql:29-40`), so a double submit gives a duplicate punch. Whether the client prevents it is UNCONFIRMED.
  - A pair belongs to the entrada's local day (`staff/.../pairing.rs`).
- **Payroll:** money is i64 cents and rates are integer (`payroll/src/enterprise/value_objects/money.rs`, `rate.rs`). Charges use i128 with a declared rounding mode (`payroll/src/enterprise/services/charges.rs:24-70`). In the CSV import, "1.234" is read as 1234 and flagged ambiguous (`payroll/src/application/import/numbers.rs:12`).
- **Desktop:**
  - The cursor is the maximum `TICKET_ID` (`desktop/scale-app/crates/source-bj/src/lib.rs:338-378`).
  - Out-of-order identity commits are mitigated by the open-ticket re-read, the change-log overlap of 10 minutes (`schema.rs:64-67`) and the `window_days` edit scan (`core/src/engine.rs:478-487`). Full coverage is UNCONFIRMED.
  - Local→UTC in a DST gap returns `None` in `source-bj/src/mapping.rs:103-107`. Brazil has had no DST since 2019.

### 3.5 Time zones and dates

Handling is consistent. Brasília dates come from `chrono_tz::America::Sao_Paulo`:
- finance: `finance/src/enterprise/value_objects/calendar.rs` (`today`, `date_of`, `start_of`, `end_of`)
- staff: `staff/.../calendar.rs`
- procurement: `procurement/.../calendar.rs`
- tasks: `tasks/.../brasilia.rs`
- drying: `drying/.../shift_period.rs`
- fiscal: `fiscal/.../certificate.rs`, `invoice/mod.rs:50`
- payroll: `payroll/src/application/ports/clock.rs`
- app jobs: `app/src/jobs/*.rs`, `app/src/adapters/finance_salary_directory.rs:89`
- SQL: `AT TIME ZONE 'America/Sao_Paulo'` in finance, tasks, weighing, payroll and audit queries.

No production `Utc::now().date_naive()` was found.

- **Lousa:**
  - The board price in effect for a date-only operation is the entry in effect at `end_of(date)` in Brasília (`finance/src/application/usecases/commercial.rs:501-516`; rule in `finance/docs/board-price-and-settings.md`).
  - Harvest closing prices at `now`, not at the closing date (`usecases/harvest_closing/mod.rs:327`).
- **Competence months:**
  - `CHECK (reference_month = date_trunc('month', …))` in finance (`finance/migrations/20261025120000…`).
  - Payroll `Competence(NaiveDate)` is the first of the month.
- **Business days:** national holidays and Easter-based days only (`shared_kernel/src/calendar.rs`, `finance/.../payment_terms.rs:27-60`). No state or municipal holidays.
- `finance/.../calendar.rs` `today()` reads `Utc::now()` directly instead of an injected clock, which only matters for testability.

---

## 4. Top 10 risks and inconsistencies (ranked)

1. **A duplicate baixa on retry through the API.** Files: `backend/crates/finance/src/application/usecases/settlement/register.rs:18` and `usecases/title/mod.rs:49-55`.
   - Mechanism: `version` is optional, so `check_version` passes on `None`, and there is no idempotency key.
   - Scenario: an integration-key client POSTs `/settlements` for R$ 10.000,00 on an installment with R$ 30.000,00 open. The response times out and the client retries. Two settlements and two transactions are written.
   - Outcome: the installment shows R$ 10.000,00 open instead of 20.000, and the account balance is R$ 10.000,00 off. The same pattern applies to manual transactions and transfers.

2. **Silent dead letter of cross-module effects.** Files: `backend/app/src/dispatcher.rs:136-162`, `backend/crates/shared_kernel/src/postgres/outbox.rs:69-76`, `backend/app/src/main.rs:313`.
   - Scenario: a storage or DB outage of about 90 minutes, or a subscriber bug, makes `TicketStockRequested` (or `HarvestClosed`, `PurchaseRegistered`) fail 10 times.
   - Outcome: `failed_at` is set and the ticket stays "Requested". The producer's balance and the finance projections never change. The only trace is a log line, and the fix is an operator CLI (`requeue-failed`).

3. **Stock value drifts away from the movement costs.** File: `backend/crates/inventory/src/infra/database/movement_repository.rs:160-176`, `:249-261`, `:277-288`.
   - Scenario: entry 10 t at R$100/t, entry 10 t at R$300/t, exit 10 t at the average R$200/t, then reversal of the first entry at its fixed cost.
   - Outcome: the remaining balance value becomes 0 (`quantity = $5`), while the line records −R$1.000. R$1.000 of stock value vanishes. Average cost and the stock value report are wrong, and no reconciliation catches it.

4. **No business-key uniqueness for event-driven stock movements.** Files: `backend/crates/inventory/migrations/20261015103029_create_inventory_tables.up.sql:119-120`, `usecases/movement/register_harvest_surplus.rs:73-82`, `post_field_application_stock.rs:78-91`.
   - Scenario: an old `FieldApplicationStockRequested` or `HarvestClosed` event is requeued by `requeue-failed` after a newer event with a different id for the same `application_id` or `closing_id` was processed, or both arrive at once.
   - Outcome: both pass `find_by_origin` (read outside the transaction) and both post. The stock is double-counted. Whether producers can emit such duplicates is UNCONFIRMED.

5. **The fiscal series can change while the counter is shared.** Files: `backend/crates/fiscal/src/infra/database/fiscal_profile_repository.rs:186-193`, `invoice_repository.rs:743-753`.
   - Scenario: a company issues notes 1–120 in série 1, including homologation tests (the environment is not part of the counter), then switches to série 2.
   - Outcome: série 2 starts at 121 instead of 1, and the homologation numbers leave gaps in the production sequence. Switching back to série 1 collides on `invoices_number_key`, and issuing fails with Conflict after its retries. No inutilização flow exists to void the gaps (`fiscal/docs/pending.md` item 2).

6. **`installments.settled` can drift from the settlements, and the drift is hidden.** Files: `backend/crates/finance/src/enterprise/entities/title.rs:520-524`, `infra/database/unit_of_work.rs:477-490`.
   - Mechanism: the denormalized `settled` is rewritten on every title save, settlements have no FK to an installment, and `unsettle` clamps to 0.
   - Scenario: any path that leaves `settled` lower than the sum of the settlements (bug, manual SQL correction, a title edit re-inserting installments).
   - Outcome: estornos clamp at 0 instead of failing, and the open amount shown in contas a pagar/receber is wrong with no error.

7. **A harvest closing's surplus is irreversible while the closing can be reopened.** Files: `backend/crates/inventory/src/application/usecases/movement/reverse.rs` (test `a_harvest_closing_adjustment_is_not_reversible`), `backend/crates/finance/src/application/usecases/harvest_closing/reopen.rs`.
   - Scenario: a closing records a technical surplus of 50 t because tickets were missing. The user reopens to fix it.
   - Outcome: the 50 t stays in company stock (carried as `carried_surplus_*` on re-close). It can only be corrected by a manual adjustment, and the closing then no longer explains the stock.

8. **Closing vs reversal race (accepted).** File: `backend/crates/inventory/src/application/usecases/movement/reverse.rs:203-230` (ADR 0032 D8).
   - Scenario: a manual movement is reversed in the same instant a harvest closing commits.
   - Outcome: the reversal lands in a closed harvest after the closing's snapshot, so the closing figures and the stock disagree. The user accepted this risk (Q-8); it has no test.

9. **No backend or frontend CI, and suites are incomplete at integration.** Files: `.github/workflows/scale-app.yml` (the only workflow); `docs/delivery/log/2026-11-10-release-1110-docs.md`, `2026-11-16-hotfix-negative-any-product.md`.
   - Evidence: a regression went unnoticed. The company purge was broken from int-1107 until release 1110 (`PURGE_ORDER` vs a composite FK). It was found by a release check, not by CI.
   - Scenario: a change to a crate outside the targeted test runs merges into `build/first-round` and is deployed by hand.
   - Outcome: production breaks with no automated gate. Branch protection is unavailable on the plan.

10. **A lost SEFAZ cancellation answer leaves an authorized ghost note.** File: `backend/crates/fiscal/docs/pending.md` item 5 (open), `fiscal/src/application/usecases/invoice/cancel.rs`.
    - Scenario: SEFAZ accepts a cancellation, but the 90 s client timeout fires first.
    - Outcome: the note stays `Authorized` locally, with no event XML and no audit record. A new cancellation gets SEFAZ's duplicate-event refusal. Finance and stock keep treating the sale as invoiced.

Lower-ranked items found:
- Duplicate time punches (no unique, `staff/migrations/20261017220000…`).
- `tickets_external_id_key` blocks a soft-deleted ticket's id.
- Asymmetric average cost after reversing an exit that crossed zero (accepted).
- A long-held outbox claim transaction.
- The TODO in `app/src/adapters/finance_document_directory.rs:33`.

---

## 5. Open questions for the product owner

**Finance**
- Must an API or integration-key settlement, transaction or transfer always carry `version` or an idempotency key, so a retry cannot pay twice?
- When `installments.settled` disagrees with the settlements, should the system refuse the estorno (and alert) instead of clamping to zero?
- Is pricing a harvest closing at the lousa in effect *now* (not at the closing date) intended?
- Should a shrink of a title total spread over earlier open installments instead of refusing when the last installment is too small?
- Should a fixation value above the title amount be reported instead of silently ignored (`release_fixation_items`)?
- Withholding competence Q2 ("paid month never emptied") and F-8 (hold all leavers vs a minimal subset): still open (IN PROGRESS — branch `origin/agent/whf1`).

**Inventory**
- On reopening a harvest closing, what should happen to the surplus already posted: an automatic reversal, a new adjustment on re-close, or a manual fix?
- Should stock value (cost basis) be reconciled with the movement costs, and which number is authoritative when they differ?
- Should one active stock movement per ticket, field application or closing be enforced by the database?
- Integration keys and the assistant cannot confirm a negative balance (ADR 0031 L-2): refuse, or allow with a confirmation?
- S4: the setting "Defensivos só saem do estoque por aplicação" (Q-5).

**Weighing**
- Should a soft-deleted ticket free its scale `external_id` for a re-send?
- AC-2a (the own-stock status/counter split) is still not delivered: when?

**Fiscal**
- May the série change after notes are issued? If so, should each (série, environment) have its own counter?
- Priority of inutilização and CC-e (`pending.md` item 2) and of reconciling lost cancellations (item 5).
- The note for a sale a fixar (item 3), and the vehicle UF for plates (item 4).

**Staff / payroll**
- Should a punch at the same instant for the same employee be rejected as a duplicate?
- DCTFWeb/DARF and FGTS revenue codes, and the 13th-advance code: waiting on the accountant (`payroll/CLAUDE.md` Pending).

**Platform / operations**
- Who watches dead-lettered events, how is that person alerted, and who may run `requeue-failed`?
- Accept or fix "no backend/frontend CI" before the next release, given that branch protection is unavailable?
- A production-schema seed for the migration gate (follow-up from 2026-11-16).
