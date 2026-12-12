# ADR 0037 amendment: Delta 7 R2 rev (append-only)

**Status:** **Accepted (2026-12-12 evening, America/Sao_Paulo)** for option (S) (section 8) and item 9 (section 9) with the user's answers folded in section 10 (`docs/delivery/decisions.md` on `agent/delivery-1210`, "2026-12-12 (evening) — ADR 0037 R2 rev 2 and item 9 answers"); section 11 (settlement reversals) is **proposed**, approved in principle only. R2 still ships only after the user's "pode aplicar" on a named dry run. Software Architect with the Database Architect view. Amends ADR 0037 D3 "R2" steps 1 and 3 (`docs/adr/0037-sale-allocations.md`; text quoted from its latest form on `agent/adr0041` @ `6e7dc169`, lines 225-244; the same text is on `main` at lines 224-243). Steps 2 and 4 are unchanged.

- **Revision 5 (2026-12-12 night, the Database Architect's round on `1bd92764`):** section 14 folds A-H1, A-M1 to A-M5 and A-L1 to A-L4, and wins over every earlier section where they differ. The reversal contract (full or partial, date, reason) is one rule, ADR 0042 D2.R (`agent/adr0042r`). Section 13 holds two items for the user, each with both options written out so either can be built.
- **Revision 4 (2026-12-12, the PO's F-7 on `agent/po-1212` @ `0a8f2653`):** section 12. It folds F-7 (a) to (e) and reviews AC-33e's texts and permission. Where 9.2, 10.2 and 10.3 differ from 12, section 12 wins: the brokerage payable shrinks in place (AC-33c), and the broker debit exists only once confirmed (AC-33b).
- **Revision 2 (2026-12-12, the user's answers):** a third option, **(S) satellite link**, is compared with (A) and (B) in section 8 and is now the recommendation (it replaces section 3's). The user decided item 9 (Q-19) rule (a), "a commission follows its part's receivable", and that a retired receivable or commission is **reversed, append-only, never removed**: designed in section 9; Q-R2-3 is answered "no" and revised there. Dry-run script: `origin/agent/prodchecks` @ `f35efe15`, `docs/ops/checks/r2-dry-run.sql`; its added checks are DR-11 to DR-16 (section 8.5).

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

## 3. Recommendation (revision 1; superseded by section 8.4)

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

- **No data migration in R2.** Steps 1 and 3 are dropped. Step 1's exact-equality check stays, as a guard migration that only reads: `<v>_check_sale_allocations_reconciled` (version assigned at build time, §14.6; folded into step 5's links migration as its first `DO`): `SET LOCAL lock_timeout = '5s'`; a `DO` block that raises with the counts of DR-1a, 1b, 1c, 1d and DR-5 when any is not zero (so a database that drifted after the dry run stops the deploy and changes nothing). Down: `SELECT 1;`.
- **The view** (superseded by (S), §8.3): `SET LOCAL lock_timeout = '5s'`; `CREATE VIEW` (additive, no lock on data beyond the catalog). Down: `DROP VIEW IF EXISTS` (stores nothing, loses nothing).
- **B3's origin checks** stay as written: `20261211130000` widens `titles_origin_check` and `commissions_origin_check` by content, `NOT VALID`, under `lock_timeout = '5s'` with an explicit `ACCESS EXCLUSIVE` lock held only for the catalog change; `20261211130100` validates them in their own migration (`SHARE UPDATE EXCLUSIVE`, reads and writes go on). Their down refuses while any `sale_allocation` row exists, so it never loses data. Widening a `CHECK` with a new value is not a narrowing change; no approval needed.
- **No `UPDATE` on `titles`, `commissions`, `offsets`, `sale_items`; no `DROP`, no new `NOT NULL`, no `CHECK` over existing rows.** R3 (dropping `sales.contract_id`) is unchanged and still needs the user's approval.
- **Order:** B2's migrations, then B3's `20261211120000` → `120100` (offsets FK, approved 2026-12-12 under conditions) → `20261211130000` → `130100`, then this amendment's guard and (S) links (superseded: the order and versioning rule are §14.6). All in the same release as B3 and B4 (the resolver), never before B3. The guard is after B3's migrations so it reads the final shape; it must sort after every migration on `main` at the time of the release (rename the timestamps if a later one lands first: a migration is never edited after it is committed, but it is renamed freely before).
- **Deploy:** stop-then-start (R-2 no longer applies: no row moves, so an old instance would find every row where it left it; stop-then-start stays the procedure). Pre-deploy backup as usual. The dry run before, the user's "pode aplicar" on that run, the dry run after with DR-0 and DR-9 identical.

## 6. Questions for the user

- **Q-R2-1:** Option A (nothing existing changes; old sales keep "Venda", new split parts are "Alocação de venda"; the system reads both as the same thing, forever)? **Recommended: yes.** Rejected: B (estorno and relançamento: impossible for settled, offset, invoiced or paid rows, so it ends as A plus noise).
- **Q-R2-2:** If the dry run finds items, allocations or offsets written during the R1 deploy that do not match (expected none), may they be fixed by code reading (no row change), and only listed for you? **Recommended: yes**; any row change would come back to you with the list.
- **Q-R2-3 (scope of the rule):** answered by the user on 2026-12-12: **no**, marking a receivable removed (`deleted_at`) is not "estorno + lançamento novo"; a retired receivable or commission is reversed, append-only. Revised as Q-R2-3r in section 9.6.

## 7. Follow-ups

- To the B4 developer (`agent/b4-finance`): defects of rows 5, 6, 7 (legacy commission not valued by a fixation, not retuned, earned twice by a new brokerage) and rows 8, 9 (sale and contract screens show no receivable or commission for a legacy whole sale); the resolver of 2.1; repository and use-case tests with a legacy `sale` receivable and commission seeded.
- B5a and FX1 briefs: rows 13 and 14 read the view.
- `docs/ops/checks/r2-dry-run.sql` (backend-dev, in parallel): align with section 4's ids.
- The finance docs (`purchases-sales-withdrawals.md`, `titles-and-settlements.md`, `brokerage.md`): "a whole allocation priced before B3 keeps its receivable and commission under origin `sale`, permanently" replaces "R2's re-point is held" once the user answers Q-R2-1 (PO / owner of the module docs).
- ADR 0037 D3's R2 text and risks R-2, R-3 point here (the architect edits `0037-sale-allocations.md` on the branch that owns it after `agent/adr0041` is merged, to avoid a conflict).
- Weighing's ops query (row 17) gains `sale_allocation`, independent of this decision.

## 8. Revision 2: option (S), satellite link

### 8.1 What (S) is

Each legacy whole sale gets one active `sale_allocation` equal to the whole sale. A new insert-only table then links each legacy receivable and commission to that allocation. The legacy rows keep `origin = 'sale'`; no money row is touched.

```sql
CREATE TABLE finance.sale_allocation_legacy_links (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  allocation_id UUID NOT NULL,
  sale_id       UUID NOT NULL,
  title_id      UUID,
  commission_id UUID,
  created_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT sale_allocation_legacy_links_allocation_fkey FOREIGN KEY (allocation_id, sale_id)
    REFERENCES finance.sale_allocations (id, sale_id),
  CONSTRAINT sale_allocation_legacy_links_sale_fkey FOREIGN KEY (sale_id, company_id)
    REFERENCES finance.sales (id, company_id),
  CONSTRAINT sale_allocation_legacy_links_one_check CHECK ((title_id IS NULL) <> (commission_id IS NULL))
);
CREATE UNIQUE INDEX sale_allocation_legacy_links_title_key ON finance.sale_allocation_legacy_links (title_id) WHERE title_id IS NOT NULL;
CREATE UNIQUE INDEX sale_allocation_legacy_links_commission_key ON finance.sale_allocation_legacy_links (commission_id) WHERE commission_id IS NOT NULL;
CREATE INDEX sale_allocation_legacy_links_allocation_idx ON finance.sale_allocation_legacy_links (allocation_id);
```

- **Insert-only by trigger,** like `payroll`'s guard (`production-data.md`): `UPDATE` and `TRUNCATE` are refused always, and `DELETE` is refused except during the company purge (the same `purging_company` pattern, with `finance`'s own setting).
- `title_id` and `commission_id` are checked by the migration's `DO` block. They are not FKs: `finance.titles` and `finance.commissions` are not keyed by `(id, company_id)` today, so an FK would need a new unique key on them, which is outside this change. The `DO` block checks the same company, the same sale (`t.origin_id = l.sale_id`) and, for a commission, that its brokerage's contract is the allocation's contract.
- Rows linked:
  - every **not removed** `sale` receivable of a legacy whole sale, **whatever the sale's status** (canceled and reverted included). This is DR-2's set. It is DR-4 class (a) plus the whole sales that DR-4 puts in class (c) only because they are canceled. A canceled whole sale with a live receivable is an anomaly (a cancel removes an unsettled receivable, and a settled one makes the sale `Reverted`, not `Canceled`); it is **still linked**, because the link only says which part the money belongs to and changes nothing. It also stays listed in DR-4 (c) and DR-10 (`canceled_sale_with_live_receivable`) for the user to resolve through the use cases. Linking every whole sale's rows matches B1's allocations, which are active for every status (D0 invariant 3);
  - every `sale` commission of such a sale whose brokerage is of the allocation's contract, **any status**. Canceled and reverted ones are included so the history of the part is complete.
  - Not linked: removed titles; remainder receivables (DR-4 (b)), which stay `sale` with their B4 meaning; and commissions of a contract the sale left (DR-3 "no"), which stay history.
