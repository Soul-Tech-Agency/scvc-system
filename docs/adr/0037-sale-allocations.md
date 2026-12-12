# ADR 0037: A sale allocated across several sale contracts (`finance.sale_allocations`)

**Status:** **Proposed (2026-12-01, America/Sao_Paulo)**. Draft by the Software Architect (with the Database Architect view). Slice B1 is built and on `main` (0ed01a59, Delta 6); the rest is not built. Track **Full** (money, receivables, commissions, migration). The user answered Q-1..Q-8 and the spec's questions 1-16 on 2026-12-01 (`docs/delivery/decisions.md`, entry 12:12, numbering note 12:13: backlog #121): every recommendation was accepted; see section 5. Q-9 (b) and Q-10 (a) decided on 2026-12-01 17:40 (5.d). Section 6: option (a) kept for future back-to-back cases (QP-2..QP-6 decided); the loads of contracts 015 and 006 are **not** option (a): they are the producer's own sales, proposed in ADR 0038 (not decided). **Delta 7 (2026-12-11)** amends part 2 (B2 to B6, F1 to F3) with the user's decisions of 2026-12-11; see section 7.

- **Amendment 2026-12-12 (the user's decisions 6, 8 and 10 of 2026-12-12, `docs/delivery/decisions.md`; spec `sale-allocations.md` on `agent/po-1212` @ `62eb141d`, AC-7, AC-27c, AC-40, F-4 to F-6; and ADR 0041 revision 7):** section 8. The suggestion needs `contract:read` too (§7.1); `GET /sales` gains `movement_kind` and `unallocated=true` leaves out sales to producers (D6); the `PATCH /sales/{id}` that ends a split (a typed price, or one contract for the whole sale) is warned, confirmed with `confirm_end_allocations` and the sale's `version`, and blocked by `sale_split_locked` when a part has a settlement or a live note (D6, §8.3); D6's "`price_per_sack` prices the remainder" is corrected to what B4 builds; D1's merge of two lines of one contract becomes a refusal (ADR 0041 §6c revision 7). R2 and D3 are not touched here (their amendment is on `agent/adr0037r2`).
- **Delta 7 (2026-12-11, the user's decisions of 2026-12-11; spec `sale-allocations.md` on `agent/po-socio` @ `977a91a0`, AC-8, AC-11, AC-21 to AC-21c, AC-27a, AC-27b, AC-34; its F-1 to F-3):** the suggestion in contract order, "Contrato completo", and the note basis per part ("Por ticket" / "Por sacas") are designed once for both sides in **ADR 0041 Part A** and applied here (section 7); D7.d, D7.f, D10 and D11 change for the basis (marked inline); B4, B5 and B6 grow, B5 splits into B5a (`finance`) and FX1/FX3 (`fiscal`); section 6's reading of contract 006 is superseded by ADR 0038 Amendment 2026-12-11 (no Marco Filho settlement). One user approval (A-1, ADR 0041 §8) gates "Por sacas" with more than one note per sale. **Revision 2 (2026-12-11, Database Architect review):** the shared `sale_notes` key closes D11's window (§7.4); `complete=` runs in SQL (§7.2); coordination with ADR 0042 M1 on offsets (§7.8). **User, 2026-12-11:** A-1 approved (FX3 in the release after FX1); the note design of §7.3 approved as is: per sacas or per ticket, never mixed within one ticket, every part shows its NF or "Sem nota", a sale without a split keeps a single NF.
- **Request:** the user, 2026-12-01: a truck (outbound ticket → `Sale`) is split between contracts (ticket 832: 19,819.8 kg to contract 007 and 58,900.2 kg to contract 008; ticket 876 across three), but `finance.sales.contract_id` holds one contract, so the contracts' delivered totals are wrong.
- **Delta 6 (2026-12-02, aligned with B1 as built and reviewed, `main` 0ed01a59; follow-ups of `docs/delivery/log/2026-12-02-121-b1-sale-allocations-r1.md`):** D3 R1 step 3: only the offsets of the sale's contract get `allocation_id`, the others stay `NULL`, and a `DO` check verifies it; D3 R2 step 1: the relink of `NULL` offsets filters by `contract_id` and `company_id` like B1's backfill (CR M1 = DBA L3); D0 and D1: the purge/export index is `(company_id, <source>_id)`, not `(company_id)` (DBA L2); section 3: the guard trigger is built in B1 (not B4), the sum-per-contract query moves from B1 to B4, and B2 gains the offsets' `(sale_id, company_id)` FK after a `DO` check, a clearer "empresa divergente" message in the offsets `DO`, `sale_allocations` in the purge counts and the export, and the module doc's Tables section.
- **Delta 5 (2026-12-01, review round 2 on `0b52b46b`):** the fixation receivables are locked `FOR UPDATE` before Q-9 (b)'s settled check (rev2 DBA M2, D7.f); the correction note stays required under Q-9 (b) (`sale_allocation_locked`, spec AC-30; the PO's point).
- **Delta 4 (2026-12-01, the user's answers of 17:40, `docs/delivery/decisions.md`):** Q-9 (b) and Q-10 (a) decided and folded into D7.f and 5.d; section 6: QP-1 answered (neither 015 nor 006 is option (a): Marco's own sale and Marco Filho's sale in his name with the cerealista's money), option (a) kept for future cases with QP-2..QP-6 as recommended plus the QP-3 addition (fees already charged at receipt neither refunded nor charged again), QP-4 the company issues the NF-e, direct sale vs venda à ordem to the accountant. Retiring 015 and 006 and linking their withdrawals to the buyer: ADR 0038 (proposal). Screen texts approved (sale status "Alocada", "Parcialmente alocada", "Não alocada", "Acima do contrato"; "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão.") are the PO's and the designer's.
- **Delta 3 (2026-12-01, review round 1):** Database Architect and Code Reviewer + QA [Security] findings on `267c448a` folded: composite company keys (D0, D1), lock order and deadlock handling (D0, D2), position renumbering and write order (D0), R1/R2 reconciliation and re-point filters (D3), origin checks widened by content (D3), the PATCH shortcut kept to `Pending` sales (D6), barter offsets lock the allocation (D9), notes in processing lock (D7.f, D11), audit personal fields (D7.f), trigger hardening (D0). New questions Q-9, Q-10 (section 5.d).
- **Delta 2 (2026-12-01):** the user's answers written as decided (section 5); the acceptance cases of tickets 876 and 832 (5.c); one NF-e per ticket for now, revisitable (5.b); the open case of producer-balance deliveries to a company sale contract (section 6).
- **Delta 1 (2026-12-01):** the user wants **one shared allocation pattern** for this ADR and for the withdrawal-fee waiver covered by several service contracts (ADR 0034 D15, `agent/wfarch`, first read @ `3354a10b`, reviewed @ `1329bc90`, aligned with D0 @ `955fc628`, Q-W5 (b)). D0 defines it; D1, D2, D3 and D7.f follow it (a `position` column; undoing the record no longer ends its allocations, the status filter of the record decides what counts).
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
| `<source>_id` | `UUID NOT NULL`, composite FK `(<source>_id, company_id)` → `finance.<source>s (id, company_id)` | `sale_id`, `withdrawal_id` |
| `<target>_id` | `UUID NOT NULL`, composite FK `(<target>_id, company_id)` → `finance.<target>s (id, company_id)` | `contract_id`, `service_contract_id` |
| `quantity` | `BIGINT NOT NULL`, `CONSTRAINT <table>_quantity_check CHECK (quantity > 0)` | grams |
| `position` | `SMALLINT NOT NULL`, `CONSTRAINT <table>_position_check CHECK (position > 0)` | the order of the shares: the line order typed on a sale; the FIFO order of the covering contracts on a withdrawal |
| `created_at`, `created_by` | `TIMESTAMPTZ NOT NULL`, `UUID` | `created_by` NULL for the `System` actor and backfills |
| `ended_at`, `ended_by`, `end_reason` | `TIMESTAMPTZ`, `UUID`, `TEXT` | set when the share is replaced or corrected; `CONSTRAINT <table>_end_reason_check CHECK (end_reason IN ('replaced', 'corrected'))`, extended per use only by adding values (by name, by content); `CONSTRAINT <table>_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL))` |
| `correction_note` | `TEXT` | the user's reason, only with `'corrected'` (`<table>_note_check`), `CONSTRAINT <table>_note_length_check CHECK (char_length(correction_note) <= 500)`, trimmed by the domain; personal data in the audit (free text) |

Keys and indexes: `UNIQUE (id, <source>_id)` (so a child row of the source, such as a sale item or an offset, references a share **of the same source** with a composite FK), unique `(<source>_id, <target>_id) WHERE ended_at IS NULL` (one active share per target), unique `(<source>_id, position) WHERE ended_at IS NULL`, `(<target>_id) WHERE ended_at IS NULL` (the target's sums), `(company_id, <source>_id)` (purge, export; Delta 6). The composite FKs need `UNIQUE (id, company_id)` on the source and target tables; where it is missing it is added by content as in `20261110140000_add_accounts_id_company_key` (a key over the primary key plus a column can reject no row: it is not a narrowing change under the production-data rule; `withdrawals_id_company_key` already exists since `20261108100000`). No sum index for "sources with a remainder" or for ended history: volumes per company are small; if a list gets slow, a plain `(<source>_id)` index is added (Database Architect, N9).

**Invariants (all uses):**

1. **Never deleted, only ended.** Active = `ended_at IS NULL`. A company purge is the only `DELETE`.
2. **Source side:** Σ active `quantity` ≤ the source's `quantity`. The remainder (`unallocated` on a sale, `charged` on a withdrawal) is derived, never stored, except as a documented mirror.
3. **Undoing the source does not end its shares.** What counts on the target side is filtered by the **source's status**, as each use already does: a sale counts unless `canceled`; a withdrawal's waiver counts while `pending` or `priced`. So a reversal gives the quantity back without rewriting the shares, and history is kept.
4. **Target side:** each use states its target check (sale: kind, product, harvest, buyer, open, and Q-4; waiver: eligibility and `measured − waived ≥ 0`), computed from the active shares, never from a stored counter.
5. **Mirror columns** on the source (`sales.contract_id`; `withdrawals.waived_by_service_contract_id` = position 1 and `withdrawals.waived_quantity` = Σ, `BIGINT NOT NULL DEFAULT 0`, as ADR 0034 D15 and the PO docs on `agent/wfpo` have it) are allowed during a transition or for a decided field; they are written only by the aggregate, from the shares, never read for a rule.
6. **Shares are replaced as a set** (`set_allocations(list)` on the aggregate): by difference, an unchanged `(target, quantity)` keeps its id, position may be renumbered (the only column updated besides the end columns), a changed quantity ends the share and creates a new one. **Write order** (the partial unique indexes cannot be deferred): (1) the `UPDATE`s that end shares; (2) kept shares whose position changes, in two passes (`position = position + 100`, then the final value; the 20-share limit and `position > 0` allow it); (3) the `INSERT`s of new shares. So a changed quantity on the same target never meets its old active row, and a swap 1↔2 never meets itself.
7. **The source's quantity is immutable** (`sales.quantity`, `withdrawals.quantity`: no `UPDATE` in the unit of work writes them). That is why the guard trigger sits only on the allocation table; if a source quantity ever becomes writable, the source table gets the trigger too.
8. **Items match the share.** Where a share has pricing items (a sale's `sale_items`), Σ items' quantity of a share = the share's `quantity` (repository test); every target figure may then sum either side.

**Concurrency (all uses):**

- The source aggregate's `version` (optimistic) serializes writes of one source's shares.
- **Lock order, global: targets (by `id`) → source.** At commit, the unit of work locks the **targets** touched (old and new), deduplicated and **sorted by `id`**, before it writes the source row and its shares. This is today's commit order for contracts (`touched_contracts` before the sale) and the fixation's (contract → sale), so the order holds across uses. B1 changes `commit` (`unit_of_work.rs:2127`) to deduplicate and sort `touched_contracts` by `id`: today no caller orders them (`sale/update.rs:109,154`, `sale/cancel.rs:77`, `barter.rs:328,358`, `brokerage.rs:573-577`, `contract_link/register.rs:88`), harmless with one contract per sale, a deadlock with two (PUT {008, 009} against PUT {009, 008}).
- **How a target is locked and checked is per use, one of two forms:** (a) the target's `version` CAS (`UPDATE ... SET version = version + 1 WHERE id = $1 AND version = $read`), used by a sale allocation since the contract form reads `delivered`: the use case reads each contract (its `version`) **before** it sums the target's figures, so any concurrent write that changed them bumped the version and the CAS fails; (b) `SELECT ... FOR UPDATE` and the check recomputed inside the transaction after the lock, used by the waiver, which must not bump the service contract's `version` (D15.6). Either way the order is `id` order, and a failed check or CAS answers 409 `conflict` to a user write and a retryable error to a `System` write (the waiver's exit event), so the inbox redelivers. Whoever changes a target's capacity (contract quantity update, ticket link or unlink, weight correction) first takes the use's lock step on **every affected target in `id` order**, before its own `version` CAS: the waiver locks all of the client's service contracts of the product, a sale allocation's contract update locks its contract. Otherwise an unlink touching B then A deadlocks with a withdrawal that holds A and waits for B (ADR 0034 D15.6, D15.12).
- **Deadlock:** Postgres `40P01` (and `40001`) from a commit that touches allocations is mapped to 409 `conflict` for a user write and to a retryable error for a `System` write, never to 500 (B1). A concurrent test per use: two PUTs with crossed contract orders; PUT × fixation register on the same contract.
- **Database guard:** one shared deferred constraint trigger function, `finance.check_allocations_within_source()`, attached per table with its arguments (`TG_ARGV`: source table, source FK column, source quantity column), raising when the active sum of a source exceeds its quantity. The function builds its query with `format('%I.%I', ...)` from `TG_ARGV` (never concatenation), is declared `SET search_path = pg_catalog, finance`, and is **not** `SECURITY DEFINER`; the trigger is `CONSTRAINT TRIGGER ... AFTER INSERT OR UPDATE OF quantity, ended_at ... DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.ended_at IS NULL)` (ending a share cannot raise the sum). Kept on every use (Database Architect, answer to D15.12 item 1): cheap (≤ 20 rows per source) and the last line against a bug in the write by difference. Built once (B1 here), reused by the waiver's table.

**Shared code.** `finance/src/enterprise/value_objects/allocation.rs`: `AllocationLine { target_id, quantity }`, `Allocations<T>` with `replace(lines, source_quantity) -> AllocationDiff { kept, ended, created }` (the sum check, the merge of duplicate targets, positions), pure and unit-tested; `infra/database/allocations.rs`: the write-by-difference and the sum query, parameterized by a `const` table description. Each use adds only its target checks and what a share generates (titles, commissions, fees).

**Migration and export, per use:** a backfill from the mirror column with a `DO` check of counts and sums; the export file `financeiro/alocacoes_[de_<finalidade>_]das_<fonte>.csv` (the table's name in pt-BR: `alocacoes_das_vendas.csv`, `alocacoes_de_isencao_das_retiradas.csv`) with every column; widening a shared `CHECK` (`titles_origin_check`, `commissions_origin_check`) is done by content and accepts the base set with or without the other use's value (D3 R2 step 2), so neither ADR's migration depends on the other's order; purge order: after whatever references the share (titles by origin, commissions, offsets), before the source.

### D1. A table of allocations, not a column on the item

`finance.sale_allocations` (a child of the `Sale` aggregate, saved under `sales.version`), the first use of D0:

```sql
-- added by content, as 20261110140000 (a key over the primary key rejects no row)
ALTER TABLE finance.sales     ADD CONSTRAINT sales_id_company_key     UNIQUE (id, company_id);
ALTER TABLE finance.contracts ADD CONSTRAINT contracts_id_company_key UNIQUE (id, company_id);

CREATE TABLE finance.sale_allocations (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  sale_id     UUID NOT NULL,
  contract_id UUID NOT NULL,
  quantity    BIGINT NOT NULL,                               -- grams
  created_at  TIMESTAMPTZ NOT NULL,
  position    SMALLINT NOT NULL,
  created_by  UUID,                                          -- actor; NULL for the backfill
  ended_at    TIMESTAMPTZ,
  ended_by    UUID,
  end_reason  TEXT,
  correction_note TEXT,                                      -- the user's reason on a correction
  CONSTRAINT sale_allocations_sale_fkey FOREIGN KEY (sale_id, company_id)
    REFERENCES finance.sales (id, company_id),
  CONSTRAINT sale_allocations_contract_fkey FOREIGN KEY (contract_id, company_id)
    REFERENCES finance.contracts (id, company_id),
  CONSTRAINT sale_allocations_id_sale_key UNIQUE (id, sale_id),
  CONSTRAINT sale_allocations_quantity_check CHECK (quantity > 0),
  CONSTRAINT sale_allocations_position_check CHECK (position > 0),
  CONSTRAINT sale_allocations_end_reason_check CHECK (end_reason IN ('replaced', 'corrected')),
  CONSTRAINT sale_allocations_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL)),
  CONSTRAINT sale_allocations_note_check CHECK (correction_note IS NULL OR end_reason = 'corrected'),
  CONSTRAINT sale_allocations_note_length_check CHECK (char_length(correction_note) <= 500)
);
CREATE UNIQUE INDEX sale_allocations_active_key
  ON finance.sale_allocations (sale_id, contract_id) WHERE ended_at IS NULL;
CREATE UNIQUE INDEX sale_allocations_position_key
  ON finance.sale_allocations (sale_id, position) WHERE ended_at IS NULL;
CREATE INDEX sale_allocations_contract_idx
  ON finance.sale_allocations (contract_id) WHERE ended_at IS NULL;
CREATE INDEX sale_allocations_company_idx ON finance.sale_allocations (company_id, sale_id);
ALTER TABLE finance.sale_items ADD COLUMN allocation_id UUID,
  ADD CONSTRAINT sale_items_allocation_fkey FOREIGN KEY (allocation_id, sale_id)
    REFERENCES finance.sale_allocations (id, sale_id);
CREATE INDEX sale_items_allocation_idx ON finance.sale_items (allocation_id) WHERE allocation_id IS NOT NULL;
ALTER TABLE finance.offsets ADD COLUMN allocation_id UUID,
  ADD CONSTRAINT offsets_allocation_fkey FOREIGN KEY (allocation_id, sale_id)
    REFERENCES finance.sale_allocations (id, sale_id);
-- then the shared guard: CREATE CONSTRAINT TRIGGER sale_allocations_within_sale ... (D0)
```

- Why a table: the allocation is what a receivable and a commission point to (`origin_id`), what a contract sums, and what a correction ends; an item is a pricing slice (a `ToBeFixed` allocation has several items, one per fixation). Items belong to one allocation (`allocation_id`) or to the remainder (`NULL`).
- **Quantity in grams** (`BIGINT`), like every finance quantity; the screen types kg or sacas and converts.
- **Never deleted, only ended** (`ended_at`): the contract's delivered history and the audit stay reconstructible, and a correction (point 10) is visible. Active = `ended_at IS NULL`. One active allocation per (sale, contract): a request naming one contract on two lines is refused (422 `invalid` on the second line's `allocations[i].contract_id`; Amendment 2026-12-12, ADR 0041 §6c revision 7; it was "merged by the domain" before).
- **Company isolation is a database fact:** composite FKs `(sale_id, company_id)` and `(contract_id, company_id)` (D0), so an allocation cannot join a sale and a contract of different companies; `company_id` is still copied from the sale by the aggregate and filtered by every query, and the repository tests cover another company's contract (404 `not_found`). The items' and offsets' `(allocation_id, sale_id)` FK keeps an item or an offset from pointing at another sale's allocation. `sales_id_company_key` and `contracts_id_company_key` are added by content (a `DO` reads `pg_constraint` and adds them only when missing), as `20261110140000`; they cannot fail and are not a narrowing change (Database Architect S4).
- `sales`, `sale_items` and `offsets` are not among the large tables named in production-data, and `sale_allocations` is new: columns, FKs and indexes are created in the same migration, under `SET LOCAL lock_timeout = '5s'`, without `CONCURRENTLY` (accepted by the Database Architect, N6).

### D2. The invariants and their checks

Domain (`Sale::set_allocations`), validated as one unit, the whole list replacing the active one:

1. `Σ quantity ≤ sale.quantity` (`allocation_exceeds_sale`, "A soma das alocações passa do peso do ticket."); the remainder `unallocated_quantity = quantity − Σ` is answered and filterable (`GET /sales?unallocated=true`).
2. Each contract: of the company, kind `Sale`, the sale's product and harvest, not closed, and the sale's buyer is its principal or an additional buyer (`check_sale_contract`, today's codes `contract_mismatch`, `contract_harvest_mismatch`, `contract_closed`). An allocation kept unchanged on a contract closed since is not re-checked for `contract_closed`.
3. A sale of `movement_kind = 'transfer'` (to a producer, priced at the lousa) takes no allocation (`invalid`).
4. At most 20 allocations per sale (`invalid`; decided, spec Q15).
5. A buyer change on a sale with allocations re-checks every allocated contract (`contract_mismatch`).

**Concurrency** (D0's, with the contract `version` bump). All writes go through the `Sale` aggregate under its `version` (optimistic, 409 `conflict`), so two requests cannot both pass the sum check. Each allocated contract, old and new, is added to `touched_contracts` (its `version` bumped by CAS in the same transaction, as `sale update` does today, D0 form (a)), so a contract `update` of quantity or terms, or another sale's allocation to it, racing this one fails with 409 instead of reading a stale `delivered`. Contracts are touched sorted by `id`, before the sale row (D0 lock order). **Database guard:** D0's shared `finance.check_allocations_within_source()` as a `CONSTRAINT TRIGGER ... DEFERRABLE INITIALLY DEFERRED` on `sale_allocations` (insert, update of `quantity`/`ended_at`), arguments `('sales', 'sale_id', 'quantity')`. It is the codebase's second trigger family (after payroll's); dropping it would drop it for every use of D0, so it is the Database Architect's call for the pattern, not per table.

The contract's own quantity is **not** a hard limit (an over-delivered contract shows `delivered > quantity`). **Decided (Q-4 (c)):** an allocation that takes the contract past its quantity (Σ delivered of the contract with this allocation > `quantity`) is refused with 422 `allocation_over_contract` ("Esta alocação passa a quantidade do contrato {número} em {kg} kg ({sacas} sc). Confirme para lançar assim.", details per contract) unless the request carries `confirm_over_contract: true`; the allocation is then saved and answered with `over_contract: true`, shown as "Acima do contrato". The check sums Σ active allocation `quantity` of the contract's sales not `canceled` (equal to Σ its items by D0 invariant 8), read after the contract's `version`; the version CAS at commit (D0 form (a)) makes it exact: a concurrent allocation to the same contract bumped the version, so one of the two answers 409.

### D3. Migration of existing data (expand, switch, contract)

**R1 (expand; behaviour unchanged).** Migration `20261201100000_add_sale_allocations.up.sql`:

1. `SET LOCAL lock_timeout = '5s'`; create the table, the indexes, the columns `sale_items.allocation_id` and `offsets.allocation_id`.
2. Backfill: one allocation per sale with `contract_id IS NOT NULL`, **for the sale's full quantity**, `id = gen_random_uuid()` (uuid v4 is fine for a backfill; new rows are v7), `company_id`, `created_at = sales.created_at`, `created_by NULL`, `position 1`, active for every status (D0 invariant 3: `canceled` sales stay out of `delivered` by the status filter, as today; `reverted` ones count, as today).
3. `UPDATE sale_items SET allocation_id` = the sale's allocation, for every item of those sales; `UPDATE offsets SET allocation_id` only for the offsets of the sale's contract (`a.sale_id = o.sale_id AND a.contract_id = o.contract_id AND a.company_id = o.company_id`); an offset of another contract stays `NULL`, and the `DO` block checks that an offset has `allocation_id` exactly when its contract is the sale's (Delta 6).
4. `DO` block: the number of sales with a contract = the number of allocations; Σ `sales.quantity` = Σ `sale_allocations.quantity` per contract; every item of an allocated sale has `allocation_id`; per contract, the delivered sum through allocations equals the delivered sum through `sales.contract_id` (the exact `totals` query, both ways). Any difference raises, nothing changes.

R1 code: the `Sale` aggregate loads and saves allocations and **dual-writes**: every path that sets `sales.contract_id` also writes the single full allocation (and items' `allocation_id`), and every path that changes or **clears** it (`PATCH` of `contract_id` or `price_per_sack`, a typed price) ends the old allocation (`replaced`); a cancel or a reversal does not clear `contract_id` and ends nothing (D0 invariant 3: the sale's status filters). Reads still use `contract_id`. A release still running R0 code against the R1 schema during the deploy may change or clear `contract_id` of a `Pending` sale without touching its allocation, or rewrite its items (`DELETE` + `INSERT`, `unit_of_work.rs:1587`) with `allocation_id` NULL; nothing is lost, and R2's step 1 reconciles it.

**R2 (switch reads, per-allocation titles and commissions, N allocations).** Migration:

1. **Reconcile** what an R0 instance wrote during the R1 deploy (Database Architect S5), in this order:
   - end (`replaced`, `ended_by NULL`) the active allocation whose `contract_id` differs from `sales.contract_id`, or whose sale now has `contract_id` NULL;
   - create the missing allocation (R1's backfill, idempotent) for a sale with `contract_id` and no active allocation;
   - set `allocation_id` on the items with `allocation_id` NULL of a sale with a single full active allocation, and on the offsets with `allocation_id` NULL of such a sale **only when the offset's `contract_id` and `company_id` equal the allocation's**, as R1's backfill (Delta 6; CR M1 = DBA L3); an offset of another contract stays `NULL`.
   Then the **exact equality** `DO` (first planned for R3): every non-null `sales.contract_id` equals the sale's single active full allocation, and every active allocation has `sales.contract_id` equal to its contract; every item of such a sale has `allocation_id`. Any difference raises.
2. **Widen the origin checks by content**, as `20261111190000`: read `pg_get_constraintdef` of `titles_origin_check` and of `commissions_origin_check` (a column check without a name in `20261017190000_add_brokerages.up.sql:24`, so Postgres named it so), accept the current set **with or without** the waiver's `'waiver_shortfall_charge'` (ADR 0034 D15), rename the old one, `ADD ... NOT VALID` the new one with `'sale_allocation'` added, drop the old; `VALIDATE CONSTRAINT` in a later migration of the same release. The down removes only `'sale_allocation'` and keeps the waiver's value if present. No order between the two ADRs' migrations.
3. **Re-point** the existing contract-sale receivables and commissions, only where the meaning is kept (Code Reviewer B2, Database Architect S7):
   - titles: `UPDATE finance.titles t SET origin = 'sale_allocation', origin_id = a.id FROM finance.sale_allocations a WHERE t.origin = 'sale' AND t.origin_id = a.sale_id AND t.company_id = a.company_id AND a.ended_at IS NULL AND t.deleted_at IS NULL`. A removed `sale` title may come from a contract the sale had before: it stays `sale`, as history.
   - commissions: the same, `AND c.company_id = a.company_id`, and only when the commission's brokerage is of the allocation's contract (`JOIN finance.brokerages b ON b.id = c.brokerage_id AND b.contract_id = a.contract_id`), whatever its status. A commission (usually `canceled`) of a contract the sale left stays `sale`.
   - one active allocation per sale at this point, so the map is 1:1. Amounts, debtors, due dates and settlements are untouched (reshape, not meaning).
   - `DO` block: count and Σ installment amounts of not removed `sale` + `sale_allocation` titles before and after are equal; no allocation has two not removed titles; no allocation has two commissions with `status <> 'canceled'` (as `commissions_origin_key`); the commissions left `sale` are counted per status and equal the expected (those whose brokerage's contract is not the sale's current one); no sale with a typed price lost its `sale` title.
4. `documents`/links and `fiscal` refer to titles by id, never by origin: unaffected (to confirm by `security-qa`/QA on `finance.document_links` and `fiscal.invoice_operations`).

R2 must not overlap an R1 instance (an R1 instance would look for `Sale(id)` titles that moved): deploy stop-then-start, which is how the manual deploy runs today. Risk R-2.

**R3 (contract; only with the user's explicit approval, a task of its own, at least one release after R2).** Drop `sales_price_check`, `sales_contract_idx`, then `sales.contract_id`, after the same exact-equality `DO` block as R2 step 1. See D5 and Q-7.

**Down migrations (development only; production rolls forward).** R1 down: refuses (`DO` raises) while any sale has more than one allocation, a partial one, or an ended one; otherwise drops the columns and the table. R2 down: refuses while any sale has more than one active allocation or a `sale_allocation` title/commission that does not map 1:1 to a sale; otherwise re-points them back to `sale` and restores the checks.

### D4. Reads switch to allocations

Every row of 1.b reads `sale_allocations` (active) instead of `sales.contract_id`. "Delivered" of a contract = Σ quantity of the items of its active allocations of sales not `canceled` (today's definition, per allocation). `unpriced_delivered` = the unpriced items of those allocations. The harvest position, totals and receiving capacity change only through the repository. Contract links (`ContractLink`) are untouched: coverage is contract-to-contract and never allocated sales; the sale side's margin price (`Fixed` price or fixations' average) does not depend on allocations. `margin_after_commission` reads the commissions, which become per allocation (D8).

### D5. `sales.contract_id`: keep as a mirror in R2, drop in R3 (decided, Q-7)

R2 writes `sales.contract_id` = the contract of the single active allocation **when it covers the whole quantity**, `NULL` otherwise; no code reads it. This keeps `vendas.csv`, any external report and the `contract_*` answer fields of today's screens coherent during the transition, and keeps `sales_price_check` true (a typed remainder price implies no full single allocation). It is a usecase write (audited with the allocations), not a migration rewrite. R3 drops it with the user's approval (production-data rule). Alternative rejected: stop writing it in R2 (it would go stale and contradict the allocations after a correction).

### D6. API

- `PUT /sales/{id}/allocations` (permission `sale:update`): body `{ version, allocations: [{ contract_id, quantity }], remainder_price_per_sack?, confirm_over_contract?, correction?: { note } }`. Replaces the active list atomically (by difference: unchanged `(contract_id, quantity)` lines keep their allocation id, title and commission; a changed quantity ends the allocation and creates a new one). Answers the sale. Errors: D2's, `title_has_settlements`, `sale_allocation_locked` (D7.f), 409 `conflict`.
- `PATCH /sales/{id}` keeps `contract_id` as "one allocation of the whole quantity", **only while the sale is `Pending`, as today** (`sale_not_pending` otherwise), so today's screen and the assistant (`finance_sale_update`, a generic `write` without enricher) keep working and can never remove and recreate receivables or commissions of a priced sale without the PUT's preview. Any change to a priced sale's allocations goes only through the PUT and `finance_sale_allocations_set` (Code Reviewer S1). ~~`price_per_sack` prices the remainder (Q-1).~~ *(Corrected by the Amendment 2026-12-12, §8.3: `price_per_sack` prices the **whole** sale at a typed price and ends every active allocation, as B4 builds it; the remainder alone is priced only by the PUT's `remainder_price_per_sack`. A PATCH that ends allocations needs `confirm_end_allocations: true` with the sale's `version`, and is refused `sale_split_locked` when a part has a settlement or a live note.)*
- The sale answer adds `allocations[]` (`id`, `contract_id`, `contract_number`, `contract_partner_name`, `contract_pricing`, `quantity`, `value`, `unpriced_quantity`, `title_*`, `commission` gated by `commission:read`) and `unallocated_quantity`; `GET /sales` takes `unallocated=true` (never a sale to a producer, Amendment 2026-12-12) and `movement_kind` (§8.2), and `contract_id` matches any active allocation.
- From the contract screen ("Dividir ticket") the same PUT is used on the chosen sale; no contract-side write route.

### D7. Receivables when one sale feeds several contracts (question 3)

**a. One receivable per allocation.** A `Fixed` allocation, once the sale has a buyer, generates its own receivable: origin `SaleAllocation(id)` (new `TitleOrigin`, origin `'sale_allocation'`), debtor the sale's buyer, amount = the allocation's quantity at that contract's price, **due by that allocation's contract** (`Term`: `payment_due_on` or `sold_on + payment_term_days`; `OnDelivery`: `sold_on`), described `Venda de {product} em {dd/mm/aaaa} · contrato {número}`, category `GrainSale`. Two contracts with different price, due date and terms give two receivables, each with its own schedule. The `(origin, origin_id)` uniqueness holds (one per allocation).

**b. `ToBeFixed` allocation.** No receivable of its own, as today: its items take quantity from **that contract's** fixations (oldest first) and their values join the fixations' receivables (due by the fixation). What no fixation covers stays an unpriced item of that allocation; a later fixation prices it (`awaiting_fixation` per allocation).

**c. The unallocated remainder.** Decided (Q-1 (a)): **no receivable until it is allocated or priced**. The user may give the remainder a typed price (`remainder_price_per_sack`, "venda avulsa"), which makes one item and one receivable with origin `Sale(id)`, due on `sold_on`, as a typed-price sale today. A remainder without a price leaves the sale `Pending`.

**d. Sale status.** `Priced` when it has a buyer and every gram is priced (each allocation priced or covered by fixations, and the remainder zero or typed-priced); otherwise `Pending`, even if some allocation receivables already exist (precedent: a `ToBeFixed` sale partly fixed is `Pending` with values in fixation receivables). The NF-e needs a fully priced sale (`fiscal` reads `fully_priced`), so a ticket with an unpriced remainder cannot be invoiced: the screen says so. *(Delta 7: on the "Por ticket" basis only; on "Por sacas" a priced part is invoiced alone, §7.3.)*

**e. Withholdings / Funrural.** None on sales: withholdings exist only on purchases (`docs/withholdings.md`). Nothing changes. Barter offsets, see D9.

**f. Correction once invoiced or settled (point 10).** An allocation is **locked** when its receivable (or, for `ToBeFixed`, a fixation receivable its items feed, under the decided Q-9 (b) below) has a settlement or an offset (a barter compensation is a settlement of kind `offset`), or when the sale has an NF-e `processing` or `authorized` (read through a `finance` port on `fiscal`, D11). Rules of the PUT:

- No allocation touched by the change is locked: free replace (`end_reason 'replaced'`), titles of ended allocations removed, new ones generated, commissions moved (D8). Audited `finance.sale.allocations.set`, `subject_ids` = the sale's buyer and the principal and additional buyers of every contract touched (spec AC-26).
- A touched allocation is locked: the request must carry `correction: { note }` (else `sale_allocation_locked`, "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo."). Then:
  - a touched receivable **with settlements** is never edited: refused `title_has_settlements` with the existing reversal path (estorno of the settlement) as the way forward. Decided Q-2 (a). No silent re-point of money.
  - with an authorized note (decided Q-3 and Q-10 (a)): the new allocation titles keep the debtor the note re-pointed them to (ADR 0012 slice 2: the note's recipient, never the sale's buyer), and the recipient must be a buyer of every new contract (spec Q12, else `contract_mismatch`); allowed only when the sale's **total value does not change** (the note's total and duplicatas would disagree otherwise); a change of value is refused `sale_invoiced_value_change` ("A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor.") (decided, Q-3 (a)); and only when the set of installments `(due_on, amount)` of the sale's receivables (the `sale` and `sale_allocation` titles and the sale's shares of fixation receivables, as `find_sales` builds the note's duplicatas, D10) is the same before and after, compared as a multiset; otherwise refused `sale_invoiced_terms_change` (422, "A nota desta venda já foi autorizada: as parcelas não podem mudar. Cancele a nota ou faça a correção fiscal antes.") (decided, Q-10 (a)). Checked after the value check, both inside the transaction, after the locks of D0.
  - a `ToBeFixed` allocation whose items feed a fixation receivable with settlements (decided Q-9 (b), today's ticket-reversal rule, `docs/stock-and-pricing.md` step 5): the change is allowed while every fixation receivable it touches keeps an amount at or above its settled amount (settlements and offsets) after the change; refused `title_has_settlements` when one would fall below. **Locking the fixation receivables** (rev2 DBA M2): after D0's locks (targets by `id`, then the sale), the PUT takes `SELECT id FROM finance.titles WHERE company_id = $1 AND id = ANY($fixation_title_ids) ORDER BY id FOR UPDATE` on every fixation receivable the change touches, and sums their settlements and offsets **only after** that lock; a settlement registered meanwhile waits for it (the settlement path already locks its title `FOR UPDATE`, `document_repository.rs`), so the correction never lowers a title below what is paid. Global order: targets → sale → titles, the ticket reversal's. Test (Postgres): a correction and a settlement at once on the same fixation receivable, both orders. Such an allocation is locked: the request still needs `correction: { note }` (without it 422 `sale_allocation_locked`, spec AC-30) and is audited as `finance.sale.allocations.correct`; Q-9 (b) changes only what is refused after the note is given: the settlement alone never refuses it, only the fall below the settled amount does.
  - accepted: old allocations ended `corrected` with `correction_note`, their unsettled titles removed, new allocations and titles created, audited `finance.sale.allocations.correct` (before/after, note; `personal_fields` include `/correction/note`, a free text, as D15's `decision_note`; `subject_ids` as above), `ActionPerformed` per contract touched.
- A ticket's reversal (estorno do movimento) keeps today's rule per allocation: unsettled titles removed, settled ones stay and the sale is `Reverted`; the allocations stay as they are (D0 invariant 3), and the sale's status decides what the contract counts.

**g. Several buyers (ADR 0012 slice 2).** The re-point of the receivable's debtor to the note's recipient applies to **every** allocation receivable of the sale. The note's recipient must be accepted by every allocated contract: `find_sales.contract_buyer_ids` becomes the intersection (D10). `ToBeFixed` stays out of several buyers, unchanged.

### D8. Commission per allocation

A delivery is an allocation: `CommissionOrigin::SaleAllocation(id)` (`origin 'sale_allocation'`), `earned_on = sold_on`, quantity and gross value of the allocation; `PerSack` valued at once, `Percentage` when the allocation is priced. Ending an allocation (replace, correction, ticket reversal) undoes its commission by today's rule: `Canceled` and off the payable; refused `title_has_settlements` when the brokerage payable is settled (as "a pending sale moved off a brokered contract" today); on a ticket reversal with a settled payable it stays `Reverted`. Existing `sale` commissions are re-pointed in R2 (D3). A `Fixed` brokerage is unaffected.

### D9. Barter

The offset (ADR 0003) is planned on the receivable of the allocation to the barter contract only; `offsets.allocation_id` names it (backfilled in R1). A sale split between a barter contract and another offsets only the first part. An offset is a settlement of kind `offset` on the allocation's receivable, so a barter allocation with an offset is **locked** (D7.f) and the PUT, replace or correction, refuses to end it with `title_has_settlements` (`docs/contracts.md`: any change to an offset title answers so; decided Q-2: no silent re-point of money). Offsets are reversed automatically only by the **ticket reversal**, as today (Code Reviewer B3).

### D10. `fiscal` and the note

*(Delta 7: superseded in part. The user decided two bases on 2026-12-11, "Por ticket" (this section, unchanged) and "Por sacas" (one note per part); see §7.3 and ADR 0041 A3.1.)*

`fiscal` keeps one note per sale, that is, **one NF-e per ticket** (decided 2026-12-01, spec Q13, **revisitable**: the user takes it to the accountant; a note per allocation would be a later ADR, the allocations already carry what it needs). The note's recipient must be a buyer of **every** allocated contract (spec Q12). `find_sales` returns the sale's items (one per allocation price, already the case for `ToBeFixed`), its installments from all of the sale's receivables (`sale` + `sale_allocation` + fixation shares), and `contract_buyer_ids` as the intersection of the allocated contracts' buyers. A note with two items of the same product at two prices is valid NF-e; `fiscal` is asked to confirm its item builder (risk R-4).

### D11. Port "is this sale invoiced"

*(Delta 7: the port answers per part, `sale_notes`, §7.4; the `sale_changed` check stays and moves to FX1, closed by the shared `sale_notes` advisory key held by both the PUT and the issue, §7.4 revision 2.)*

`FiscalNoteReader` gains `locked_sale_notes(company_id, sale_ids) -> HashMap<Uuid, NoteState>` with the sales that have a note `processing` or `authorized` (not canceled, not rejected), implemented in `app` from `fiscal.issued_invoices` (`status`, unique `sale_id` among `processing`/`authorized`). A note `processing` locks like an authorized one (Code Reviewer S3: a note built before the PUT and authorized after it would carry the old values). The remaining window (the issue starts between the PUT's read and its commit) is closed on the `fiscal` side: the issue records the sale's `version` when it builds the note and, when it moves the note to `processing`, re-reads the sale and refuses (`sale_changed`, "A venda mudou enquanto a nota era montada. Monte a nota de novo.") if the version differs. That `fiscal` change is part of B5 (`Integration`, since it touches `fiscal` and `app`).

### D12. Assistant (MCP)

`finance_sale_allocations_set` is added to `assistant-operations.txt` as `write` (generic preview/apply from `openapi.json`), with an enricher in `backend/mcp/src/enrichers.rs` that reads `GET /sales/{id}` (binding its `version`) and shows: "Venda do ticket {código} ({sacas} sc): contrato {nº} → {sacas} sc a R$ {preço}; …; sem contrato: {sacas} sc", the receivables created or removed, the commissions undone, and, for a correction, "Correção: a alocação já tinha nota ou recebimento. Motivo: {nota}." A correction is `write_s` (alone in its batch) while it touches a locked allocation; the enricher detects it from the read. `finance_sale_update` keeps working (single allocation).

## 3. Slices (each at most 1 day, Full track)

| # | Who | What | Depends |
|---|---|---|---|
| S0 | `product-owner` | spec `docs/product/features/sale-allocations.md` with ACs from the request's 10 points and this ADR; writes the answered Qs into the module docs | answered 2026-12-01 (spec on `agent/alpo`) |
| S0-D | `ux-ui-designer` | split editor on the sale, "Dividir ticket" from the contract, sales list column/filter, title and commission origins | S0 |
| B1 | `backend-dev` | D0's shared code (`allocation.rs` value object, `infra/database/allocations.rs`, the trigger function, `commit` sorting `touched_contracts` by `id`, `40P01` → 409/retry; the sum-per-contract query is in B4, Delta 6) + R1 and the DB guard trigger `sale_allocations_within_sale` (with `sales_id_company_key`, `contracts_id_company_key`, composite FKs): migration + `DO` checks + down; `SaleAllocation` in the aggregate, load/save, dual-write; repository tests (backfill sums, isolation). No behaviour change | S0 |
| B2 | `backend-dev` | reads switch (all of 1.b: aggregate, totals, in_use, sale_buyers, sale filter, `of_contract`, `awaiting_fixation`, `awaiting_board_price`, `find_sales`, export, purge, fakes); answers `allocations[]`, `unallocated_quantity`; offsets' composite FK `(sale_id, company_id)` → `sales` preceded by a `DO` check, with a clearer "empresa divergente" message in the offsets `DO`; `sale_allocations` in the purge counts and the export; the module doc's Tables section lists the table and the new columns (Delta 6) | B1 |
| B3 | `backend-dev` | R2 migration (origins re-point + checks); `TitleOrigin::SaleAllocation`, `CommissionOrigin::SaleAllocation`; `sale_title`, `undo_sale`, `FixationPool`, barter per allocation; title origin mapping | B2 |
| B4 | `backend-dev` | `SetSaleAllocationsUseCase`, `PUT /sales/{id}/allocations`, `PATCH` shortcut, remainder price, D2 validations, contract touches, the sum-per-contract query (D0's `infra/database/allocations.rs`), audit; OpenAPI | B3 |
| B5 | `backend-dev` | locks and correction (D7.f), `authorized_sale_notes` port + `app` adapter, errors, audit *(Delta 7: replaced by B5a, FX1 and FX3, §7.6)* | B4 |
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
- **R-6 Commissions already paid.** Ending an allocation with a settled brokerage payable is refused, which may block corrections; decided Q-5 (a), today's rule.
- **R-8 Two designs drifting.** ADR 0034 D15 (other architect) and this ADR share D0; any change to D0 is made in this ADR and re-checked by both owners.
- **R-9 Lock order.** N contracts per sale make deadlocks possible where one contract never could; D0 fixes the order (targets by `id` → source), B1 sorts `touched_contracts`, and `40P01` maps to 409/retry, with concurrent tests.
- **R-10 Two ADRs widening the same checks.** Mitigated by widening by content with or without the other's value (D3 R2 step 2).
- **R-7 Scope.** 10 user points, ~6 backend + 3 frontend days plus QA rounds; R3 later.

## 5. Decisions of the user (2026-12-01, America/Sao_Paulo)

Source: `docs/delivery/decisions.md` on `origin/agent/delivery` @ `004d94f1`, entries "2026-12-01 12:12" (answers to the spec's questions 1-16, "accepted as recommended (1-15)") and "12:13" (backlog item #121, this ADR is 0037). The spec is `docs/product/features/sale-allocations.md` on `agent/alpo`; its numbers are written "spec Qn" here.

### 5.a This ADR's questions: all decided as recommended

| Q | Decided | Where |
|---|---|---|
| Q-1 Unallocated remainder | (a) no receivable until allocated or priced by hand ("venda avulsa"); a ticket with an unpriced part cannot be invoiced (spec Q1) | D7.c, D7.d |
| Q-2 Correction on a settled receivable | (a) refused until the settlement is reversed (estorno) (spec Q2) | D7.f |
| Q-3 Correction after an authorized NF-e | (a) only when the sale's total value does not change (spec Q3) | D7.f |
| Q-4 Over the contract's quantity | (c) warn, confirm, mark "Acima do contrato" (spec Q4) | D2 |
| Q-5 Commission already paid | (a) refuse moving the allocation, today's rule (spec Q5) | D8, R-6 |
| Q-6 Priced, no note, no settlement | yes: allocations change freely; titles and commissions redone, audited (spec Q6) | D7.f |
| Q-7 `sales.contract_id` | kept as a mirror; dropped in a later release (R3) only with the user's explicit OK at that time (spec Q7) | D5, D3 R3 |
| Q-8 Receivable description | `Venda de {produto} em {dd/mm/aaaa} · contrato {número}` (spec Q11) | D7.a |

### 5.b The spec's other answers that bind this ADR

- **Permission** (spec Q8): `sale:update` for the PUT, the PATCH shortcut and the MCP operation (D6, D12).
- **Units** (spec Q9): the screens show kg with sacas beside; the API stays in grams (D1).
- **"Dividir ticket" from the contract** (spec Q10) edits an existing sale through the same PUT; it never creates a sale (D6).
- **NF-e recipient** (spec Q12): only a CNPJ that is a buyer (principal or additional) of every contract of the sale (D7.g, D10).
- **One NF-e per ticket** (spec Q13): for now, **revisitable**; the user takes it to the accountant (D10).
- **A sale to a producer** (lousa price, `movement_kind = 'transfer'`) is never allocated (spec Q14; D2.3).
- **At most 20 allocations per sale** (spec Q15; D2.4).

### 5.c Acceptance cases (spec Q16)

Both are tests of B4 (use case and route) and B6 (end to end), with the remainder 0 and each contract's `delivered` up by exactly its allocation:

| Ticket | Allocations (kg → grams) | Total |
|---|---|---|
| 876 | 008/2026: 8,640.0 kg = 8,640,000 g (144.00 sc) · 009/2026: 9,279.6 kg = 9,279,600 g (154.66 sc) · 010/2026: 35,760.4 kg = 35,760,400 g (596.01 sc) | 53,680.0 kg = 53,680,000 g |
| 832 | 007/2026: 19,819.8 kg = 19,819,800 g (330.33 sc) · 008/2026: 58,900.2 kg = 58,900,200 g (981.67 sc) | 78,720.0 kg = 78,720,000 g |

Contract 008/2026 appears in both tickets: its `delivered` grows by 67,540.2 kg (67,540,200 g) from the two. Sacas are shown rounded to 2 places; values are computed from grams (`grams × price_per_sack / 60,000`, rounded once per allocation).

### 5.d Questions from review round 1 (decided 2026-12-01 17:40)

- **Q-9 `ToBeFixed` allocation and a fixation receivable with a settlement.** A fixation's receivable is shared by every sale its fixation priced; any settlement on it (even paid for another ticket) would lock this allocation for good under D7.f. (a) Strict: locked while the fixation receivable has any settlement. (b) As today's ticket reversal: the change is allowed while the fixation receivable stays at or above what was settled on it, and refused (`title_has_settlements`) when it would fall below. **Decided: (b)** (user, 2026-12-01 17:40), the rule the ticket reversal already follows (`docs/stock-and-pricing.md`, step 5). Folded in D7.f; B5 builds (b).
- **Q-10 Correction after an authorized NF-e (beyond Q-3).** Q-3 allows a correction when the total value does not change; but the recreated receivables follow the new contract's due date and terms, so the note's duplicatas (due date, amount) would no longer match the receivables. (a) Also require that the set of installments `(due date, amount)` of the sale's receivables does not change, else refuse with `sale_invoiced_terms_change` ("A nota desta venda já foi autorizada: as parcelas não podem mudar. Cancele a nota ou faça a correção fiscal antes."). (b) Allow it and let the receivables differ from the note's duplicatas. **Decided: (a)** (user, 2026-12-01 17:40), message as proposed. Folded in D7.f; B5 builds it.

## 6. An outbound load from a PRODUCER's balance delivered to the buyer of a company sale contract (decided 2026-12-01 17:40)

**Decided (user, 2026-12-01 17:40, `docs/delivery/decisions.md` A).**

- **QP-1: neither 015 nor 006 is option (a).** Contract 015 (Hiperagro) is Marco's own sale: Marco, a sócio, sold directly to Hiperagro; the grain was stored at the cerealista, no fee was charged to him as a partner, and the company neither bought nor sold it. Contract 006 (Cevamix) is a sale in Marco Filho's name (contract and invoice) with the cerealista's money. In both cases the tickets stay the producer's withdrawals and are **not converted**, and the contracts must stop counting as company sale contracts. How to retire them and how to link the withdrawals to the buyer and record Marco Filho's settlement with the cerealista: **ADR 0038** (proposal, not decided). Nothing of this ADR's allocation code is used for them.
- **Option (a) stays for future cases** where the company really buys from the producer and sells to the buyer. Its questions, which apply only to (a) cases, are decided as recommended:
  - **QP-2:** the price is chosen at conversion as for any purchase (lousa plus adicional, or the producer's purchase contract).
  - **QP-3:** no withdrawal fee on a converted load (it is a purchase); any discount goes into the purchase price. **Addition:** the drying and cleaning fees already charged at receipt are neither refunded nor charged again by the conversion.
  - **QP-4:** the company issues the NF-e to the buyer. Direct sale vs venda à ordem goes to the accountant (accountant list item 2, with spec Q13 as item 1).
  - **QP-5:** past (a) loads are converted one by one by the conversion usecase, after checking the withdrawal fee was not paid. 015 and 006 are not such loads.
  - **QP-6:** until it is built, clerks register the purchase before weighing and post such tickets out of the company's stock (no code).
- Option (a) is not built by this ADR's slices; it gets its own slice (the conversion usecase and the `inventory` movements) when the first real (a) case needs it.

The analysis below is the one the user answered, kept as written.


**The case (user, 2026-12-01).** Some outbound tickets take grain out of a **producer's** balance (not the company's stock) and the truck goes to the buyer of one of the **company's** sale contracts (examples given: contract 015, buyer Hiperagro; contract 006, buyer Cevamix). Today such a ticket's `Exit` is on a producer's balance, so `finance` makes a `Withdrawal` (the producer takes his own grain and pays the drying and cleaning fee, or the fee is waived by a service contract) and **no `Sale`**: nothing can be allocated, the contract's `delivered` does not move, no receivable from the buyer exists, and nothing is owed to the producer. The user asked for options before anything is built. The contracts 015 and 006 were not read: the read through the SCVC assistant was not permitted in this session, and production is not queried; nothing below depends on their data.

**What the current docs say.**

- `docs/purchases-sales-withdrawals.md` and `docs/stock-and-pricing.md` (Applying a movement, step 4): an `Exit` on a producer's balance is a `Withdrawal`, always; a `Sale` comes only from an `Exit` on the company's stock or a `Transfer` with purpose `Sale`. Sales and withdrawals are never created through the API; they follow the stock. A purchase is registered in one step (`POST /purchases`) and moves the grain producer → company with a `Purchase` transfer; it may take the producer's balance below zero with a confirmation (ADR 0013).
- `docs/contracts.md`: a contract's `delivered` is the quantity of the purchases or **sales** allocated to it. Nothing else counts.
- `docs/partner-contracts.md` and ADR 0019: the nearest precedent. A sócio's sale of his own grain to a buyer, **in his own name**, is a partner contract: withdrawals are linked to it, its `delivered` sums them, and it creates no title, commission or company figure. It exists precisely because such a sale is **not** a company contract. ADR 0019 fact 1: a withdrawal's status cannot tell "fee canceled, the grain left" from "movement reversed", so links are removed on reversal (`StockDirectory::is_reversed`) instead of filtered by status.
- `docs/service-contracts.md` and ADR 0034 D15: a withdrawal's fee may be waived by service contracts (`withdrawal_waiver_allocations`, D0 of this ADR).
- `fiscal/docs/pending.md`: the return of stored grain on a withdrawal (nota de retorno de depósito) is not built; CFOPs and taxes depend on the accountant.

### Option (a): back-to-back, the load becomes a purchase from the producer and a sale to the buyer

The company buys the grain from the producer and sells it to the buyer in the same load. A finance usecase on the withdrawal ("Converter em compra e venda"): the withdrawal is canceled (its fee title removed, refused with `title_has_settlements` if paid), a `Purchase` from the producer is registered for the load's quantity (price by the user: lousa plus adicional, or the producer's purchase contract), and a `Sale` to the buyer is created for the same quantity and harvest, linked to the same movement, which is then allocated to the company contract by D6. The `inventory` side has to give the same net effect as "the company bought it, then it left the company's stock" (a `Purchase` transfer producer → company and the exit re-owned to the company, or equivalent); the exact movements are for the `inventory` owner to design and are the main technical unknown of this option.

- **Company stock:** in and out the same quantity, net 0; the history shows the purchase and the sale.
- **Producer's balance:** down by the load, as today (the exit becomes the purchase).
- **Withdrawal fee:** none; the withdrawal is canceled (a purchase carries no drying fee today; whether the company deducts one from the price is the user's price choice).
- **Contract delivered:** yes, through the sale's allocation, with every rule of this ADR (locks, correction, "Acima do contrato").
- **Receivable from the buyer:** yes, per allocation at the contract's price (D7).
- **Payable to the producer:** yes, the purchase's payable, with its withholdings (Funrural) as any purchase.
- **NF-e:** the company issues the sale's NF-e to the buyer (it owns the grain at that moment); the producer's note of sale to the company (nota do produtor / contranota) is outside the system as today. Whether the accountant wants a "venda à ordem" or a direct sale is the accountant's call.
- **Commission:** the sale contract's broker earns per allocation (D8); a broker on the producer's purchase contract earns on the purchase as today.
- **Docs:** fits every current rule (it is a purchase plus a sale); only the conversion usecase and the `inventory` movements are new.
- **Today, without code:** a load can already be done this way if the purchase is registered **before** the ticket and the ticket goes out of the company's stock. Past loads (015, 006) need the conversion.

### Option (b): allocate the producer's withdrawal to the company sale contract (D0 pattern)

A new D0 use, `finance.withdrawal_sale_allocations` (`withdrawal_id`, `contract_id`, `quantity`, ...; D0 naming: a withdrawal has two kinds of allocations, waiver and sale), counted in the contract's `delivered` beside the sale allocations.

- **Company stock:** unchanged (the grain never was the company's).
- **Producer's balance:** down by the load, as today.
- **Withdrawal fee:** charged as today (or waived by a service contract); the producer pays to take grain that the company then bills to its buyer.
- **Contract delivered:** yes, but from a load the company never owned: the harvest position's `to_deliver` falls without company stock moving, and the contract totals mix company and producer grain.
- **Receivable from the buyer:** a new origin (`WithdrawalAllocation`) at the contract's price, due by the contract.
- **Payable to the producer:** **none by itself**: the company is paid for the producer's grain and owes him nothing in the system; the payable has to be typed by hand (or a purchase added, which is option (a) in pieces).
- **NF-e:** the company would invoice grain that never entered its stock; no fiscal flow covers it today (accountant).
- **Commission:** per allocation, as D8.
- **Docs:** contradicts `docs/contracts.md` (delivered = purchases or sales) and the line between company contracts and partner contracts (ADR 0019); and it breaks D0 invariant 3 for this use: a withdrawal's status cannot say "reversed" (ADR 0019 fact 1), so reversals would have to end these allocations, as partner contracts do.

### Option (c): a manual "delivery by a third party" record on the contract

A record on the sale contract (date, quantity, producer, optional ticket, note, who) that counts in `delivered`, and optionally generates the receivable at the contract's price.

- **Company stock:** unchanged.
- **Producer's balance:** down by the withdrawal, which stays as today (fee charged or waived).
- **Withdrawal fee:** as today.
- **Contract delivered:** yes, by hand; nothing links it to the ticket, so a reversed or reposted ticket leaves the record wrong, and the same load can be typed twice.
- **Receivable from the buyer:** by hand or generated per record.
- **Payable to the producer:** by hand (manual title).
- **NF-e:** outside the system, or the company issues a manual note.
- **Commission:** needs its own origin, or none.
- **Docs:** a new kind of delivery; the lightest to build (about 1-2 days), the weakest in consistency.

### Recommendation

**(a) back-to-back**, if what happens in reality is that the company pays the producer and invoices the buyer: it is the only option where stock, the producer's payable (with Funrural), the buyer's receivable, the contract's delivered, the commission and the NF-e all agree, and it reuses everything of this ADR. As a process, until it is built: register the purchase before weighing and post the ticket out of the company's stock. If instead the **producer** sells in his own name and is paid by the buyer, the company contract is the wrong place: that is a partner-contract-like case (ADR 0019) and none of (a)-(c) applies. (b) is not recommended (no payable, fiscal gap, a second meaning of "delivered"); (c) only as a stopgap.

### Questions for the user (answered 2026-12-01 17:40, see the top of this section)

- **QP-1** In these loads (e.g. 015 Hiperagro, 006 Cevamix), who sells to the buyer: (a) the company, which pays the producer for the grain, or (b) the producer, in his own name, the company only storing and loading it? **Recommendation:** if (a), option (a); if (b), a partner-contract-like flow, not a company contract.
- **QP-2** At what price does the company pay the producer: the lousa of the load's day plus adicional, his purchase contract, or a price typed each time? **Recommendation:** as any purchase (lousa plus adicional, or his purchase contract), chosen at conversion.
- **QP-3** Is the drying and cleaning fee charged on these loads? **Recommendation:** no (it is a purchase, not a withdrawal); any discount goes into the purchase price.
- **QP-4** Who issues the NF-e to the buyer, and which kind (venda direta, venda à ordem)? **Recommendation:** the company, as for any sale; confirm with the accountant together with spec Q13.
- **QP-5** The loads already made (015, 006 and others): convert them, or only from now on? **Recommendation:** convert them, one by one, by the conversion usecase, after checking that the withdrawal fee was not paid.
- **QP-6** Until it is built, may the clerks register the purchase before weighing and post such tickets out of the company's stock? **Recommendation:** yes; it needs no code.

## 7. Delta 7 (2026-12-11): part 2 with the user's decisions of 2026-12-11

**Source:** the user, 2026-12-11 (`docs/delivery/decisions.md`), as written by the PO in `docs/product/features/sale-allocations.md` (`agent/po-socio` @ `977a91a0`): AC-27a (suggestion in contract order), AC-27b ("Contrato completo"), AC-11 kept (#127 Q-14), AC-8 and AC-21 to AC-21c (the note basis per part), AC-34 (no Marco Filho settlement). The rules shared with the purchase side (#130) are designed once in **ADR 0041 Part A**; this section applies them to the `Sale` aggregate. Nothing here changes B1 (on `main`) or the R1/R2/R3 migrations of D3.

### 7.1 The suggestion (AC-27a)

- `GET /sales/{id}/allocation-suggestion` (owner, or `sale:read` **and** `contract:read`, user 2026-12-12, §8.1; read-only): `candidates` and `lines` from ADR 0041 A1's `fill_in_order`, for the sale's quantity. Candidates: open, not removed sale contracts of the sale's product and harvest of which the sale's buyer is a buyer (`Contract::is_buyer`), ordered by `delivery_from`, `created_at`, `id`; each with `remaining = max(quantity − delivered_without_this_sale, 0)`, `complete`, `over_delivered`. The sale's own active allocations are left out of `delivered`, so reopening the editor suggests what was saved. A sale to a producer (`movement_kind = 'transfer'`, D2.3) answers no candidates.
- Used by the split editor (F1) and "Dividir ticket" (F2) to prefill; nothing is saved by it (the PUT of D6 is unchanged). The excess of a line above its contract (AC-11) is moved by the frontend to the next contract of `candidates`.
- Built in **B4** (the function's first user; the purchase side reuses it).

### 7.2 "Contrato completo" and "Acima do contrato" (AC-27b, AC-11)

ADR 0041 A2: `complete` and `over_delivered` answered by every contract (both kinds), derived from `delivered`, never stored; `GET /contracts` and the totals take `complete=`, filtered in SQL before pagination (ADR 0041 A2's correlated sum). D2's `allocation_over_contract` / `confirm_over_contract` is unchanged and is the only way a "Contrato completo" contract receives more. Built in **B2** (the read switch already touches `delivered`).

### 7.3 The note basis (AC-8, AC-21 to AC-21b; spec F-1)

ADR 0041 A3 and A3.1. A sale's parts are its active allocations (keyed by **contract**) and its priced remainder (no contract). "Por ticket" is D10 as written (one note, whole sale fully priced, recipient a buyer of every allocated contract). "Por sacas" is one note per part: the part fully priced, the recipient a buyer of that part's contract (the sale's buyer for the remainder), items and duplicatas of that part only (`FinanceDirectory.sale_part`). One basis per sale, set by the first live note, free when none is live. D7.d's "a ticket with an unpriced part cannot be invoiced" holds for "Por ticket" only. D7.g (ADR 0012 slice 2): a "Por sacas" note's recipient re-points only that part's receivable.

The sale answer adds, per allocation and for the remainder, `note: { invoice_id, number, basis, status } | null`, read through the port of §7.4; the contract screen's deliveries carry the same per allocation. Revision 4 (ADR 0041 §6a): the cover is answered with `sale:read` alone (number and basis only, nothing else of the note); each allocation also answers `locked: null | { reason: "settlement" | "note", title_id?, invoice_id? }` by §7.4's rule, and `sale_invoiced_value_change` carries `details.contract_id`.

### 7.4 Locks per part (AC-21c; spec F-2) — replaces D11's port and refines D7.f

- **Port:** `FiscalNoteReader.sale_notes(company_id, sale_ids) -> Vec<SaleNote { sale_id, invoice_id, number, basis, part_contract_id, status }>` (live notes: `processing` or `authorized`), implemented in `app` from a `fiscal` public query (FX1). It replaces D11's `locked_sale_notes` (never built).
- **Which allocations a note locks:** a live "Por ticket" note → every part of the sale; a live "Por sacas" note → only the part of its `part_contract_id` (or the remainder). A touched part that is covered needs `correction: { note }` (else `sale_allocation_locked`), as D7.f.
- **What a correction may change:** with "Por ticket", D7.f's checks on the whole sale (`sale_invoiced_value_change`, `sale_invoiced_terms_change`), unchanged. With "Por sacas", the same two checks **per covered part**: its value (Σ its items) and the multiset of its installments `(due_on, amount)` (its allocation receivable, or its items' shares of fixation receivables, or the remainder's `Sale(id)` title) must stay equal. A covered part whose contract disappears from the list or whose quantity changes changes its value, so moving quantity into or out of it is refused with `sale_invoiced_value_change` (AC-21c's "as AC-32 says"). Uncovered parts follow AC-29 to AC-31a.
- **Races (revision 2, Database Architect):** D11's `sale_changed` alone left a window: `fiscal` re-reads the sale `version` through its port on **another connection**, which cannot see an allocations PUT that has written but not committed, so a note could reach `processing` with the old values while the PUT commits the new ones. Closed by one advisory key shared by both modules, `shared_kernel::locks::sale_notes(company_id, sale_id)` = `'sale-notes:<company_id>:<sale_id>'` (ADR 0041 I-0), taken with `pg_advisory_xact_lock(hashtextextended($1, 0))` and held to commit:
  - **`finance`, B5a:** the allocations PUT takes it as the **first** statement of its commit transaction, **before** D0's locks (targets by `id` → sale → titles), and reads `sale_notes` only after it. Every other `finance` use case that changes a covered part's value or installments and checks D7.f takes it first too (one key per sale; the multi-sale paths, such as a fixation pricing several sales, take the keys sorted by `sale_id`). Global order: `sale_notes` keys → D0's.
  - **`fiscal`, FX1:** issue and retry take it before reading the sale's notes (ADR 0041 A3.1's exclusivity uses this key, no `fiscal`-only key) and hold it **from the re-read of the sale `version` through the commit that moves the note to `processing`**.
  - Either the PUT commits first (the issue waits on the key, then re-reads the new `version` and refuses `sale_changed`), or the issue's `processing` commits first (the PUT waits on the key, then reads the `processing` note and applies D7.f). Test (Postgres, B6 with both adapters): PUT × issue on one sale, both orders.

### 7.5 Titles' "sem nota fiscal"

`documents`' `missing_invoice` (`backend/crates/finance/docs/documents.md`) matches a title to its note by `fiscal_notes.operation = titles.origin`. After B3 a contract sale's receivable has origin `sale_allocation`, which no note's operation names: without a change every such receivable would read "sem nota fiscal" (a case of R-3). **B3:** a `sale_allocation` title is covered by an active issued note of its allocation's sale. **B5a:** exact per part, from `finance.fiscal_notes.sale_basis` / `sale_part_contract_id` (ADR 0041 M-P2, fed by the new `FiscalNoteChanged` fields): covered when a live note of the sale is "ticket", or "sacas" with `part_contract_id` = the allocation's contract. The remainder's `sale` title: a "ticket" note, or a "sacas" note with no part contract.

### 7.6 Slices of part 2 (supersedes the rows B4 to B6 and F1 to F3 of section 3 where they differ)

| # | Owner | What (added by Delta 7 in bold) | Depends |
|---|---|---|---|
| B2 | `backend-dev` Owns: finance | as section 3, **+ `allocations[].position`, `contract_price_per_sack`, `contract_status`, `over_contract` (ADR 0041 §6b)**, **+ `complete`, `over_delivered`, `complete` filter in SQL (§7.2, ADR 0041 A2)**; **the offsets FK `DO` skips `sale_id` NULL (§7.8)** | B1; **before ADR 0042 M1** |
| B3 | same | as section 3, **+ `missing_invoice` for `sale_allocation` titles (§7.5)**, **+ `allocations[].title_id`, `title_status`, `title_next_due_on`, `title_overdue` (ADR 0041 §6b)** | B2 |
| B4 | same | as section 3, **+ `fill_in_order` and `GET /sales/{id}/allocation-suggestion` (§7.1) with the `candidates[]` fields of ADR 0041 §6b (payment terms, `has_brokerage`, `has_barter`), and the PUT's error paths `allocations[i].<field>`, `title_has_settlements` with `error.title_id`, `allocation_over_contract` with `error.over_contract` and its message (ADR 0041 §6c)** | B3 |
| B5a | same | D7.f locks and correction **per part (§7.4)**, **the shared `sale_notes` key first in the PUT**, `FiscalNoteReader.sale_notes` (trait + fake), the allocations' `note` (with `sale:read`) **and `locked` (`settlement` / `note`), `remainder_note`, `details.contract_id` on `sale_invoiced_value_change` (ADR 0041 §6a, §6b)**, **M-P2** (ADR 0041), `missing_invoice` per part, errors, audit | B4, ADR 0041 I-0 |
| FX1 | `backend-dev` Owns: fiscal | **errors `sale_note_basis_conflict`, `sale_part_already_invoiced` (texts by the PO), M-F1, `basis`/`part` on issue, preview, retry, recipient per part, the shared `sale_notes` key held from the version re-read through the `processing` commit, `sale_changed` (D11), the interim `sale_already_invoiced` mapping, `FinanceDirectory.sale_part`, the event's fields, public query `sale_notes`** (ADR 0041 A3.1) | ADR 0041 I-0; runs in parallel with B2 to B5a |
| FX3 | same | **the index swap (A-1, approved by the user 2026-12-11), the release after FX1** | FX1 in production |
| B6 | `backend-dev` Integration | as section 3, **+ app adapters for `sale_notes` and `sale_part`** | B5a, FX1 |
| F1 | `frontend-dev` Owns: finance | as section 3, **+ prefill from the suggestion, "Contrato completo" in the contract list, "Passar o excedente para o próximo contrato"** | B4 (MSW), ADR 0041 D-1 |
| F2 | same | as section 3, **+ "Dividir ticket" from a contract: the saved lines plus this contract's line, no automatic suggestion for other contracts, a "Sugerir o resto" button (ADR 0041 §6a)**; contract badges | F1 |
| F3 | same | as section 3, **+ the note per part on the sale and contract screens** | B5a, F2 |
| FF1 | `frontend-dev` Owns: fiscal | **the issue dialog: basis and part, which parts are priced and which have notes** | FX1 (MSW), D-1 |

The purchase side's slices, and the order of the whole `finance` lane, are in ADR 0041 section 6.

### 7.7 Section 6 and ADR 0038

Section 6's reading of contract 006 ("Marco Filho's sale in his name with the cerealista's money", QP-1) is superseded by ADR 0038 Amendment 2026-12-11 (on `agent/adr0038-1211`): the Cevamix CTR2610 deal is Marco Filho's own, with no settlement with the cerealista; spec AC-34 removes the settlement title. Nothing of this ADR's slices touches 015 or 006. `fiscal` Pending 6 (c) still describes the withdrawn settlement: the PO updates it (#121 F-3).

### 7.8 Coordination with ADR 0042 (branch `agent/adr0042`)

ADR 0042's **M1** drops `NOT NULL` on `finance.offsets.sale_id` and `contract_id` and adds offsets that are not a barter's (a `purpose` column). This ADR's offset readers assume every offset is a barter offset with a sale:

- **B2 ships before M1** (B2 is in R2; M1 is a later release of ADR 0042). B2's `DO` check and composite FK `offsets (sale_id, company_id) → sales (id, company_id)` are still written to **skip rows with `sale_id` NULL** (the `DO` counts only `sale_id IS NOT NULL`; a composite FK with a NULL column is not checked by PostgreSQL, `MATCH SIMPLE`), so the FK stays valid when M1's rows arrive.
- **Once M1 exists**, every offset reader of this ADR filters `purpose = 'barter'`: R2's relink of `NULL` `allocation_id` offsets (D3), B3's barter per allocation (D9, `barter.rs`), `offset_value` and the "an offset locks the allocation" read of D7.f. Whichever of B3 and ADR 0042's M1 lands second adds the filter (the owner of `finance` in that wave); a repository test with a non-barter offset on the same sale proves it is ignored.

### 7.9 Production data

Nothing in this Delta changes a stored row. M-P2 and M-F1 are additive (ADR 0041 section 7); `complete`/`over_delivered` are reads; every existing note reads as "Por ticket", which it is. The only change that needed the user's approval is A-1 (ADR 0041 §8), which gates "Por sacas" with more than one note per sale; **the user approved it on 2026-12-11** (FX3, the release after FX1). "Por ticket" ships without it.

## 8. Amendment 2026-12-12: the user's decisions 6, 8 and 10

**Source:** `docs/delivery/decisions.md` (entry 2026-12-12, on `agent/delivery-1210`) and the spec `sale-allocations.md` as the PO wrote it on `agent/po-1212` @ `62eb141d` (AC-7, AC-27c, AC-40; F-4, F-5, F-6). Code read: `agent/b4-finance` @ `c0182b94` (`application/usecases/sale/update.rs`, `reallocation.rs`, `set_allocations.rs`, `suggestion.rs`, `list.rs`). Nothing here changes a stored row or a migration; R2 and D3 are untouched (their amendment is on `agent/adr0037r2`). Decision 9 (the commission on a reversal that keeps the sale valid, Q-19) is still pending: D8 stands as written.

### 8.1 The suggestion needs `contract:read` (decision 8, AC-27c; resolves F-6's first half)

`GET /sales/{id}/allocation-suggestion` answers an owner, or a member with **both** `sale:read` and `contract:read`; anything less is 403 `forbidden` (the kernel's body, no detail). The candidates are sale contracts (number, partner, price, payment terms, remaining quantity), which `GET /contracts` shows only with `contract:read`. `PUT /sales/{id}/allocations` is unchanged (`sale:update`): a member without `contract:read` can still save a split typed by hand, as AC-27c says; the split editor opens without the suggestion bar when the member lacks the permission (`me.permissions`), and never calls the route then.

**Code:** B4, `suggestion.rs`: `actor.require("sale:read")?` becomes both checks (a helper that requires the two, the owner passing); a usecase test for each of the three cases and an HTTP test for the 403. F1 (`agent/fe-split`): hide the suggestion bar and skip the call without `contract:read`; an MSW test.

### 8.2 Sales to producers: out of "Com saldo não alocado", their own filter (decision 6, AC-7; resolves F-4)

- `GET /sales?unallocated=true` keeps `unallocated_quantity > 0`, status not `canceled`, **and `movement_kind = 'exit'`**: a sale to a producer (`movement_kind = 'transfer'`, never allocated, D2.3) is never listed by it, whatever its remainder.
- New filter `GET /sales?movement_kind=<exit|transfer>`: `transfer` lists the sales to producers ("Vendas a produtores", the label is the designer's and the PO's), `exit` the ticket sales; empty or absent = no filter; any other value answers 422 `invalid` on `movement_kind` ("Tipo de venda inválido.", proposed). It combines with every other filter by AND (so `unallocated=true&movement_kind=transfer` is always empty, by design). SQL: one more predicate in `filter_sales!` (`$n::text IS NULL OR s.movement_kind = $n`), no index (the list is already bounded by company and the other filters; `sales` is not a large table).
- The sale answer already carries `movement_kind`; nothing else changes.

**Code:** B4 (the owner of `finance` now; it is adding it): `list.rs` (parse, `invalid`), the repository filter and the fake, tests (a transfer sale with a remainder is not in `unallocated=true`; `movement_kind=transfer` lists only those; the 422). `openapi.json` in B6. Frontend: the sales list screen spec gets the filter (designer), then F1 or F3 builds it.

### 8.3 A `PATCH /sales/{id}` that ends a split (decision 10, AC-40; resolves F-5)

**What undoes splits today (B4 as built).** `PATCH /sales/{id}` works only on a `Pending` sale (`check_pending`). With `price_per_sack` it calls `reallocate` with **no lines** and `RemainderPricing::Typed(price)`: every active allocation is ended (`replaced`), their receivables removed, their commissions undone, their fixation quantity freed (AC-41), and the whole quantity is priced at the typed price with one `Sale(id)` receivable. With `contract_id` it calls `reallocate` with one line of the whole quantity: every other active allocation is ended the same way. Backend QA's reading is right; D6's "prices the remainder" never matched the code and is corrected above. The PO's reading (D6 as written) is withdrawn. Why this way and not a remainder-only price: the user decided (decision 10) on exactly this edit, "warn before a price edit undoes splits"; the remainder alone already has its route (the PUT's `remainder_price_per_sack`, the split editor's "Preço do restante"). A `Pending` sale can hold splits with money (a `Fixed` part with its own receivable beside an unpriced remainder; a "Por sacas" note on a priced part, §7.3), so the case is real.

**The rule.** A PATCH **ends allocations** when the sale has at least one active allocation and the request carries `price_per_sack`, or a `contract_id` other than that of a single active allocation covering the whole quantity. Such a PATCH:

1. Checks in this order, after `sale_not_pending` and before any write: `version` (below); then **blocked**; then **confirmed**. A buyer change in the same request is checked after these, as today.
2. **Blocked** (always refused, whatever the confirmation): any active allocation is locked by §7.4's rule, that is (a) its own `sale_allocation` receivable has a live settlement or an offset, or, for a `ToBeFixed` part, any fixation receivable its items feed has one (stricter than the PUT's Q-9 (b), which allows a correction above the settled amount: here the user decided "block when a part has a settlement"; the correction goes through the split editor), or (b) a live note (`processing` or `authorized`) covers it ("Por ticket" covers every part; "Por sacas" its own part). The user said "authorized"; `processing` is included because the note is on its way to authorized and §7.4 already locks on it. Answer: 422 **`sale_split_locked`**, `field` = `price_per_sack` (or `contract_id`), `error.contract_id` = the part's contract (the first by `position` when several), `error.title_id` = the blocking receivable for (a), absent for (b). Messages (proposed, the PO confirms): with `price_per_sack`, "Não é possível mudar o preço: a parte do contrato {número} já tem recebimento ou nota autorizada. Estorne as baixas ou cancele a nota antes."; with `contract_id`, "Não é possível mudar o contrato: a parte do contrato {número} já tem recebimento ou nota autorizada. Estorne as baixas ou cancele a nota antes."
3. **Confirmed:** the body carries `confirm_end_allocations: true` **and** `version` (the sale's version the client read). Without the flag: 422 **`sale_split_confirmation_required`**, `field` = `confirm_end_allocations`, "Esta mudança desfaz a divisão desta venda entre contratos. Confirme para continuar." (proposed). With the flag but no `version`: 422 `invalid` on `version`, "Informe a versão da venda." A `version` other than the stored one: 409 `conflict` (the kernel's body, no field), so a confirmation never ends a split the user did not see (another member's PUT in between changes the version).
4. Then `reallocate` as today; the audit `finance.sale.update` records the ended allocations (already in `before`) and `confirm_end_allocations: true`.

A PATCH that ends no allocation (no split, or only a buyer change) ignores `confirm_end_allocations` and takes `version` as optional, as today. The PUT is unchanged: the split editor shows every line it removes, so it needs no extra confirmation (D7.f still governs it).

**How the frontend learns the affected splits: from the sale it already holds, no preview route.** Such a PATCH ends **every** active allocation, so the list is exactly `GET /sales/{id}`'s `allocations[]` (each with `contract_number`, `quantity`; from B5a also `locked`), with the sale's `version`. The "Definir o comprador e o preço" dialog, on a sale with `allocations.length > 0`, shows AC-40's warning (one line per allocation, "Contrato {número}: {kg} kg ({sc} sc)") and sends `confirm_end_allocations: true` with `version` only after "Desfazer a divisão e mudar o preço". When any allocation has `locked` (B5a), the dialog shows the blocked text instead and sends nothing; before B5a it relies on the API's `sale_split_locked`. On `conflict` it reloads the sale and shows the list again. The assistant (`finance_sale_update`, generic write) receives `sale_split_confirmation_required` and must resend with both fields: the user sees and confirms the end of the split in the assistant's own confirmation step.

**Code and slices.**

- **B4** (`update.rs`, request and handler): `version: Option<i64>`, `confirm_end_allocations: Option<bool>`; the "ends allocations" test; the settlement half of "blocked" (own receivable settled or offset, and for `ToBeFixed` any fixation receivable its items feed with `settled > 0`, read after the titles' `FOR UPDATE` of D7.f, in the global order targets → sale → titles); the confirmation and the version; the two new keys (`sale_split_locked` as `UseCaseError::Detailed` with `contract_id` and `title_id`, `sale_split_confirmation_required` as a field rule); usecase tests for each refusal and order, an HTTP test per key. `deny_unknown_fields` on the body stays.
- **B5a**: the note half of "blocked", reading `FiscalNoteReader.sale_notes` after taking the shared `sale_notes` key **first** (§7.4), the same as the PUT; a Postgres test PATCH × issue on one sale, both orders. Depends on B5's port (FX1's public query, B6's adapter); until then a note does not block the PATCH, as no note blocks the PUT before B5a.
- **F1/F3** (`frontend-dev` Owns: finance): the dialog's warning, the confirmation, the blocked state; texts by the PO and the designer (AC-40).
- **B6**: `openapi.json` (the two body fields, the two error codes).

### 8.4 Code summary

| Change | Slice | Who |
|---|---|---|
| suggestion needs `sale:read` + `contract:read` | B4 | backend-dev finance |
| `unallocated=true` without `transfer`; `movement_kind` filter | B4 | backend-dev finance |
| PATCH: `version`, `confirm_end_allocations`, `sale_split_locked` (settlement), `sale_split_confirmation_required` | B4 | backend-dev finance |
| PATCH: `sale_split_locked` (note), under the `sale_notes` key | B5a | backend-dev finance |
| duplicate contract lines refused (ADR 0041 §6c rev 7, L1) | B4 | backend-dev finance |
| suggestion bar hidden without `contract:read`; dialog warning/confirm/block; "Vendas a produtores" filter; 404 on the PUT reloads | F1 (F3 for the note block) | frontend-dev finance |
| `openapi.json`, `schema.ts` | B6, F integration | integration tasks |

