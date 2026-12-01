# ADR 0036: A sale allocated across several sale contracts (`finance.sale_allocations`)

**Status:** **Proposed (2026-12-01, America/Sao_Paulo)**. Draft by the Software Architect (with the Database Architect view), analysis only: nothing is built. Track **Full** (money, receivables, commissions, migration). Open decisions are in Questions for the user (Q-1..Q-8), each with a recommendation; nothing marked "Q" is built before it is answered.

- **Request:** the user, 2026-12-01: a truck (outbound ticket → `Sale`) is split between contracts (ticket 832: 19,819.8 kg to contract 007 and 58,900.2 kg to contract 008; ticket 876 across three), but `finance.sales.contract_id` holds one contract, so the contracts' delivered totals are wrong.
- **Delta 1 (2026-12-01):** the user wants **one shared allocation pattern** for this ADR and for the withdrawal-fee waiver covered by several service contracts (ADR 0034 D15, `agent/wfarch` @ `3354a10b`, Q-W5 (b)). D0 defines it; D1, D2, D3 and D7.f follow it (a `position` column; undoing the record no longer ends its allocations, the status filter of the record decides what counts).
- **Related:** ADR 0003 (barter offset), ADR 0011 (contracts totals), ADR 0012 (several buyers, receivable following the note), ADR 0001/0004/0005 (assistant writes), `docs/product/features/sale-contract-several-buyers.md` (#71).
- **Module docs read:** `backend/crates/finance/CLAUDE.md`, `docs/purchases-sales-withdrawals.md`, `docs/stock-and-pricing.md`, `docs/contracts.md`, `docs/brokerage.md`, `backend/docs/production-data.md`, `docs/ops/delivery-and-resources.md`, `backend/mcp/CLAUDE.md`.
- **Production:** not queried. Volumes (sales with a contract, settled sale receivables, authorized notes of contract sales) are unknown; the migration's `DO` checks make it safe whatever they are.

## Context

Today a `Sale` has `contract_id: Option<Uuid>` (with `price_per_sack`, the typed price, mutually exclusive: `sales_price_check`). Setting it (`PATCH /sales/{id}`, only while `Pending`) checks the contract (`check_sale_contract`: kind `Sale`, product, harvest, buyer = principal or additional buyer), prices the sale (`Fixed`: one item at the contract's price; `ToBeFixed`: items taken from the contract's fixations, oldest first, the rest one unpriced item), creates **one receivable per sale** (origin `Sale(id)`, due by the contract's modality) or joins the fixations' receivables, earns the broker's commission (origin `Sale(id)`, one per sale) and, on a barter contract, plans the offset. Every contract figure (`delivered`, `unpriced_delivered`, the totals' `to_move`, the harvest position, the receiving capacity) sums sale items grouped by `sales.contract_id`.

A priced sale never changes its contract today (`sale_not_pending`). The request asks for 0..N allocations per sale, each with its own contract, quantity, price, receivable and commission, and a correction flow once a sale is invoiced or settled.

## 1. Inventory: who reads or writes the sale's contract

"Sale's contract" = `finance.sales.contract_id`, `Sale::contract_id()`, the `contract_*` fields of a sale's answer, and the `GET /sales?contract_id=` filter. Purchases' `contract_id` is out of scope (purchases stay 1 contract each). Paths are from the repository root; line numbers at `95b57506`.

### 1.a Backend: writes and domain

| Where | What it does | With allocations |
|---|---|---|
| `backend/crates/finance/migrations/20261015200000_create_finance_tables.up.sql:242,247,251` | column `sales.contract_id` FK to `contracts`; `sales_price_check` (typed price XOR contract); index `sales_contract_idx` | column kept as a mirror (D5), then dropped in a later release with the user's approval; the check keeps holding (D5) |
| `backend/crates/finance/src/enterprise/entities/sale.rs:109,274,339,369,387-403` | `contract_id` field; `price_by_fixed_contract`, `allocate_to_be_fixed`, cleared by `price_typed`; part of `is_fully_priced` | the aggregate gains `allocations: Vec<SaleAllocation>`; `set_allocations(list)` replaces them as a unit, validated (D2); items belong to an allocation or to the remainder |
| `backend/crates/finance/src/application/usecases/sale/update.rs:69-140` | `PATCH /sales/{id}` `contract_id`: repricing, release of fixation items, release of the commission (`CommissionOrigin::Sale`), touch of the old contract, check, price, title | `contract_id` stays as a shortcut for **one allocation of the whole quantity**; the general path is the new `SetSaleAllocationsUseCase` (D6) |
| `backend/crates/finance/src/application/usecases/sale/cancel.rs:76` | touches the sale's contract on cancel (version bump) | touches every contract of the active allocations |
| `backend/crates/finance/src/application/usecases/sale/mod.rs:27,54` | audit JSON `contract_id`; contract ids for the answer's labels | audit carries `allocations` before/after; labels for each allocation's contract |
| `backend/crates/finance/src/application/usecases/commercial.rs:154-177` (`sale_title`) | the sale's receivable, due by the contract (`contract.due_date(sold_on)`) | one receivable per priced `Fixed` allocation (origin `SaleAllocation(id)`), due by that allocation's contract; the remainder's typed price keeps origin `Sale(id)` (D7) |
| `backend/crates/finance/src/application/usecases/commercial.rs:313-360` (`undo_sale`) | reversal: releases fixation items or removes the `Sale(id)` title; `Reverted` when settled | per allocation: each allocation title or fixation share is undone; the sale is `Reverted` when any of them stays (D7.e) |
| `backend/crates/finance/src/application/usecases/commercial.rs:361-490` (`FixationPool`) | prices a `ToBeFixed` sale's unpriced items from its contract's fixations | runs per `ToBeFixed` allocation, on that allocation's items only |
| `backend/crates/finance/src/application/usecases/commercial.rs:632` (`check_sale_contract`) | kind, product, harvest, buyer (`is_buyer`), closed | run for every allocation (user's point 3) |
| `backend/crates/finance/src/application/usecases/movement/apply.rs` (reversal path, via `undo_sale`) | a ticket's reversal cancels the sale, its title, commission, offsets | same, over every allocation |
| `backend/crates/finance/src/application/usecases/fixation/register.rs:105-122` | a new fixation prices the sales awaiting it (`sales.awaiting_fixation(contract)`) and earns their `Percentage` commissions (`sale_delivery`) | awaits per allocation; the commission's delivery is the allocation |
| `backend/crates/finance/src/application/usecases/fixation/remove.rs` | `fixation_in_use` from sale items | unchanged (items keep `fixation_id`) |
| `backend/crates/finance/src/application/usecases/brokerage.rs:101-108` (`sale_delivery`) | a delivery = the whole sale (`quantity`, `value`, `CommissionOrigin::Sale`) | a delivery = an allocation (its quantity, its items' value), `CommissionOrigin::SaleAllocation(id)` (D8) |
| `backend/crates/finance/src/application/usecases/brokerage.rs:636-655,850,914` | a contract's deliveries (`sales.of_contract`) for a broker set later or changed | `allocations.of_contract` |
| `backend/crates/finance/src/application/usecases/barter.rs:191-220,337-350` | plans the offset of the sale's receivable on a barter contract (`offsets.contract_id`, `sale_id`) | offset of that allocation's receivable only (D9) |
| `backend/crates/finance/src/application/usecases/contract/update.rs:191` | `contract_buyer_in_use` via `contracts.sale_buyers` | buyers of the sales with an active allocation to the contract |
| `backend/crates/finance/src/application/usecases/contract/figures.rs:179-186` | `delivered`, `unpriced_delivered` from `ContractRepository::totals` | unchanged code; the repository sums allocations |
| `backend/crates/finance/src/application/usecases/receiving_capacity.rs:345-352` | a `Fixed` sale contract's remainder to deliver (`quantity − delivered`) | unchanged code; `delivered` comes from allocations |
| `backend/crates/finance/src/application/usecases/harvest_position.rs` (through `ContractRepository::aggregate`) | sold, to deliver, average prices | unchanged code; the aggregate reads allocations |

### 1.b Backend: SQL and adapters

| Where | What it computes | With allocations |
|---|---|---|
| `backend/crates/finance/src/infra/database/contract_repository.rs:72-75` (`aggregate`) | contracts totals and harvest position: delivered, priced quantity and value per contract | `FROM finance.sale_allocations a JOIN finance.sale_items i ON i.allocation_id = a.id JOIN finance.sales s` with `a.ended_at IS NULL AND s.status <> 'canceled'`, grouped by `a.contract_id` |
| `.../contract_repository.rs:371-382` (`totals`) | a contract's `delivered`, priced, average, unpriced (contract get/list, margin's `ToBeFixed` side, receiving capacity) | same switch |
| `.../contract_repository.rs:476-490` (`in_use`) | contract remove / terms change refused after an allocation | `EXISTS` active allocation of a sale not canceled |
| `.../contract_repository.rs:493-500` (`sale_buyers`) | buyers that block removing an additional buyer | through allocations |
| `backend/crates/finance/src/infra/database/sale_repository.rs:19,33,233-265` | select of `contract_id`; `GET /sales?contract_id=` filter; `of_contract`; `awaiting_fixation` | filter `EXISTS` active allocation; `of_contract` returns the sales with an allocation to it; `awaiting_fixation` per allocation; `assemble` loads allocations |
| `.../sale_repository.rs:280` (`awaiting_board_price`) | `contract_id IS NULL` for a lousa-priced transfer sale | `NOT EXISTS` allocation (a transfer sale to a producer is never allocated) |
| `backend/crates/finance/src/infra/database/unit_of_work.rs:1623-1662` | insert/update `sales.contract_id` | writes the mirror (D5) and the allocations by difference (end, insert) |
| `.../unit_of_work.rs:662-668` | inserts `offsets(contract_id, sale_id)` | adds `allocation_id` |
| `.../unit_of_work.rs:969` | `fixation_in_use` via `sale_items` | unchanged |
| `backend/crates/finance/src/infra/database/fixation_repository.rs:146` (`used`) | a fixation's used quantity from sale items | unchanged |
| `backend/crates/finance/src/infra/database/queries.rs:32,47,106-120,171` (`find_sales`, for `fiscal`) | the sale's installments from the title `origin = 'sale'` (the NF-e's duplicatas); `contract_buyer_ids` of the sale's contract | installments of `sale` **and** `sale_allocation` titles of the sale (and fixation shares, as today); `contract_buyer_ids` = the buyers accepted by **every** allocated contract (intersection, D10) |
| `backend/crates/finance/src/infra/database/title_repository.rs:405` | a title's origin record status (`sales` by id) | adds `sale_allocation` → its sale |
| `backend/crates/finance/src/infra/database/commission_repository.rs` | commission origin `sale` | adds `sale_allocation` |
| `backend/crates/finance/src/infra/database/fiscal_note_titles.rs:223` | suggests a sale for a received note by buyer and total | unchanged (sale items' value) |
| `backend/crates/finance/src/infra/database/export/mod.rs:990-1040` (`vendas.csv`) | exports `contract_id` | keeps the column (mirror) and adds `financeiro/alocacoes_das_vendas.csv`; `itens_das_vendas.csv` gains `allocation_id` |
| `backend/crates/finance/src/infra/database/company_data_repository.rs:64,139` | company purge and counts | deletes `sale_allocations` before `sales` (and after `offsets`, `commissions`, `sale_items`) |
| `backend/crates/finance/src/infra/http/sale.rs:24,101,142,184,222` | answer `contract_*` fields; list filter | adds `allocations[]` and `unallocated_quantity`; `contract_*` filled only with exactly one allocation of the whole quantity (compatibility), `null` otherwise |
| `backend/crates/finance/src/application/repositories/fakes/{sale,contract}_repository.rs` | fakes of the above | same switch |
| `backend/app/src/adapters/finance_operation_directory.rs:50-90` | `SaleSummary` → `fiscal::SaleInfo` (items, installments) | unchanged shape; carries more items and installments |
| `backend/crates/fiscal` (`invoice/issuing.rs:108`, `sale_already_invoiced`) | one note per sale | unchanged; `finance` will read "the sale has an authorized note" through a port (D11) |
| `backend/mcp` + `backend/assistant-operations.txt:209-212` | generic `finance_sale_update` (write) from `openapi.json` | new operation `finance_sale_allocations_set` and its enricher (D12) |
| `backend/openapi.json` | sale schema, `PATCH /sales/{id}` | new schema and route |

### 1.c Frontend

| Where | What it shows | With allocations |
|---|---|---|
| `frontend/src/features/finance/components/sale-page.tsx:160-190,232,269,333,679-683` | the contract line, "Registrar fixação" link, item links, the commission | a table of allocations (contract, sacas, price, receivable, commission) and the unallocated remainder |
| `frontend/src/features/finance/components/sale-price-dialog.tsx:92,118-130` | pick one contract or a typed price | becomes the split editor (contract + quantity per line, remaining kg/sacas live, save blocked over the ticket) |
| `frontend/src/features/finance/components/sales-page.tsx:170-172` | contract chip from the filtered rows | chip from the contract query; column shows "2 contratos" / "Sem contrato" / "Parcial" |
| `frontend/src/features/finance/components/contract-page.tsx:535-538` | latest deliveries `useSales({ contract_id })` | shows the allocation quantity (not the ticket's), plus "Dividir ticket" entry |
| `frontend/src/features/finance/components/title-origin.tsx:10-25`, `lib/paths.ts` | link from a title to its origin | `sale_allocation` → the sale page |
| `frontend/src/features/finance/components/commissions-page.tsx` | origin of a commission | `sale_allocation` → the sale |
| `frontend/src/features/finance/lib/commercial.ts`, `schemas/sale-price-schema.ts` | labels and form schema | new schema for the split |
| `frontend/src/lib/api/schema.ts` | generated | regenerated |
| `frontend/docs/design/screens/finance/{sale,sales,contract,title,commissions}.md` | screen specs | updated by `ux-ui-designer` |

### 1.d Docs

`backend/crates/finance/docs/purchases-sales-withdrawals.md` (Sale, routes, errors, tables), `stock-and-pricing.md` (Pricing, Items, Later, Titles), `contracts.md` (`delivered`, allocation errors, Several buyers, Barter), `brokerage.md` (delivery, commission origin), `harvest-position.md` and `receiving-capacity.md` (only the source of `delivered`), `integration.md` (locks), `glossary.md` ("alocação"), `backend/mcp/CLAUDE.md`, `docs/adr/0012-...md` (slice 2's re-point covers every allocation title).

## 2. Decisions

### D0. The shared allocation pattern (Delta 1)

An **allocation** splits the quantity of one finance record (the *source*: a sale, a withdrawal) among several *targets* (sale contracts, service contracts), each share a quantity in grams. Every allocation in `finance` follows this pattern; this ADR's `sale_allocations` is its first use and ADR 0034 D15's waiver (several service contracts per withdrawal, Q-W5 (b)) its second, `finance.withdrawal_waiver_allocations`.

**Name.** `finance.<source>_allocations` when the source has one kind of allocation, `finance.<source>_<purpose>_allocations` when it may have more (withdrawals already link partner contracts, so the waiver's is `withdrawal_waiver_allocations`). Rust: `<Source>Allocation`, a child entity of the source's aggregate.

**Columns (all uses identical, only the two FK names change):**

| Column | Type | Rule |
|---|---|---|
| `id` | `UUID PRIMARY KEY` | v7; the `origin_id` of the titles and commissions the share generates |
| `company_id` | `UUID NOT NULL` | copied from the source by the aggregate; every query filters it |
| `<source>_id` | `UUID NOT NULL REFERENCES finance.<source>s (id)` | `sale_id`, `withdrawal_id` |
| `<target>_id` | `UUID NOT NULL REFERENCES finance.<target>s (id)` | `contract_id`, `service_contract_id` |
| `quantity` | `BIGINT NOT NULL CHECK (quantity > 0)` | grams |
| `position` | `SMALLINT NOT NULL CHECK (position > 0)` | the order of the shares: the line order typed on a sale; the FIFO order of the covering contracts on a withdrawal |
| `created_at`, `created_by` | `TIMESTAMPTZ NOT NULL`, `UUID` | `created_by` NULL for the `System` actor and backfills |
| `ended_at`, `ended_by`, `end_reason` | `TIMESTAMPTZ`, `UUID`, `TEXT` | set when the share is replaced or corrected; `end_reason IN ('replaced', 'corrected')`, extended per use only by adding values; `CHECK ((ended_at IS NULL) = (end_reason IS NULL))` |
| `correction_note` | `TEXT` | the user's reason, only with `'corrected'` (`CHECK`), ≤ 500 characters, trimmed |

Indexes: unique `(<source>_id, <target>_id) WHERE ended_at IS NULL` (one active share per target), unique `(<source>_id, position) WHERE ended_at IS NULL`, `(<target>_id) WHERE ended_at IS NULL` (the target's sums), `(company_id)` (purge, export).

**Invariants (all uses):**

1. **Never deleted, only ended.** Active = `ended_at IS NULL`. A company purge is the only `DELETE`.
2. **Source side:** Σ active `quantity` ≤ the source's `quantity`. The remainder (`unallocated` on a sale, `charged` on a withdrawal) is derived, never stored, except as a documented mirror.
3. **Undoing the source does not end its shares.** What counts on the target side is filtered by the **source's status**, as each use already does: a sale counts unless `canceled`; a withdrawal's waiver counts while `pending` or `priced`. So a reversal gives the quantity back without rewriting the shares, and history is kept.
4. **Target side:** each use states its target check (sale: kind, product, harvest, buyer, open, and Q-4; waiver: eligibility and `measured − waived ≥ 0`), computed from the active shares, never from a stored counter.
5. **Mirror columns** on the source (`sales.contract_id`; `withdrawals.waived_by_service_contract_id` = position 1 and `waived_quantity` = Σ) are allowed during a transition or for a decided field; they are written only by the aggregate, from the shares, never read for a rule.
6. **Shares are replaced as a set** (`set_allocations(list)` on the aggregate): by difference, an unchanged `(target, quantity)` keeps its id, position may be renumbered in place (the only column updated besides the end columns), a changed quantity ends the share and creates a new one.

**Concurrency (all uses):**

- The source aggregate's `version` (optimistic) serializes writes of one source's shares.
- At commit, the unit of work locks the **targets** touched (old and new) with `SELECT ... FOR UPDATE` in `id` order (no deadlock), recomputes each target's check inside the transaction, and fails when it no longer holds: a user write answers 409 `conflict`; a `System` write (the waiver's exit event) returns a retryable error so the inbox redelivers. Writes that change a target's capacity (contract quantity update, ticket unlink) already update the target row and so wait for that lock.
- Whether the target's `version` is also bumped is per use: a sale allocation bumps the contract's `version` (the contract form reads `delivered`); the waiver does not (D15.6: a withdrawal must not make the contract form stale).
- **Database guard:** one shared deferred constraint trigger function, `finance.check_allocations_within_source()`, attached per table with its arguments (`TG_ARGV`: source table, source FK column, source quantity column), raising when the active sum of a source exceeds its quantity. Built once (B1 here), reused by the waiver's table.

**Shared code.** `finance/src/enterprise/value_objects/allocation.rs`: `AllocationLine { target_id, quantity }`, `Allocations<T>` with `replace(lines, source_quantity) -> AllocationDiff { kept, ended, created }` (the sum check, the merge of duplicate targets, positions), pure and unit-tested; `infra/database/allocations.rs`: the write-by-difference and the sum query, parameterized by a `const` table description. Each use adds only its target checks and what a share generates (titles, commissions, fees).

**Migration and export, per use:** a backfill from the mirror column with a `DO` check of counts and sums; the export file `financeiro/<tabela>.csv` with every column; purge order: after whatever references the share (titles by origin, commissions, offsets), before the source.

### D1. A table of allocations, not a column on the item

`finance.sale_allocations` (a child of the `Sale` aggregate, saved under `sales.version`), the first use of D0:

```sql
CREATE TABLE finance.sale_allocations (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  sale_id     UUID NOT NULL REFERENCES finance.sales (id),
  contract_id UUID NOT NULL REFERENCES finance.contracts (id),
  quantity    BIGINT NOT NULL CHECK (quantity > 0),          -- grams
  created_at  TIMESTAMPTZ NOT NULL,
  position    SMALLINT NOT NULL CHECK (position > 0),
  created_by  UUID,                                          -- actor; NULL for the backfill
  ended_at    TIMESTAMPTZ,
  ended_by    UUID,
  end_reason  TEXT CHECK (end_reason IN ('replaced', 'corrected')),
  correction_note TEXT,                                      -- the user's reason on a correction
  CONSTRAINT sale_allocations_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL)),
  CONSTRAINT sale_allocations_note_check CHECK (correction_note IS NULL OR end_reason = 'corrected')
);
CREATE UNIQUE INDEX sale_allocations_active_key
  ON finance.sale_allocations (sale_id, contract_id) WHERE ended_at IS NULL;
CREATE UNIQUE INDEX sale_allocations_position_key
  ON finance.sale_allocations (sale_id, position) WHERE ended_at IS NULL;
CREATE INDEX sale_allocations_contract_idx
  ON finance.sale_allocations (contract_id) WHERE ended_at IS NULL;
CREATE INDEX sale_allocations_company_idx ON finance.sale_allocations (company_id);
ALTER TABLE finance.sale_items ADD COLUMN allocation_id UUID REFERENCES finance.sale_allocations (id);
CREATE INDEX sale_items_allocation_idx ON finance.sale_items (allocation_id) WHERE allocation_id IS NOT NULL;
ALTER TABLE finance.offsets ADD COLUMN allocation_id UUID REFERENCES finance.sale_allocations (id);
```

- Why a table: the allocation is what a receivable and a commission point to (`origin_id`), what a contract sums, and what a correction ends; an item is a pricing slice (a `ToBeFixed` allocation has several items, one per fixation). Items belong to one allocation (`allocation_id`) or to the remainder (`NULL`).
- **Quantity in grams** (`BIGINT`), like every finance quantity; the screen types kg or sacas and converts.
- **Never deleted, only ended** (`ended_at`): the contract's delivered history and the audit stay reconstructible, and a correction (point 10) is visible. Active = `ended_at IS NULL`. One active allocation per (sale, contract): two lines of the same contract are merged by the domain.
- **Company isolation:** `company_id` copied from the sale by the aggregate (as `contract_buyers`), every query filters it, the repository tests cover another company's contract (404 `not_found`). No composite FK: `sales` has no `(id, company_id)` key, and adding a unique index is a narrowing change by the production-data rule, not worth it here.
- `sales` (tickets) is not one of the large tables named in production-data, and `sale_allocations` is new: its indexes are created in the same migration, under `SET LOCAL lock_timeout = '5s'`. `sale_items_allocation_idx` is on an existing table; if the Database Architect judges `sale_items` large, it goes to its own `-- no-transaction` `CONCURRENTLY` migration.

### D2. The invariants and their checks

Domain (`Sale::set_allocations`), validated as one unit, the whole list replacing the active one:

1. `Σ quantity ≤ sale.quantity` (`allocation_exceeds_sale`, "A soma das alocações passa do peso do ticket."); the remainder `unallocated_quantity = quantity − Σ` is answered and filterable (`GET /sales?unallocated=true`).
2. Each contract: of the company, kind `Sale`, the sale's product and harvest, not closed, and the sale's buyer is its principal or an additional buyer (`check_sale_contract`, today's codes `contract_mismatch`, `contract_harvest_mismatch`, `contract_closed`). An allocation kept unchanged on a contract closed since is not re-checked for `contract_closed`.
3. A sale of `movement_kind = 'transfer'` (to a producer, priced at the lousa) takes no allocation (`invalid`).
4. At most 20 allocations per sale (provisional limit, `invalid`).
5. A buyer change on a sale with allocations re-checks every allocated contract (`contract_mismatch`).

**Concurrency** (D0's, with the contract `version` bump). All writes go through the `Sale` aggregate under its `version` (optimistic, 409 `conflict`), so two requests cannot both pass the sum check. Each allocated contract, old and new, is added to `touched_contracts` (its `version` bumped in the same transaction, as `sale update` does today), so a contract `update` of quantity or terms racing an allocation fails with 409 instead of reading a stale `delivered`. Contracts are locked `FOR UPDATE` and touched in `id` order to avoid deadlocks. **Database guard:** D0's shared `finance.check_allocations_within_source()` as a `CONSTRAINT TRIGGER ... DEFERRABLE INITIALLY DEFERRED` on `sale_allocations` (insert, update of `quantity`/`ended_at`), arguments `('sales', 'sale_id', 'quantity')`. It is the codebase's second trigger family (after payroll's); dropping it would drop it for every use of D0, so it is the Database Architect's call for the pattern, not per table.

The contract's own quantity is **not** a limit today for sales (an over-delivered contract shows `delivered > quantity`); see Q-4.

### D3. Migration of existing data (expand, switch, contract)

**R1 (expand; behaviour unchanged).** Migration `2026120x_add_sale_allocations.up.sql`:

1. `SET LOCAL lock_timeout = '5s'`; create the table, the indexes, the columns `sale_items.allocation_id` and `offsets.allocation_id`.
2. Backfill: one allocation per sale with `contract_id IS NOT NULL`, **for the sale's full quantity**, `id = gen_random_uuid()` (uuid v4 is fine for a backfill; new rows are v7), `company_id`, `created_at = sales.created_at`, `created_by NULL`, `position 1`, active for every status (D0 invariant 3: `canceled` sales stay out of `delivered` by the status filter, as today; `reverted` ones count, as today).
3. `UPDATE sale_items SET allocation_id` = the sale's allocation, for every item of those sales; `UPDATE offsets SET allocation_id` likewise.
4. `DO` block: the number of sales with a contract = the number of allocations; Σ `sales.quantity` = Σ `sale_allocations.quantity` per contract; every item of an allocated sale has `allocation_id`; per contract, the delivered sum through allocations equals the delivered sum through `sales.contract_id` (the exact `totals` query, both ways). Any difference raises, nothing changes.

R1 code: the `Sale` aggregate loads and saves allocations and **dual-writes**: every path that sets `sales.contract_id` also writes the single full allocation (and items' `allocation_id`). Reads still use `contract_id`. A release still running R0 code against the R1 schema is safe (it ignores the new table, and a sale it prices gets no allocation: the R2 migration repeats the backfill idempotently for those, see below).

**R2 (switch reads, per-allocation titles and commissions, N allocations).** Migration:

1. Repeat the R1 backfill for any sale with `contract_id` and no allocation (rows written by an R0 instance during the deploy), with the same `DO` check.
2. Widen `titles_origin_check` and `commissions.origin` check with `'sale_allocation'` (adding a value is additive).
3. **Re-point** the existing contract-sale receivables and commissions: `UPDATE finance.titles SET origin = 'sale_allocation', origin_id = a.id FROM sale_allocations a WHERE titles.origin = 'sale' AND titles.origin_id = a.sale_id AND a.ended_at IS NULL` (one allocation per sale at this point, so the map is 1:1), and the same for `commissions`. This moves the record a title points to; amounts, debtors, due dates, settlements are untouched (reshape, not meaning). `DO` block: count and Σ installment amounts of `sale` + `sale_allocation` titles before and after are equal; no allocation has two titles; no sale with a typed price lost its `sale` title.
4. `documents`/links and `fiscal` refer to titles by id, never by origin: unaffected (to confirm by `security-qa`/QA on `finance.document_links` and `fiscal.invoice_operations`).

R2 must not overlap an R1 instance (an R1 instance would look for `Sale(id)` titles that moved): deploy stop-then-start, which is how the manual deploy runs today. Risk R-2.

**R3 (contract; only with the user's explicit approval, a task of its own, at least one release after R2).** Drop `sales_price_check`, `sales_contract_idx`, then `sales.contract_id`, after a `DO` block proving every non-null `contract_id` equals the sale's single active full allocation. See D5 and Q-7.

**Down migrations (development only; production rolls forward).** R1 down: refuses (`DO` raises) while any sale has more than one allocation, a partial one, or an ended one; otherwise drops the columns and the table. R2 down: refuses while any sale has more than one active allocation or a `sale_allocation` title/commission that does not map 1:1 to a sale; otherwise re-points them back to `sale` and restores the checks.

### D4. Reads switch to allocations

Every row of 1.b reads `sale_allocations` (active) instead of `sales.contract_id`. "Delivered" of a contract = Σ quantity of the items of its active allocations of sales not `canceled` (today's definition, per allocation). `unpriced_delivered` = the unpriced items of those allocations. The harvest position, totals and receiving capacity change only through the repository. Contract links (`ContractLink`) are untouched: coverage is contract-to-contract and never allocated sales; the sale side's margin price (`Fixed` price or fixations' average) does not depend on allocations. `margin_after_commission` reads the commissions, which become per allocation (D8).

### D5. `sales.contract_id`: keep as a mirror in R2, drop in R3 (recommendation)

R2 writes `sales.contract_id` = the contract of the single active allocation **when it covers the whole quantity**, `NULL` otherwise; no code reads it. This keeps `vendas.csv`, any external report and the `contract_*` answer fields of today's screens coherent during the transition, and keeps `sales_price_check` true (a typed remainder price implies no full single allocation). It is a usecase write (audited with the allocations), not a migration rewrite. R3 drops it with the user's approval (production-data rule). Alternative rejected: stop writing it in R2 (it would go stale and contradict the allocations after a correction).

### D6. API

- `PUT /sales/{id}/allocations` (permission `sale:update`): body `{ version, allocations: [{ contract_id, quantity }], remainder_price_per_sack?, correction?: { note } }`. Replaces the active list atomically (by difference: unchanged `(contract_id, quantity)` lines keep their allocation id, title and commission; a changed quantity ends the allocation and creates a new one). Answers the sale. Errors: D2's, `title_has_settlements`, `sale_allocation_locked` (D7.f), 409 `conflict`.
- `PATCH /sales/{id}` keeps `contract_id` as "one allocation of the whole quantity" (same rules as the PUT), so today's screen and the assistant keep working until the new screen ships; `price_per_sack` prices the remainder (Q-1).
- The sale answer adds `allocations[]` (`id`, `contract_id`, `contract_number`, `contract_partner_name`, `contract_pricing`, `quantity`, `value`, `unpriced_quantity`, `title_*`, `commission` gated by `commission:read`) and `unallocated_quantity`; `GET /sales` takes `unallocated=true`, and `contract_id` matches any active allocation.
- From the contract screen ("Dividir ticket") the same PUT is used on the chosen sale; no contract-side write route.

### D7. Receivables when one sale feeds several contracts (question 3)

**a. One receivable per allocation.** A `Fixed` allocation, once the sale has a buyer, generates its own receivable: origin `SaleAllocation(id)` (new `TitleOrigin`, origin `'sale_allocation'`), debtor the sale's buyer, amount = the allocation's quantity at that contract's price, **due by that allocation's contract** (`Term`: `payment_due_on` or `sold_on + payment_term_days`; `OnDelivery`: `sold_on`), described `Venda de {product} em {dd/mm/aaaa} · contrato {número}`, category `GrainSale`. Two contracts with different price, due date and terms give two receivables, each with its own schedule. The `(origin, origin_id)` uniqueness holds (one per allocation).

**b. `ToBeFixed` allocation.** No receivable of its own, as today: its items take quantity from **that contract's** fixations (oldest first) and their values join the fixations' receivables (due by the fixation). What no fixation covers stays an unpriced item of that allocation; a later fixation prices it (`awaiting_fixation` per allocation).

**c. The unallocated remainder.** Recommendation (Q-1): **no receivable until it is allocated or priced**. The user may give the remainder a typed price (`remainder_price_per_sack`, "venda avulsa"), which makes one item and one receivable with origin `Sale(id)`, due on `sold_on`, as a typed-price sale today. A remainder without a price leaves the sale `Pending`.

**d. Sale status.** `Priced` when it has a buyer and every gram is priced (each allocation priced or covered by fixations, and the remainder zero or typed-priced); otherwise `Pending`, even if some allocation receivables already exist (precedent: a `ToBeFixed` sale partly fixed is `Pending` with values in fixation receivables). The NF-e needs a fully priced sale (`fiscal` reads `fully_priced`), so a ticket with an unpriced remainder cannot be invoiced: the screen says so.

**e. Withholdings / Funrural.** None on sales: withholdings exist only on purchases (`docs/withholdings.md`). Nothing changes. Barter offsets, see D9.

**f. Correction once invoiced or settled (point 10).** An allocation is **locked** when its receivable (or, for `ToBeFixed`, a fixation receivable its items feed) has a settlement or an offset, or when the sale has an authorized, not canceled NF-e (read through a `finance` port on `fiscal`, D11). Rules of the PUT:

- No allocation touched by the change is locked: free replace (`end_reason 'replaced'`), titles of ended allocations removed, new ones generated, commissions moved (D8). Audited `finance.sale.allocations.set`.
- A touched allocation is locked: the request must carry `correction: { note }` (else `sale_allocation_locked`, "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo."). Then:
  - a touched receivable **with settlements** is never edited: refused `title_has_settlements` with the existing reversal path (estorno of the settlement) as the way forward. Recommendation Q-2 (a). No silent re-point of money.
  - with an authorized note: allowed only when the sale's **total value does not change** (the note's total and duplicatas would disagree otherwise); a change of value is refused `sale_invoiced_value_change` ("A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor.") (Q-3).
  - accepted: old allocations ended `corrected` with `correction_note`, their unsettled titles removed, new allocations and titles created, audited `finance.sale.allocations.correct` (before/after, note), `ActionPerformed` per contract touched.
- A ticket's reversal (estorno do movimento) keeps today's rule per allocation: unsettled titles removed, settled ones stay and the sale is `Reverted`; the allocations stay as they are (D0 invariant 3), and the sale's status decides what the contract counts.

**g. Several buyers (ADR 0012 slice 2).** The re-point of the receivable's debtor to the note's recipient applies to **every** allocation receivable of the sale. The note's recipient must be accepted by every allocated contract: `find_sales.contract_buyer_ids` becomes the intersection (D10). `ToBeFixed` stays out of several buyers, unchanged.

### D8. Commission per allocation

A delivery is an allocation: `CommissionOrigin::SaleAllocation(id)` (`origin 'sale_allocation'`), `earned_on = sold_on`, quantity and gross value of the allocation; `PerSack` valued at once, `Percentage` when the allocation is priced. Ending an allocation (replace, correction, ticket reversal) undoes its commission by today's rule: `Canceled` and off the payable; refused `title_has_settlements` when the brokerage payable is settled (as "a pending sale moved off a brokered contract" today); on a ticket reversal with a settled payable it stays `Reverted`. Existing `sale` commissions are re-pointed in R2 (D3). A `Fixed` brokerage is unaffected.

### D9. Barter

The offset (ADR 0003) is planned on the receivable of the allocation to the barter contract only; `offsets.allocation_id` names it (backfilled in R1). A sale split between a barter contract and another offsets only the first part. Ending a barter allocation reverses its offsets first, as the ticket reversal does today.

### D10. `fiscal` and the note

`fiscal` keeps one note per sale. `find_sales` returns the sale's items (one per allocation price, already the case for `ToBeFixed`), its installments from all of the sale's receivables (`sale` + `sale_allocation` + fixation shares), and `contract_buyer_ids` as the intersection of the allocated contracts' buyers. A note with two items of the same product at two prices is valid NF-e; `fiscal` is asked to confirm its item builder (risk R-4).

### D11. Port "is this sale invoiced"

`FiscalNoteReader` gains `authorized_sale_notes(company_id, sale_ids) -> HashSet<Uuid>` (authorized, not canceled), implemented in `app` from `fiscal.invoice_operations`. Read in the same request as the PUT; a note being authorized at that instant is not seen (accepted, like ADR 0012's removal guard); the NF-e issue reads the sale afterwards, so the note matches the sale as saved.

### D12. Assistant (MCP)

`finance_sale_allocations_set` is added to `assistant-operations.txt` as `write` (generic preview/apply from `openapi.json`), with an enricher in `backend/mcp/src/enrichers.rs` that reads `GET /sales/{id}` (binding its `version`) and shows: "Venda do ticket {código} ({sacas} sc): contrato {nº} → {sacas} sc a R$ {preço}; …; sem contrato: {sacas} sc", the receivables created or removed, the commissions undone, and, for a correction, "Correção: a alocação já tinha nota ou recebimento. Motivo: {nota}." A correction is `write_s` (alone in its batch) while it touches a locked allocation; the enricher detects it from the read. `finance_sale_update` keeps working (single allocation).

## 3. Slices (each at most 1 day, Full track)

| # | Who | What | Depends |
|---|---|---|---|
| S0 | `product-owner` | spec `docs/product/features/sale-allocations.md` with ACs from the request's 10 points and this ADR; writes the answered Qs into the module docs | answers to Q-1..Q-8 |
| S0-D | `ux-ui-designer` | split editor on the sale, "Dividir ticket" from the contract, sales list column/filter, title and commission origins | S0 |
| B1 | `backend-dev` | D0's shared code (`allocation.rs` value object, `infra/database/allocations.rs`, the trigger function) + R1: migration + `DO` checks + down; `SaleAllocation` in the aggregate, load/save, dual-write; repository tests (backfill sums, isolation). No behaviour change | S0 |
| B2 | `backend-dev` | reads switch (all of 1.b: aggregate, totals, in_use, sale_buyers, sale filter, `of_contract`, `awaiting_fixation`, `awaiting_board_price`, `find_sales`, export, purge, fakes); answers `allocations[]`, `unallocated_quantity` | B1 |
| B3 | `backend-dev` | R2 migration (origins re-point + checks); `TitleOrigin::SaleAllocation`, `CommissionOrigin::SaleAllocation`; `sale_title`, `undo_sale`, `FixationPool`, barter per allocation; title origin mapping | B2 |
| B4 | `backend-dev` | `SetSaleAllocationsUseCase`, `PUT /sales/{id}/allocations`, `PATCH` shortcut, remainder price, D2 validations, contract touches, DB guard trigger, audit; OpenAPI | B3 |
| B5 | `backend-dev` | locks and correction (D7.f), `authorized_sale_notes` port + `app` adapter, errors, audit | B4 |
| B6 | `backend-dev` (Integration) | `assistant-operations.txt`, MCP enricher, `openapi.json`, `schema.ts` regen, full backend validation | B5 |
| F1 | `frontend-dev` | sale page: allocations table + split editor (live remaining, blocked over the ticket, correction note) | B4, S0-D |
| F2 | `frontend-dev` | contract page "Dividir ticket", deliveries by allocation; sales list column and `unallocated` filter | F1 |
| F3 | `frontend-dev` | title and commission origins `sale_allocation`, correction states and errors | B5, F2 |
| — | QA per slice (`backend-qa`, `frontend-qa`), `security-qa` on the whole change | | |
| R3 | `backend-dev` | drop `sales.contract_id` (only after the user's approval, ≥1 release after R2) | approval |

The waiver's `withdrawal_waiver_allocations` (ADR 0034 D15, Q-W5 (b)) starts after B1 is merged, reusing its shared code; until then it does not create the trigger function or the value object on its own (one owner: B1 here, or whichever of the two is built first, decided by the Maestro). B1–B3 ship as separate releases where possible (R1 alone; R2 = B2+B3), so the backfill is proven in production before the read switch.

## 4. Risks

- **R-1 Backfill correctness.** Mitigated by the `DO` checks (counts and per-contract delivered sums both ways) that abort the migration.
- **R-2 Deploy overlap at R2.** An R1 instance serving after the R2 migration would miss re-pointed titles. Deploy must be stop-then-start (as today); the release note says so.
- **R-3 Re-pointed origins and other readers.** Anything matching `titles.origin = 'sale'` (reports, filters, `title-origin.tsx`, the assistant's "title not manual" refusal, documents) must accept `sale_allocation`. B3's QA greps every `'sale'`/`Sale(` origin use.
- **R-4 NF-e with two prices.** `fiscal` must build a note from several items of one product; to be confirmed by a `fiscal` test in B2.
- **R-5 Settled receivables.** The correction never moves money silently; the user must reverse the settlement first (more steps, but auditable).
- **R-6 Commissions already paid.** Ending an allocation with a settled brokerage payable is refused, which may block corrections; Q-5.
- **R-8 Two designs drifting.** ADR 0034 D15 (other architect) and this ADR share D0; any change to D0 is made in this ADR and re-checked by both owners.
- **R-7 Scope.** 10 user points, ~6 backend + 3 frontend days plus QA rounds; R3 later.

## 5. Questions for the user (each with the recommendation)

- **Q-1 Unallocated remainder.** (a) No receivable until it is allocated, or priced by hand at a typed price as a "venda avulsa"; the ticket cannot be invoiced while a part has no price. (b) Price it at the lousa automatically. **Recommendation: (a).**
- **Q-2 Correction on a settled receivable.** (a) Refuse until the settlement is reversed (estorno), then correct. (b) Move the settled amount to the new receivable automatically. **Recommendation: (a)**: no money moves without the user's explicit estorno.
- **Q-3 Correction after the NF-e is authorized.** (a) Allowed only when the sale's total value doesn't change (moving sacas between contracts of the same price); a value change needs the note canceled or a fiscal correction first. (b) Always allowed, with a warning that the note differs. **Recommendation: (a).**
- **Q-4 Contract quantity.** Today a sale contract may be over-delivered (the totals show it). With splits, should an allocation be refused when it passes the contract's remaining quantity? (a) Keep today (allowed, the contract shows over-delivery). (b) Refuse. (c) Warn and allow with a confirmation. **Recommendation: (c)**, consistent with the several-buyers note that a sale "must be precise".
- **Q-5 Commission already paid.** When an allocation is moved off a brokered contract whose broker payable is already paid: (a) refuse (today's rule). (b) Allow and leave the commission `Reverted` for manual settlement. **Recommendation: (a)**, same rule as today.
- **Q-6 Priced but not invoiced or settled.** May the allocations of a priced sale change freely (receivables recreated, audited) while there is no note and no payment? **Recommendation: yes** (point 10 only locks invoiced/settled).
- **Q-7 `sales.contract_id`.** Keep it as a mirror during the transition and drop it in a later release (R3), with your approval at that time. **Recommendation: yes**; dropping is never done without your explicit OK.
- **Q-8 Receivable description.** `Venda de {produto} em {dd/mm/aaaa} · contrato {número}` for each allocation's receivable. **Recommendation: yes.**