- **The one read path:** "the money of allocation X" = the `sale_allocation` rows with `origin_id = X` **union** the rows linked to X. It lives in one view, `finance.sale_allocation_money (company_id, allocation_id, title_id, commission_id)`, and in one Rust function that the use cases call (`allocation_money(X)`, which loads both). `origin = 'sale'` then means only "the remainder's" (or a sale before allocations existed that has no contract), with no state rule.

**What (S) inserts in production.** Production (`ed520ad6`) has no `sale_allocations` yet. B1's migration `20261201100000`, which is in the same release, inserts one whole allocation per sale with `contract_id` (`gen_random_uuid()`, `position 1`, active for every status), and its `DO` block checks counts and sums. That is exactly (S)'s "single-part allocation equal to the whole sale". So in production (S) inserts **no allocation of its own**, only the link rows (one per legacy receivable and per legacy commission). (S)'s migration runs after B1's, B2's and B3's in the same release and **never inserts an allocation** (DBA A-L3). A sale with `contract_id` and no active allocation (DR-1b) is 0 by construction in production, because B1 creates them all in the same deploy. If one exists, the guard `DO` that opens the links migration raises and the deploy stops; nothing is repaired.

### 8.2 Comparison

| Criterion | (B) reversal + relaunch | (A) dual read forever | (S) satellite link |
|---|---|---|---|
| Rows created | Per unsettled legacy receivable: a reversal entry (section 9.1) + a new title + its installments. Per legacy commission: a reversal + a new commission + a reversal or growth on the brokerage payable. Settled, offset, invoiced or paid rows are impossible to do (2.2), so they stay `sale` | 0 | 1 link per legacy receivable + 1 per legacy commission; 0 allocations in production (B1 makes them) |
| Rows changed | the reversal entries change `installments.settled`, as any settlement does | none | none |
| Report and export noise | High: every legacy receivable shows "Estornado" plus a copy, with no business event; the revenue reports show a reversal and a relaunch in the release month; `titulos.csv` doubles those rows | None in totals; two labels ("Venda" and "Alocação de venda") for the same thing | None in totals; the export can label a linked row "Alocação de venda" through the view; one more export file (`financeiro/vinculos_legados_alocacoes_das_vendas.csv`, the D0 naming), so the data portability export is complete |
| Query complexity | the (A) code still needed for the rows B cannot touch, plus the relaunch | a resolver that needs sale state ("whole" = one active allocation with `quantity = sales.quantity`); in SQL a join to `sales` and a count of active allocations | one join (`view` = `sale_allocation` titles UNION link rows); no state rule; the Rust `Book` matches a commission by id from the link instead of by an origin alias |
| Items' `allocation_id` (the three SQL readers: `contract_repository.rs` 92-97, 405-418; `sale_repository.rs` 280-288) | not affected (items are not money) | not affected | not affected: (S) links money only; DR-1c still decides (2.4) |
| Robust to later state | n/a | the meaning of a `sale` row depends on the sale's current allocations; a quantity change that makes a partial allocation whole changes the reading | frozen at the release: a link never changes, even after a split, a cancel or a reversal, so the history of an ended part keeps its legacy money |
| Rollback | not possible without data loss (the down would delete the appended reversals and copies) | nothing to roll back | down: refused (`DO` raises) in production; in development it drops the view and the table, which lose no money data, since the links are derivable again from the same rule. Production rolls forward |
| Data safety | money rows written in bulk by a migration | nothing written | only new rows in a new table; a wrong link is fixed by a purge-free correction migration that inserts nothing into money tables |
| Settled receivables | impossible (settlements cannot move; an estorno of each settlement changes the bank and closed months) | untouched, read by the resolver | untouched, linked |
| Paid commissions | impossible (D8, Q-5 (a)) | untouched | untouched, linked |
| Barter offsets | impossible (reversing one reverses both sides) | untouched (offsets are by `sale_id`) | untouched, linked through the receivable |
| Authorized NF-e | the new title loses the note's link (`fiscal_notes.title_id`, `titles.fiscal_invoice_id`) and the recipient re-point | untouched | untouched; `missing_invoice` per part (B5a) and FX1's `sale_part` read the view |
| B4 defects of 2.1 rows 5-9 | still there for the rows B cannot touch | fixed by the resolver | fixed by `allocation_money` (the same sites, matching by link) |
| Effort | the most: (A) + relaunch + a big dry run | ~1 day (resolver + view) | ~1.5 days: (A)'s sites through `allocation_money`, + the table, trigger, insert migration with `DO` checks, export file, purge order (links before titles, commissions and allocations) |

### 8.3 What (S) changes in sections 1 to 5

- Section 1: unchanged; R2's steps 1 and 3 are still dropped.
- 2.1's rows 5 to 14 read through `allocation_money` / `finance.sale_allocation_money` instead of the state rule. Rows 1-4 (by origin) keep working: they still ask for `Sale(id)`, which also finds the legacy rows. They may move to the view later, but don't need to.
- Section 5: the view migration of 5 is replaced by `<v>_add_sale_allocation_legacy_links` (version at build time, §14.6), with `SET LOCAL lock_timeout = '5s'`:
  - first, the guard `DO` of section 5 (DR-1a to DR-1d, DR-5), raising on any count;
  - create the table, its indexes and the trigger;
  - insert the links (`gen_random_uuid()`, `created_at = now()`);
  - a `DO` block that checks the counts and the Σ amount and Σ value against the same selection made independently. It also checks: no title or commission linked twice (the unique indexes); every link on an active whole allocation of the same sale and company; every commission's brokerage on the allocation's contract; and no allocation with money under both a link and a `sale_allocation` row (DR-5). Any difference raises, and nothing is inserted.
  - then `CREATE VIEW finance.sale_allocation_money`.
  - Down: refuses while any link exists, with no escape (DBA A-L2; a development database is reset instead). Without links it drops the view, the trigger and the table. It never touches a money row.
- Order: §14.6. All in one release. This is never before B3, and only after "pode aplicar" on a named dry run.

### 8.4 Recommendation (replaces section 3)

