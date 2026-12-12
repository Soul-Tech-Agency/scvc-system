# ADR 0037 amendment: Delta 7 R2 rev (append-only)

**Status:** **Proposed (2026-12-12, America/Sao_Paulo)**, waiting for the user. Software Architect with the Database Architect view. Amends ADR 0037 D3 "R2" steps 1 and 3 (`docs/adr/0037-sale-allocations.md`; text quoted from its latest form on `agent/adr0041` @ `6e7dc169`, lines 225-244; the same text is on `main` at lines 224-243). Steps 2 and 4 are unchanged.

**Why.** The user did not approve R2 (`docs/delivery/decisions.md` on `agent/delivery-1210`, "2026-12-12 — User answers", R2): money rows are append-only, a correction is a reversal plus new entries and never an `UPDATE` of an existing receivable or commission; R2 ships only with B3, and only after the user's "pode aplicar" on a read-only dry-run report per company whose totals before and after match exactly.

**Code read:** B3 `agent/b3-finance` @ `0b661315` (migrations `20261211120000`/`120100` offsets FK, `20261211130000`/`130100` origin checks); B4 `agent/b4-finance` @ `c0182b94` (newer than `498eaeb8`); ADR 0041 rev 6 `agent/adr0041` @ `6e7dc169`; the Maestro entry "2026-12-11 night, #121 part 2 B3, reversible"; `backend/docs/production-data.md`; `backend/crates/finance/docs/titles-and-settlements.md` and `purchases-sales-withdrawals.md` (B4 form).

## 1. What R2 as written changes

R2 is four steps. Step 2 is already built as B3's own migrations; steps 1 and 3 are not built anywhere yet.

| Step | Statement (quoted from D3) | Table | Kind | Money row? |
|---|---|---|---|---|
| 1a | "end (`replaced`, `ended_by NULL`) the active allocation whose `contract_id` differs from `sales.contract_id`, or whose sale now has `contract_id` NULL" | `sale_allocations` | **UPDATE** `ended_at`, `ended_by`, `end_reason` | no (classification), but it moves a sale off a contract |
| 1b | "create the missing allocation (R1's backfill, idempotent) for a sale with `contract_id` and no active allocation" | `sale_allocations` | INSERT | no |
| 1c | "set `allocation_id` on the items with `allocation_id` NULL of a sale with a single full active allocation" | `sale_items` | **UPDATE** `allocation_id` | derived (see 2.4) |
| 1d | "and on the offsets with `allocation_id` NULL of such a sale **only when the offset's `contract_id` and `company_id` equal the allocation's**" | `offsets` | **UPDATE** `allocation_id` | yes: an offset is a barter settlement |
| 1e | "Then the **exact equality** `DO` ..." | — | read, raises | — |
| 2 | "Widen the origin checks by content ... `ADD ... NOT VALID` ... `VALIDATE CONSTRAINT` in a later migration" | `titles`, `commissions` (DDL) | constraint only, no row; **built in B3** (`20261211130000`, `20261211130100`) | no |
| 3a | "`UPDATE finance.titles t SET origin = 'sale_allocation', origin_id = a.id FROM finance.sale_allocations a WHERE t.origin = 'sale' AND t.origin_id = a.sale_id ...`" | `titles` | **UPDATE** `origin`, `origin_id` of existing receivables, settled ones included | **yes** |
| 3b | "commissions: the same ... whatever its status" | `commissions` | **UPDATE** `origin`, `origin_id`, paid ones included | **yes** |
| 3c | "`DO` block: count and Σ installment amounts ... before and after are equal ..." | — | read, raises | — |

So R2 as written **updates rows in place**; it appends nothing except 1b. Amounts, debtors, due dates and settlements are untouched, but 3a and 3b rewrite the identity (`origin`, `origin_id`) of existing receivables and commissions, settled and paid ones included, with no audit record. That is exactly what the user's rule forbids. Steps 1a, 1c and 1d exist only to repair what an R0 instance could have written during the R1 deploy; deploys are stop-then-start, so the expected count of each is zero (the dry run proves it, section 4, DR-1).

## 2. Options

