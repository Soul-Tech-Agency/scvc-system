# 03 — Data model

## Part 1 — audit, auth, data_export, drying, farming, finance, fiscal, inventory, outbox

Source: the production lineage, read only, at `/home/dev/projects/scvc-system.wt/dossier`, revision `ed520ad6` (= `origin/main` = `build/first-round`). The final schema comes from applying each module's `backend/crates/<module>/migrations/*.up.sql` in timestamp order, with later ALTERs taking precedence. Behaviour claims come from repository SQL in `backend/crates/<module>/src/infra/database/*.rs` and from the module docs (`backend/crates/<module>/CLAUDE.md`, `docs/*.md`). Nothing was executed. Where something could not be found, it is marked NOT FOUND or UNKNOWN.

## 0. Conventions that apply to every module

| Topic | Rule | Evidence |
|---|---|---|
| Schemas | One Postgres schema per module (`finance.*`, `inventory.*` …). There are no cross-module FKs: a reference to another module's row is just its UUID. | `backend/CLAUDE.md` "Boundary rules" 3; confirmed in all migrations read (for example `finance.purchases.product_id` has no FK) |
| Ids | UUID v7, generated in Rust (`Uuid::now_v7()`). No DB defaults. | `backend/CLAUDE.md` Conventions |
| Money | Integer cents in `BIGINT` (`i64`). No `float`, no `numeric` for money anywhere in these modules. Every money input is capped at R$ 100 bilhões. | `backend/CLAUDE.md`; `finance/CLAUDE.md` "Money, prices, and quantities" |
| Grain price | Cents per saca of **60 kg** (`price_per_sack`). Value = `quantity_grams × price_per_sack / 60_000`, computed in `i128` and rounded half up. | `finance/CLAUDE.md` |
| Quantities | `BIGINT` in the product's smallest unit: **grams** (kilogram products), **milliliters** (liter), **units**. | `inventory/CLAUDE.md` "Quantities" |
| Areas | `BIGINT` m² (`area_m2`, `planted_area_m2`). Hectare = 10 000, alqueire paulista = 24 200, alqueire mineiro = 48 400. | `farming/docs/costs-and-yield.md` |
| Rates | Integer hundredths of a percent (`rate INTEGER CHECK 1..10000`). | `finance` `20261017111229_add_withholdings`, `20261017190000_add_brokerages` |
| Non-money decimals | `NUMERIC` only for measurements: moisture and temperatures `NUMERIC(4,1)`/`(5,1)` (drying), quality limits `NUMERIC(7,2)`, freight measure `NUMERIC(12,3)`. | the migrations named in each section |
| Time | Instants are `TIMESTAMPTZ` (`DateTime<Utc>`). Business dates are `DATE`, taken in Brasília time (`America/Sao_Paulo`) in Rust. One SQL view converts explicitly: `finance.document_retention`. | `backend/CLAUDE.md` Conventions; `finance` `20261105130000_add_documents` |
| Enums | No Postgres `ENUM` types. Every enum is `TEXT` with an inline `CHECK (col IN (...))`, mapped to Rust enums through `as_str`. Widening a CHECK means drop and re-add; late migrations read the CHECK by content (`pg_get_constraintdef`) before rewriting it. | all migrations; `finance` `20261111190000_add_intercompany_payments_catalog` |
| Soft delete | The common pattern is `deleted_at TIMESTAMPTZ` plus partial unique indexes `WHERE deleted_at IS NULL`. Hard `DELETE` is mostly used by the owner `purge` and by the LGPD company purge (`company_data_repository.rs` / `company_*_repository.rs` in each module). | grep of `DELETE FROM` per module (§ per module) |
| Concurrency | Optimistic `version BIGINT` on the aggregates. Updates use `WHERE … AND version = $n` and bump the version. | `finance/src/infra/database/unit_of_work.rs` (transactions, titles) |
| Triggers / functions / materialized views | **NONE** in these modules. `CREATE TRIGGER`/`FUNCTION`/`MATERIALIZED` appear only in `payroll` and `procurement` migrations, which are outside this part. Every derived value is kept consistent by application code. | grep over `*/migrations` |

### 0.1 Shared tables: outbox and inbox

- `outbox.events`, created in `backend/app/migrations/20261014193222_create_outbox_events.up.sql`: `id UUID PK`, `event_type TEXT`, `payload JSONB` (the whole envelope), `sensitive BOOLEAN`, `created_at`, `attempts INT`, `next_attempt_at`, `last_error`, `failed_at`. Partial index `events_pending_idx (created_at, id) WHERE failed_at IS NULL`.
  - Rows are **deleted after successful delivery** (`shared_kernel/src/postgres/outbox.rs:62` `DELETE FROM outbox.events WHERE id = $1`).
  - After 10 attempts a row is marked `failed_at`. A sensitive payload is replaced by `'{}'` at that point (`shared_kernel/docs/outbox-and-inbox.md`). Non-sensitive failed events can be requeued by `app requeue-failed`.
  - **Risk:** a dead-lettered event (`failed_at`) silently stops cross-module propagation (stock → money, see §6.6). A sensitive one cannot be requeued, because its payload was wiped.
- `<module>.inbox (event_id UUID, subscriber TEXT, processed_at TIMESTAMPTZ DEFAULT now(), PK (event_id, subscriber))` exists in each module schema: `audit`, `auth`, `data_export`, `drying`, `farming`, `finance`, `fiscal`, `inventory` (and others). It provides idempotent consumption. No pruning of inbox rows was found: NOT FOUND, so the tables grow without bound.

---

## 1. audit

Migrations: `audit/migrations/20261015031355_create_audit_tables`, `…17210000_add_change_record_read_permission`, `…27130000_add_assistant_connection_id`, `…1105190000_mark_employee_payment_amount_personal` (a data migration).

| Table | Key columns | Constraints / indexes |
|---|---|---|
| `audit.request_records` | `id UUID`, `request_id`, `company_id?`, `actor_kind TEXT` (user/integration/anonymous), `actor_id?`, `method`, `route`, `params JSONB`, `status SMALLINT`, `duration_ms INT ≥0`, `ip?`, `user_agent?`, `occurred_at TIMESTAMPTZ`, `anonymized_at?`, `assistant_connection_id?` | **Partitioned by RANGE(occurred_at)**, monthly. PK `(id, occurred_at)`. CHECK actor_kind∈{user,integration} ⇔ actor_id not null. Idx `(company_id, occurred_at)`, `(actor_id)` |
| `audit.change_records` | `id`, `request_id?`, `company_id?`, `actor_kind` (+system), `actor_id?`, `action`, `entity`, `entity_id`, `before JSONB?`, `after JSONB?`, `personal_fields TEXT[]`, `subject_ids UUID[]`, `occurred_at`, `anonymized_at?`, `read_permission TEXT?`, `assistant_connection_id?` | Partitioned the same way. Idx `(company_id, occurred_at)`, `(entity, entity_id)`, `(actor_id)`, GIN `(subject_ids)` |
| `audit.purged_subjects` | `subject_hash BYTEA PK` (32 bytes, SHA-256 of the purged id), `kind` (user/partner/company), `replacement_id?`, `purged_at` | CHECK kind=company ⇔ replacement_id null |

- **Partitions** are created by `EnsurePartitionsUseCase` at startup and daily: the current month plus the next two (`audit/CLAUDE.md`). If that job stops for about 2 months, inserts fail, because there is no DEFAULT partition (none was found in the migration).
- **Append-only by rule, not by DB enforcement.** "Records are never edited or deleted" (`audit/CLAUDE.md`). The only UPDATEs are anonymization: `actor_id` replaced by a random UUID, `personal_fields` replaced by `"[anonymized]"`, and `before`/`after` set to NULL on `CompanyPurged`. One data migration (`20261105190000`) rewrote existing rows by user decision (ADR 0015 Erratum 4). The `DELETE FROM audit.*` at `purged_subject_repository.rs:824-828` is in test code. No trigger forbids UPDATE or DELETE.
- Retention: kept forever for now (`audit/CLAUDE.md` "Retention").
- Stored vs derived: nothing derived is stored.

## 2. auth

Migrations: `auth/migrations/20261014213349_create_auth_tables` through `…1104120000_add_assistant_confirmation_approval`.

| Table | Purpose / key columns | Constraints |
|---|---|---|
| `auth.login_codes` | OTP: `user_id`, `purpose` (sign_up/login/contact_change/company_purge), `purge_request_id?`, `channel` (email/whatsapp), `destination`, `code_hash`, `attempts SMALLINT ≥0`, `expires_at`, `used_at?` | CHECK purpose=company_purge ⇔ purge_request_id. Idx `(user_id, created_at)`, `(destination, created_at)` |
| `auth.login_code_attempts` | `user_id`, `login_code_id`, `attempted_at` (rate limiting) | idx `(user_id, attempted_at)`; no FK |
| `auth.sessions` | `user_id`, `token_hash` UNIQUE, `ip`, `user_agent`, `expires_at`, `ended_at?` | idx `(user_id, created_at DESC, id DESC)` |
| `auth.integration_keys` | `company_id`, `name`, `secret_hash`, `last_four VARCHAR(4)`, `permissions TEXT[]` (non-empty), `created_by`, `revoked_at?` | unique `(company_id, name) WHERE revoked_at IS NULL` |
| `auth.assistant_authorizations` / `assistant_codes` / `assistant_code_companies` / `assistant_connections` / `assistant_connection_companies` / `assistant_tokens` | OAuth-style flow for the AI assistant (MCP). Scope ∈ {read, partners_titles, full} (`…28120000_widen_assistant_scope_to_full`). Connections became multi-company in `…28180000` (backfill with a count check) | FKs inside `auth` with ON DELETE CASCADE. `assistant_tokens.token_hash` UNIQUE. Unique active `(connection_id, company_id) WHERE removed_at IS NULL`. `revoked_reason`/`removed_reason` CHECK lists |
| `auth.assistant_confirmations` + `assistant_confirmation_items` | two-step write confirmations: `batch_sha256`, `item_count 1..100`, `approval` (required/approved/refused), and per item `state` (pending/running/done/failed), `status SMALLINT`, `response JSONB` | PK `(confirmation_id, index)` |

- Mutable by design: codes, sessions, tokens and connections are updated (`used_at`, `ended_at`, `revoked_at`, `last_used_at`) and deleted (expiry cleanup and purge). The grep shows `DELETE FROM auth.sessions`, `auth.login_codes`, `auth.assistant_*`.
- After `…28180000`, `assistant_connections.company_id` and `scope` are nullable legacy columns. The source of truth is `assistant_connection_companies`. Both copies exist, which is a drift risk if old code still reads the legacy columns: UNKNOWN whether any does.
- Secrets are stored hashed only (`code_hash`, `token_hash`, `secret_hash`).

## 3. data_export

Migration: `data_export/migrations/20261015213556_create_data_export_tables`.