**(S).** It costs about half a day more than (A), and it gives what (A) can't: one explicit, frozen link instead of a rule that depends on the sale's current state, a `sale` origin that keeps a single meaning (the remainder's), and an export that can name the legacy rows as their part. Both leave every money row untouched; (B) can't do the settled, paid, offset or invoiced rows at all.

In plain terms for the user: *"Nenhuma conta a receber ou comissão existente é alterada. Cada venda antiga ganha uma 'parte' única (a venda inteira no contrato dela), e uma tabela nova, só de inclusão, diz 'esta conta e esta comissão antigas são dessa parte'. Daí em diante tudo lê as partes do mesmo jeito. Os totais não mudam, porque nada foi mexido; a tabela de vínculos pode ser conferida linha a linha no relatório de teste."*

### 8.5 Dry-run checks added for (S) (align `docs/ops/checks/r2-dry-run.sql`)

| Id | Check | Expected |
|---|---|---|
| DR-11 | Preview of the links (S) would insert, per company: receivables (count, Σ amount, Σ settled) and commissions (count, Σ value, by status), selected as 8.1 says: every not removed `sale` receivable of a whole sale **of any sale status**, and every `sale` commission of a whole sale whose brokerage is of the allocation's contract, any status. Also printed: how many linked receivables belong to canceled sales | the receivables equal DR-2's totals exactly (DR-2 counts every whole sale, canceled included); the commissions equal DR-3's "brokerage of the whole allocation's contract = yes" totals. The linked receivables of canceled sales equal the whole-sale rows of DR-4 (c) and also appear in DR-10 as `canceled_sale_with_live_receivable` (linked and listed, both) |
| DR-12 | A title or commission that 8.1's selection would link twice, or to two allocations | 0; otherwise listed (reason `link_twice`) |
| DR-13 | The allocations the link needs: on production (no `sale_allocations`), the count and Σ grams of sales with `contract_id`, i.e. what B1 will insert; on a schema with allocations, the sales with `contract_id` and no active whole allocation (as DR-1b) | printed; the second part 0 |
| DR-14 | Per contract: Σ receivable amount through the (S) view's definition (inlined: `sale_allocation` rows + previewed links) equals Σ through (A)'s resolver (DR-8's left side) | 0 differences (the two read paths agree before the choice) |
| DR-15 | Linked commissions whose brokerage payable has a settlement, and linked receivables with an offset or a live note | printed (information: (S) links them, untouched) |
| DR-16 | For section 9 (rules change forward, nothing converted): commissions today in status `reverted` (count, Σ value, Σ paid share) and sales `reverted` with a settled receivable | printed for the user; not converted to broker debits or refunds |

After the release: DR-0 and DR-9 identical, and DR-11's totals equal `SELECT count(*), Σ` over the real link table.

## 9. Item 9 (Q-19): a commission follows its part's receivable; reversal, not removal

**User, 2026-12-12:** rule (a). A commission follows its part's receivable. On a ticket reversal where the sale stays valid (is `Reverted` because one part has a settled receivable), part B, whose receivable is retired, has its commission undone, and part A, which keeps its receivable, keeps its commission. B's receivable and commission are **reversed (append-only), not removed**. If B's commission was already paid, it becomes a **broker debit** that offsets the next payment, never a silent undo.

### 9.1 A receivable's reversal: a no-bank settlement of purpose `reversal`

The codebase has no negative title (installment `amount > 0`). These are the candidates:

| Candidate | Append-only? | Verdict |
|---|---|---|
| A status on the title plus an audit record (`reversed_at`, `reversed_by`, reason) | no: it is an `UPDATE` of the receivable, the same in spirit as `deleted_at` | rejected (the user's answer to Q-R2-3) |
| A negative "reversal title" (origin `reversal`, amount < 0) | yes | rejected: it breaks `amount > 0` and every sum, aging, status and settlement rule that assumes a positive title |
| **A no-bank settlement of purpose `reversal`** (ADR 0042 D1: kind `offset`, one row of `finance.offsets` with a `purpose`) | yes: it inserts an `offsets` row and its settlements; the title keeps its amount, debtor, due dates and id | **chosen** |

- **What it is.** It closes the title's open installments with no account and no transaction, the way ADR 0042's `waiver` ("Não cobrar") does. The difference is meaning, not mechanics: a `waiver` is a loss the company accepts, while a `reversal` says the sale's part no longer exists.
- **What it inserts.** One `finance.offsets` row (`purpose = 'reversal'`, `sale_id`, `allocation_id`, `amount` = the open amount, `settled_on` = the date of the event, `reason`: `ticket_reversed` / `allocation_ended` / `sale_canceled` / `buyer_changed` / `remainder_repriced`), plus one settlement of kind `offset` per open installment. `installments.settled` grows, exactly as with any settlement.
- **What the screens show.** The title's status reads **"Estornado"** (open amount 0, settled by a `reversal`), not "Pago". The title list and the sale screen show it with the reason and the action that caused it.
- **What the reports do.** The reports already tell `purpose` apart (ADR 0042 D1). A `reversal` is not cash received, and it is a deduction from sales revenue in the month of the event; the original month is untouched, so a closed period is never edited (period close, 2026-12-10).
- **Partially settled receivable:** only the open part is reversed. Whether the ended part may be retired at all stays as decided: Q-2 (a) refuses a split or correction that touches a settled receivable. The ticket reversal follows 9.4.
- **Never undone by removal.** Re-establishing a reversed receivable is a new title (9.3), not the removal of the `reversal`. `settlement remove` refuses a `reversal` settlement (`settlement_is_offset`, as for every no-bank kind).
- **Dependencies.** This needs ADR 0042 M1 (`finance.offsets.purpose`, `sale_id` nullable) in the same or an earlier release. `offsets_purpose_check` gains `'reversal'`, widened by content like the origin checks (a widening, no approval).

### 9.2 A commission's reversal and the broker debit

- **Commission reversal: a new insert-only table, `finance.commission_reversals`.** Columns: `id`, `company_id`, `commission_id`, `amount` (> 0, at most the commission's value minus earlier reversals), `reason` (as 9.1), `reversed_on`, `action_id`, `created_by`, `created_at`. Insert-only by trigger.
  - The commission row keeps its value and status. Its **net** = value − Σ reversals.
  - The screens answer `reversed_amount` and a status "Estornada" when the net is 0.
  - `Canceled` stays only for a commission that never counted: a `Pending` one with no value, ended before pricing. Nothing was owed, so there is nothing to reverse. That is a status change of a row with value 0, not a money change.
- **The brokerage payable follows the net Σ:**
  - **The net goes down by `d`.** Reverse `min(d, payable open)` on the payable with a `reversal` no-bank settlement (9.1; the payable side). The rest, `d − that`, has already been paid to the broker: that is the **broker debit**.
  - **The net goes up** (a new commission earned): the payable's installment grows as today. Growth adds money owed and retires nothing, so it is not a correction.
    - Alternative: a new payable per growth. Not proposed; it would change every brokerage screen.
    - **Q-19b** asks whether the user also wants growth append-only.
- **Broker debit: a receivable from the broker.**
  - It is a title of kind `Receivable`, partner = the broker, origin **`broker_debit(commission_reversal_id)`** (a new `TitleOrigin`, widening `titles_origin_check` by content), category `BrokerCommission`, due on the event's date, described `Estorno de comissão já paga: contrato {número}, venda do ticket {código}`.
  - It is a real receivable: it shows in the aging, and the broker may pay it back in cash.
- **Consumed at the next payment.** At the next payment of any payable to that broker (normally a brokerage payable), the settlement screen and the API propose an **encontro** (ADR 0042 purpose `encontro`, #126) between the open broker debit and that payable, for `min(debit open, payable open)`, before the cash part: "Débito do corretor de R$ X será abatido deste pagamento."
  - The member confirms it, so it is never silent.
  - The assistant shows it in the preview.
  - **Q-19c** asks whether the encontro should instead be automatic, with no confirmation.
- **What this replaces.** Today a commission stays `Reverted` and keeps counting in a payable that is already paid (`brokerage.md`, "Undoing a delivery"). Under rule (a) it is reversed and the excess becomes a broker debit. Existing `reverted` commissions are not converted (rules change forward; DR-16 lists them).

### 9.3 What B4's removals become

| B4 path (`sale/reallocation.rs`, `cancel.rs`, `movement/apply.rs`) | Today | Under rule (a), append-only |
|---|---|---|
| Split or PATCH ends a part (unsettled receivable) | title removed (`deleted_at`); commission `Canceled` | `reversal` of the receivable (reason `allocation_ended`); commission reversal; payable reversal, or a broker debit for what was paid. The new part gets a new title under its new allocation id, so there is no origin conflict |
| Split or PATCH ends a part (settled receivable, or paid commission) | refused `title_has_settlements` (Q-2 (a), Q-5 (a)) | unchanged: refused. **Q-19d:** with the broker debit available, may a paid commission no longer block a split? Recommended: keep the refusal until the user says otherwise |
| Buyer change, kept allocation | its receivable removed and re-generated under the same origin | `reversal` (reason `buyer_changed`) + a new title. The same `(origin, origin_id)` is used twice, which `titles_origin_key` (unique among titles not removed) refuses. Proposed: **end the allocation and create a new one** (new id, same contract and quantity, `end_reason 'replaced'`), so the new title has a new origin; the allocation row's end is classification, as D1 allows |
| Remainder repriced, or remainder of a buyer change | its `Sale(id)` receivable removed and re-generated | `reversal` + a new title, again the same origin. Proposed: titles gain `origin_seq SMALLINT NOT NULL DEFAULT 1`. A new unique index `(origin, origin_id, origin_seq) WHERE origin_id IS NOT NULL AND deleted_at IS NULL` is built first; then the old `titles_origin_key` is dropped (it is loosened, never narrowed, but it is the money uniqueness guard, so it needs **the user's approval, Q-19e**). The live title of an origin is the highest `origin_seq`; the aggregate locks the origin's titles `FOR UPDATE` before re-issuing. Alternative without the index change: price changes of the remainder only through a new remainder line. Rejected: it changes the screen |
| Sale cancel | titles removed when unsettled; commission `Canceled` or `Reverted` | `reversal` (reason `sale_canceled`) per part; commission reversal + payable reversal or broker debit |
| Ticket reversal | per sale: unsettled titles removed, settled stay and the sale is `Reverted`; commission `Canceled`, `Reverted`, or "stays" | per part, 9.4 |
| Fixation receivable shrink (items of a `ToBeFixed` part released) | installment amount lowered (an `UPDATE`) | a partial `reversal` on the fixation receivable for the released value (Q-9 (b)'s floor still applies); the fixation's other sales' shares are untouched |

The audit actions are kept (`finance.sale.allocations.set`, `finance.sale.cancel`, ...) and their `after` lists the reversals and broker debits created. The "Removed" wording in `purchases-sales-withdrawals.md`, `brokerage.md` and `stock-and-pricing.md` step 5 becomes "Estornado" (PO / docs owner).

### 9.4 Ticket reversal per part, and A's settled receivable

Per part of the reversed sale:

- **Receivable open (no settlement):** `reversal` of the whole receivable (reason `ticket_reversed`), and reversal of its commission (payable reversal, or a broker debit if paid). This is part B in the user's example.
- **Receivable settled or partly settled:** nothing automatic. The receivable stays as it is and its commission stays (rule (a): A keeps both). The sale is `Reverted`, as today.
- **`ToBeFixed` part:** its items' values come off the fixation receivables by a partial `reversal` (Q-9 (b)'s floor). Its commission follows each share's fate.

**Proposal for A's settled receivable (open question).** The load was undone, but the buyer paid for part A. Nothing is done silently. The `Reverted` sale is listed in a worklist "Vendas estornadas com recebimento", where the user picks one of three outcomes per part:

1. **Relançar.** The ticket is posted again (a re-weighing), and the new sale's part on the same contract is settled from A's money. This is an encontro between a **buyer credit** (below) and the new receivable. Commission: A's commission is reversed and the new part earns its own, so the broker is paid once.
2. **Crédito do comprador.** A's received money becomes a **buyer credit**:
   - a `Payable` to the buyer, origin `sale_refund(allocation_id or sale_id)` (a new origin), category "Devolução de venda", for A's settled amount;
   - it is used by an encontro (ADR 0042) against the buyer's next receivables, or paid in cash.
3. **Devolver.** The same payable, paid to the buyer (a normal payment from an account).

In 2 and 3, A's receivable itself stays settled (its money really came in), and the new payable is the reversal of that money. **A's commission is reversed when the payable is created**, as the user said ("if A is ever refunded, A's commission is reversed too"), and becomes a broker debit if it was paid.

If A has an authorized NF-e, the note must be canceled (within the SEFAZ window) or answered by a nota de devolução. That is the accountant's call (`fiscal` Pending), so the worklist shows "Nota autorizada: fale com o contador" and the user decides it outside this design.

- **Q-19a:** Is the worklist with the three outcomes right? Recommended: yes; the default is to do nothing until the user chooses.

### 9.5 Slices and cost (superseded by section 10.10)

- **B4 changes before it ships** (Full track, `finance`; ADR 0042 M1 first):
  - the `reversal` purpose, `commission_reversals`, `broker_debit` origin, `origin_seq` (if Q-19e) and the buyer-change re-allocation of 9.3;
  - about 2 to 3 dev days, plus QA, the Code Reviewer, the DBA and QA [Security] (money).
- **A later slice:** the worklist and the `sale_refund` origin of 9.4, about 2 days, once Q-19a is answered and the accountant has spoken on the note.
- **Migrations, all additive:**
  - two new tables (links, commission reversals) with insert-only triggers;
  - widenings by content of `offsets_purpose_check`, `titles_origin_check` (`broker_debit`, later `sale_refund`) and `commissions` (none);
  - `origin_seq` with a `DEFAULT`, and a new unique index;
  - the drop of `titles_origin_key` only with Q-19e;
  - each under `lock_timeout = '5s'`, checks `NOT VALID` then `VALIDATE` in a separate migration, and downs that refuse while a new value or row exists.

### 9.6 Questions for the user (answered 2026-12-12 evening; see section 10)

- **Q-R2-4:** Option (S), the satellite link (8.4)? **Recommended: yes.** Alternatives: (A) dual read, (B) estorno and relançamento.
- **Q-R2-3r (replaces Q-R2-3):** a retired receivable is shown as **"Estornado"**: the title stays with its amount, and a no-bank "estorno" closes what was open (it counts as a revenue deduction in the month of the event, not as money received). A commission gets an "estorno" entry, and if it was already paid, a **débito do corretor**: a receivable from the broker, offset against his next payment with the member's confirmation. **Recommended: yes.**
- **Q-19a:** After a ticket reversal, a paid part goes to a "Vendas estornadas com recebimento" list, with three choices: relançar, crédito do comprador, or devolver. Its commission is reversed in the last two. **Recommended: yes.**
- **Q-19b:** Must a brokerage payable that **grows** (a new commission) also be append-only (a new payable instead of a larger one)? **Recommended: no** (growth corrects nothing).
- **Q-19c:** Should the broker debit be offset automatically at the next payment, or proposed and confirmed? **Recommended: proposed and confirmed.**
- **Q-19d:** Should a paid commission still block a split? **Recommended: yes for now** (Q-5 (a)).
- **Q-19e:** To re-issue a receivable for the same sale (remainder repriced), replace the "one title per origin" index with "one per origin and sequence"? **Recommended: yes.**
- **Outside this design:** a settlement's "estorno da baixa" today also marks the settlement removed (`deleted_at`). Does the append-only rule reach settlements too? To ask; nothing changes until the user answers.

## 10. Revision 3: the user's answers (2026-12-12 evening) and what they change

| Q | Answer | Where |
|---|---|---|
| Q-R2-4 | (S), the insert-only link table, is chosen. (A) and (B) are rejected | section 8 is the design; section 3 and 2.1's resolver are history |
| Q-R2-3r | Approved. A retired receivable is "Estornado" through a no-bank `reversal`; a commission gets a reversal entry; an already-paid commission becomes a broker debit | 9.1, 9.2, 10.2 |
| Q-19a | Approved (relaunch, buyer credit, refund). If such cases are rare, it ships **right after B4, as its own slice**, and does not block B4. DR-16 gives the count from production | 10.10 slice W |
| Q-19b | A growing brokerage payable need not be insert-only, but every change is audited: who, when, old value, new value | 10.4 |
| Q-19c | The broker debit is **always proposed** for confirmation, never applied automatically | 10.3 |
| Q-19d | A paid commission keeps blocking split changes | 9.3 unchanged (refused `title_has_settlements`) |
| Q-19e | Approved, with a database-enforced rule: **at most one active (not reversed) title per origin at any time** | 10.5 |
| Settlements | Settlement reversals become append-only in principle. They are planned separately and **do not block B4** | section 11 |
| Release order | ADR 0042's M1 migration (`offsets.purpose`) lands before B4 or with it | 10.1 |

### 10.1 ADR 0042 M1: where it stands, and who builds it

- **Status:** designed, **not built**. ADR 0042 is "proposed (2026-12-11)" on `agent/adr0042` @ `6058eb94`. Its D9 lists M1 (`<v>_generalize_offsets`, `<v>_validate_offsets`); its CHECKs over existing rows (`offsets_purpose_shape`, `offsets_reversal_shape`, `offsets_reversal_reason_check`) were approved by the user as Q-A on 2026-12-11.
- No branch has a migration that adds `offsets.purpose`; I searched every remote branch's `backend/crates/finance/migrations`. The board lists #126 as "specified" with the code after #123 is in production. ADR 0042's slice table makes M1 a 2-day `finance` slice (M1a mechanism + encontro; M1b waiver + reports) that depends on S0-F and ADR 0041's B2.
- **Who builds it: the B4-item9 developer, as step 1 (10.10), named "M1-schema".** It is ADR 0042's two M1 migrations exactly as D9 writes them, plus the `reversal` purpose of 10.2, and the `Offset` domain's `purpose` (load, save, `barter` default). It does **not** build `POST /offsets`, the encontro, the waivers or the reports; those stay ADR 0042's M1a and M1b, built later on top.
  - Reasons: `finance` has one owner at a time; the schema part depends only on B2 (DBA D1), not on S0-F; and splitting the schema from the features is the smallest step that satisfies "M1 lands before or with B4".
- **ADR 0042's Architect folds in** the `reversal` purpose (10.2) and the note that M1's migrations are built by B4-item9. That is a change to their ADR; the Maestro routes it to them, and until it lands, ADR 0042's D9 shape plus 10.2 is the contract.

### 10.2 The `reversal` purpose in ADR 0042's shape

ADR 0042's `offsets_purpose_shape` requires every non-barter row to have `contract_id`, `sale_id` and `allocation_id` NULL, a `reason` and a `created_by`. A `reversal` row needs three differences, so the widened CHECKs (`NOT VALID`, then the `DO` proof, then `VALIDATE`, as M1) read:

- `offsets_purpose_check`: `purpose IN ('barter','encontro','waiver','reversal')`. Two-company purposes are added later by S-P, by content.
- `offsets_purpose_shape` gains a branch `OR (purpose = 'reversal' AND contract_id IS NULL AND reason IS NOT NULL)`:
  - `sale_id` and `allocation_id` **may** be set: they say which sale or part was reversed (NULL for a brokerage payable or a fixation receivable);
  - `created_by` may be NULL: a ticket reversal arrives as an event and has no member.
  - The composite FKs of `sale_id` and `allocation_id` (B2) hold as for barter rows.
- **A reversal is final**, never itself reversed. Re-establishing a receivable is a new title (10.5). This is enforced by the trigger below, **not** by rewriting `offsets_reversal_shape`. ADR 0042 revision R (`agent/adr0042r` @ `3f4a1174`, D9.R) keeps Q-A's CHECKs unchanged and adds `reversal` by widening only; ADR 0042 D1, D2.R and D9.R are the canonical text of this section.
- **A trigger `offsets_reversal_insert_only`** refuses `UPDATE` and `DELETE` of a `purpose = 'reversal'` row and of its settlements (the company purge excepted, through `finance`'s purge setting). It is the same pattern as `payroll`'s guard.
- **`reason`** carries a fixed pt-BR text written by the system: "Ticket estornado", "Parte encerrada na divisão", "Venda cancelada", "Comprador alterado", "Preço da sobra alterado", "Fixação liberada", "Comissão estornada". The audit action names the cause.
- **Exceptions to ADR 0042 D2 for `reversal`:**
  - D2.3: the date is the event's date, not typed by the user;
  - D2.6: no `/reverse`;
  - D2.7: a `reversal` is the undo itself, so it never blocks the operation under it, and a reversed title blocks nothing;
  - D2.10: `baixas.csv` type "Estorno".

### 10.3 The broker debit, always proposed (Q-19c)

- **Created** by B4-item9 as in 9.2: a `Receivable` from the broker, origin `broker_debit(commission_reversal_id)`. `titles_origin_check` is widened by content with `'broker_debit'`.
- **Consumed** only through an **encontro** (ADR 0042 purpose `encontro`, slice M1a) that the member confirms.
  - The brokerage payable's settlement screen (and `GET /titles/{id}` of a payable to that broker) answers `broker_debits: [{ title_id, open_amount }]`.
  - The screen shows "Este corretor tem débito de R$ X (comissão estornada). Abater deste pagamento?" with the encontro pre-filled and nothing saved until the member confirms.
  - The assistant shows the same in its preview and never writes it in the same batch as the payment.
- **Until M1a exists,** the debit is an open receivable from the broker. The screen shows the warning with no action; the broker can pay it in cash, or the member waits for M1a. Nothing is applied automatically, ever.

### 10.4 Audit of a growing brokerage payable (Q-19b)

- **Where it lives.** Every finance write produces an `ActionPerformed` (outbox) that the `audit` module stores as a `ChangeRecord` (`backend/docs/gateways-and-audit.md`): who (`actor_kind`, `actor_id`), when (`occurred_at`), the action and `before`/`after` JSON.
  - The commission and payable changes ride on the action that caused them: `finance.sale.*`, `finance.fixation.register`, `finance.contract.update` (brokerage), `finance.purchase.*`.
  - In those actions the `commissions` key is `books_json` (`brokerage.rs` `Book::json`).
- **What already exists:** who and when (the `ChangeRecord`), the brokerage terms, each changed commission's JSON (value, status), the removed commission ids, and the payable's `title_id`.
- **What is missing:** the payable's **old and new amount**. `Book::json` names the payable but not its amount before and after.
- **Fix (B4-item9 step 3):** `Book::json` adds `"payable": { "title_id", "amount_before", "amount_after", "due_on_before", "due_on_after" }`, written whenever the payable is generated, grows, shrinks (by a `reversal`, 10.2) or is removed.
  - It applies to every action that writes a book, so a payable's amount history is complete in the audit.
  - Test: a sale priced on a brokered contract writes the book with `amount_before` 0 → `amount_after` = the commission; a second delivery grows it, before = after of the first.

### 10.5 At most one active title per origin, enforced by the database (Q-19e)

**The problem.** A partial unique index's `WHERE` can read only the columns of its own row. A reversal is an `offsets` row with its settlements, so the index can't see it, and "not reversed" must be a column on the title.

**Design: a write-once pointer to the reversal.**

```sql
ALTER TABLE finance.titles
  ADD COLUMN origin_seq SMALLINT NOT NULL DEFAULT 1,          -- catalog only
  ADD COLUMN reversed_by_offset_id UUID;                      -- NULL = active
CREATE UNIQUE INDEX titles_origin_active_key ON finance.titles (origin, origin_id)
  WHERE origin_id IS NOT NULL AND deleted_at IS NULL AND reversed_by_offset_id IS NULL;
CREATE UNIQUE INDEX titles_origin_seq_key ON finance.titles (origin, origin_id, origin_seq)
  WHERE origin_id IS NOT NULL AND deleted_at IS NULL;
```

- **`titles_origin_active_key` is the rule the user asked for:** at most one live, not reversed title per `(origin, origin_id)` at any time. Two concurrent re-issues collide on it and one gets 409; double billing is impossible at the database level. `titles_origin_seq_key` numbers the history: a re-issue takes `max(origin_seq) + 1` under the origin's titles `FOR UPDATE`.
- **Why a column, and why it's still append-only friendly.** `reversed_by_offset_id` is not the reversal; it points to the append-only `reversal` row. Two triggers keep it honest:
  - `titles_reversed_by_write_once` (`BEFORE UPDATE`): the column may go only from NULL to a value, never back and never to another value. Every other column keeps its rules (amount, debtor and origin are never touched by a reversal).
  - `titles_reversed_by_valid` (`CONSTRAINT TRIGGER ... DEFERRABLE INITIALLY DEFERRED`, on insert or update of the column): the offset exists, has `purpose = 'reversal'`, `deleted_at IS NULL`, the title's company, and a settlement on this title; and the title's open amount is 0 at commit. So a title is "reversed" only when a real reversal closed it.
  - The reversal and the pointer are written in the same transaction by `Title::reverse` (domain) and the unit of work. This is the one column a reversal writes on the title, written once.
  - Rejected: a trigger only, with no column (a `BEFORE INSERT` that looks for an active sibling through `offsets`, under an advisory lock). It is not an index, it depends on the lock taken by every writer, and it can't be shown as a constraint; the user asked for an index "or equivalent", and the index is stronger.
- **Migrations, in this order** (`SET LOCAL lock_timeout = '5s'` each; `finance.titles` is not among the large tables of `production-data.md`, so a normal `CREATE UNIQUE INDEX` inside the migration is fine; it holds a `SHARE` lock on titles for the build, seconds at this size):
  1. `add_titles_reversal_pointer`: the two columns, the two triggers, the two new indexes. Every existing row has `reversed_by_offset_id` NULL and `origin_seq` 1, and `titles_origin_key` already makes `(origin, origin_id)` unique among them, so both indexes build without a failure. A `DO` block counts duplicates first and raises if any.
  2. `drop_titles_origin_key` (a later migration, same release): `DROP INDEX finance.titles_origin_key`. This loosens a guard, and `titles_origin_active_key` takes its place; **approved by the user (Q-19e, 2026-12-12 evening).** Down: recreates it, refusing (`DO`) while two live titles share an origin.
  - Downs: drop the triggers, indexes and columns only while no `reversed_by_offset_id` is set and no `origin_seq > 1` exists (`DO` raises otherwise). Production rolls forward.
- **Readers.** `by_origin(s)` answers the active title of each origin (`reversed_by_offset_id IS NULL`). History screens list the reversed ones too, labelled "Estornado". Readers that sum receivables need no change: a reversed title's open amount is 0, and its `reversal` settlements are excluded from "received" by purpose (ADR 0042 D3).

### 10.6 Item 9's other sections, as decided

- 9.1 and 9.2 stand, with 10.2 (shape) and 10.5 (pointer).
- 9.3 stands. Buyer change: the allocation is ended and recreated (new id). Remainder repriced: a new title with `origin_seq + 1`. A paid commission blocks the split (Q-19d).
- 9.4: the automatic parts (an open receivable reversed with its commission; settled parts untouched and the sale `Reverted`) are B4-item9. The worklist with relaunch, buyer credit and refund is slice W (10.10), after B4.

## 11. Settlement reversals append-only (approved in principle; separate plan, does not block B4)

**Today.**
- "Estorno da baixa" (`DELETE /settlements/{id}`, `settlement:delete`) marks the settlement removed (`deleted_at`) and also removes its account transaction, and the installment's `settled` drops.
- The settlement correction (ADR 0022 S2, `PATCH /settlements/{id}`) edits a settlement in place: account, amount, interest, discount, date.
- Barter offsets are removed on both sides (ADR 0003), and ADR 0042's `POST /offsets/{id}/reverse` marks the offset and its settlements removed with a reason.

**Options:**

| Option | What it stores | Bank side | Verdict |
|---|---|---|---|
| S1: a negative settlement | a settlement with `amount < 0` | a negative transaction | rejected: it breaks `amount > 0` and every sum, receipt and status rule |
| S2: `finance.settlement_reversals` (insert-only: `settlement_id`, `reason`, `reversed_on`, `created_by`, `action_id`) + a **counter-transaction** on the account (origin `settlement_reversal`, opposite direction, same amount) | the settlement and its transaction stay; the reversal is a new row; the installment's `settled` drops as today (a derived running sum) | the statement shows the payment and its estorno, as a bank does | **recommended** |
| S3: a status on the settlement (`reversed_at`, reason) and a flag on its transaction | an `UPDATE` of a money row | the transaction disappears from the balance by flag | rejected (the same reason as Q-R2-3) |

**S2's choices:**
- **The counter-transaction's date:** the reversal's date. The original month is never edited, and if the payment was a typo inside an open month, both lines fall in that month and cancel out.
- **A correction** (`PATCH /settlements/{id}`) becomes a reversal plus a new settlement. ADR 0022's checks stay; the screen still says "Corrigir".
- **No-bank offsets** (barter, encontro, waiver): ADR 0042's `/reverse` becomes a row in `offset_reversals` instead of `deleted_at`, and a barter reversal reverses both sides by inserts.
- **A `reversal` (10.2)** stays final.

**Affected paths:**
- `finance`:
  - settlement `register`, `remove`, `update`; `Title::settle` / `unsettle` and the derived `settled`;
  - the `transactions` repository, account balance and statements; receipts (`NO_RECEIPT_KINDS`);
  - documents linked to settlements (comprovantes);
  - the barter `undo_offsets` and `reverse_offset`; the ticket reversal and the cancel when they reverse offsets;
  - ADR 0042's `/reverse` and its pair purposes (D5);
  - intercompany settlements (ADR 0025: removed only through their payment);
  - employee payments and monthly withholdings, which settle titles;
  - exports `baixas.csv`, `movimentacoes.csv`, `compensacoes.csv`; reports (cash flow, received/paid, DRE);
  - purge order; the assistant's settlement tools and their previews.
- Elsewhere:
  - `payroll` guides paid through titles;
  - the future bank reconciliation and period close (#129: counter-entries match the statement's estorno lines);
  - the frontend: settlement history, account statement, "Estornar baixa" dialogs, the title detail.

**Effort:** an ADR of its own (Architect + DBA, ½ day). Backend about 4 to 5 days in `finance` (Full track), as ≤ 1-day branches: reversal table and domain; counter-transactions and balances; correction as reversal + new; offsets (barter, encontro, waiver); exports, reports, assistant. Frontend about 2 days. QA, Code Reviewer, DBA and QA [Security] on each. It **does not block B4**: B4-item9's `reversal` purpose is already insert-only (10.2) and never removed.

**Production data:** existing removed settlements stay as they are (rules change forward). The dry run of that slice counts them per company for the user.

## 10.10 Slices (supersede 9.5)

### B4-item9: what the B4 developer builds, in order

- Owns: `finance`, branch per step, each ≤ 1 day (delivery policy). Full track.
- Before step 1: B4's open review round (Code Reviewer and DBA CHANGES REQUESTED on `498eaeb8`/`c0182b94`) is closed, and B2 and B3 are merged into the branch base.
- Rules for every step:
  - `cargo check` while editing; `cargo test -p finance <filter>` only at the end, through the queue;
  - every migration with `SET LOCAL lock_timeout = '5s'`, CHECKs `NOT VALID` then `DO` then `VALIDATE` in a separate migration, downs that refuse while new data exists;
  - timestamps after B3's `20261211130100`.

| Step | Builds | Tests (affected only) | Estimate |
|---|---|---|---|
| 1. M1-schema | ADR 0042 D9's `generalize_offsets` and `validate_offsets` with 10.2's `reversal` branch and the `offsets_reversal_insert_only` trigger; `Offset.purpose` in the domain (barter default); this ADR's offset readers filter `purpose = 'barter'` (ADR 0037 §7.8: R2 relink, barter per allocation, `offset_value`, the lock read) | migration over a database with barter rows (unchanged, CHECKs valid); a non-barter offset on the same sale ignored by the barter readers; a `reversal` row refuses `UPDATE` and `DELETE` | 1 day |
| 2. Title reversal | 10.5's columns, triggers and indexes (migration 1), then `drop_titles_origin_key` (migration 2); `Title::reverse(reason, date)` producing a `reversal` offset over the open installments and setting the pointer; `by_origin(s)` answers the active title; the "Estornado" status in the title answer | Postgres: two concurrent re-issues of one origin, one 409; a pointer to a non-reversal offset refused at commit; the pointer never changes once set; reversing leaves amount, debtor and origin untouched | 1 day |
| 3. Commission reversal and broker debit (as 12.2, 12.3) | `finance.commission_reversals` (insert-only); the status `reversed` (one-way, trigger-guarded) and `commissions_origin_key` excluding it; the payable shrinks in place, audited (AC-33c); the paid excess becomes a `broker_debit_proposals` row, and `POST /broker-debit-proposals/{id}/confirm` and `/decline` create the `broker_debit` receivable or record the loss; `Book::json` payable `amount_before`/`amount_after`/`due_on_*` (10.4); the debit's warning field on payables to that broker | fully paid commission reversed → proposal = paid share, no title until confirmed; partly paid → payable lowered to what was paid plus a proposal for the rest; confirm and decline once only; audit before/after on growth and shrink | 1 day |
| 4. B4's removals become reversals | 9.3's table: split/PATCH ending a part, cancel, buyer change (end and recreate the allocation), remainder repriced (`origin_seq + 1`), fixation release (partial `reversal`, Q-9 (b) floor); ticket reversal per part (9.4 automatic parts: an open receivable reversed with its commission; a settled one kept with its commission; sale `Reverted`); the paid-commission refusal kept (Q-19d) | the user's example (A settled stays with its commission; B reversed with its commission; B's paid commission becomes a debit); every row of 9.3 with an open and a settled receivable; nothing removed (`deleted_at` never set by these paths) | 1 day |
| 5. (S) links and the read path | 8.1's table, trigger, insert migration with its `DO` checks, the view `finance.sale_allocation_money`; `allocation_money(X)` in Rust; 2.1's rows 5 to 9 through it (fixation pricing, retune, uncovered deliveries, sale and contract screens); the export file; the purge order | each of rows 5-9 with a legacy `sale` receivable and commission seeded and linked; the link migration over a seeded legacy database (counts and sums equal DR-11) | 1.5 days |
| 6. Guard and docs | the guard migration of section 5 (DR-1 and DR-5 raise); module docs: "Removed" → "Estornado" in `purchases-sales-withdrawals.md`, `brokerage.md` (Undoing a delivery, the payable, broker debit), `stock-and-pricing.md` step 5, `titles-and-settlements.md` (the `reversal` purpose, `broker_debit` origin, the active-title rule); OpenAPI | `cargo test -p finance` filters of steps 1-5 again on the final branch | ½ day |

- **Total:** about 6 days of backend.
- **Then:** `backend-qa`, the Code Reviewer, the DBA and QA [Security] on the whole of B4 + B4-item9.
- **Frontend (F3):** "Estornado" and "Estornada" labels, the broker-debit warning on payments, and the reason lines, about 1 day.
- **The dry run** (`docs/ops/checks/r2-dry-run.sql`, DR-0 to DR-16) is run on production before the release; the user's "pode aplicar" names that run.

### Slice W (after B4, does not block it): "Vendas estornadas com recebimento"

The list and the three choices of 9.4:
- relaunch: an encontro between a buyer credit and the new receivable;
- buyer credit: a `Payable` to the buyer, origin `sale_refund`, widened by content;
- refund: that payable, paid from an account.

A's commission is reversed when the buyer credit or refund payable is created. W depends on M1a (encontro) for "relançar" and for using a credit; the refund needs only the payable. Backend about 2 days, frontend about 1½ days, plus the accountant's word on a part with an authorized NF-e. DR-16 gives the production count: if it is 0 or a handful, W follows B4 in the next release; until then those sales stay `Reverted`, as today, and are listed.

### ADR 0042 M1a / M1b

Built later on top of step 1 (encontro, waivers, reports). M1a also enables the broker-debit proposal of 10.3 and slice W's encontros.

## 12. Revision 4: the PO's F-7 (spec `sale-allocations.md` on `agent/po-1212` @ `0a8f2653`)

### 12.1 F-7 (a): "remove" becomes "Estornado"

Each text below is owned by someone else; the replacements are given here so each owner can apply them in the same release as B4-item9.

| Where | Today | Becomes | Owner |
|---|---|---|---|
| Spec AC-29 (unchanged part's change, an ended part) | its unsettled titles are removed | its unsettled receivable is **"Estornado"** (a no-bank `reversal` of its open amount, §10.2) and its commission gets a reversal entry (§12.2); the title stays, visible, with the reason | PO |
| Spec AC-33 (ticket reversal) | unsettled titles removed, settled ones stay | per part (AC-33a): an open receivable is "Estornado" with its commission; a settled one stays with its commission and the sale is `Reverted` | PO |
| ADR 0037 D7.f ("titles of ended allocations removed", "their unsettled titles removed") and the last bullet ("unsettled titles removed") | removed | "reversed (`reversal`, this amendment §10.2), never removed" | Architect, in `0037-sale-allocations.md` after `agent/adr0041` merges (§7 follow-ups) |
| `backend/crates/finance/docs/stock-and-pricing.md` step 5 | "cancels it and removes its title" | "cancels it and reverses its open title (`reversal`, 'Estornado'); a settled title stays and the operation becomes `Reverted`". Purchases and withdrawals keep today's rule until the user extends the append-only rule to them: **question for the user** (a purchase payable or a withdrawal fee is also money) | B4-item9 step 6 (docs) |
| `brokerage.md` "Undoing a delivery" | `Canceled`, or `Reverted` when paid | 12.2 and 12.3 | B4-item9 step 6 |

### 12.2 F-7 (d): the commission's status after its reversal entry

- **A new stored value, `reversed`** ("Estornada"), widening `commissions_status_check` by content. It is set **once**, in the same transaction as the `finance.commission_reversals` row that brings the commission's net to 0. In every case of 9.3 and 9.4 the whole commission is reversed: a part either loses its receivable or keeps it.
- **One-way, trigger-guarded.** `commissions_reversed_one_way` (`BEFORE UPDATE`) refuses any change of a `reversed` row, and any move to `reversed` without a reversal row of the same commission. The value, quantity, gross and origin are never touched. This is the same "write-once marker pointing at an append-only fact" as the title's pointer (§10.5).
- **Uniqueness:** `commissions_origin_key` (unique `(origin, origin_id)` among not `canceled`) is replaced by one that also excludes `reversed`, in the same pattern and order as §10.5 (new index first, old dropped in a later migration). This is F-7 (c)'s rule applied to commissions, under the Q-19e approval.
- **The other statuses:**
  - `canceled` stays only for a `Pending` commission with no value (ended before pricing, nothing owed). Its status change is not a money change.
  - `reverted` is no longer written. Existing `reverted` rows keep their meaning (rules change forward; DR-16 counts them for the user).
  - `pending` and `earned` are unchanged.
- **Who reads it:**
  - the payable sums `earned` (as today);
  - the commission list shows "Estornada" with the reversal's reason and date;
  - the export `comissoes.csv` adds, appended, `estornada_em` and `motivo_estorno`.

### 12.3 F-7 (b): the brokerage payable and the broker debit (supersedes 9.2's payable rule and 10.3's creation)

- **The payable** may be updated in place, audited (AC-33c, §10.4): when a commission is reversed, its payable's installment drops by the commission's value, never below what is settled on it.
- **The broker debit is proposed, and exists only once confirmed (AC-33b).**
  - **Proposal.** The part of the reversed commission that was already paid (the payable would go below its settled amount) is not lost and not silent. It becomes a row of `finance.broker_debit_proposals`, insert-only: `id`, `company_id`, `broker_id`, `brokerage_id`, `commission_id`, `commission_reversal_id`, `amount`, `created_at`. It shows on the commission, the contract and the broker's payables: "Comissão já paga ao corretor: R$ X. Lançar débito do corretor?"
  - **Answer, recorded in a second insert-only table, `finance.broker_debit_decisions`** (`proposal_id` unique, `decision` `confirmed`/`declined`, `reason`, `decided_by`, `decided_at`, `title_id`), so the proposal row is never updated:
    - **confirm** creates the `Receivable` from the broker, origin `broker_debit(proposal id)`, described "Débito do corretor: comissão estornada, contrato {número}, ticket {código}";
    - **decline** records a written reason and creates nothing: the company accepts the loss, and the decision is in the reports' commission figures as "não cobrado do corretor".
  - **Consumption at the next payment:** the encontro of §10.3, proposed and confirmed.
  - Permission: owner, or a member with `commission:update` and `title:create` (it creates a receivable). Audited `finance.broker_debit.confirm` / `.decline`.
- **What this replaces:** D8's "on a ticket reversal with a settled payable it stays `Reverted`" and `brokerage.md`'s "stays, as `Reverted`, for the user to settle by hand".

### 12.4 F-7 (c): title uniqueness ignores reversed titles

This is §10.5: `titles_origin_active_key` excludes removed **and** reversed titles (`reversed_by_offset_id IS NOT NULL`). AC-33d's wording matches. `titles-and-settlements.md` "Tables" changes in B4-item9 step 6.

### 12.5 F-7 (e): how a buyer credit and a refund are posted (#135, slice W)

Each choice inserts; nothing existing is edited. A's receivable stays settled (its money really came in).

- **"Devolver ao comprador"** (refund):
  1. A `Payable` to the buyer, origin `sale_refund(allocation id, or sale id for the remainder)` (widening `titles_origin_check` by content), system category "Devolução de venda" (a deduction from sales revenue in the reports, new `SystemCategory::SaleRefund`), amount = the part's settled amount, due today, described "Devolução ao comprador: venda do ticket {código}, contrato {número}".
  2. A's commission reversed (12.2), with a broker-debit proposal when it was paid (12.3).
  3. The screen then opens the normal payment dialog on that payable. The cash leaves only when a member with `settlement:create` registers the payment from an account.
- **"Deixar como crédito do comprador"** (buyer credit): the same payable and the same commission reversal. The payable stays open, with no due date pressure: due = the choice's date, and it is shown as "Crédito do comprador", not overdue.
  - It is used by an **encontro** (ADR 0042 M1a) against the buyer's next receivable. The settlement screen of any receivable of that buyer proposes it ("O comprador tem crédito de R$ X. Abater?") and the member confirms.
  - It can also be paid in cash later, which turns it into a refund.
- **"Relançar a venda"** (the grain really went; the PO's text: "the sale is registered again and the receivable stays with it"):
  - The reposted ticket gives a new sale. Its part on the **same contract and buyer** takes over A's receivable and commission **without new money rows**: a row in an insert-only `finance.sale_relaunch_links` (`old_allocation_id`, `new_allocation_id`, `company_id`, `created_by`, `created_at`, unique on each id), read by §8's view (`sale_allocation_money` unions it). So the new part shows A's receivable and commission, both kept, and the commission is not reversed (AC-33e reverses it only on the last two choices).
  - Conditions, refused otherwise with a message:
    - same contract, buyer and product;
    - the new part's quantity at least A's (any extra is priced as a normal part of its own);
    - the new part has no receivable yet;
    - the old sale is `Reverted` and is not already relaunched.
  - If the quantity is smaller, the user picks credit or refund instead.
- **Audit:** `finance.sale.reversed_receipt.resolve` with the choice, the part, the amounts and the titles and commissions created or kept.
- **Fiscal:** if A had an authorized NF-e, the list shows "Nota autorizada: fale com o contador antes de escolher" and the choice is still allowed. The note's cancellation or devolução is `fiscal`'s, outside #135.

### 12.6 Review of the PO's proposals (AC-33e)

- **List title "Vendas estornadas com recebimento":** good. It says exactly what it lists (reversed, with money received), and it matches the "Estornado" vocabulary.
- **"Relançar a venda":** keep it, but its confirmation must say that the receivable carries over: "Relançar a venda: o ticket foi pesado de novo e o recebimento de R$ X passa para a nova venda."
- **"Deixar como crédito do comprador":** good.
- **"Devolver ao comprador":** good; its confirmation should say "O valor de R$ X fica a pagar ao comprador; registre o pagamento em seguida."
  - Also proposed: the column "Valor recebido" in the list, and a "Resolvido em" filter.
- **Permission "owner or `sale:update`":** right for seeing the list and for **relaunching** (no money moves). Not enough for the other two, which create a payable to the buyer and reverse a commission, money going out.
  - Proposed: **owner, or a member with `sale:update` and `title:create`** for credit and refund. The cash payment still needs `settlement:create`, as any payment.
  - The broker-debit answer needs `commission:update` and `title:create` (12.3).
  - **Question for the user through the PO** (permissions are product): accept this split?

## 13. Two items for the user (both options written; not decided by the team)

### 13.1 The brokerage payable when a commission is reversed

| | Option 1: shrink in place, audited (AC-33c as the PO wrote it) | Option 2: a partial `reversal` on the payable |
|---|---|---|
| What is written | the payable's installment `amount` drops by the commission's value, never below its settled amount; `Book::json` records `amount_before`/`amount_after` (§10.4) | an `offsets` row `purpose = 'reversal'`, `reason_code = 'commission_reversed'`, partial (ADR 0042 D2.R 1), settling the payable's open part by the commission's value; the installment's `amount` never changes; the pointer is never set (the payable stays active) |
| What the screen shows | a smaller payable | the same payable, with "Estorno de comissão: R$ X" in its settlements |
| Paid part | the excess over what is settled becomes a broker-debit proposal (§12.3) | the same |
| Growth later (a new commission) | the installment grows in place, audited (Q-19b) | the same; a payable can then carry both a partial reversal and a larger amount, which reads as "R$ Y, estornado R$ X" |
| Code | today's `Book` path plus the audit fields | `Title::reverse` partial on a `brokerage` title, `Book` writes an offset instead of lowering `amount`, the reports show `reversed` under "Comissão de corretagem" |
| Effort | 0 beyond §10.4 | about ½ day more in step 3 |
| Database | none new | `reason_code` already allows `commission_reversed` (ADR 0042 D9.R) |

ADR 0042 D2.R 1 already allows both: the `brokerage` payable is listed for a partial reversal **only if option 2 is chosen**. Recommendation, if asked: option 1. A payable is the company's own running total to the broker, and AC-33c already allows it in place with a full audit.

### 13.2 The commission's `reversed` status and the one-active-commission index

| | Option 1: the same approval as titles (Q-19e) | Option 2: no new status, no index change |
|---|---|---|
| Status | new stored value `reversed`, widening `commissions_status_check` by content (a widening, no approval of its own) | the status is unchanged (`earned` or `pending`); "Estornada" is derived from `commission_reversals` (net 0) |
| Uniqueness | `commissions_origin_key` (unique `(origin, origin_id)` among not `canceled`) replaced by one also excluding `reversed`: new index first, old one dropped in a later migration, as §10.5 | `commissions_origin_key` unchanged; a re-earn on the same origin is impossible, which is acceptable because every re-creation in §9.3 uses a new allocation id (buyer change ends and recreates the allocation); a remainder has no commission |
| Readers | the payable sums `earned`; reversed rows are excluded by status | every reader of commission values (payable, lists, totals, margin, export) subtracts `commission_reversals`, or the repository answers the net |
| Triggers | `commissions_reversed_one_way` (§14.3) | `commission_reversals` insert-only; no one-way trigger on the status |
| Risk | dropping `commissions_origin_key` loosens a guard; the new index carries the rule | a reader that forgets the net double counts |
| Effort | as written in step 3 | about ½ day more (net everywhere), none in migrations |

Recommendation, if asked: option 1, with the index swap stated in the task as approved by the user, the same way Q-19e covers titles.

## 14. Revision 5: the Database Architect's round on `1bd92764` (A-H1 to A-L4)

### 14.1 A reversed title never reopens (A-H1)

- **The pointer's validity trigger:** `finance.check_title_reversed()` as `CONSTRAINT TRIGGER titles_reversed_by_valid AFTER INSERT OR UPDATE ON finance.titles DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.reversed_by_offset_id IS NOT NULL)`. At commit it checks that the offset exists, has `purpose = 'reversal'` and the title's company, is not deleted, has a settlement on this title, and that it is the full reversal of ADR 0042 D2.R 1.
- **The installments stay closed:** `finance.check_installment_reversed()` as `CONSTRAINT TRIGGER installments_reversed_closed AFTER INSERT OR UPDATE ON finance.installments DEFERRABLE INITIALLY DEFERRED FOR EACH ROW`. When the installment's title has `reversed_by_offset_id` set, it requires `settled = amount` at commit. So removing a settlement, correcting one downward, or undoing a barter offset on a reversed title fails in the database even if a use case forgot.
- **The use cases answer first:** 422 `title_reversed` ("Esta conta foi estornada e não pode ser reaberta.", ADR 0042 D2.R 4) from settlement `remove`, settlement `update` (ADR 0022 correction), `reverse_offset` and `undo_offsets` (barter), and ADR 0042's `/offsets/{id}/reverse`, whenever a title they touch is reversed. Each is tested against a reversed title.
- **§11 (settlement reversals) carries the same rule:** a settlement reversal on a reversed title is refused `title_reversed`, and `installments_reversed_closed` covers it too.

### 14.2 Every query by origin, and its filter (A-M1)

"Active" means `deleted_at IS NULL AND reversed_by_offset_id IS NULL`.

| Query | What it is for | Filter after B4-item9 |
|---|---|---|
| `infra/database/queries.rs:50` (installments of `sale` and `sale_allocation` titles of the sales; `find_sales`, sale summaries) | the note's duplicatas and D7.f's installment multiset | **active only** (a reversed title has nothing to invoice and nothing due) |
| `queries.rs:86` (first due date of `fixation` titles) | the fixation's due date shown on the sale | `deleted_at IS NULL` as today; fixation titles are only ever partly reversed and never carry the pointer (ADR 0042 D2.R 1), so no change; a comment-free test proves a partial reversal keeps it |
| `title_repository.rs:298` `by_origins` | every use case that finds "the title of this operation" (reallocation, cancel, `undo_sale`, labels, barter) | **active only**. A new `by_origins_with_history` (all not removed, reversed included, ordered by `origin_seq`) serves the history screens and the audit `before` |
| `title_repository.rs:42` (`GET /titles` list, `origin`/`origin_id` filters) | the titles list | **no filter**: reversed titles are listed with status "Estornado" (history) |
| view `finance.titles_missing_invoice` (B3 `20261211130000`) | "sem nota fiscal" | **active only** (`AND t.reversed_by_offset_id IS NULL`); a reversed title is never flagged |
| `document_repository.rs:2438-2441` (fiscal note ↔ title by `operation = origin` or `title_id`; `sale_allocation` through its sale) | the note's coverage of a title and the debtor re-point (ADR 0012 slice 2) | matching by operation: **active only**; matching by `fn.title_id = t.id` keeps the exact title even if it was later reversed (the history of what the note covered) |
| `fiscal_note_titles.rs:221` (the sale's operation for a note) | note → sale | none (by sale, not by title) |
| `backend/crates/weighing/docs/queries/s1-tickets-deleted-at-scale.sql` 159, 192 | ops report | active only, and add `sale_allocation` (2.1 row 17) |
| the view `finance.sale_allocation_money` (§8.1) | the allocation's money | `sale_allocation` titles: **active and reversed** (history), each with a `reversed` flag; the readers that need "what is owed" filter active |

**Test (step 2, Postgres):** a remainder repriced twice gives `Sale(id)` titles `origin_seq` 1 (reversed), 2 (reversed) and 3 (active). Then:
- `by_origins` answers only 3, and `by_origins_with_history` answers all three;
- `find_sales` installments come only from 3;
- `titles_missing_invoice` never lists 1 or 2;
- a note matched by operation covers only 3;
- the titles list shows all three.

### 14.3 Write order, conflicts, and the one-way triggers (A-M2, A-M3)

- **Unit of work order** for a reversal followed by a re-issue, in one transaction:
  1. insert the reversal offset and its settlements (installments' `settled` up);
  2. update T1 with `reversed_by_offset_id`;
  3. insert T2 (`origin_seq` + 1) and its installments.

  The unique indexes are checked per statement (not deferrable), so T1 must leave `titles_origin_active_key` before T2 enters. `write_title` and `write_offset` follow this order whenever a title of `Changes` carries a new pointer.
- **23505** on `titles_origin_active_key` or `titles_origin_seq_key` maps to `RepositoryError::Conflict` → 409 `conflict`. This is the race of two re-issues; the other request already won.
- **The one-way triggers compare rows, because the unit of work saves the full row:**
  - `titles_reversed_by_write_once` (`BEFORE UPDATE ON finance.titles FOR EACH ROW`): when `OLD.reversed_by_offset_id IS NOT NULL`, it refuses `NEW.reversed_by_offset_id IS DISTINCT FROM OLD.reversed_by_offset_id`, and `NEW.deleted_at IS DISTINCT FROM OLD.deleted_at` (**a reversed title can never be removed**). A full-row save that rewrites equal values passes. Before the pointer is set, a change of it from `NULL` to a value is allowed (step 2 of the order).
  - **Commissions, if §13.2 option 1:** `commissions_reversed_one_way` (`BEFORE UPDATE OR DELETE ON finance.commissions FOR EACH ROW`):
    - when `OLD.status = 'reversed'`, an update with `NEW IS DISTINCT FROM OLD` (the whole row) is refused;
    - a `DELETE` is refused outside the company purge (ADR 0042 D9.R's exact purge pattern, `finance.purging_company`);
    - a move to `reversed` without a `commission_reversals` row of that commission is refused at commit by a deferred constraint trigger.
- **B4's `Book::write` hard-deletes commissions** (`Book.deleted`, when a brokerage is removed without settlements). Under this rule:
  - `Book::write` never deletes a commission with a reversal;
  - a brokerage that has one is **ended** (`Book::end`), not removed;
  - `change_brokerage(Remove)` without settlements chooses `end` when any of its commissions has a reversal.

  Tested.

### 14.4 Database guards on the new money tables (A-M4, A-L1)

```sql
CREATE TABLE finance.commission_reversals (
  id UUID PRIMARY KEY, company_id UUID NOT NULL, commission_id UUID NOT NULL,
  amount BIGINT NOT NULL, reason_code TEXT NOT NULL, reason TEXT NOT NULL,
  reversed_on DATE NOT NULL, created_by UUID, created_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT commission_reversals_commission_fkey FOREIGN KEY (commission_id) REFERENCES finance.commissions (id),
  CONSTRAINT commission_reversals_commission_key UNIQUE (commission_id),
  CONSTRAINT commission_reversals_id_company_key UNIQUE (id, company_id),
  CONSTRAINT commission_reversals_amount_check CHECK (amount > 0),
  CONSTRAINT commission_reversals_reason_check CHECK (reason_code IN ('ticket_reversed','allocation_ended','sale_canceled','buyer_changed','refund','buyer_credit') AND length(reason) BETWEEN 1 AND 200)
);
CREATE TABLE finance.broker_debit_proposals (
  id UUID PRIMARY KEY, company_id UUID NOT NULL, broker_id UUID NOT NULL, brokerage_id UUID NOT NULL,
  commission_id UUID NOT NULL, commission_reversal_id UUID NOT NULL, amount BIGINT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT broker_debit_proposals_reversal_fkey FOREIGN KEY (commission_reversal_id, company_id)
    REFERENCES finance.commission_reversals (id, company_id),
  CONSTRAINT broker_debit_proposals_commission_fkey FOREIGN KEY (commission_id) REFERENCES finance.commissions (id),
  CONSTRAINT broker_debit_proposals_brokerage_fkey FOREIGN KEY (brokerage_id) REFERENCES finance.brokerages (id),
  CONSTRAINT broker_debit_proposals_reversal_key UNIQUE (commission_reversal_id),
  CONSTRAINT broker_debit_proposals_id_company_key UNIQUE (id, company_id),
  CONSTRAINT broker_debit_proposals_amount_check CHECK (amount > 0)
);
CREATE TABLE finance.broker_debit_decisions (
  id UUID PRIMARY KEY, company_id UUID NOT NULL, proposal_id UUID NOT NULL,
  decision TEXT NOT NULL, reason TEXT, title_id UUID, decided_by UUID NOT NULL, decided_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT broker_debit_decisions_proposal_fkey FOREIGN KEY (proposal_id, company_id)
    REFERENCES finance.broker_debit_proposals (id, company_id),
  CONSTRAINT broker_debit_decisions_title_fkey FOREIGN KEY (title_id, company_id)
    REFERENCES finance.titles (id, company_id),
  CONSTRAINT broker_debit_decisions_proposal_key UNIQUE (proposal_id),
  CONSTRAINT broker_debit_decisions_decision_check CHECK (decision IN ('confirmed','declined')),
  CONSTRAINT broker_debit_decisions_shape_check CHECK (
    (decision = 'confirmed' AND title_id IS NOT NULL AND reason IS NULL)
    OR (decision = 'declined' AND title_id IS NULL AND reason IS NOT NULL AND length(reason) BETWEEN 1 AND 500))
);
```

- **Company checks:**
  - `commission_id`, `brokerage_id` and `broker_id` are checked against the company by the use case and by a `BEFORE INSERT` trigger on each table (`commissions` and `brokerages` have no `(id, company_id)` key; adding one is outside this change, A-L1).
  - Titles use the composite FK through `titles_id_company_key`, added by content (a `DO` that adds `UNIQUE (id, company_id)` only when missing, as D1 did for `sales`; a key over the primary key rejects no row).
- **The links of (S) (A-L1):**
  - `title_id` gets the composite FK `(title_id, company_id) → titles (id, company_id)`;
  - `commission_id` gets a single-column FK to `commissions (id)` plus the migration's `DO` company check (links are inserted only by that migration).
- **Insert-only:** all three tables, and the links, carry ADR 0042 D9.R's guard: `UPDATE` never; `DELETE` only in the purge (`finance.purging_company`, transaction-bound); `TRUNCATE` never.
- **Downs** refuse while any row exists (`DO` raises).
- **Tests:**
  - a second decision on one proposal is refused by `broker_debit_decisions_proposal_key`, so two concurrent confirms leave one title (the second gets 409);
  - a second reversal of one commission is refused by `commission_reversals_commission_key`;
  - a decision `confirmed` without a title fails the CHECK.

### 14.5 Purge order (A-L4)

`finance`'s `PURGE_ORDER` (`company_data_repository.rs`):
1. its **first** statement sets `finance.purging_company` (ADR 0042 D9.R);
2. then `broker_debit_decisions` → `broker_debit_proposals` → `commission_reversals`;
3. then `sale_allocation_legacy_links` and `sale_relaunch_links`;
4. all of these before `commissions`, `titles` (and installments, settlements, offsets) and `sale_allocations`, in today's order for those.

`titles.reversed_by_offset_id` has **no FK** (the deferred trigger of 14.1 validates it), so titles and offsets are purged in today's order with no cycle. A purge test runs on a company with every new row kind and leaves no row of it.

### 14.6 Migration order and versioning (A-M5)

- **No fixed versions.** Every version in this amendment (`<v>`) is assigned **at build time**, after every `finance` migration on `main` and on every open branch (ADR 0025 Delta 11 rule 1), and the names `20261212…` written in earlier revisions are withdrawn.
- **The order, as the Database Architect fixed it:**
  1. **B1** `20261201100000` (on `main`);
  2. **main**'s later migrations;
  3. **S0** (ADR 0042 S0-F, if built first);
  4. **B2**;
  5. **B3** (`20261211120000` → `120100` → `130000` → `130100`);
  6. **M1-schema** (ADR 0042 D9.R: `generalize_offsets` → `validate_offsets` → `add_offsets_reversal_purpose` → `validate_offsets_reversal_purpose`);
  7. **B4-item9 step 2** (`add_titles_reversal_pointer`: `titles_id_company_key` by content, the columns, triggers and the two new indexes; then `drop_titles_origin_key`);
  8. **step 3** (`commission_reversals`, `broker_debit_*`, and the commissions status widening and index swap if §13.2 option 1);
  9. **step 5 (S)** (`add_sale_allocation_legacy_links`: guard `DO`, table, links, view).
- **Locks:** each migration takes `ACCESS EXCLUSIVE` on the tables it alters (catalog changes, index builds on `titles`, triggers) under `lock_timeout = '5s'`. This is acceptable because the deploy stops the app before migrating (stop-then-start), so nothing waits behind it. `VALIDATE` steps take `SHARE UPDATE EXCLUSIVE`.

### 14.7 What changes in the slice plan (§10.10)

- **Step 1:** ADR 0042 D9.R (revision R2): `reason_code`, the exact purge pattern, the settlements trigger, the content guards in both orders. About 1 day.
- **Step 2:** 14.1, 14.2, 14.3 and the test of 14.2. About 1½ days, was 1.
- **Step 3:** 14.4, and §13's two options depending on the user's answers. About 1 day (+½ with §13.1 option 2, +½ with §13.2 option 2).
- **Step 5:** A-L1's FKs, no allocation insert, the guard `DO` first, no dev escape.
- **Step 6:** the guard migration is gone (it is step 5's first `DO`); only the docs and OpenAPI remain. ½ day.
- **Total:** about 6½ to 7½ days.