### 2.1 Option A: no row changes; legacy rows keep origin `sale` permanently

Receivables and commissions created before B3 for a sale with one whole allocation stay `origin = 'sale'`, `origin_id = sale id`, forever. Every path that looks for "the money of allocation X" must also find, **when X is the sale's whole allocation**, the `sale` rows of its sale. The rule is unambiguous, and B4 already uses it (`reallocation.rs` 296-321, `whole_before`): a sale with a whole allocation has no remainder, so a live `sale` receivable of that sale can only be the whole allocation's; once the sale is split, B4 removes that `sale` receivable (refused if settled), so the two meanings never overlap. The dry run proves it holds for every existing row (DR-4, DR-5).

Paths that read or write by origin, at B4 `c0182b94`:

| # | Path | Where | Reads both origins today? | Missing |
|---|---|---|---|---|
| 1 | Ticket reversal (estorno do movimento) | `movement/apply.rs` 438 (`sale_commission_origins`), `undo_sale` (`sale_title_origins`) | **yes**: both helpers chain `Sale(id)` with every active allocation | — |
| 2 | Cancel | `sale/cancel.rs` 50, 79 | **yes** (same helpers) | — |
| 3 | PUT split and PATCH shortcut (same engine) | `sale/reallocation.rs` 296-321 | **yes**: `whole_before` drops `TitleOrigin::Sale` and `CommissionOrigin::Sale` | — |
| 4 | Buyer change on PATCH | `reallocation.rs` 308-317 | **yes** for titles | — |
| 5 | Fixation pricing a legacy `ToBeFixed` sale (Percentage commission valued at pricing) | `fixation/register.rs` 121 → `brokerage::price` → `books_of_deliveries([SaleAllocation(a)])` | **no**: `contract_sale_delivery` answers `SaleAllocation(a)`, `Book::live_index` compares origins exactly, so the legacy `sale` commission is not loaded and stays unvalued | resolver in `contract_sale_delivery`/`books_of_deliveries` |
| 6 | Brokerage rate change (retune) | `brokerage.rs` 425-452 | **no**: `deliveries.get(&origin)` misses `Sale(id)`, the loop `continue`s, the legacy commission keeps the old rate | same resolver |
| 7 | Brokerage set or rate family change (`uncovered_deliveries`) | `brokerage.rs` 701-735 | **no**: the covered set holds `Sale(id)`, the delivery is `SaleAllocation(a)`, so a sale already paid to another broker looks uncovered and earns a **second** commission | same resolver |
| 8 | Sale screen: flat `title_*`/`commission` and `allocations[].title_*`/`commission` | `infra/http/sale.rs` 254-255, 306-308 (`receivable_id` = whole allocation id) | **no**: labels keyed by allocation id; a legacy sale shows no receivable and no commission | resolver in `label_ids`/labels (`sale/mod.rs` 66-89 already loads both; only the key differs) |
| 9 | Contract screen deliveries (title and commission per delivery) | `DeliveryCommissionData::of(labels, allocation.id())`, contract get | **no** (same key) | same |
| 10 | Titles list, filter `origin=sale` ("Venda") | `title_repository.rs` 42 | **yes** (both origins); `origin_sale_id` for a `sale` row is its `origin_id` | the row's part (decided 2026-12-12: "each row shows its part and buyer") must come from the resolver for a legacy row |
| 11 | Commissions list | `commission/mod.rs` 33-40, `list.rs` 123 | **yes**: a `sale` commission names its sale directly | the part label, as 10 |
| 12 | Note's duplicatas, "Por ticket" (`find_sales`) | `infra/database/queries.rs` 44-60 | **yes** (`sale` UNION `sale_allocation`) | — |
| 13 | `missing_invoice` ("sem nota fiscal") | view `titles_missing_invoice` (B3 `20261211130000`) | **yes**: a legacy `sale` title matches `fiscal_notes.operation = 'sale'` natively | B5a per part: a "Por sacas" note on the whole allocation's contract must cover a legacy `sale` title (Delta 7 §7.5 reads a `sale` title as the remainder's) |
| 14 | FX1 `FinanceDirectory.sale_part` and the D7.f per-part checks (value and installments multiset) | not built (ADR 0041 A3.1, Delta 7 §7.3, §7.4) | n/a | must take the whole allocation's legacy `sale` title as that part's |
| 15 | Barter | `barter.rs` 191-262, 334-390 | **yes**: offsets are found by `sale_id` and settle a title by id, origin-blind | — |
| 16 | Reports (DRE, cash flow, aging) and `titulos.csv`/`comissoes.csv` | by category and kind; export labels by origin kind | **yes**: totals never group by origin; a legacy row exports as "Venda", a new one as "Alocação de venda" | nothing for totals; the export carries both labels (acceptable, documented) |
| 17 | Ops query `backend/crates/weighing/docs/queries/s1-tickets-deleted-at-scale.sql` 159, 192 | reads `origin = 'sale'` only | **no**, but for the opposite reason: it misses **new** `sale_allocation` rows | needed after B3 whatever R2 does |