- `data_export.company_exports`: `company_id`, `purge_request_id` UNIQUE, `company_name` (copied), `requested_by`, `owner_ids UUID[]`, `status` (building/ready/expired), `attempts`, `last_error?`, `next_attempt_at?`, `ready_at?`, `expires_at?`, `requester_purged_at?`. CHECKs tie status to the timestamps (`building ⇔ ready_at IS NULL`, and so on). Partial idx `WHERE status='building'`.
- `data_export.export_files`: `export_id PK FK→company_exports`, `key` (object storage key), `name`, `size_bytes`, `sha256` (hex regex).
- Status machine rows are updated in place (16 UPDATE sites). `export_files` rows are deleted on expiry. The file content lives in object storage, not in the DB.

## 4. drying

Migrations: `drying/migrations/20261025160000_create_drying_cost_items`, `20261026120000_create_drying_log`.

| Table | Key columns | Constraints |
|---|---|---|
| `drying.cost_items` | `company_id`, `category_id` (finance category UUID), `share SMALLINT 1..100` (percent), `position` | PK `(company_id, category_id)` |
| `drying.dryers` | `name`, `temperature_1..3_name`, `deleted_at?` | unique `(company_id, lower(name)) WHERE deleted_at IS NULL` |
| `drying.silos` | `name`, `deleted_at?` | same pattern |
| `drying.shifts` | `dryer_id FK`, `date DATE`, `period` (day/night), `operator_user_id`, `helper_name?`, `product_id?`, `notes?`, `version`, `deleted_at?` | unique `(dryer_id, date, period) WHERE deleted_at IS NULL` |
| `drying.readings` | `shift_id FK ON DELETE CASCADE`, `read_at TIMESTAMPTZ`, `moisture_in/out NUMERIC(4,1) 0..100`, `temperature_1..3 NUMERIC(5,1) −50..300`, `silo_id? FK` | UNIQUE `(shift_id, read_at)` |

- Stored vs computed: the shift averages (`avg_moisture_in/out`, `points_removed`) and the whole **drying cost report** are computed on read. Only the `cost_items` list is stored (`drying/docs/drying-cost.md`: "Nothing is stored but the items"). The report reads finance expenses through a port and the received kg from weighing. Nothing is cached, so there is no drift.
- Mutable: `cost_items` is replaced as a whole (DELETE + INSERT). Readings can be changed, moved or deleted (`DELETE FROM drying.readings` in `shift_repository.rs`). Dryers, silos and shifts are soft-deleted. There is no history of reading edits other than the audit change records.
- Money link: none stored. Cost per saca = cost × 60 / kg, computed (`drying-cost.md`).

## 5. farming

Migrations: `farming/migrations/20261026130000_create_farming_tables`, `20261027140100_create_farming_applications`, `20261027180000_create_farming_harvest_records`.

| Table | Key columns | Constraints |
|---|---|---|
| `farming.properties` | `name`, `deleted_at?` | unique `(company_id, name)` live |
| `farming.fields` (talhões) | `property_id? FK`, `name`, `area_m2 BIGINT >0`, `deleted_at?` | unique `(company_id, property_id, name) NULLS NOT DISTINCT` live |
| `farming.plantings` | `field_id FK`, `harvest_id` (inventory safra UUID, no FK), `planted_area_m2 >0`, `planted_on DATE?`, `cultivar?`, `version`, `deleted_at?` | unique `(field_id, harvest_id)` live |
| `farming.applications` | `planting_id FK`, `started_on`/`ended_on DATE`, `applied_area_m2`, `area_per_pump_m2?`, `operation` (planting/fertilizing/spraying/fueling/other), `stock_status` (requested/posted/rejected/reversal_requested/canceled), `stock_rejection?`, `rejected_product_id?`, `version` | CHECK dates; rejection fields only in the matching status |
| `farming.application_items` | PK `(application_id, product_id)`, `position`, `dose_per_area BIGINT` (smallest unit per `dose_area_unit` ∈ hectare/alqueire_paulista/alqueire_mineiro), `quantity BIGINT`, `movement_id?`, `cost BIGINT?` (cents) | CHECK `(movement_id IS NULL) = (cost IS NULL)` |
| `farming.harvest_records` (colheitas) | `planting_id FK`, `harvested_on DATE`, `net_grams`, `final_grams` (0 < final ≤ net), `destination_id?` (partner), `ticket_code?`, `version`, `deleted_at?` | idx `(company_id, harvested_on)` |

- **Stock ↔ farming:** an application asks `inventory` for one `Exit` per item through an event (`FieldApplicationStockRequested`/`Posted`/`Rejected`/`ReversalRequested`/`Reversed`). When it is posted, `application_items.movement_id` and `cost` are **copied** from inventory's answer (`farming/docs/applications.md`). That cost is a stored copy of `inventory.movement_lines.cost`. It is kept consistent only by the event handshake, and the status machine guards it (answers are applied only in the waiting status).
- Applications are never edited. A mistake is handled by `cancel` (status flip, inventory reverses the exits), then registering again (`applications.md`: "never changed or deleted (the company purge deletes it)").
- **A colheita never moves stock** (`farming/docs/harvest-records.md` line 5). The farm's harvested grain is recorded only as weights in `harvest_records`, and its stock sits at the cerealista. The `ticket_code` is typed text with no link to `weighing`. Harvest records are editable and soft-deleted.
- **Cost per talhão is entirely computed on read** (`farming/docs/costs-and-yield.md`: "Nothing is stored"): applications_total = Σ posted `application_items.cost`; expenses_total = finance manual payables and outgoing lançamentos with `planting_id` (`finance.titles.planting_id`, `finance.transactions.planting_id`, added by `finance` `20261027024411`). Sacas = final_grams × 100 / 60 000 (hundredths). An expense counts at its full value, paid or not.

## 6. finance

The largest schema: 26 migrations, `finance/migrations/20261015200000_create_finance_tables` through `20261111210000_count_intercompany_receipts`.

### 6.1 Accounts and lançamentos