**What option A costs.** One resolver, used everywhere instead of per-site fallbacks (the Maestro's 2026-12-11 objection was eight sites each with their own dual logic):

- Rust: `fn allocation_origins(sale, allocation) -> [SaleAllocation(a), Sale(s) if a is the whole allocation]` (titles and commissions), and `Delivery` carries its legacy alias; `Book::live_index` matches either; `contract_deliveries`, `price`, `retune`, `uncovered_deliveries` and the labels go through it. About 1 day of `backend-dev` in `finance` plus tests (each of rows 5-9 with a legacy row seeded under `sale`), inside B4 or as "B4-legacy" before B5a.
- SQL: one view, `finance.sale_allocation_money` (`allocation_id`, `title_id`/`commission_id`), the union of `sale_allocation` rows and the legacy `sale` rows of whole allocations; B5a's `missing_invoice` per part and FX1's `sale_part` read it. A view stores nothing.
- A guard that the two origins never both hold live money for one allocation: the dry run (DR-5) now, and a repository test.
- Permanent: two labels in exports ("Venda" and "Alocação de venda") for the same kind of receivable, and one rule every future reader must know (documented in `purchases-sales-withdrawals.md`; the B4 text already says "keeps its receivable and commission under origin `sale` (R2's re-point is held)").

Rows 5, 6 and 7 are defects of B4 as it is, **whatever** R2 becomes, until R2 runs: a commission left unvalued, a commission at the old rate, a commission paid twice. They must be fixed before B4 ships (sent to the B4 developer).

### 2.2 Option B: append-only R2 (reversal plus a new entry under `sale_allocation`)

For each legacy receivable and commission: reverse it, and create an equal one under `sale_allocation`. What "reverse" means in this codebase decides it:

- **A receivable has no reversal entry.** There is no negative title (installment `amount > 0`). The only way to retire a generated title is `remove` (`deleted_at`, the row is kept), and only **without settlements** (`title_has_settlements`). Removing is itself an `UPDATE` of the row.
- **A settled or partially settled receivable cannot be reversed.** Settlements point to the title (`title_id`, installment); they cannot be moved. Moving the money would need an estorno of each settlement (which removes its bank transaction), then a new settlement on the new title: the account's movements change, statements already reconciled stop matching, and a closed month would have to be reopened (period close, user 2026-12-10: "never alter a closed period except via reopen"). Not acceptable as a migration. Settled ones would stay `sale`.
- **Barter offsets:** an offset settles the receivable and the input payables together; reversing it reverses both sides (ADR 0003). Same answer: such receivables stay `sale`.
- **NF-e:** an authorized note names the title (`fiscal_notes.title_id`, `titles.fiscal_invoice_id`) and its debtor is the note's recipient (ADR 0012 slice 2); its duplicatas are the installments already sent to SEFAZ. A new title has no link to the note: it would read "sem nota fiscal" and the note would point at a removed title. Such receivables stay `sale` too, or the link is copied (a write into `fiscal`'s projection).
- **Commissions:** a commission can be canceled and a new one earned (append-style), but canceling one whose brokerage payable is settled is refused (D8, Q-5 (a)); the payable's amount is Σ its live commissions, so cancel plus new rewrites the payable's installments (an `UPDATE`) even when the total is equal. Paid ones would stay `sale`.
- **Audit trail:** one `finance.sale.*` action per sale, a removed title and a new one for every legacy receivable; the title history of each sale doubles with no business event behind it.
- **Reports:** totals match only if every copy is exact (amounts, installments, due dates, category, planting, description, debtor) and removed rows are excluded everywhere; any report by creation date or "títulos excluídos" changes. Exact match is provable (section 4) but the risk is real.

**Result:** option B can touch only the unsettled, un-offset, un-invoiced, unpaid rows; every other legacy row stays `sale`. So option B still needs all of option A's code, and adds churn, an `UPDATE` (`deleted_at`) per row, and a bigger dry run. Not recommended.

### 2.3 Option C: anything better

- **C1: create whole-allocation money under `sale` from now on** (flip B3's `sale_title_origin`/`sale_delivery` so a whole allocation uses `Sale(id)`; `sale_allocation` only for split parts). Old and new whole sales would agree, and rows 5-7 would heal by themselves. Rejected: it changes D7.a/D8 and the reviewed B3; every reader keyed by allocation still needs the whole-allocation case; and a sale whose quantity changes so that a partial allocation becomes whole would carry a `sale_allocation` title under a `sale` rule, so readers still ask for both origins.
- **C2: an append-only alias table** (`sale_allocation_legacy_money`: `allocation_id`, `title_id` or `commission_id`, inserted once, `UPDATE`/`DELETE` refused by trigger as `payroll`'s guard). It touches no money row and freezes the mapping. Rejected for now: the mapping is derivable from state (2.1) and the view gives the same reads without storing anything; kept as the fallback if the dry run finds sales where the state rule is ambiguous (DR-5 not zero).
- **Option A with the resolver and the view is the "C"**: no money row changes, one rule, one place.

### 2.4 The items' `allocation_id` (step 1c)

`sale_items.allocation_id` is **derived data**, not a money row: it says which part an item belongs to; the item's quantity, price and value do not change, and it is a function of the sale's active allocations (whole allocation, items without part ⇒ the whole allocation's). The aggregate already reads it that way in memory (`enterprise/entities/sale.rs` 222-238, `assign_items`) and writes the result the next time a use case saves the sale (items are rewritten on save), audited with the sale.

It can be avoided **in Rust**, but not in SQL as written: `contract_repository.rs` 92-97 (priced delivered), 405-418 (contract figures) and `sale_repository.rs` 280-288 (`awaiting_fixation`) join `sale_items.allocation_id = a.id`, so a whole-allocated sale with NULL items would drop out of the contract's priced figures and **would never be priced by a new fixation**. R1's backfill set every item of an allocated sale (its `DO` checked it); only an R0 instance during the R1 deploy could have written NULLs.

Decision proposed: R2 does **not** fill the column. The dry run counts such items (DR-1c). Zero (expected): nothing to do. Not zero: those sales are listed for the user, and either the three SQL readers add `OR (i.allocation_id IS NULL AND a.quantity = s.quantity)` (code only), or the user approves the fill as a derived-data change. Same for 1a, 1b and 1d (allocations and offsets): the migration only **checks** (D3's exact-equality `DO`, which raises), never repairs.

## 3. Recommendation

**Option A with one resolver (2.1) and no data migration.** R2 becomes: the guard migration (section 5) + B3's two migrations (already written) + the resolver code. No receivable, commission, offset or item is changed by the release.

In plain terms for the user: *"Nenhuma conta a receber ou comissão existente é alterada. As vendas antigas continuam com a origem 'Venda'; as novas, divididas por contrato, aparecem como 'Alocação de venda'. As telas, a nota e os relatórios leem as duas como a mesma coisa, e os totais não mudam porque nada foi mexido. O custo: o sistema carrega para sempre essa regra dupla (um ponto central no código), e nas exportações as vendas antigas aparecem como 'Venda' e as novas como 'Alocação de venda'. A alternativa de estornar e relançar só funcionaria nas contas sem baixa, sem nota e sem troca; as baixadas ficariam como estão, então teríamos a regra dupla do mesmo jeito, mais estornos sem motivo de negócio no histórico."*

## 4. Dry-run checks (`docs/ops/checks/r2-dry-run.sql`)

Read-only: `BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;` ... `ROLLBACK;`, one snapshot, every result **per company** (`company_id`, the company's name). Amounts in centavos, quantities in grams. "Legacy whole sale" = a sale with exactly one active allocation whose `quantity = sales.quantity`. "Live" = title `deleted_at IS NULL`; commission `status <> 'canceled'`.

| Id | Check | Expected |
|---|---|---|
| DR-0 | Snapshot: count and Σ installment `amount` and Σ `settled` of live titles by `origin` (`sale`, `sale_allocation`) and kind; count and Σ `value` of commissions by `origin` and `status`; plus a checksum `md5(string_agg(id || origin || origin_id || version || amount, ',' ORDER BY id))` of titles and of commissions of those origins | printed; re-run after the release: **identical** (option A changes no row) |
| DR-1a | Sales with `contract_id` whose active allocations are not exactly one of that contract and the whole quantity; active allocations of a sale whose `contract_id` is NULL or another contract | 0; otherwise listed (ticket, sale, contracts) |
| DR-1b | Sales with `contract_id` and no active allocation | 0; otherwise listed |
| DR-1c | Items with `allocation_id` NULL of a legacy whole sale (count, Σ quantity) | 0; otherwise listed (2.4) |
| DR-1d | Offsets with `allocation_id` NULL whose `contract_id`, `company_id` equal the sale's whole allocation's | 0; otherwise listed |
| DR-2 | Legacy receivables: live `sale` titles of legacy whole sales: count, Σ amount, Σ settled, split by status (open, partial, settled), with an offset, with a live note (`fiscal_notes` active on `operation='sale'`), with `fiscal_invoice_id` | printed (the user's "affected sales" and totals) |
| DR-3 | Legacy commissions: live and canceled `sale` commissions of legacy whole sales, by status and by "brokerage's contract = the whole allocation's contract" yes/no, count and Σ value, with the payable settled yes/no | printed; "no" rows listed as history (they stay `sale` under every option) |
| DR-4 | Classification of every live `sale` receivable: (a) whole allocation's (legacy), (b) remainder's (sale with no whole allocation), (c) neither (sale without allocations and without typed price, or canceled) | (a)+(b)+(c) = all live `sale` receivables (count and Σ); (c) listed |
| DR-5 | Ambiguity: an allocation with live money under both origins (a live `sale` title of its whole sale and a live `sale_allocation` title; the same for commissions of one brokerage) | 0; otherwise listed and option C2 reconsidered |
| DR-6 | Uniqueness: per allocation, at most one live receivable and one live commission per brokerage, counting both origins | 0 violations |
| DR-7 | Per contract: delivered, priced quantity, priced value and unpriced quantity through active allocations and their items equal the same figures through `sales.contract_id` (R1's equality, both ways) | 0 differences |
| DR-8 | Per contract: Σ receivable amount reached through the resolver (the view's definition, inlined) vs Σ value of its `Fixed` allocations of sales not canceled | differences listed (an edited installment schedule is legitimate); count printed |
| DR-9 | Per company: Σ open amount and Σ settled of `GrainSale` receivables; Σ live commissions; count of rows in `titles_missing_invoice` | printed; identical after the release |
| DR-10 | Sales that don't fit: union of the lists of DR-1, DR-4 (c), DR-5, DR-6, DR-8 | the report's last section, for the user |

The script never writes; it prints its date, the database name and the migration version (`max(version)` of `_sqlx_migrations`), so before and after runs can be compared. Run it before the release and after it; the "pode aplicar" refers to a named run.

## 5. Migration safety

- **No data migration in R2.** Steps 1 and 3 are dropped. Step 1's exact-equality check stays, as a guard migration that only reads: `20261212100000_check_sale_allocations_reconciled.up.sql`: `SET LOCAL lock_timeout = '5s'`; a `DO` block that raises with the counts of DR-1a, 1b, 1c, 1d and DR-5 when any is not zero (so a database that drifted after the dry run stops the deploy and changes nothing). Down: `SELECT 1;`.
- **The view** (`20261212100100_add_sale_allocation_money_view`): `SET LOCAL lock_timeout = '5s'`; `CREATE VIEW` (additive, no lock on data beyond the catalog). Down: `DROP VIEW IF EXISTS` (stores nothing, loses nothing).
- **B3's origin checks** stay as written: `20261211130000` widens `titles_origin_check` and `commissions_origin_check` by content, `NOT VALID`, under `lock_timeout = '5s'` with an explicit `ACCESS EXCLUSIVE` lock held only for the catalog change; `20261211130100` validates them in their own migration (`SHARE UPDATE EXCLUSIVE`, reads and writes go on). Their down refuses while any `sale_allocation` row exists, so it never loses data. Widening a `CHECK` with a new value is not a narrowing change; no approval needed.
- **No `UPDATE` on `titles`, `commissions`, `offsets`, `sale_items`; no `DROP`, no new `NOT NULL`, no `CHECK` over existing rows.** R3 (dropping `sales.contract_id`) is unchanged and still needs the user's approval.
- **Order:** B2's migrations, then B3's `20261211120000` → `120100` (offsets FK, approved 2026-12-12 under conditions) → `20261211130000` → `130100`, then this amendment's `20261212100000` (guard) → `20261212100100` (view). All in the same release as B3 and B4 (the resolver), never before B3. The guard is after B3's migrations so it reads the final shape; it must sort after every migration on `main` at the time of the release (rename the timestamps if a later one lands first: a migration is never edited after it is committed, but it is renamed freely before).
- **Deploy:** stop-then-start (R-2 no longer applies: no row moves, so an old instance would find every row where it left it; stop-then-start stays the procedure). Pre-deploy backup as usual. The dry run before, the user's "pode aplicar" on that run, the dry run after with DR-0 and DR-9 identical.

## 6. Questions for the user

- **Q-R2-1:** Option A (nothing existing changes; old sales keep "Venda", new split parts are "Alocação de venda"; the system reads both as the same thing, forever)? **Recommended: yes.** Rejected: B (estorno and relançamento: impossible for settled, offset, invoiced or paid rows, so it ends as A plus noise).
- **Q-R2-2:** If the dry run finds items, allocations or offsets written during the R1 deploy that do not match (expected none), may they be fixed by code reading (no row change), and only listed for you? **Recommended: yes**; any row change would come back to you with the list.
- **Q-R2-3 (scope of the rule):** B4's split and cancel retire an **unsettled** receivable of an ended part by marking it removed (`deleted_at`, the row stays, audited) and create the new part's receivable; a commission is canceled and a new one earned. This is the codebase's only "estorno" of an unsettled receivable (decided Q-6, 2026-12-01). Does it satisfy "estorno mais lançamento novo"? **Recommended: yes** (the row is never edited in amount or identity, it is closed and kept, and anything settled is refused).

## 7. Follow-ups

- To the B4 developer (`agent/b4-finance`): defects of rows 5, 6, 7 (legacy commission not valued by a fixation, not retuned, earned twice by a new brokerage) and rows 8, 9 (sale and contract screens show no receivable or commission for a legacy whole sale); the resolver of 2.1; repository and use-case tests with a legacy `sale` receivable and commission seeded.
- B5a and FX1 briefs: rows 13 and 14 read the view.
- `docs/ops/checks/r2-dry-run.sql` (backend-dev, in parallel): align with section 4's ids.
- The finance docs (`purchases-sales-withdrawals.md`, `titles-and-settlements.md`, `brokerage.md`): "a whole allocation priced before B3 keeps its receivable and commission under origin `sale`, permanently" replaces "R2's re-point is held" once the user answers Q-R2-1 (PO / owner of the module docs).
- ADR 0037 D3's R2 text and risks R-2, R-3 point here (the architect edits `0037-sale-allocations.md` on the branch that owns it after `agent/adr0041` is merged, to avoid a conflict).
- Weighing's ops query (row 17) gains `sale_allocation`, independent of this decision.