| Table | Key columns | Constraints |
|---|---|---|
| `finance.accounts` | `name`, `kind` (bank/cash/**card** since `20261111170000`), `opening_balance BIGINT` (may be negative), `opening_on DATE`, `version`, `deleted_at?` | unique live `(company_id, name)`; `UNIQUE (id, company_id)` (`20261110140000`) |
| `finance.bank_accounts` | 1:1 `account_id PK FK CASCADE`, `bank_code`, `branch`, `number` | |
| `finance.categories` | `name`, `kind` (expense/income), `system_key?` (grain_purchase, grain_sale, freight, drying_cleaning_fee, broker_commission, withheld_tax, intercompany_receivable, intercompany_payable), `is_payroll BOOL` (expense only) | unique live name; unique `(company_id, system_key)` |
| `finance.transactions` | `account_id FK`, `direction` (in/out), `amount >0`, `occurred_on DATE`, `description`, `origin` (manual/settlement/transfer/intercompany), `origin_id?`, `category_id?`, `planting_id?`, `version`, `deleted_at?` | CHECK manual ⇔ category set and no origin_id |

- **Account balance is NOT stored.** It is `opening_balance + Σ live transactions` (`accounts-and-transactions.md` line 19), and `balance_after` is computed per row. Removing an account is refused unless that sum is 0 (`unit_of_work.rs` ~l.260).
- **Lançamentos are mutable.** `PATCH /transactions/{id}` corrects them in place (ADR 0022): `UPDATE finance.transactions SET account_id, amount, occurred_on, … WHERE version = $10` (`unit_of_work.rs` ~l.352). Removal is a soft delete (`deleted_at`). Correcting `opening_balance` after transactions exist is owner-only, and every balance follows it retroactively. History of corrections exists only in audit change records.

### 6.2 Titles (contas a pagar/receber), installments, settlements (baixas)

| Table | Key columns | Constraints |
|---|---|---|
| `finance.titles` | `kind` (payable/receivable), `partner_id?`, `description`, `category_id FK`, `origin` (manual, purchase, sale, fixation, withdrawal, freight, input_purchase, brokerage, monthly_withholding, employee_payment, intercompany_receivable, intercompany_payable), `origin_id?`, `planting_id?`, `fiscal_invoice_id?`, `version`, `deleted_at?` | unique live `(origin, origin_id)`; unique live `(company_id, fiscal_invoice_id)`; `titles_partner_check` (partner may be null for a manual payable or intercompany); `fiscal_invoice_id` only for manual |
| `finance.installments` | PK `(title_id, number)`, `due_on DATE`, `amount >0`, **`settled BIGINT`** (0 ≤ settled ≤ amount), `company_id UUID NULL` | FK `title_id` CASCADE; composite FK `(title_id, company_id)` **NOT VALID** (`20261107130300`) |
| `finance.settlements` | `title_id FK CASCADE`, `installment_number`, `kind` (payment/offset/intercompany), `account_id?`, `offset_id?`, `intercompany_payment_id?`, `amount >0`, `interest ≥0`, `discount ≥0`, `settled_on DATE`, `deleted_at?` | CHECK net = amount+interest−discount > 0; `settlements_kind_check` shape per kind (validated in `20261111200000`) |
| `finance.offsets` | barter compensation: `contract_id`, `sale_id`, `amount`, `settled_on`, `deleted_at?` | |

- **Stored derived value: `installments.settled`** = Σ live settlements of that installment (`titles-and-settlements.md` l.37). It is kept by the `Title` aggregate in Rust (`enterprise/entities/title.rs` ~l.522 `resettle`/unsettle). On every title write, `unit_of_work.rs` does `DELETE FROM finance.installments WHERE title_id` followed by re-INSERT (~l.555), all in the same DB transaction as the settlement row, serialized by the title `version`. There is no trigger and no reconciliation job (NOT FOUND). **Drift risk:** any write path that touches `settlements` without going through the `Title` aggregate (an ad-hoc SQL fix, a future module) would leave status (open/partial/settled) and "a receber/a pagar" totals wrong. Title status is computed from `settled` vs `amount` and is not stored.
- **Settlements are mutable.** `PATCH /settlements/{id}` (ADR 0022) updates `account_id, amount, interest, discount, settled_on` in place (`unit_of_work.rs` ~l.630), and the linked transaction follows in the same commit. **Estorno da baixa** = soft delete (`deleted_at`) of the settlement and its transaction. Removing either side of an offset reverses the whole offset.
- Title remove: manual only and without settlements, as a soft delete. `purge` hard-deletes installments, then the title, guarded by `NOT EXISTS live settlement` (`unit_of_work.rs` `purge_title` ~l.575).
- **The `installments.company_id` migration is unfinished in production.** The column is nullable and the FK is NOT VALID. The backfill command `app backfill-installment-companies` and the "contract" step (SET NOT NULL, VALIDATE, index) are described as follow-ups (`finance/docs/expense-report.md` l.28-33). No contract migration exists in the lineage. Whether the backfill was run in production: UNKNOWN.

### 6.3 Grain trading: contracts, purchases, sales, withdrawals

| Table | Key columns (units) |
|---|---|
| `finance.board_prices` (lousa) | `product_id`, `effective_at TIMESTAMPTZ`, `price_per_sack` (cents/saca); unique `(company_id, product_id, effective_at)`; insert/delete only (no update route) |
| `finance.settings` | 1 row per company: `withdrawal_markup_per_sack`, `drying_cleaning_fee_per_sack?`, `buyer_/producer_payment_business_days?`; `settings_shareholders` (sócios) |
| `finance.contracts` | `kind` (purchase/sale), `partner_id`, `product_id`, `harvest_id`, `quantity` (g), `pricing` (fixed/to_be_fixed), `price_per_sack?`, `premium?`, `payment_modality` (term/on_fixation/on_delivery) + term days or due date, `delivery_from/until`, `number?` (unique live per company+kind, case-insensitive), `closed_at?`, `version`, `deleted_at?`; children `contract_quality_items`, `contract_buyers`, `contract_attachments`, `brokerages` |
| `finance.fixations` | `contract_id`, `quantity` (g), `price_per_sack`, `fixed_on`; no status, no deleted_at (hard `DELETE` exists: 2 sites) |
| `finance.contract_links` | sale↔purchase coverage: `quantity`, unique pair |
| `finance.purchases` | `producer_id`, `product_id`, `quantity` (g), `purchased_on`, `harvest_id?`, `contract_id?`, `status` (pending/priced/canceled/reverted), `stock_movement_id?`, `rejection_code?`, `version`; `purchase_spot_prices` (copied lousa price + premium); `purchase_items` (`quantity`, `price_per_sack?`, `board_price_id?`, **`value`** cents); `purchase_withholdings` (copied name+rate, `amount`, status) |
| `finance.sales` | `movement_id` (unique per company), `movement_kind` (exit/transfer), `ticket_id?`, `buyer_id?`, `quantity`, `sold_on`, `occurred_at`, `price_per_sack?` xor `contract_id?`, `status`; `sale_items` (`fixation_id? ON DELETE SET NULL`, **`value`**) |
| `finance.withdrawals` | `movement_id` (unique per company), `producer_id`, `quantity`, `status`, `partner_contract_id?` (+ linked_at/by); `withdrawal_charges` (`fee_per_sack`, **`value`**) |
| `finance.input_purchases` + `input_purchase_items` (`quantity`, `cost` cents); `barter_purchases` (input purchase paid with grain, linked to a contract) |
| `finance.freights` + `freight_payments` (`method` per_km/per_ton/per_hour/fixed, `rate`, `measure NUMERIC(12,3)`, **`value`**, `due_on`) |
| `finance.brokerages` + `commissions` (`rate_kind`, `rate_value`, **`value?`**, status pending/earned/canceled/reverted; unique live `(origin, origin_id)`) |
| `finance.withholding_taxes`, `producer_withholdings`, `monthly_withholdings` (unique `(company_id, tax_id, month)`, month = 1st day) |
| `finance.partner_contracts` (+ attachments): sócio's own sale; never counted with company contracts |
| `finance.employee_payments`: `kind`, `reference_month` (1st day), `amount`, `half_days?`, `status` (registered/canceled), `origin` (manual/scheduled_salary) + unique `(company_id, origin_id)` |

**Stored-but-derivable money values** (every one is computed in Rust and written in the same transaction as its operation):
- `purchase_items.value`, `sale_items.value`, `withdrawal_charges.value` = qty × price/fee ÷ 60 000. Prices are **copied** at the time of the operation (`purchase_spot_prices.board_price`, withholding `name`/`rate`), so a later lousa change does not reprice. That is intentional history.
- `commissions.value` is recomputed when the brokerage changes ("a new rate values every commission not Canceled again", `brokerage.md`). Overwritten in place.
- **Generated titles' installment `amount`** is the copy of the operation's net value (purchase gross − withholdings, sale value, fee, freight value). "A generated title's installments and total never change" (`titles-and-settlements.md` l.95). The exception: the **monthly withholding payable grows** with each priced purchase of the month, even after it is paid (`withholdings.md` l.96).
- Purchase/sale/withdrawal `status` is a state machine, not derivable from the DB alone.

### 6.4 Harvest closing (fechamento de safra): stored snapshot

`finance.harvest_closings` (`closed_at/by`, `partial`, `reopened_at/by/reason`; unique in-force per `(company_id, harvest_id) WHERE reopened_at IS NULL`) and its children `harvest_closing_products` (bought, sold, average prices, gain per saca, gross result, to_deliver, to_receive, company_stock, uncovered, carried/own surplus, `surplus_movement_id`, `surplus_status`), `harvest_closing_owners` and `harvest_closing_tickets`. These are a **deliberate frozen snapshot** of the harvest position (`harvest-position.md` l.82). The live position is computed on read. Reopening flips `reopened_at` and keeps the row as history; closing again carries the recorded sobra. The sobra técnica creates an inventory `adjustment` with origin `harvest_closing` (§8). The snapshot will diverge from the live position by design after late entries. Users must reopen and close again.

### 6.5 Documents, fiscal-note projection, intercompany

- `finance.documents`, `document_versions` (supersession chain, unique current version), `document_links` (title or settlement target; unlink is a soft flag, NO ACTION FKs), typed satellites `document_invoices`/`document_boletos`/`document_payment_proofs`/`document_receipts`, and `document_idempotency`. Files live in object storage; purge sets `purged_at`/`objects_deleted_at`.
- **Views (computed, not materialized):** `payroll_titles`, `document_visible_links`, `document_counting_links`, `restricted_documents`, `payment_proof_balances`, `titles_missing_receipt`, `titles_missing_invoice`, `titles_receipt_mismatch`, `document_retention` (uses `AT TIME ZONE 'America/Sao_Paulo'`). Final definitions come from `20261109100000` and `20261111210000`, which count `kind IN ('payment','intercompany')`.
- `finance.fiscal_notes` is a **projection of `fiscal.invoices`**, fed by the `FiscalNoteChanged` event. It has `source_version` and no FK and no unique key on `access_key` (comment in `20261105130000`). It is eventually consistent. Drift is possible if events are dead-lettered; it drives the "sem nota fiscal" filter.
- `finance.sharing_links`, `account_offers`, and `intercompany_payments` (ADR 0025): one row records a payment that writes in two companies (a settlement in A, a transaction plus receivable/payable titles in B). It stores copied names (`expense_company_name`, `account_name`) and `net_amount`. Unique partial indexes on each linked id. Soft delete with `deleted_at/by`.

### 6.6 How money and stock are linked (finance ↔ inventory)

- No FK and no shared transaction. `inventory` publishes `MovementRegistered`, and `finance` applies it asynchronously through the outbox/inbox (`purchases-sales-withdrawals.md` "The stock and the money"; `stock-and-pricing.md` steps 1-6).
  - Exit from own stock → `finance.sales` (+ receivable).
  - Exit from a producer's balance → `finance.withdrawals` + drying/cleaning fee receivable.
  - Transfer purpose `sale` → sale to the producer at lousa + markup.
  - Transfer purpose `purchase` ← requested by `finance.purchases`; inventory answers with `stock_movement_id` or `PurchaseRejected`.
  - Input purchase → inventory `entry` with origin `input_purchase` at `input_purchase_items.cost`.
  - Correction transfers, adjustments, losses and entries → nothing in finance.
- **Reversals:** an inventory `reversal` cancels the sale/purchase/withdrawal and removes its title. If the title already has settlements, both stay and the operation becomes `reverted`, to be settled by hand (`stock-and-pricing.md` l.35).
- Uniqueness guards: `sales_movement_key`, `withdrawals_movement_key` `(company_id, movement_id)`, `titles_origin_key`, `inventory.movements_purchase_key`/`movements_reversal_key`.
- **Risks:**
  1. Eventual consistency. Between commit and delivery, stock shows an exit with no sale or receivable.
  2. A dead-lettered `MovementRegistered` leaves a permanent stock-without-money gap. No reconciliation job between `inventory.movements` and `finance.sales/withdrawals/purchases` was found (NOT FOUND).
  3. `finance.sales.quantity`/`product_id` duplicate the movement line, and nothing re-checks them.
- **Grain stock has no money value in inventory.** Average cost is kept "for every product outside grain" (`inventory/CLAUDE.md` intro). Grain value comes from finance prices. For inputs, the cost flows inventory → farming (`application_items.cost`) and finance → inventory (`input_purchase_items.cost`).

### 6.7 Append-only vs mutable in finance

Almost everything is mutable. The grep counts UPDATE on 33 finance tables and DELETE on 54. Most DELETEs belong to the company purge (`company_data_repository.rs`) and the owner purge.
- **Immutable by rule:** `board_prices` (no update route), `fixations` (create/delete), and the `harvest_closings` snapshot (only `reopened_*` and the surplus status change).
- **Status flips:** purchases, sales, withdrawals, input purchases, employee payments, commissions, withholdings.
- **In-place correction (ADR 0022):** transactions, settlements, account opening balance, titles (description/category/installments split).
- **Soft delete:** transactions, settlements, titles, offsets, contracts, freights, accounts, categories.

## 7. fiscal

Migrations: `fiscal/migrations/20261015140000_create_fiscal_tables`, `20261105140000_add_invoice_version`, `20261106120000_expand_invoice_files`, `20261107120000_add_invoice_import`.

| Table | Key columns | Constraints |
|---|---|---|
| `fiscal.profiles` | PK `company_id`, legal data, `state_registration`, `tax_regime` (simples/simples_excess/normal/mei), address + `city_code` (IBGE 7 digits), `environment` (homologation/production), `series INT 1..999`, **`next_number BIGINT`** | regex CHECKs |
| `fiscal.certificates` | PK FK `company_id`, `pfx BYTEA`, `password BYTEA` (AES-256-GCM sealed, key in `CERTIFICATE_KEY`, `profile-and-certificate.md` l.35), `owner`, `expires_at`, `last_warned_days` | |
| `fiscal.product_taxes` (NCM, unit), `customer_tax_profiles` (system keys rural_producer/taxpayer/non_taxpayer), `partner_tax_profiles`, `tax_rules` (`operation`='sale', `destination`, `ncm?`, `cfop`, `taxes JSONB`) | unique live scope `(company_id, operation, profile_id, destination, ncm) NULLS NOT DISTINCT` |
| `fiscal.invoices` | `direction` (issued/received), `kind` (nfe/cte/other), `access_key?` (44 chars, alphanumeric CNPJ allowed), `number TEXT`, `series TEXT?`, issuer/recipient docs, `issued_on DATE`, **`total BIGINT` cents**, `version`, `deleted_at?` (received only) | unique live `(company_id, access_key)`; unique `(company_id, series, number) WHERE direction='issued'`; `UNIQUE (id, company_id)` |
| `fiscal.invoice_operations` | 1:1 `invoice_id`, `operation` (sale/purchase/freight/input_purchase/title), `operation_id` | non-unique idx on `(operation, operation_id)` |
| `fiscal.issued_invoices` | `sale_id`, `status` (processing/authorized/rejected/denied/canceled), `environment`, `tax_rule_id FK`, `processing_since` | unique `(sale_id) WHERE status IN (processing, authorized)` |
| `fiscal.sefaz_answers` | PK `(invoice_id, answered_at)`, step, result, code, message (append log) | |
| `fiscal.invoice_cancellations`, `invoice_files` (BYTEA `content` or `storage_key`; kinds include `received_xml_superseded`) | |
| `fiscal.invoice_imports`, `invoice_import_files`, `invoice_import_idempotency`, `received_invoice_details` (signature verdict, protocol), `invoice_duplicatas` (`due_on`, `amount` cents, position 1..120), `pending_object_deletions` | rich CHECKs on the status/result codes |

- **Numbering:** `next_number` is a counter row, taken with an optimistic `UPDATE … WHERE next_number = <read>` with up to 3 retries (`fiscal/docs/issuing.md` l.34). The counter is one per company and series, regardless of `environment`. The issued-number unique key also ignores environment. Inutilização (voiding unused numbers) is not implemented (`fiscal/docs/pending.md` item 2), so a rejected or denied number leaves a gap with no void event.
- **Issued notes are never updated or deleted** while the company exists (`invoices.md` l.67, error `invoice_issued`). Cancellation adds rows (`invoice_cancellations`, `sefaz_answers`, a file) and flips `issued_invoices.status`. Received invoices are soft-deleted, purged (`invoice_repository.rs:957`), or deleted by retention maintenance (`note_maintenance.rs:94`).
- **Money link:** `fiscal.invoices.total` and `invoice_duplicatas.amount` are not reconciled with `finance` titles. A manual title can be created from duplicatas (`finance.titles.fiscal_invoice_id`), copying amounts once. Finance sees notes only through the `finance.fiscal_notes` projection, which does not store the total.

## 8. inventory

Migrations: `inventory/migrations/20261015103029_create_inventory_tables`, `20261026120000_add_harvest_season`, `20261026150000_add_harvest_closing_origin`, `20261027140000_add_field_application_origin`, `20261104100000_allow_negative_partner_grain`. Uses `btree_gist`.

| Table | Key columns | Constraints |
|---|---|---|
| `inventory.products` | `name`, `normalized_name`, `category` + `subcategory` (large CHECK lists per category), `unit` (kilogram/liter/unit), `deleted_at?` | unique live `(company_id, name)` |
| `inventory.harvests` (safras) | `name`, `crop` (CHECK list), `season?` (first/second/third), `starts_on`/`ends_on DATE` | EXCLUDE gist: no overlap per `(company_id, crop, COALESCE(season,''))` for live rows; unique live name |
| `inventory.movements` | `kind` (entry/exit/transfer/adjustment/loss/reversal), `origin` (manual/ticket/purchase/input_purchase/harvest_closing/field_application/reversal), `origin_id?`, `transfer_purpose?` (purchase/sale/correction), `reason?`, `counterparty_id?`, `used_in_harvest_id?`, `occurred_at TIMESTAMPTZ`, `created_at` | `movements_origin_kind_check` (origin↔kind matrix); reason required for adjustment/loss; unique `(origin_id) WHERE origin='purchase'` and `WHERE origin='reversal'` (each movement reversed at most once) |
| `inventory.movement_lines` | PK `(movement_id, line ∈ {1,2})`, `company_id` (the destination of an inter-company transfer may differ), `product_id`, `owner_id?` (NULL = company's own stock), `harvest_id?`, `quantity BIGINT ≠ 0` (signed, smallest unit), `cost BIGINT` (cents, same sign as qty or 0) | FK CASCADE to movements |
| `inventory.stock_balances` | `company_id`, `product_id`, `owner_id?`, `harvest_id?`, **`quantity`**, **`value`** (cents) | UNIQUE NULLS NOT DISTINCT on the 4 keys; CHECK `quantity ≥ 0 OR (owner_id IS NOT NULL AND value = 0)` (partners may go negative, `20261104100000`); `value ≥ 0` |

- **Append-only ledger by rule:** "Movements are never edited or deleted" (`inventory/docs/movements.md` l.5). The repository has no UPDATE on movements or lines. `DELETE FROM inventory.movements` exists only in the company purge (`company_stock_repository.rs`) and export test code. Corrections are new rows: a `reversal` (signs flipped, original costs, `occurred_at = now`), a `correction` transfer, or an adjustment. A manual reversal is refused while a harvest closing is in force (ADR 0032, `transfers-and-reversals.md` l.25). No DB trigger enforces append-only.
- **`stock_balances` is a stored cache of the ledger.** It is updated in the same transaction as the movement insert by `movement_repository.rs` (`decrease` ~l.152, `decrease_below_zero` ~l.190, `increase` ~l.240, `add_value` ~l.275) under `FOR UPDATE` row locks. `quantity` = Σ lines (fully derivable). **`value` is not purely derivable.** It is a moving-average cost: exits take `round(value × moved / quantity)`, and crossing zero resets value to 0. The result depends on the order of operations and on rounding, so rebuilding it from `movement_lines.cost` is the only check. No reconciliation or rebuild job was found (NOT FOUND). **Drift risk:** a manual SQL fix or a bug in one of the four statements would silently corrupt balances, average costs, the costs given to farming applications, and the receiving capacity. Average cost (`value/quantity`) is computed on read.
- Negative partner balances are allowed (ADR 0013/0031) only with `value = 0`, decided in Rust by `enterprise::stock_policy::negative_policy` (`inventory/CLAUDE.md`).
- Quantities are in g, ml or units. Sacas are not stored here. Inventory stores grain value as 0 by design (cost kept only for non-grain products).

## 9. Cross-cutting findings (part 1)

1. **No DB-level enforcement of append-only or derived-value consistency.** No triggers, no materialized views. `inventory.stock_balances` and `finance.installments.settled` are caches kept only by application code in the same transaction, with no reconciliation job found.
2. **Stock ↔ money is eventual (outbox events) with no reconciliation.** A dead-lettered event (`outbox.events.failed_at`) creates a permanent stock/finance gap, and sensitive payloads are wiped after 10 failures.
3. **Financial records are corrected in place.** Transactions, settlements and opening balances are updated by `PATCH` (ADR 0022), and soft delete is the estorno. History of the previous values lives only in `audit.change_records` (JSONB before/after, which are NULL after a company purge).
4. **Unfinished expand/contract** on `finance.installments.company_id` (nullable, FK NOT VALID) in production.
5. **Money is consistently integer cents (`BIGINT`).** There is no float. Rounding happens in Rust `i128` (half up) and, for average cost, in SQL `round(numeric)`. These are two rounding sites to keep identical.
6. **Business dates are `DATE` in Brasília, computed in Rust.** The only SQL-side TZ conversion is in `finance.document_retention`.

## 10. IN PROGRESS — not in production

- **Branch `origin/agent/s84f` (finance, ADR 0034 service contracts, #84):** `20261125100000_add_service_contracts` adds `finance.service_contracts`, `service_lines` (`service_type` cleaning/drying, `pricing` per_sack/per_ton/per_sack_per_moisture_point, `price BIGINT`, `base_moisture NUMERIC(6,3)`), `service_statements` (`status` confirmed/reversed, `total BIGINT`), `service_statement_items` (`basis_weight_grams`, `measured_moisture NUMERIC(9,3)`, `moisture_points NUMERIC(9,3)`, `value BIGINT`), `service_ticket_links` and `service_contract_attachments`. `20261125100100_add_withdrawal_service_waiver` adds `finance.withdrawals.waived_by_service_contract_id` with an FK NOT VALID. `20261125100200_add_service_statement_title_origin` adds `titles_origin_check` + `service_statement`. `20261125100300_validate_service_contract_constraints` runs the VALIDATEs and a partial index. Its statements store a computed `value`/`total` (another stored derived money value).
- **Branch `origin/agent/whf1` (finance, ADR 0028 withholding competence):** `20261126100000_add_purchases_competence` adds `finance.purchases.competence DATE`, `competence_source` (fiscal_invoice/document/access_key/purchased_on), `competence_pending`, `competence_pending_reason`, `competence_warnings JSONB`. `20261126100100_fill_purchases_competence` is a data backfill = month of `purchased_on`, with count checks and a table lock. `20261126100200_add_fiscal_notes_issued_on` adds `finance.fiscal_notes.issued_on DATE`, filled by event replay. `20261126100300_add_purchases_competence_pending_index`.
- **Branch `origin/port/cameras-service-contracts`:** its migration diff against `origin/main` touches only `backend/crates/monitoring/migrations/20261125120000_create_monitoring_tables`, a module outside this part. No migrations for the modules in this part.

## 11. Open questions for the product owner

**inventory**
- Should there be a periodic reconciliation of `stock_balances` against `movement_lines` (quantity exact, value by replay), and who acts on a mismatch?
- Is a negative partner balance with `value = 0` acceptable to show in reports as "deve grãos", and must it be settled before a harvest closing?
- Pending item 2 (`inventory/CLAUDE.md`): should the API hide the other company's ids on inter-company transfer lines?

**finance**
- Corrections in place (ADR 0022) vs reversal rows: is the audit trail alone enough for the accountant, or is a visible correction history per lançamento or baixa required?
- When a stock reversal leaves a sale or purchase `reverted` because the title has settlements, what is the expected user workflow, and should there be a worklist?
- Who runs the `installments.company_id` backfill and contract step, and when?
- Should a missing finance record for a stock movement (dead-lettered event) be detected and alerted on?
- Should the monthly withholding payable keep growing after it is paid, or should a new payable open (`withholdings.md` l.96)?
- Harvest closing snapshot vs live position: how should divergence after a closing be presented?

**fiscal**
- Inutilização of skipped numbers (rejected or denied notes): when will it be specified (`fiscal/docs/pending.md`)?
- Homologation and production share `next_number` and the issued-number unique key. Should the first production note restart the numbering?
- Should `fiscal.invoices.total` / duplicatas be reconciled against finance titles for the same operation?

**farming**
- A colheita never enters stock. Is a farm that also stores its own grain (no cerealista) out of scope?
- `harvest_records.ticket_code` is free text with no link to `weighing` tickets. Is that intended?

**drying**
- Readings can be edited or deleted with no history except audit. Is that acceptable for quality disputes with producers?

**audit**
- Partitions are created only 2 months ahead and there is no default partition. Is an alert on partition creation wanted? Retention ("forever") needs a decision before volume grows.

**auth / data_export**
- `assistant_connections.company_id`/`scope` remain as legacy nullable columns after the multi-company change. Can they be dropped (needs explicit approval)?
- Inbox tables are never pruned. Is a retention policy wanted?


## Part 2 — notification, party, payroll, procurement, staff, tasks, weighing, app/mcp

Source: production lineage `origin/main` (= `build/first-round`) at `ed520ad6`, read from `/home/dev/projects/scvc-system.wt/dossier`. Final schema obtained by reading each module's `migrations/*.up.sql` in timestamp order, with later `ALTER`s applied. Repository behaviour is cited from `src/infra/database/*.rs` and module docs (`backend/crates/<module>/CLAUDE.md`, `docs/*.md`). Nothing was executed against a database.

## Conventions common to every module in this part

| Topic | What the schema does | Evidence |
|---|---|---|
| Schemas | One Postgres schema per module (`party`, `weighing`, ...); one sqlx migration folder per crate. | `backend/crates/*/migrations` |
| Tenant column | Every business table has `company_id UUID NOT NULL`. Cross-module references (to `party.companies`, `party.partners`, `inventory.*`, `finance.*`) are **plain UUIDs without FK**; FKs exist only inside a schema. | all migrations below; `payroll/CLAUDE.md` "Company isolation" |
| Composite FKs | Only `payroll` (everywhere), `party.partner_phones` and `staff.employee_salary_history` use `(company_id, id)` composite FKs so a child cannot point to another company's parent. Other modules use single-column FKs, so tenant consistency of child rows relies on repository code. | `payroll/migrations/20261106100000..400`, `party/.../20261103120000_create_partner_phones.up.sql`, `staff/.../20261114140000_add_salary_raise.up.sql` |
| Inbox | Each module has `<schema>.inbox (event_id UUID, subscriber TEXT, processed_at TIMESTAMPTZ, PK(event_id, subscriber))` for idempotent event consumption. | every `create_*_tables.up.sql` |
| Time | All instants are `TIMESTAMPTZ`; business days/months are `DATE` (months stored as the first day, enforced by `CHECK (x = date_trunc('month', x)::date)`). The business timezone `America/Sao_Paulo` appears in SQL only in `payroll.documents.retain_until`; elsewhere "today in Brasília" is computed in Rust. | `payroll/.../20261106100000_create_payroll_config.up.sql`; `staff/docs/salary.md`; `weighing/docs/stock.md` (alert quiet hours) |
| Money | Integer cents in `BIGINT` (payroll, staff, procurement), capped at `10000000000000` (R$ 100 bilhões) by `CHECK` where present. Rates in payroll are `INT` hundredths of a percent (10000 = 100%). No `float` anywhere in these schemas. | `payroll/CLAUDE.md` "Money"; `procurement/CLAUDE.md`; staff migrations |
| Quantity | `weighing`: gross/tare/net in `INTEGER` kg; discounts and final weight in `BIGINT` grams; lab values in `NUMERIC`. `procurement`: `NUMERIC(15,3)` in the request's own unit. No saca (60 kg) is stored in these modules; sacas are a display/pricing unit in `finance` (example in `finance/docs/stock-and-pricing.md`: 18,000 kg = 300 sacas). | weighing and procurement migrations |
| Soft delete | `deleted_at TIMESTAMPTZ` + partial unique indexes `WHERE deleted_at IS NULL` is the dominant pattern; "purge" usecases hard-delete. | below |
| Optimistic locking | `version BIGINT` on aggregates (companies, tickets, employees, purchase requests, tasks, sectors, observations, payroll config rows). | below |

---

## 1. `app` (outbox) and `mcp`

### `outbox.events` (`backend/app/migrations/20261014193222_create_outbox_events.up.sql`)

| Column | Type | Notes |
|---|---|---|
| id | UUID PK | |
| event_type | TEXT NOT NULL | |
| payload | JSONB NOT NULL | |
| sensitive | BOOLEAN NOT NULL DEFAULT false | |
| created_at | TIMESTAMPTZ DEFAULT now() | |
| attempts | INT DEFAULT 0 | |
| next_attempt_at | TIMESTAMPTZ DEFAULT now() | |
| last_error | TEXT | |
| failed_at | TIMESTAMPTZ | |

Index `events_pending_idx (created_at, id) WHERE failed_at IS NULL`.

Behaviour (`backend/crates/shared_kernel/src/postgres/outbox.rs`):
- Events are written in the same transaction as the business change (`docs/events-and-queries.md`).
- The dispatcher selects `WHERE failed_at IS NULL AND next_attempt_at <= now() AND event_type = ANY($1)`: **only event types with a registered subscriber are picked up**.
- On success the row is deleted (`DELETE FROM outbox.events WHERE id = $1`, line 62). On error: exponential backoff capped at 1 h; at attempt 10 `failed_at` is set and, for `sensitive` events, `payload` is replaced by `'{}'` (lines 72-76).
- So the table is a queue, not an event log. Rows of an event type that has no subscriber stay forever (see notification finding about `PurchaseApprovalRequested`/`PurchaseApprovalDecided`).

### `mcp`
`backend/mcp` owns **no tables**: its `CLAUDE.md` says it calls the API over HTTP only and "never depends on `sqlx`". Rate limits and the negative introspection cache are in memory. Assistant confirmations/previews (`auth.assistant_confirmations`, `auth.assistant_confirmation_items`, ...), `finance.document_idempotency` and `fiscal.invoice_import_idempotency` belong to `auth`, `finance` and `fiscal` and are outside this part.

### Jobs
There is **no jobs table**. Scheduled work (`RequestTicketStockUseCase`, `RepostDueTicketsUseCase`, `DispatchAwaitingAlertsUseCase`, staff's daily salary job, party's purge scheduler) runs in-process in `app`, with state kept in the business tables (`weighing.ticket_stock`, `weighing.ticket_alerts`, `staff.salary_launches`, `party.company_purge_requests`). Run records are audit actions (e.g. `staff.salary_launch_run`, `staff/src/application/usecases/salary/run.rs:148`), not rows in a job table.

---

## 2. `notification`

Migrations: `backend/crates/notification/migrations/20261014230058..20261030220100`.

### `notification.deliveries`
| Column | Type | Notes |
|---|---|---|
| id | UUID PK | |
| event_id | UUID NOT NULL | the event that asked for the message |
| user_id | UUID NOT NULL | plain UUID (party user) |
| channel | TEXT CHECK IN (`email`,`whatsapp`) | |
| destination | TEXT NOT NULL | e-mail or phone (personal data) |
| template | TEXT CHECK IN (16 values, last set in `20261030220100_add_awaiting_link_templates.up.sql`) | |
| provider_message_id | TEXT | |
| sent_at | TIMESTAMPTZ NOT NULL | |

Unique `deliveries_event_user_channel_key (event_id, user_id, channel)` = idempotency of sends. Index on `user_id`.

- Append-only in practice: inserts only; the one `DELETE` is the user purge (`delivery_repository.rs:128`, `DELETE ... WHERE user_id = $1`). No retention job: deliveries (with destinations) live until the user is purged.
- Nothing derived is stored.

**Schema/code/doc mismatch on `template`:**
- The `CHECK` allows `ticket_removed_at_scale`, which the Rust enum does not have (`src/enterprise/value_objects/delivery/template.rs`, 15 variants).
- `notification/CLAUDE.md` lists `DailyReport`, `PurchaseApprovalRequested`, `PurchaseApprovalDecided`. They are neither in the code enum nor in the `CHECK`, and there is no send usecase for them (`src/application/usecases/delivery/`).
- `procurement` does enqueue `PurchaseApprovalRequested` (`procurement/src/application/usecases/purchase_request/choose.rs`) and `PurchaseApprovalDecided` (`reject.rs`, approve). No module subscribes to them (grep over `app/src`, `crates/notification`). Given the dispatcher filter above, these rows **accumulate in `outbox.events` without being delivered or cleared**.
- `tasks`' `DailyReportReady` is documented (`tasks/docs/integration.md`) but nothing publishes it in production code.

---

## 3. `party`

Migrations: `backend/crates/party/migrations/20261014201725..20261112100000` (19 files).

### Tables

**`party.users`**: `id` UUID PK, `name` TEXT, `email` TEXT (nullable since `20261017230000`), `phone` TEXT NOT NULL, `document` VARCHAR(14) NOT NULL (CPF), `confirmed_at`, `created_at`, `deleted_at`, `replacements TIMESTAMPTZ[] DEFAULT '{}'` (no longer written, kept because dropping it needs approval: `docs/users.md`), `email_proven_at`, `phone_proven_at`, `confirmation_channel` CHECK (`email`,`whatsapp`).
Uniques (partial, `deleted_at IS NULL`): `users_email_key`, `users_phone_key`, `users_confirmed_document_key (document) WHERE ... confirmed_at IS NOT NULL` (replaced the unconditional document key in `20261026200000`). `users_unconfirmed_idx` serves the purge of unconfirmed sign-ups.
Data migrations `20261027120100` and `20261028000100` backfilled `email_proven_at`/`phone_proven_at` from `audit.change_records`. The second falls back to `phone_proven_at = confirmed_at` when no evidence exists and the e-mail is unproven, so that column is partly inferred, not proven.

**`party.companies`**: `id`, `name`, `document` VARCHAR(14), `kind` CHECK (`farm`,`grain_merchant`), `version`, `created_at`, `deleted_at`, `assistant_enabled BOOLEAN DEFAULT false`. Unique `document` among non-removed.

**`party.members`**: FK to companies and users; `role` CHECK (`owner`,`restricted`); unique `(company_id, user_id)` among non-removed. **`party.member_permissions`** (`member_id` FK `ON DELETE CASCADE`, `permission` TEXT, PK both). Permission strings are not constrained in SQL.

**`party.partners`** (final shape):
| Column | Type | Notes |
|---|---|---|
| id | UUID PK | |
| company_id | UUID FK companies | |
| name | TEXT NOT NULL | trimmed, ≤200 chars, no control chars (Rust, `party/CLAUDE.md` "Text fields") |
| normalized_name | TEXT NOT NULL | derived search key |
| phone | TEXT NOT NULL | legacy main phone, dual-written; `''` = no phone |
| document | VARCHAR(14) NULL | one CPF **or** CNPJ, digits; nullable since `20261112100000` |
| person_kind | TEXT CHECK (`individual`,`company`) | NULL on rows written before #79 |
| types | TEXT[] CHECK non-empty and ⊆ {customer, producer, carrier, grain_merchant, driver, broker, employee, supplier} | |
| state_registration | TEXT NULL | digits or `ISENTO` |
| created_at, deleted_at | TIMESTAMPTZ | |

Constraints: `partners_document_not_blank_check (btrim(document) <> '')`, `partners_document_or_person_kind_check (document IS NOT NULL OR person_kind IS NOT NULL)`. Indexes: unique `partners_company_document_key (company_id, document) WHERE deleted_at IS NULL` (NULLs never collide), unique `(company_id, id)` (target of the composite FK), `partners_company_document_removed_idx` for removed partners, list index.

**`party.partner_addresses`**: 1:1 (`partner_id` PK, FK `ON DELETE CASCADE`); street, number, complement (nullable), district, city, `city_code VARCHAR(7)` (IBGE), `state VARCHAR(2)`, `zip VARCHAR(8)`.

**`party.partner_phones`** (`20261103120000`): `id`, `company_id`, `partner_id`, `position SMALLINT 1..5`, `phone TEXT CHECK E.164 (^\+[1-9][0-9]{7,14}$)`, `label` (≤30 chars, no control/bidi/zero-width characters: long regex in the CHECK), `is_main BOOLEAN`, `created_at`. Composite FK `(company_id, partner_id) → partners(company_id, id) ON DELETE CASCADE`; unique `(partner_id, position)`, `(partner_id, phone)`, partial unique `is_main`; `partner_phones_company_phone_idx (company_id, phone text_pattern_ops)` for prefix search. Backfilled from `partners.phone` by `20261103120100` (which aborts if any phone is not E.164 and verifies one main per partner).

**`party.partner_payment_accounts`** (`20261017180000`): `method` CHECK (`pix`,`bank_account`,`boleto`,`check`,`cash`); pix fields, bank fields (`bank_code`, `branch`, `number`, `account_kind` checking/savings), `holder_name`/`holder_document` (both or none), `notes`, `is_primary`, `deleted_at`. CHECKs tie the fields to the method. Partial uniques: one primary per partner, unique pix key, unique bank account, one row per `boleto`/`check`/`cash`. **`company_id` has no FK and is not part of the FK to `partners`**, so a row's `company_id` can disagree with its partner's at SQL level.

**`party.contact_changes`**: pending e-mail/WhatsApp change per `(user_id, channel)` (unique).

**`party.company_purge_requests`**: `status` CHECK (`awaiting_code`,`scheduled`,`canceled`,`exporting`), `purge_at` coherent with status by CHECK; one active request per company (partial unique); `company_purge_requests_due_idx` for the scheduler.

**`party.company_links`** (`20261027180000`): farm ↔ grain merchant link with the partner record that represents the farm inside the grain merchant. FKs to both companies and to `partners`, `ON DELETE CASCADE`; unique pair; `CHECK farm <> grain_merchant`. Immutable; `remove` hard-deletes (`docs/company-links.md`).

### How a partner holds documents, contacts and optional data
- **Documents: exactly zero or one** CPF/CNPJ per partner (`party.partners.document`, single column). There is no child table of documents; a group of companies or a producer with several CPF/CNPJ (e.g. per farm) needs several partner rows. Uniqueness is per company among non-removed partners (`partners_company_document_key`), so the same document can exist in many companies. Since #79 (ADR 0026) the document is optional and `person_kind` carries PF/PJ (`docs/partners.md`). The same document can be re-registered after a soft delete.
- **Contacts:** 0..5 phones in `party.partner_phones` with one main; the main is also written to `party.partners.phone` ("release R1 of #65 ... dual write", `docs/partners.md` Tables), and **reads of the main still come from the legacy column**. Partners have no e-mail column. One optional address (1:1). Many payment accounts.
- **Optional fields:** `document`, `person_kind` (legacy rows), `state_registration`, address, phones. "Incomplete" (`missing_fields`: document, phone) is computed, never stored (`docs/partners.md`).
- **Name normalization:** names are only trimmed and validated. **There is no title-case normalization** (no match for title case / `to_title` in `backend/`). `normalized_name` is a search key: lowercase, accents removed (NFD), punctuation removed, spaces collapsed (`shared_kernel::text::normalize_for_search`, `docs/partners.md`). It is written by the repository on every save of the aggregate, in the same transaction.
- **Legacy import:** NOT FOUND. No partner import from a previous system or spreadsheet exists in `party` (no migration, usecase or doc). The only bulk-ish creation paths are the assistant (`mcp` `party_preview_partners`, via the normal API) and partner drafts built from NF-e XML in `fiscal` (`crates/fiscal/src/application/usecases/import/*`, `partner_draft.rs`, cited in `docs/adr/0026-partner-incomplete.md`).

### Stored-but-derivable, consistency, mutability
| Value | Kept consistent by | Drift risk |
|---|---|---|
| `partners.normalized_name` | repository write on each save (same tx) | a direct SQL update of `name` leaves search stale |
| `partners.phone` vs main row of `partner_phones` | dual write in `partner_repository.rs` (same tx) | two sources of truth until R3. Any write path that skips one (scripts, a future module) breaks list/search, which read `partners.phone`. `phone = ''` crashes older binaries (`docs/partners.md` "Deploy rules") |
| `partners.person_kind` | written on every save; NULL on old rows, then derived from the document | a NULL kind with a cleared document is refused by CHECK |
| `users.email_proven_at` / `phone_proven_at` | usecases; backfilled from audit | backfill inferred proof for some rows |

Mutability: partners, users, companies, members and payment accounts are updated in place and soft-deleted. Hard deletes happen in purge (`partner_repository.rs:521-530` deletes company_links, phones, then the partner) and in phone/address replacement on save (`partner_repository.rs:280, 308`). History is only in `audit.change_records`.

### Not in production
`backend/crates/party/tests/fixtures/qa_s5_party_migrations/20261110180000_add_partner_groups.up.sql` and `20261110185000_validate_partner_groups.up.sql` create `party.partner_groups` and `partners.group_id`. They are **test fixtures copied from branch `build/be-71-s5-party`** (`qa_partner_incomplete_tests.rs` header). That branch is not among the remote refs of this clone, and its timestamps precede `20261112100000`, which is already applied. **IN PROGRESS — branch build/be-71-s5-party, not in production.**

---

## 4. `weighing`

Migrations: `backend/crates/weighing/migrations/20261015180000..20261115120000` (15 files).

### Tables (final shape)

**`weighing.scales`**: `id`, `company_id`, `name` (unique per company among non-removed), `responsible_user_id`, `created_at`, `deleted_at`.

**Aliases** (how a scale's codes map to system records; all FK `scale_id → scales ON DELETE CASCADE`):
- `participant_aliases`: `partner_type` CHECK (8 partner types), `external_id`, `name`, `normalized_name`, `partner_id` (plain UUID, nullable = unlinked), `own_stock BOOLEAN` (CHECK: only for `producer` and without `partner_id`). Unique `(scale_id, partner_type, external_id)`.
- `product_aliases`: `external_id`, `name`, `normalized_name`, `product_id` (plain UUID → inventory), `no_stock BOOLEAN` (CHECK not both `no_stock` and `product_id`). Unique `(scale_id, external_id)`.
- `discount_aliases`: `external_id`, `name`, `normalized_name`, `moisture BOOLEAN`. Unique `(scale_id, external_id)`.

**`weighing.tickets`**:
| Column | Type | Notes |
|---|---|---|
| id | UUID PK | |
| company_id | UUID | |
| scale_id | UUID FK scales (no cascade) | |
| external_id | TEXT | unique `(scale_id, external_id)` |
| scale_code | TEXT | the code shown to the producer |
| direction | TEXT CHECK (`inbound`,`outbound`) | |
| tare_weight_kg | INTEGER CHECK > 0 | |
| gross_weight_kg | INTEGER, CHECK ≥ tare | |
| net_weight_kg | INTEGER **GENERATED** (gross − tare) STORED | |
| discount_weight_grams | BIGINT DEFAULT 0, CHECK ≥0 and ≤ net×1000 | sum of discounts, stored |
| final_weight_grams | BIGINT **GENERATED** (net×1000 − discount_weight_grams) STORED | |
| first_weighing_at / second_weighing_at | TIMESTAMPTZ, CHECK second ≥ first | |
| tractor_plate | TEXT | trailer_plates TEXT[] |
| third_party | BOOLEAN | pesagem avulsa |
| sent_fingerprint / last_sent_fingerprint | TEXT | resend detection |
| version | INTEGER DEFAULT 0 | |
| created_at, deleted_at | TIMESTAMPTZ | |

The kg→grams migration (`20261017190000`) verified the totals before switching. `20261026120000` and `20261027130000` dropped `final_weight_kg` and `discount_weight_kg` after verifying no mismatch.

**Ticket children** (FK `ticket_id ON DELETE CASCADE`):
- `ticket_products` (1:1, `alias_id` FK product_aliases, `name` snapshot).
- `ticket_participants` (PK `(ticket_id, partner_type)`, `alias_id`, `name` snapshot).
- `ticket_discounts` (PK `(ticket_id, alias_id)`, unique position, `measured_value NUMERIC(9,3)`, `discount_percentage NUMERIC(6,3)` 0..100, `weight_grams BIGINT NOT NULL`).
- `ticket_corrections` (PK `(ticket_id, corrected_at)`, `user_id` nullable = scale resend, `reason`, `fields TEXT[]` non-empty).
- `scale_events` (PK `(scale_id, event_id)`, `ticket_id`, `fingerprint`, `received_at`): dedup of scale resends by event id.

**`weighing.ticket_stock`** (1:1 per ticket): `stock_status` CHECK (`skipped`,`awaiting_links`,`requested`,`posted`,`rejected`,`reversal_requested`,`reverted`), `stock_movement_id` (plain UUID → `inventory.movements`, set iff posted/reversal_requested by CHECK), `stock_rejection` (CHECK tied to status), `harvest_id`, `alerted_at`, `stock_weight_grams BIGINT > 0` (quantity actually sent, NULL for tickets sent before the final-weight rule), `negative_balance_grams BIGINT < 0` and `negative_balance_harvest_id` (only while posted/reversal_requested), `repost_due BOOLEAN` (rollout flag). Partial indexes on `awaiting_links` and `repost_due`.

**`weighing.ticket_alerts`** (1:1, immediate-alert mode): `status` (`held`,`sent`,`dropped`), `reason` (`immediate`,`catch_up`,`night`,`ceiling`), `catch_up_id`, `due_at`, `settled_at`, with CHECKs per rule. `ticket_alerts_catch_up_sent_idx` is built `CONCURRENTLY` in a no-transaction migration (`20261031120000`).

### Stock and money linkage (weighing ↔ inventory ↔ finance)
- Linkage is **asynchronous by events, without FKs** (`weighing/docs/stock.md`, `docs/integration.md`):
  1. A ticket with complete links goes to `requested` and publishes `TicketStockRequested { product_id, owner_id (producer partner or None = own stock), counterparty_id (customer on outbound), harvest_id, quantity_grams = final weight, occurred_at = second_weighing_at }` in the same transaction.
  2. `inventory` answers `TicketStockPosted` (movement id stored in `stock_movement_id`) or `TicketStockRejected`.
  3. `inventory` then publishes `MovementRegistered` (with `source_ticket_id`), which `finance` applies (`finance/docs/stock-and-pricing.md`, "Applying a movement"). An inbound `Entry` changes nothing in finance. An outbound `Exit` on the company's own stock creates a `Sale` (Pending, unpriced). An `Exit` on a producer's balance creates a `Withdrawal` priced by `drying_cleaning_fee_per_sack`. A `Reversal` cancels the sale/withdrawal and removes its title, or marks it `Reverted` when the title already has settlements.
- Quantities cross the boundary in grams (`quantity_grams` i64). The ticket keeps kg integers for gross/tare and grams for discounts/final. Money is not stored in `weighing`.
- An outbound exit takes the net weight (no discounts); an inbound takes the final weight. Tickets requested before the rule keep their net-weight movement until reverted and reposted (`docs/stock.md`).
- Negative producer balance (ADR 0013): `negative_balance_grams` is a **snapshot at posting, never recomputed**; the live balance is read from inventory (`docs/stock.md`).

### Stored-but-derivable, consistency
| Value | Kept by | Drift risk |
|---|---|---|
| `net_weight_kg`, `final_weight_grams` | generated columns | none |
| `discount_weight_grams` | Rust writes it with the discount rows in the same tx (`write_children`, `ticket_repository.rs:294`) | the sum of `ticket_discounts.weight_grams` is not enforced in SQL |
| `ticket_stock.stock_status` / `stock_movement_id` | event answers from inventory, applied only in the waiting status; every-minute jobs (`RequestTicketStockUseCase`, `RepostDueTicketsUseCase`) | weighing's view and inventory's ledger can diverge if an event fails permanently (outbox `failed_at` after 10 attempts); nothing reconciles them |
| `stock_weight_grams` | written with each `TicketStockRequested` | NULL for legacy rows, no backfill |
| alias `normalized_name` | repository | as party |
| participant/product `name` on ticket children | snapshot of alias name at import/correction | intentional snapshot |

### Mutability, corrections, reversals
- `tickets` are **updated in place** by corrections (`PATCH /tickets/{id}`) and by scale resends. Child rows are deleted and re-inserted on each save (`ticket_repository.rs:294-298`). Each correction appends a `ticket_corrections` row (who/when/why/fields); before/after values live only in the audit (`docs/corrections.md`).
- Fields that move the stock can be corrected only when the ticket is not in stock (`ticket_in_stock`). A posted ticket is fixed with `revert` (→ inventory reversal) → correct → `repost` (→ new movement). Inventory and finance never see an edited quantity, only reversal + new movement.
- Soft remove (`deleted_at`); **purge hard-deletes** a ticket when its stock status is not `requested`/`posted`/`reversal_requested` (`ticket_repository.rs:1039`). This includes `reverted` tickets, whose inventory movement and reversal keep a `source_ticket_id` pointing to a row that no longer exists. Scale purge only works when the scale has no tickets (`scale_repository.rs:240`). Company purge deletes everything (`company_data_repository.rs:62-66`).
- `ticket_alerts` rows: status updated in place; `scale_events`: insert only.

### IN PROGRESS — not in production
- **Branch `origin/port/cameras-service-contracts`**: adds `backend/crates/monitoring/migrations/20261125120000_create_monitoring_tables.up.sql`: `monitoring.cameras` (name 1..100, `retention_days` 1..30, `publish_secret_hash` sha256 hex, soft delete, unique name per company), `monitoring.camera_stream_events` (append-only `publish_started/stopped/rejected` with reasons, composite FK `(camera_id, company_id)`), `monitoring.inbox`. **No weighing migration** on that branch: its weighing changes are code only, the read queries `find_service_tickets` / `search_service_tickets` for #84 (`weighing/src/infra/database/queries.rs`, `docs/integration.md`).
- **Branch `origin/agent/s84f`** (#84 service contracts, finance-owned): `finance/migrations/20261125100000_add_service_contracts.up.sql` and `...100100`, `...100200`, `...100300`. It creates `finance.service_ticket_links` (unique `ticket_id`, plain UUID to `weighing.tickets`) and `finance.service_statement_items`, which **snapshot ticket data** (`basis_weight_grams`, `measured_moisture NUMERIC(9,3)`, `scale_code`, `second_weighing_at`) and value in BIGINT cents. A weighing correction or purge after billing would not update these snapshots.

---

## 5. `payroll`

Migrations: `backend/crates/payroll/migrations/20261106100000..20261106100400`. Design: ADR 0017 + Amendments 1-5 (`payroll/CLAUDE.md`).

### Guard functions (SQL triggers)
- `payroll.forbid_change()`: raises `restrict_violation` on UPDATE/DELETE, except a DELETE during a company purge. Since `20261106100300` the purge needs `current_setting('payroll.purging_company') = company_id || ':' || txid_current()`, so the bypass is bound to the purging transaction.
- `payroll.forbid_truncate()` on every table.
- `payroll.allow_only(cols...)`: an UPDATE may change only the listed columns.
- `payroll.keep_identity()`: id/company_id never change (rubrics, cost_centers, revenue_codes, import_mappings).
- `payroll.check_version_open()`: refuses inserting employees/lines into a reversal version or into a version superseded by a later number.
- Deferred constraint triggers `allocations_total` / `allocation_shares_total`: shares of an allocation sum to 10000.

### Tables
| Table | Key columns | Mutability |
|---|---|---|
| `documents` | `purpose` (`accountant_report`,`import_file`), `storage_key = 'payroll/<company>/<id>'` (CHECK), `sha256`, `document_date DATE`, `retain_until DATE GENERATED (document_date or upload date in America/Sao_Paulo + 5 years)`, `purged_at` | update only `purged_at`, `retain_until`; no delete |
| `charge_profiles` | effective-dated by `valid_from` (month); `employer_type`, `tax_regime`, `fpas`, rates INT (bp; `fap_factor` 5000..20000), `fgts_rounding`, `inss_substitution` (`funrural` → employer INSS and RAT = 0), confirmation and supersession pairs | update only confirmation/supersession; unique live version per month |
| `charge_profile_third_parties` | `(company_id, profile_id, entity)` PK, `rate` | immutable |
| `rubrics` | `code` (unique among non-removed), `nature` (`earning`,`deduction`,`informative`), base flags (INSS/FGTS/IRRF), `management_category`, `in_provision_average`, `active`, `version`, `deleted_at` | updatable (identity kept), no delete |
| `cost_centers` | `kind` (`machine`,`silo`,`field`,`administrative`), `name_key` lower, `field_id` (iff field), `system_key` | updatable, no delete |
| `revenue_codes` | `code ^[0-9]{4}(-[0-9]{2})?$`, `component` | updatable, no delete |
| `import_mappings` | `columns JSONB` | updatable, no delete |
| `imports` | `format`, `file_id` → documents, `mapping_snapshot JSONB`, `run_type`, `competence`, `status` (`validated`,`failed`), `problems JSONB` | immutable |
| `runs` | `(company_id, competence, run_type, label)` UNIQUE NULLS NOT DISTINCT; label required only for vacation/termination | immutable |
| `run_versions` | `number` per run, `kind` (`recorded`,`reversal`), `source`, `import_id` (unique), `reported_earnings/deductions/net BIGINT` (NULL iff reversal), `reason` required for n>1 | immutable |
| `run_documents` | run ↔ document; one run per document | update only detach pair |
| `run_employees` | per version: `employee_id`, `partner_id` (plain UUIDs), `job_title`, `base_salary`, `monthly_hours`, INSS/FGTS/IRRF bases, `fgts_amount` (BIGINT cents) | immutable |
| `run_rubric_lines` | `rubric_id`, `nature` (copied), `reference BIGINT`, `amount BIGINT ≥0`, `position` | immutable |
| `guides` | `competence`, `guide_kind` (`fgts_digital`,`dctfweb_darf`,`darf_irrf`,`other`), `period` (`monthly`,`thirteenth`; thirteenth only DCTFWeb/DARF in December), removal pair | update only removal/version |
| `guide_titles` | `id` PK (since `100300`), `guide_id`, `title_id` (plain UUID → `finance.titles`), `role`, link/unlink pairs; unique live link per title | update only unlink pair |
| `guide_lines` | `revenue_code_id`, `amount 1..10^13`, `superseded_at`; unique live line per code | update only `superseded_at` |
| `allocations` / `allocation_shares` | per employee, `scope` (`default`,`month`), `origin`, shares 1..10000 summing to 10000 | supersede only |
| `provision_openings` | `kind` (vacation due/proportional, 13th proportional), `as_of` month, `amount`, `document_id` | supersede only |

Views (derived reads, not stored): `current_run_versions` (latest version per run), `run_employee_totals`, `run_version_totals` (with `totals_match` against the accountant's reported totals), `run_totals`, `provision_bases` (12-month rolling variable average, half-up integer division).

### Derived values, append-only, corrections
- **Derive, don't store** (`payroll/CLAUDE.md`). Totals, charges, divergences, provisions, employer cost and allocation are computed. The only stored totals are the accountant's `reported_*` figures, used to check the imported lines (`totals_match`), not as a source.
- **Append-only enforced in the database**: corrections are version n+1 (a full snapshot); a reversal is a version with no lines; the current version is the max `number`. Repository code has no UPDATE/DELETE on recorded facts except `purge_repository.rs:76` under the purge setting.
- **Payroll ↔ finance**: payroll never creates payables. Guides are linked to existing `finance.titles` through `guide_titles.title_id` (plain UUID, read via the `FinanceDirectory` port). Reconciliation compares net pay with `finance` employee payments (`NetPayQuery`). A finance title removed or edited after linking is not reflected in SQL; it is re-read at query time.
- Money: BIGINT cents capped by CHECK; computation in i128 with one rounding (`enterprise/services/charges.rs`).

---

## 6. `staff`

Migrations: `backend/crates/staff/migrations/20261017220000`, `20261105120000`, `20261114140000`.

### Tables
- **`staff.employees`**: `partner_id` (plain UUID; the partner must have type `employee`), `kind` CHECK (`registered`,`day_laborer`,`contractor`), `user_id` (linked account), `job_title`, `admitted_on DATE`, `terminated_on DATE` (≥ admitted), `notes`, `version`, `deleted_at`. Partial uniques: one current record per partner and per user (`deleted_at IS NULL AND terminated_on IS NULL`). Non-overlap of periods is enforced in Rust only (`docs/employees.md`).
- **`staff.time_punches`**: FK employee; `punched_at TIMESTAMPTZ` (server time), `origin` (`employee`,`manager`), `disregarded`, `version`.
- **`staff.time_punch_adjustments`**: FK punch `ON DELETE CASCADE`; `kind` (`add`,`change`,`disregard`) with CHECK on `before/after`; `reason`, `adjusted_by`.
- **`staff.time_sheet_closings`**: `month DATE` (day 1), `signed_on DATE`, reopen triple (all or none); unique live closing per `(employee_id, month)`.
- **`staff.employee_salaries`**: PK `employee_id` (1:1), `amount BIGINT` cents (1..10^13), `due_rule` (`fifth_business_day`,`fixed_day`) with `pay_day 1..28`, `category_id` (plain UUID → finance category), `starts_month`, `updated_at`. Unique `(employee_id, company_id)`.
- **`staff.employee_salary_history`**: PK `(employee_id, until_reference_month)`, composite FK to `employee_salaries`, `amount`.
- **`staff.salary_launches`** (salary ledger): `due_month`, `reference_month` (month before due), `amount`, `due_on DATE`, `category_id`, `status` CHECK (`requested`,`launched`,`rejected`,`withdrawing`,`withdrawn`,`kept`), `rejection_code`, `employee_payment_id` and `title_id` (plain UUIDs → finance, both or none), `attempts`, `last_requested_at`, `withdrawal_requested_at`, `pending_amount` + `amount_change_id` (pair), `version`. Unique `(company_id, employee_id, due_month) WHERE status <> 'withdrawn'`.

### Staff ↔ finance (money)
- `staff` decides which salary months are due and publishes `EmployeeSalaryLaunchRequested`. `finance` creates the `EmployeePayment` (kind Salário) and its payable and answers `ScheduledSalaryRegistered/Rejected/Canceled/CancelRefused/ReplacedByManual`. Finance's `ScheduledSalarySettled` triggers the launch of later months (`staff/docs/salary.md`).
- `salary_launches.status`, `employee_payment_id` and `title_id` are a **local mirror of finance's state**, kept by events (inbox) plus the daily job, which re-sends `requested` rows stuck for 24 h, retries `rejected` rows and "ensures" settled months. A paid-by-hand guard reads finance before each decision. A documented accepted race can create two payments (`docs/salary.md`, "Accepted race").
- `amount` on a launch is a snapshot of the terms at launch time; a raise applies only to months not launched (`pending_amount` while finance has not answered).

### Mutability, corrections
- Employees updated in place, soft removed. `remove`/`purge` only without punches. Purge deletes the ledger and the terms but **finance keeps its payments and payables** (`docs/salary.md`, "Purge").
- Punches are **never deleted by a usecase**: a wrong punch is disregarded and a time change records `before/after` in an adjustment. `punched_at` itself is updated in place (`UPDATE staff.time_punches`), so the original value lives in the adjustment row. Closed months block adjustments; reopening is recorded in the closing row (update of the reopen triple) and a new closing row is inserted.
- `employee_salary_history` is **replaced wholesale** on each raise (`salary_ledger_repository.rs:244`, delete + insert).
- `employee_salaries` is overwritten in place (`updated_at`); the full history of terms is only in audit (`staff.employee.salary_set`).
- Pairs, hours and the "long pair" / "incomplete" marks are computed from punches on every read (`docs/time-clock.md`).

---

## 7. `procurement`

Migrations: `backend/crates/procurement/migrations/20261017200000`, `20261017210000`.

### Tables
- **`procurement.purchase_requests`**: number = `(company_id, year, sequence)` unique, assigned under `pg_advisory_xact_lock` per company and year (`docs/integration.md`). `requested_on DATE`, `item TEXT`, `product_id` (plain UUID → inventory, non-grain), `quantity NUMERIC(15,3) > 0`, `unit` CHECK (22 units), `requested_by TEXT` (typed name, not a user id), `notes`, `status` CHECK (`waiting`,`quoting`,`awaiting_approval`,`approved`,`rejected`,`bought`,`canceled`), `version`. No `deleted_at`.
- **`procurement.quotes`**: FK request `ON DELETE CASCADE`; `store_name` TEXT, `product_unit_price` and `service_unit_price` BIGINT cents ≥0, `quotes_price_check` (one > 0).
- 1:1 parts (PK `request_id`, FK cascade): `request_choices` (`quote_id` FK quotes, `store_name`, `amount` cents, `reason`, `chosen_by`), `request_approvals` (`decision`, `quote_id` without FK, `amount`, `note`, `decided_by`), `request_buys` (`bought_on DATE`, `bought_by TEXT`), `request_cancellations` (`reason`), `request_expenses` (`origin` `input_purchase`/`title`, `origin_id` plain UUID → finance, `amount`, `recorded`, `changed_at`).
- **`procurement.settings`**: `approval_required` per company.
- Function `procurement.fold(text)` (accent folding via `translate`, IMMUTABLE) for name suggestions.

### Derived vs stored
- Quote total = `quantity × (product + service unit price)`, half-up to the cent: **computed, never stored** (`procurement/CLAUDE.md`). Changing the request quantity moves every total.
- `status` is stored and must agree with the presence of the part rows; only Rust enforces this (no CHECK links status to `request_choices` / `request_buys` / ...).
- `request_expenses` is a **mirror of finance**, fed by `PurchaseRequestExpenseChanged` with "newest event wins" ordering (`docs/choosing-and-buying.md`, "The expense"). `pending_expense` is computed from it.

### Mutability, links
- The request is never deleted (cancel only; company purge excepted). But **the aggregate's part rows are deleted and rewritten on each save** (`purchase_request_repository.rs:375-388`). So `undo-choice` / `undo-buy` physically remove the choice/approval/buy rows, and removed quotes are deleted. That history exists only in `audit`.
- Procurement ↔ finance/inventory: there is no FK. The expense is recorded in finance (input purchase → inventory entry, or manual payable) naming the request. Procurement keeps only `origin_id` and `amount`. The request's `unit` is not the stock unit (`docs/requests-and-quotes.md`: "inventory keeps only kilograms, liters, and units").
- Typed names (`requested_by`, `bought_by`, store names) have no subject, so a partner/user purge never anonymizes them (`procurement/CLAUDE.md` Pending 1).

---

## 8. `tasks`

Migrations: `backend/crates/tasks/migrations/20261017230000..20261110100000`.

### Tables
- **`tasks.areas`** / **`tasks.sectors`**: unique `lower(name)` per company among non-removed. Sector: `area_id` FK, `what_to_look_at`, `frequency_days 1..365`, `version`, `deleted_at`.
- **`tasks.sector_caretakers`**: `sector_id` FK cascade, `user_id` **or** `partner_id` (CHECK `num_nonnulls = 1`, since `20261110100000`), `position`. The PK was dropped and replaced by unique indexes.
- **`tasks.task_sequences`**: `(company_id PK, last_number)`, a per-company counter, upserted (`unit_of_work.rs:258`).
- **`tasks.tasks`**: `number` unique per company, `title`, `description`, `notes`, `area_id` FK, `sector_id` FK, `requester_id`, `priority` (`high`,`medium`,`low`), `deadline DATE`, `status` (`to_do`,`in_progress`,`done`,`canceled`), `concluded_on DATE` (iff done), `cancel_reason` (iff canceled), `origin` (`manual`,`observation`) + `origin_id` (unique per observation), `version`.
- **`tasks.task_responsibles`**: `user_id` or `partner_id` (employee), CHECK exactly one, `position`.
- **`tasks.observations`**: `date DATE`, `record_of` (`inspection`,`task`), `record_of_id`, `sector_id` (required for inspection), `point`, `text`, `situation` (`ok`,`done`,`minor`,`moderate`,`severe`), `author_id`, `version`.
- **`tasks.attachments`**: `observation_id` FK, `kind` photo/video coherent with `content_type` (CHECK), `size_bytes`, `sha256`, soft removal pair.

### Derived, mutability
- Task situation (Em dia, Atrasada, ...), days late, sector scores and "sectors due" are computed on read with Brasília's today (`docs/tasks.md`, `docs/observations.md`). None of them is stored.
- Tasks are never deleted, only canceled; status is updated in place. Observations are editable (`observation:update`). Attachments are soft removed. Responsibles/caretakers are deleted and re-inserted on save (`unit_of_work.rs:136,144`).
- No money or stock.
- **Doc ahead of schema:** `tasks/docs/routines.md` describes `tasks.routines`, `routine_responsibles`, `routine_items`, `routine_runs`, `routine_run_responsibles`, `routine_run_items` and a 15-minute job. **No migration creates them** and the code has only the `routine:*` permission strings (`tasks/src/lib.rs:26-28`). `observations.record_of` has no `routine_run` value.

---

## Cross-module findings (summary)

1. **Event-mirrored state without reconciliation.** `weighing.ticket_stock`, `staff.salary_launches` and `procurement.request_expenses` mirror state owned by `inventory`/`finance` through outbox events. After 10 failed attempts an event is parked (`failed_at`; payload wiped if sensitive) and nothing rebuilds the mirror. Staff's daily job is the only self-healing path.
2. **Outbox rows without a subscriber never leave.** `PurchaseApprovalRequested`/`Decided` are enqueued but have no consumer, and their notification templates are missing from both the code enum and the `CHECK`.
3. **No FK across modules.** Every link (ticket → movement, guide → title, launch → payment/title, expense → input purchase/title, alias → partner/product) is a plain UUID. Purges in one module can leave dangling ids in another (e.g. purge of a `reverted` ticket; staff purge leaving finance payments).
4. **Party holds one document per partner.** Multi-document entities need several partner rows. There is no title-case normalization and no legacy import. Phones live in two places during the #65 dual-write phase.
5. **Strong append-only discipline in `payroll`, enforced by triggers; weaker elsewhere.** Weighing tickets, staff salary terms and procurement parts are rewritten in place, and their history depends on `audit.change_records`.

## Open questions for the product owner

**notification**
- Should `PurchaseApprovalRequested`/`PurchaseApprovalDecided` and `DailyReportReady` be delivered? If yes, their templates and subscribers are missing. If no, should procurement stop enqueuing them, given that they accumulate in `outbox.events`?
- `ticket_removed_at_scale` is allowed by the `CHECK` but has no template in code: planned or obsolete?
- Retention of `notification.deliveries` (destinations are personal data) is unbounded until the user is purged. Is a retention period required?

**party**
- Must one partner be able to hold several CPF/CNPJ (e.g. a producer with several farms or state registrations, a group of companies)? Today that needs one partner per document.
- Should names be normalized for display (title case) or kept as typed? Only a search key is normalized today.
- Is a migration/import of partners from the previous system expected? None exists.
- When does release R3 of #65 (drop `party.partners.phone`) happen, and what is the status of partner groups (#71 S5, branch `build/be-71-s5-party`)?
- `phone_proven_at` was backfilled as `confirmed_at` for some users without evidence: acceptable as "proven"?

**weighing**
- Should a ticket whose stock movement was reverted be purgeable while inventory/finance keep movements naming it?
- What should happen to #84 service statements (snapshotted weights and moisture) when a billed ticket is corrected (revert/correct/repost) or removed?
- Who reconciles a ticket stuck in `requested`/`reversal_requested` after its event failed permanently?
- Pending in `weighing/CLAUDE.md`: subjects of `register` audit records for aliases linked later (LGPD anonymization).

**payroll**
- Revenue codes for DCTFWeb/DARF and FGTS Digital (seeded empty) and the farm's code for the 13th advance (`payroll/CLAUDE.md` Pending 1-2).
- Should a finance title linked to a guide be protected from edit/removal, or is re-reading at query time enough?

**staff**
- Is it acceptable that purging an employee keeps finance payments/payables whose `origin_id` points to deleted launches?
- Should the history of salary terms be kept in tables (today the history is replaced on each raise and the rest is in audit)?
- Time clock as an internal control, not a REP-P: still to be confirmed with the accountant/labour lawyer (`staff/docs/time-clock.md`).

**procurement**
- Should undoing a choice/purchase keep the previous choice/approval as history in the data, not only in audit?
- Should `requested_by`/`bought_by`/store names reference employees or partners (Pending 1, backlog #34)?

**tasks**
- Routines are specified (`docs/routines.md`) but have no tables or code in production: confirm their priority and whether the doc should be marked "not built".
