# ADR 0041: A delivery split across purchase contracts (#130), and the split rules shared with the sale side (#121 part 2)

**Status:** **Proposed (2026-12-11, America/Sao_Paulo)**. Software Architect (with the Database Architect view). Nothing built. Track **Full** (money, payables, withholdings, commissions, a new link, a fiscal change). Needs the Database Architect's review (migrations M-P1, M-P2, M-F1, M-F2) and Code Reviewer + QA [Security] (company isolation of the ticket link, advisory locks across `finance` and `fiscal`). The one approval it needed (A-1, section 7) was **given by the user on 2026-12-11**; nothing waits for the user.

- **User decisions of 2026-12-11 (after revision 2):** **A-1 approved**: FX3 replaces the "one live note per sale" index with the per-basis/per-part index, in the release after FX1, as designed. **The note design (A3) approved as is**: per sacas or per ticket, never mixed within one ticket; every part shows its NF or "Sem nota"; a sale without a split keeps a single NF (its one part, "Por ticket", today's behaviour). **Q-1 not answered**: the design default stands, a fixação prices the whole part (PS4, option (a)); partial fixation stays open for the user.

- **Revision 3 (2026-12-11, W-1's finding):** `weighing` does not store the posted harvest; the ticket's harvest is read from its entry movement through a new `inventory` public query (PS1, slice IN-1), with no migration and no event change.
- **Revision 2 (2026-12-11, Database Architect review of `c805a771`, NOT APPROVED, every item folded):** three shared lock keys in `shared_kernel::locks` (`purchase_ticket_notes`, new `purchase_notes`, new `sale_notes`) with one order (A3.2, ADR 0037 Delta 7 §7.4); the ticket lock in finance's `FiscalNoteChanged` subscriber and a new level in finance's competence lock order (A3.2); the interim and final unique-violation mapping of FX1/FX3 and FX3's migration (A3.1); `complete=` in SQL (A2); the release order FX2 after M-P2 (section 6); M-P2's `CHECK`s and the competence join on `company_id` (A3.2, PS5); the over-contract race accepted (PS2); canceled purchases' notes (A3.2); PS4's price until #97 (PS4); coordination with ADR 0042 M1 (ADR 0037 Delta 7 §7.8).

- **Request:** the user, 2026-12-11 (`docs/delivery/decisions.md`): split a ticket across contracts on **both** sides, with a suggestion in contract order, the "Contrato completo" flag, "Acima do contrato" kept, and the note basis per part ("por sacas" or "por ticket"). Purchase side: one purchase per part, optionally linked to its ticket; a part on a contract a fixar enters with no price.
- **Specs (PO):** `docs/product/features/purchase-split.md` (#130: AC-1..AC-14, AC-3a, AC-6a, AC-9a; conflicts F-1..F-4) and `docs/product/features/sale-allocations.md` (#121: AC-8, AC-11, AC-21..AC-21c, AC-27a, AC-27b, AC-34; conflicts F-1..F-3), both on `agent/po-socio` @ `977a91a0` when this ADR was written.
- **Related:** ADR 0037 (sale allocations; its **Delta 7** applies this ADR to the sale side), ADR 0038 Amendment 2026-12-11 (`agent/adr0038-1211`: no Marco Filho settlement; answers #121 F-3), ADR 0028 (withholding competence by NF), ADR 0008 Delta 1 (tickets deleted at the scale, not built), ADR 0013 (negative balances), ADR 0034 D15 (waiver allocations; the D0 pattern of ADR 0037).
- **Module docs read:** root `CLAUDE.md`; `backend/crates/finance/CLAUDE.md`, `docs/purchases-sales-withdrawals.md`, `docs/stock-and-pricing.md`, `docs/contracts.md`, `docs/withholdings.md` (Competence), `docs/brokerage.md`, `docs/documents.md` (`fiscal_notes`, `missing_invoice`), `docs/harvest-position.md`, `docs/receiving-capacity.md`, `docs/integration.md`; `backend/crates/fiscal/CLAUDE.md`, `docs/invoices.md`, `docs/pending.md`, `docs/import.md`; `backend/crates/inventory/docs/tickets-and-purchases.md`; `backend/crates/weighing/docs/tickets.md`, `docs/stock.md`, `docs/scales-and-import.md`; `backend/docs/production-data.md`. Code read for the ports: `finance/src/application/ports/{ticket_directory,fiscal_note_reader}.rs`, `fiscal/src/application/ports/finance_directory.rs`, the `fiscal` and `finance.fiscal_notes` migrations, `shared_kernel/src/events/fiscal.rs`.
- **Production:** not queried. No existing row changes meaning; every migration is additive except A-1 (section 7), approved by the user on 2026-12-11.

## Why one ADR for the purchase side plus the shared rules, and a Delta on ADR 0037

The suggestion in order, "Contrato completo", "Acima do contrato" and the note basis are **one design used by both sides**; writing them twice would let them drift (ADR 0037 R-8 is the precedent). The purchase split itself is a different shape from the sale allocations: the user chose **one purchase per part** (each part already carries a price, a payable, withholdings, a commission and its own stock transfer), so there is no allocation table and ADR 0037 D0 does not apply. So: **this ADR** holds the shared rules (Part A) and the purchase split (Part B); **ADR 0037 Delta 7** applies Part A to the sale aggregate and amends D7.d, D7.f, D10, D11 and the slices. ADR 0037 is already 77 KB of decided allocation design; adding the purchase side there would bury both.

---

## Part A: rules shared by both sides

### A1. The suggestion in contract order (sale AC-27a, purchase AC-2)

One pure domain function in `finance` (`enterprise/services/fill_in_order.rs`), unit-tested, used by the sale side (built in ADR 0037 B4) and the purchase side (P2):

```
fill_in_order(candidates, quantity) -> { lines: [(contract_id, grams)], left: grams }
  candidates sorted by (delivery_from ASC, created_at ASC, id ASC)
  for each candidate with complete = false and remaining > 0:
      take = min(remaining, left); push (id, take); left -= take; stop at left = 0
```

- **Candidates.** Sale: open, not removed sale contracts of the sale's product and harvest whose principal or additional buyer is the sale's buyer (`Contract::is_buyer`). Purchase: open, not removed purchase contracts of the ticket's producer, product and harvest. A contract whose remaining is 0 or that is "Contrato completo" is listed (so the screen can show it and the user can add it by hand) but never filled.
- **Remaining** = `max(quantity − delivered_without_this_source, 0)`, where *this source* is the sale being re-split (its own active allocations are left out) or, for the purchase split, nothing (a new purchase is never already counted). So reopening a sale's split editor suggests the same list it saved.
- **Never written by the suggestion.** It is a read: `GET /sales/{id}/allocation-suggestion` (ADR 0037 Delta 7) and the `suggestion` of `GET /purchase-splits/{ticket_id}` (PS2 below) answer `candidates` (ordered, each with `number`, `delivery_from`, `quantity`, `delivered`, `remaining`, `complete`, `over_delivered`, pricing and price) and `lines`. The frontend edits the lines; "move the excess to the next contract" (sale AC-11, purchase AC-6) is the frontend walking the same ordered `candidates`.
- The user's example is the function's first test: A 1.000 sc with 900 sc delivered, B 1.000 sc with none, 400 sc → A 100 sc, B 300 sc, left 0.

### A2. "Contrato completo" and "Acima do contrato" (sale AC-27b, purchase AC-6a; resolves purchase F-4)

**Derived, never stored.** On both kinds of contract, `get` and `list` answer:

- `complete` = `delivered >= quantity` ("Contrato completo");
- `over_delivered` = `delivered > quantity` ("Acima do contrato"),

with `delivered` as each kind already defines it (a purchase contract: its purchases not `Canceled`; a sale contract: its active allocations of sales not `Canceled`, ADR 0037 D4). `GET /contracts` and the contracts totals take `complete=true|false`.

**The `complete=` filter runs in SQL, before pagination.** Today `delivered` is computed in Rust after the page is read (`contract_repository.rs`, the totals per page), so a filter on it in Rust would page wrongly and make the totals disagree with the list. The filter is added to `filter_contracts!` (used by the list, its count and the totals CTE) as a correlated sum per contract:

```sql
AND ($n::boolean IS NULL OR $n = (
  CASE c.kind
    WHEN 'purchase' THEN (SELECT COALESCE(SUM(i.quantity), 0) FROM finance.purchases p
                          JOIN finance.purchase_items i ON i.purchase_id = p.id
                          WHERE p.company_id = c.company_id AND p.contract_id = c.id
                            AND p.status <> 'canceled')
    ELSE (SELECT COALESCE(SUM(a.quantity), 0) FROM finance.sale_allocations a
          JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
          WHERE a.company_id = c.company_id AND a.contract_id = c.id
            AND a.ended_at IS NULL AND s.status <> 'canceled')
  END >= c.quantity))
```

Served by `purchases_contract_idx` (`contract_id WHERE contract_id IS NOT NULL`) and `sale_allocations_contract_idx` (`contract_id WHERE ended_at IS NULL`); no new index. The sum is the same definition as `delivered` in the totals (a repository test with the fake and Postgres checks that a contract is listed under `complete=true` exactly when its answered `complete` is true, both kinds, including a canceled purchase or sale and an ended allocation). Built in B2 (after the read switch, so the sale side sums allocations).

Why derived: the user's rule is exactly "flagged while delivered reaches the quantity, unflagged when a reversal or correction takes it below", which is what the formula says with no state to keep in step; a stored flag would need every path that changes `delivered` (purchase register, cancel, reversal, allocation set, ticket reversal, migration) to maintain it. The contract stays **open** until the user's `close`, as today. No column, no migration, no backfill: existing contracts show the flag from the first read (a read, not a change of data).

**Above the contract** (the rule of 2026-12-01 kept, ADR 0037 D2 Q-4 (c)): a line that takes a contract past its quantity (`delivered_without_this_source + line > quantity`) is refused with 422 unless the request carries `confirm_over_contract: true`; the sale side's code is `allocation_over_contract` (ADR 0037 D2), the purchase side's `purchase_over_contract`. A "Contrato completo" contract receives sacas only this way: it is never filled by the suggestion, and adding it by hand always meets the confirmation. The confirmation is recorded in the audit `after` of the write (`confirm_over_contract: true`, with each contract's excess).

### A3. The note basis per part (sale AC-21..AC-21c, purchase AC-10; resolves both specs' F-1)

**The model, same words on both sides.** A *ticket* is one sale (sale side; one per outbound movement) or one inbound ticket's purchases (purchase side). Its *parts* are: on a sale, each active allocation, keyed by its **contract** (one active allocation per contract, ADR 0037 D1), plus the priced remainder ("venda avulsa", the part with no contract); on a ticket's purchases, each purchase (one purchase per part). Its notes have one **basis**:

- **"Por ticket"**: one note covers every part;
- **"Por sacas"**: one note per part, covering only that part.

Invariants (both sides): no part is covered by two live notes; a ticket never has notes of both bases at once; the basis is set by the first live note and is free again when no live note is left ("live": an issued note `processing` or `authorized`; a received note not removed). Each part answers its cover: `{ invoice_id, number, basis }` or `null` ("Sem nota"); the screens show "NF {número} · por sacas", "NF {número} · por ticket", or "Sem nota".

Why the part is keyed by the **contract** on the sale side and not by the allocation id: an allocation is ended and recreated when its quantity changes (D0 invariant 6), so a note pointing at an allocation id would dangle after any correction; the contract is stable, and one active allocation per (sale, contract) is a database fact. Moving a part to another contract is, by this key, ending one part and starting another, which the lock rules of A4 treat as a change of both parts' value.

#### A3.1 Sale side: issued notes (`fiscal.issued_invoices`)

- **Columns (M-F1, additive):** `basis TEXT NOT NULL DEFAULT 'ticket'` with `CONSTRAINT issued_invoices_basis_check CHECK (basis IN ('ticket', 'sacas'))`, and `part_contract_id UUID` (only with `'sacas'`; `NULL` with `'sacas'` = the remainder part), with `CONSTRAINT issued_invoices_part_check CHECK (basis = 'sacas' OR part_contract_id IS NULL)`. Every existing note is one note per sale, so `'ticket'` is its true basis: the default is the meaning, not a guess. Both `CHECK`s are declared on the new columns, which every existing row passes by its default; the migration still runs a `DO` count (no row with `basis <> 'ticket'`) as the rule asks.
- **Issue, preview, retry:** `POST /invoices/issue` and `/issue/preview` take `basis` (default `ticket`, today's behaviour) and, with `sacas`, `part: { contract_id: Uuid | null }` (`null` = the remainder). Validation:
  - `ticket`: the sale is fully priced (today's rule; sale AC-8), the recipient a buyer of **every** allocated contract (ADR 0037 D10, unchanged); items and duplicatas from the whole sale (`FinanceDirectory.sales`, unchanged).
  - `sacas`: the part exists (an active allocation to that contract, or a remainder with a typed price above 0 grams) and is fully priced (a `ToBeFixed` part: every item priced by fixations; sale AC-21a, fiscal Pending 3 unchanged); the recipient is a buyer of that contract (`Contract::is_buyer`), or the sale's buyer for the remainder; items and duplicatas from **that part only**, read through a new `FinanceDirectory.sale_part(company_id, sale_id, contract_id: Option<Uuid>) -> SaleInfo` (same shape as `sales`: the part's items, its receivable's installments or its items' shares of fixation receivables, `contract_buyer_ids` of that contract).
- **Exclusivity**, under a transaction-level advisory lock per sale **shared with `finance`**, taken before any read of the sale's notes, in issue and retry: `shared_kernel::locks::sale_notes(company_id, sale_id) -> String` = `'sale-notes:<company_id>:<sale_id>'`, taken with `pg_advisory_xact_lock(hashtextextended($1, 0))` (the pattern of `note_writes.rs:243`) and held from before the read of the notes and the re-read of the sale `version` (through `FinanceDirectory`, another connection) through the commit that moves the note to `processing`. `finance` takes the same key first in every transaction that changes a sale's parts (ADR 0037 Delta 7 §7.4), so the version re-read never misses an uncommitted allocations PUT. Inside it: `ticket` is refused when the sale has any live note (`sale_note_basis_conflict` if a `sacas` one, today's `sale_already_invoiced` if a `ticket` one); `sacas` is refused when the sale has a live `ticket` note (`sale_note_basis_conflict`) or the part already has a live note (`sale_part_already_invoiced`). ADR 0037 D11's `sale_changed` re-read of the sale `version` when the note moves to `processing` stays and covers a split changed while the note was being built.
- **Database safety net:** today `issued_invoices_active_sale_key` (unique `sale_id` among `processing`/`authorized`) allows one live note per sale, which is exactly "Por ticket" and blocks "Por sacas". Its replacement by `UNIQUE (sale_id, basis, part_contract_id) NULLS NOT DISTINCT WHERE status IN ('processing', 'authorized')` is a **drop of an index plus a new unique index**: it needs the user's explicit approval (A-1, section 7). Until then, "Por ticket" works in full and "Por sacas" can issue only one live note per sale: the code is the same, only the database net differs.
  - **The index name is in the code.** `ACTIVE_SALE_CONFLICT = "issued_invoices_active_sale_key"` (`fiscal/src/application/repositories/traits/invoice_repository.rs:16`) is mapped to 422 `sale_already_invoiced` (`invoice/issuing.rs:107`, `infra/database/invoice_repository.rs:1965`), and `invoice/issue.rs:118` **retries** every other unique-violation name. **FX1 (interim):** a second live "Por sacas" note on a sale that the old index refuses answers 422 `sale_already_invoiced` (today's `ALREADY_INVOICED` text, "Esta venda já tem uma nota emitida em processamento ou autorizada.") through today's mapping; FX1 does not touch the mapping, and the system's own check under the lock refuses everything else first with its own code. The PO adds to AC-21 that, until A-1, "Por sacas" issues one note per sale.
  - **FX3 (with A-1):** the new index is named `issued_invoices_active_part_key`; FX3 maps **both** names (old and new, so the code is right before and after its migration runs) as non-retryable in `issue.rs`'s retry guard, and maps a violation of the new one by the request's basis: `ticket` → `sale_already_invoiced`, `sacas` → `sale_part_already_invoiced` (the same code and text as the system's own check; text for the PO). A test per name proves neither is retried.
  - **FX3 migration**, one transaction, `SET LOCAL lock_timeout = '5s'`: a `DO` block that raises if any `(sale_id, basis, part_contract_id)` has two live rows (cannot happen under the old index, proven anyway); `CREATE UNIQUE INDEX issued_invoices_active_part_key ON fiscal.issued_invoices (sale_id, basis, part_contract_id) NULLS NOT DISTINCT WHERE status IN ('processing', 'authorized')` (PostgreSQL 15+, already used by `stock_balances_key`, `harvest_closing_owners_key`, `payroll runs_key`; no `COALESCE` sentinel, so a part's `NULL` is the remainder by meaning, not by a magic uuid); then `DROP INDEX fiscal.issued_invoices_active_sale_key`. Down (development only): the reverse, refused by a `DO` while any sale has two live notes.
- **Event:** `FiscalNoteChanged` gains `sale_basis: Option<String>` and `sale_part_contract_id: Option<Uuid>` (`#[serde(default)]`: events already stored, and the startup snapshot replay, read as "ticket"; `shared_kernel`, shared change I-0). `finance.fiscal_notes` stores them (M-P2), so `documents`' `missing_invoice` of a `sale_allocation` receivable is exact per part (ADR 0037 Delta 7 §7.5).

#### A3.2 Purchase side: received notes (`fiscal.invoice_operations`)

The producer's note is a received note linked by `invoice_operations` to **one** operation (1:1 by `invoice_id`, kept: "a note links to at most one operation" holds). "Por ticket" is a note linked to a **new operation kind**, the ticket's purchases:

- `InvoiceOperation::PurchaseTicket(ticket_id)`, stored `operation = 'purchase_ticket'`, `operation_id = ticket_id`. Checked with `FinanceDirectory` like any operation: it exists when the ticket has at least one purchase not `Canceled` of the company (new `FinanceDirectory.ticket_purchases(company_id, ticket_id) -> Vec<Uuid>`). The `invoice_operations_operation_check` is widened by content (M-F2, the way `20261107120000` added `'title'`); the text value is only added.
- "Por sacas" is today's link `Purchase(id)` on a purchase that has a ticket.
- **Rules**, in every `fiscal` path that sets or changes a received note's operation (attach, update, import confirm, hand-attach restore), when the operation is `Purchase(p)` with `p` linked to a ticket (`FinanceDirectory.purchase_ticket(company_id, purchase_id) -> Option<Uuid>`) or `PurchaseTicket(t)`, under the shared lock keys in the order below (the ticket's and, for `Purchase(p)`, the purchase's), before any read of the notes: a `purchase_ticket` note is refused when the ticket already has a live `purchase_ticket` note or any of its purchases has a live note (`ticket_note_basis_conflict`); a `Purchase(p)` note is refused when `p`'s ticket has a live `purchase_ticket` note (`ticket_note_basis_conflict`) or `p` already has a live note (`purchase_part_already_has_note`). Purchases with **no** ticket keep today's rule ("an operation can have several invoices"): the basis concept does not apply to them.
- **A `Canceled` purchase is not a part.** Its live note (if any) is left as it is, but it counts in no ticket-basis rule: it neither blocks a `purchase_ticket` note on its ticket, nor counts as "a purchase with a live note" on a link, nor keeps a ticket's basis set; `FinanceDirectory.ticket_purchases` already answers only purchases not `Canceled`, and every rule above reads the notes of those purchases only. A `purchase_ticket` note whose ticket has only canceled purchases left stays linked (a note is never unlinked by finance) and covers nothing; the purchases' screens show no cover for a canceled purchase.
- **Two lock keys shared by two modules** (the note side in `fiscal`, the link side in `finance`, PS2), both in `shared_kernel::locks` (I-0), both taken with `pg_advisory_xact_lock(hashtextextended($1, 0))` and held to the commit:
  - `purchase_ticket_notes(company_id, ticket_id)` = `'purchase-ticket-notes:<company_id>:<ticket_id>'` (the ticket);
  - `purchase_notes(company_id, purchase_id)` = `'purchase-notes:<company_id>:<purchase_id>'` (one purchase's notes and link).

  **Order, everywhere: every ticket key (sorted by `ticket_id`), then every purchase key (sorted by `purchase_id`), then rows** (and, in `finance`, the competence levels 0 onwards, below). Each side reads the other's committed state (through its port, on another connection) only **after** taking its keys.
  - **`fiscal`, `Purchase(p)`** (attach, update, import confirm, restore): the ticket of `p` is not known before a lock, and a link may be committing. So: (1) read `t0 = FinanceDirectory.purchase_ticket(p)`; (2) take `purchase_ticket_notes(t0)` when `t0` is some; (3) take `purchase_notes(p)`; (4) re-read `t1 = purchase_ticket(p)`; when `t1 ≠ t0`, refuse 409 `conflict` (the client repeats; a link moved under it). Then the basis checks above. An update that moves a note from one operation to another collects the tickets and purchases of the **old and new** operation and takes them in the order above.
  - **`fiscal`, `PurchaseTicket(t)`:** `purchase_ticket_notes(t)` (and the old operation's keys on an update), then the checks; no purchase key is needed, since every write of a note on one of `t`'s purchases, and every link to or unlink from `t`, takes `t`'s key.
  - **`finance`, link** (`PATCH /purchases/{id}` with `ticket_id`): the **new** ticket's key, then `purchase_notes(p)`; **unlink** (`ticket_id: null`): the **old** ticket's key (read from the purchase before the lock, re-read after it with the purchase row's `version`; a change answers 409 `conflict`), then `purchase_notes(p)`. The split (`POST /purchase-splits`) takes only the ticket's key (its purchases are new and have no notes).
  - Why both keys: a note on `p` attached while `p` is being linked to a ticket that has a `purchase_ticket` note would otherwise take no common lock (fiscal saw no ticket; finance locked only the ticket), and `p` would be covered twice. With `purchase_notes(p)` they meet: whichever commits second either sees the other's row (finance reads the note after the lock) or sees the ticket change (fiscal's re-read) and stops.
- **Withholding competence (ADR 0028):** a live `purchase_ticket` note counts for every purchase of that ticket exactly as a note linked to the purchase does: source (a) of Resolving it becomes "the received invoices active in `fiscal_notes` linked to the purchase, **or to its ticket** (`operation = 'purchase_ticket' AND fiscal_notes.operation_id = purchases.ticket_id AND fiscal_notes.company_id = purchases.company_id`), or to its producer payable". Moves happen, as today, in finance's `FiscalNoteChanged` subscriber (for a `purchase_ticket` note: the purchases of the old and new ticket) and, new, in the purchase's ticket **link or unlink** (PS2: resolves that purchase in the same transaction, under lock 1 like a documents write). The `finance.fiscal_notes.operation` check is widened by content (M-P2). `missing_invoice` on a purchase's payable is false when such a ticket note is active (same join, with `company_id`).
- **The subscriber takes the ticket key too.** Without it, a link of `p` to `t` and the `FiscalNoteChanged` of a `purchase_ticket` note on `t` both run under lock 1 **shared**, and neither sees the other's uncommitted row: the subscriber resolves `t`'s purchases without `p`, the link resolves `p` without the note, and `p`'s competence ignores the note. So, when the event's **old or new** link is `purchase_ticket`, the subscriber takes `purchase_ticket_notes` of those tickets (sorted by `ticket_id`, blocking, not a try) as the first statements of its transaction (after the inbox row), **before** levels 0 and 1; then it reads `t`'s purchases. A link waiting on that key then reads the committed note; a link that committed first is seen by the subscriber's read. **Finance's competence lock order** (`backend/crates/finance/docs/integration.md`, ADR 0028) gains a level before 0: **T. the `purchase-ticket-notes` keys (by `ticket_id`), then the `purchase-notes` keys (by `purchase_id`)**; then 0, 1 (shared, try) and onwards as today. The subscriber, the link/unlink and the split are the only finance paths that take level T; none takes it after level 0. The implementing `backend-dev` (P3-fin) updates `integration.md`'s lock-order bullet and the `FiscalNoteChanged` subscriber row in the same change. Test (Postgres, P3-fin): a link and a `purchase_ticket` event on the same ticket at once, both orders, the purchase's month ends with the note counted.

### A4. Locks after a note, per part (sale AC-21c; resolves #121 F-2)

ADR 0037 D7.f locks "the sale" when it has a live note. With a basis it locks **the parts the note covers** (ADR 0037 Delta 7 §7.4 spells out the PUT): `ticket` basis → every part, and D7.f's value (`sale_invoiced_value_change`) and installments (`sale_invoiced_terms_change`) checks compare the whole sale, as decided; `sacas` basis → only the covered parts, and the same two checks compare **each covered part** (its value; the multiset of its receivable's or fixation shares' `(due_on, amount)`). A part keyed by contract that disappears or changes quantity changes its value, so moving quantity into or out of a covered part is refused with `sale_invoiced_value_change`, the code AC-32 already names. Uncovered parts change as AC-29 to AC-31a say. The purchase side has no equivalent lock: a purchase never changes its price or contract once priced (AC-9).

---

## Part B: the purchase split (#130), sections PS0 to PS6

### PS0. Shape

- **One purchase per part** (user, 2026-12-11), each registered by today's rules ([Registering a purchase](../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase)), with an **optional link to its ticket**: `finance.purchases.ticket_id`. A purchase belongs to at most one ticket; a purchase with no ticket (taken from the producer's accumulated balance) stays valid and `POST /purchases` stays as it is.
- **No allocation table.** The ticket is not a `finance` record (it lives in `weighing`), so D0's source-side table and trigger cannot hold it; the purchase already is the share. The source-side invariant (Σ the ticket's purchases not `Canceled` ≤ the ticket's final weight) is checked in the use case under the ticket's advisory lock (PS2); the weight is another module's data, so no database trigger can check it.
- **The balance does not change meaning** (purchase spec, Out of scope): a purchase still takes from the producer's balance of the harvest; the ticket link is traceability. `docs/stock-and-pricing.md`'s "which ticket the sacas came from doesn't matter" becomes "doesn't matter to the balance; a purchase may name its ticket for traceability" (resolves purchase F-2's first half; the PO writes it).

### PS1. Reading the ticket (resolves purchase F-2's second half)

New method on `finance`'s existing `TicketDirectory` port (additive; `find` and the service-ticket methods unchanged):

```rust
async fn purchase_tickets(&self, company_id: Uuid, ids: &[Uuid])
    -> Result<Vec<PurchaseTicketInfo>, UseCaseError>;

pub struct PurchaseTicketInfo {
    pub id: Uuid,
    pub scale_code: String,
    pub direction: TicketDirection,
    pub third_party: bool,
    pub final_weight_grams: Option<i64>,
    pub owner_id: Option<Uuid>,          // partner of the Producer participant
    pub product_id: Option<Uuid>,        // product of the product alias
    pub harvest_id: Option<Uuid>,        // the harvest the stock posted the entry to
    pub stock_status: PurchaseTicketStock, // Posted | Reverted | Other
    pub removed: bool,                   // deleted_at set
    pub deleted_at_scale: bool,          // ADR 0008 Delta 1's "Excluído na balança"; false until built
    pub second_weighing_at: DateTime<Utc>,
}
```

Implemented in `app` (adapter `weighing_ticket_directory.rs`) from two public queries, joined in the adapter:

- **`weighing::find_purchase_tickets(pool, company_id, ids)`** (W-1, built on `agent/w1-weighing` @ `9241c5e6`): unlike `find_service_tickets`, it **includes removed tickets** (the alert of AC-9a needs them), ordered by `(second_weighing_at, id)`, and answers the ticket's **`stock_movement_id`** (its entry movement in `inventory`, set only while the stock is `Posted` or `ReversalRequested`), not a harvest.
- **`inventory::find_movement_harvests(pool, company_id, movement_ids) -> Vec<(movement_id, Option<harvest_id>)>`** (new slice IN-1): the harvest of each entry movement's line (`inventory.movement_lines.harvest_id`, by its primary key `(movement_id, line)`, filtered by `company_id`). This is the harvest the stock actually posted the entry to, whether the user chose it or `inventory` picked it by date.

**Decision (revision 3, 2026-12-11, after W-1 found the gap):** `weighing` does not store the posted harvest (`weighing.ticket_stock.harvest_id` holds only a harvest the user chose; when none is chosen `inventory` picks it by date, and `TicketStockPosted` carries only `movement_id`). Option (a) is chosen: the adapter resolves the harvest from the entry movement through `inventory`, which already holds it for every posted ticket, old and new. **No migration, no event change, no existing row touched**, and the answer is right for tickets posted before this ADR. Rejected (b): `TicketStockPosted` gaining an optional `harvest_id` and `weighing` storing `ticket_stock.posted_harvest_id`: three modules and `shared_kernel` change, and existing rows would need a backfill read from `inventory` (a change of existing data), for a value `inventory` already answers.

The adapter answers `harvest_id: None` when the ticket has no `stock_movement_id` (not `Posted`: the split refuses it anyway, `ticket_not_purchasable`) or the movement is absent. Only the company's tickets and movements come back; a foreign or nonexistent id is simply absent. Two batched calls per page (R-3). **After ADR 0008 Delta 1's B1 (PR #11) merges**, `find_purchase_tickets` adds one field for the "removed at the scale" state, mapped to `deleted_at_scale` (`false` until then); a one-line follow-up in `weighing` and the adapter, owned by whichever of W-1's follow-up and P4 runs after the merge.

**The scale alert (AC-9a) is derived at read time, no event:** a purchase whose ticket is `removed`, `deleted_at_scale`, or not `Posted` answers `ticket_alert: "ticket_reverted"`, shown "Ticket estornado na balança: confira as compras deste ticket."; a ticket whose purchases not `Canceled` sum above its current final weight (a weight corrected down at the scale) answers `ticket_alert: "purchases_exceed_ticket"` with the excess, shown "As compras deste ticket passam do peso dele em {kg} kg." (a text for the PO). Rejected: a subscriber on the ticket's reversal storing a flag on the purchases (state to keep in step with a ticket that can be reposted; ADR 0019 fact 1's lesson that a status alone can't tell). `finance` already hears the ticket entry's reversal (`MovementRegistered`, service contracts) and changes nothing more for purchases: they stay (user, Q-3).

### PS2. The split, the link, and the view

**`POST /purchase-splits`** (owner or `purchase:create`; `GrainMerchant` router only, as purchase contracts' screens, AC-14):

```json
{ "ticket_id": "…", "purchased_on": "2026-12-11",
  "expected_in_deposit": 24000000,            // optional; 409 conflict when it differs (the assistant binds it, AC-13)
  "confirm_over_contract": false, "confirm_negative_balance": false,
  "lines": [ { "contract_id": "…", "quantity": 6000000 },
             { "spot_price": { "board_price_id": null, "premium": 200 }, "quantity": 18000000,
               "withholding_tax_ids": null, "installments": null } ] }
```

`RegisterPurchaseSplitUseCase`, one transaction, all lines or none (AC-3):

1. **Ticket** (`TicketDirectory.purchase_tickets`): of the company (absent → 404 `not_found`, identical body for a foreign id), inbound, not `third_party`, `Posted`, not removed, with an owner and a `Grain` product; otherwise 422 `ticket_not_purchasable` ("Este ticket não pode receber compras: precisa ser uma entrada de produtor lançada no estoque."). The purchases' producer, product and harvest are the ticket's (`owner_id`, `product_id`, posted `harvest_id`), never typed.
2. **Lines:** 1 to 20 (`invalid` on `lines`, the sale side's limit), each `quantity > 0` ("Informe uma quantidade maior que zero."), exactly one of `contract_id` and `spot_price`. A contract line: a purchase contract of the ticket's producer, product and harvest (`contract_mismatch`, `contract_harvest_mismatch`), open (`contract_closed`), not removed (404); one failing line refuses all (AC-5). Two lines may name the same contract (each is its own purchase).
3. **Above the contract** (A2): summed per contract over the request's lines; refused 422 `purchase_over_contract` with each contract's excess in `details` unless `confirm_over_contract: true`. **Race accepted:** `POST /purchases` does not bump the contract's `version`, so a purchase registered on the same contract between the split's read of `delivered` and its commit is not seen, and the split can take the contract past its quantity without the confirmation. This is accepted: "Acima do contrato" is a confirmation the user gives, not a hard limit (the over-delivery is allowed with it, and the contract shows `over_delivered` afterwards). The split reads each contract's `version` **no later than** its `delivered` (same statement or before), so the CAS of step 7 catches every write that does bump it (contract update, another split, a link).
4. **Within the ticket** (AC-4): after taking the ticket's advisory lock (A3.2's key, first statement of the commit transaction), the sum of the ticket's purchases not `Canceled`, re-read inside the transaction, plus the lines, must not pass `final_weight_grams`; otherwise 422 `purchase_split_exceeds_ticket` ("A soma passa do peso do ticket em {kg} kg."), and with `expected_in_deposit` given and different, 409 `conflict`.
5. **Negative balance:** today's advisory check (ADR 0013) on the lines' total against the producer's balance of that harvest; `confirm_negative_balance` as on `POST /purchases`.
6. **Each line becomes a `Purchase`** with `ticket_id`, by today's rules: a `Fixed` contract's price; a spot price; a `ToBeFixed` contract **unpriced and allocated** (PS4). Withholdings, the payable (only when priced), the broker's commission on the contract (`PerSack` at once; `Percentage` once priced), `PurchaseRegistered` per purchase, an `ActionPerformed` and an audit `finance.purchase.register` per purchase with `ticket_id` and, when confirmed, `confirm_over_contract` (AC-12).
7. **Commit order:** ticket key (A3.2's level T) → contracts touched, deduplicated and sorted by `id` (ADR 0037 D0's order and `commit`'s sorted `touched_contracts`, version CAS) → purchases. `40P01`/`40001` → 409 `conflict` (ADR 0037 B1).

The answer is the view below.

**`GET /purchase-splits/{ticket_id}`** (owner or `purchase:read`): `ticket` (`scale_code`, `final_weight`, producer, product, harvest and their names, `second_weighing_at`, `ticket_alert`), `purchases` (each with contract number or "Pela lousa", quantity, price or `awaiting_fixation`, status, `note` cover per A3.2, `ticket_alert`), `purchased_quantity`, `in_deposit_quantity` (`final_weight − purchased`, may be negative with `purchases_exceed_ticket`), and, with P2, `candidates` and `suggestion` (A1, filled up to `in_deposit_quantity`). Foreign ticket: 404.

**`GET /purchases?ticket_id=`** filters; every purchase answers `ticket_id`, `ticket_scale_code` (`TicketDirectory`), `ticket_alert`, `awaiting_fixation`, `fixed_on` and its `note` cover; a purchase without ticket answers `ticket_id: null` ("Sem ticket", AC-7). `GET /purchases?contract_id=` (the contract screen) carries the same.

**Linking an existing purchase (AC-8):** `PATCH /purchases/{id}` takes `ticket_id` (owner or `purchase:update`): a ticket as in step 1 of the purchase's producer, product and harvest, the purchase not `Canceled`, not linked to another ticket (`purchase_already_linked`, "Esta compra já está ligada ao ticket {código}."), and, under the ticket's and the purchase's lock keys (A3.2's order), the ticket's purchases still within its final weight (`purchase_split_exceeds_ticket`). `ticket_id: null` unlinks (the way back from a wrong manual link; a point for the PO to add to AC-8). Notes, under the same lock, read through the port (A3.2): linking a purchase with more than one live note, or with its own note to a ticket with a `purchase_ticket` note, is refused (`ticket_note_basis_conflict`); unlinking the last purchase of a ticket that has a `purchase_ticket` note is refused (`ticket_note_basis_conflict`: the note would cover nothing). Audited `finance.purchase.ticket_link` (before/after). Resolves the purchase's withholding competence (A3.2). No migration links an existing purchase (AC-8: none gets a ticket by itself).

### PS3. Corrections and the scale (AC-9, AC-9a)

Unchanged mechanism: a wrong part is undone by reversing that purchase's `Purchase` transfer (`Canceled`, or `Reverted` with a settled payable); its quantity returns to the ticket's free quantity; a priced purchase's contract never changes. A ticket reversed, deleted at the scale, or removed leaves its purchases as they are, with the derived alert (PS1). For ADR 0008 Delta 1 (not built), a point for its owner: whether a ticket with linked purchases counts as "linked" (review instead of automatic reversal); its entry's reversal usually already falls under "an entrada whose reversal `inventory` refuses below zero".

### PS4. A part on a purchase contract a fixar (AC-3a; resolves purchase F-3)

The user's rule changes three statements of the finance docs; the smallest change that carries it:

1. **"A purchase gets its `contract_id` only when priced"** becomes: **a purchase may be allocated to a `ToBeFixed` contract while unpriced**, only through the split (a line on such a contract). It is `Pending` with `contract_id` set, no spot price, one unpriced item, no payable; answered `awaiting_fixation: true`, shown "A fixar". The grain moves to the company's stock as for any purchase (`PurchaseRegistered`). Its contract's `delivered` counts it; the contract's `fixed` (today "the same as `delivered`" for a purchase contract) becomes its **priced** purchases, and `unpriced_delivered` is answered for a purchase contract a fixar too (its `awaiting_fixation` purchases). The contracts totals' SQL already treats a delivered-and-unpriced purchase as unpriced `to_move` (`docs/contracts.md`, Contracts totals: "handled by the SQL and the fake but not built in a test"); P1b adds that test. The harvest position counts it in `bought_unpriced`, the receiving capacity in `pending_purchases_value` (at the lousa in effect, as any `Pending` purchase; adding the contract's `premium` is a point for the PO, not built). A `Percentage` commission waits for the price, a `PerSack` one is earned at once (today's rules).
2. **"A purchase contract has no fixations"** stays true: no `Fixation` record is created for a purchase contract (`fixation_not_allowed` unchanged). **The fixação of a part is the pricing of that purchase**: `POST /purchases/{id}/fixation` (owner or `purchase:update`), `FixPurchaseUseCase`, only for a purchase `awaiting_fixation` (else 422 `purchase_not_awaiting_fixation`, "Esta compra não está esperando fixação."), with `{ fixed_on, board_price_id?, withholding_tax_ids?, installments? }`: `fixed_on` not in the future and not before `purchased_on`; the price is the lousa entry in effect at the end of `fixed_on` (or the named entry in effect on `fixed_on`) **plus the contract's `premium`**, as a `ToBeFixed` purchase is priced today. A price typed apart from lousa + premium is #97's "Negociar preço" (`price:negotiate`, decided, not built) and arrives with #97 on this same route. **Until #97, a fixação is priced only at the lousa + `premium`**: AC-3a's "at the price the user types (by default the lousa plus premium)" is met only for its default. *Note for the PO:* AC-3a says until #97 the price is the lousa in effect on `fixed_on` (or a named lousa entry of that day) plus the contract's `premium`; typing another price arrives with #97. It is allowed on a contract closed since (the part is already delivered; closing must not strand unpriced grain). In one transaction: the item priced, `fixed_on` stored, withholdings computed (competence as today for a purchase priced by `update`), the payable generated, a `Percentage` commission valued, `Priced`; audit `finance.purchase.fix`.
3. **"Its date"** for the titles (`docs/stock-and-pricing.md`, Titles) of a purchase priced by its fixação is **`fixed_on`**, for every modality (`OnFixation`: `fixed_on` + days; `Term`: `payment_due_on` or `fixed_on` + days; `OnDelivery`: `fixed_on`), mirroring a sale contract's fixation; the commission's `earned_on` stays `purchased_on` (the delivery). `PATCH /purchases/{id}` with `spot_price` or `contract` on an `awaiting_fixation` purchase is refused 422 `purchase_awaiting_fixation` ("Esta compra está num contrato a fixar: o preço vem na fixação."), so its contract never changes.

What stays: `POST /purchases` with a `ToBeFixed` contract still prices at registration (a producer fixing from his accumulated balance, "he chooses the moment"); the split always enters such a line unpriced (user, Q-5). A fixação prices the **whole part** (question Q-1, section 8, for fixing part of a part).

### PS5. Migrations (finance)

**M-P1 `2026121210xxxx_add_purchase_ticket.up.sql`** (additive; `finance.purchases` is not a large table; one transaction):

```sql
SET LOCAL lock_timeout = '5s';
ALTER TABLE finance.purchases ADD COLUMN ticket_id UUID, ADD COLUMN fixed_on DATE;
CREATE INDEX purchases_ticket_idx ON finance.purchases (company_id, ticket_id) WHERE ticket_id IS NOT NULL;
```

No backfill, no `CHECK` on existing rows (the "awaiting fixation" shape and `fixed_on` only with a contract are domain invariants with repository tests), no foreign key (the ticket is `weighing`'s, read through the port, as `freights.ticket_id`). Down: drops the index and the columns, refused by a `DO` block while any row has either column set (development only).

**M-P2 `…_widen_fiscal_notes_for_split.up.sql`** (additive): `finance.fiscal_notes` adds `sale_basis TEXT` and `sale_part_contract_id UUID` (nullable; `NULL` = ticket, as every stored note), with `CONSTRAINT fiscal_notes_sale_basis_check CHECK (sale_basis IS NULL OR sale_basis IN ('ticket', 'sacas'))` and `CONSTRAINT fiscal_notes_sale_part_check CHECK (sale_part_contract_id IS NULL OR sale_basis = 'sacas')` (new nullable columns: every existing row passes; a `DO` count proves it); its operation check is widened by content to accept `'purchase_ticket'` (read `pg_get_constraintdef`, add the new `NOT VALID`, drop the old, `VALIDATE` in a later migration of the release, as ADR 0037 D3 R2 step 2; the down removes only `'purchase_ticket'`, refused while a row has it).

**Export:** `financeiro/compras.csv` adds `ticket_id` and `fixed_on` (`data_export` contents doc). **Purge:** unchanged (new columns, no new table).

### PS6. Assistant (AC-13)

`finance_purchase_split` (`write`, generic preview/apply from `openapi.json`) with an enricher in `backend/mcp/src/enrichers.rs` that reads `GET /purchase-splits/{ticket_id}` and binds `expected_in_deposit`: "Ticket {código} ({sc} sc) de {produtor}: contrato {nº} → {sc} sc a R$ {preço}; contrato {nº} → {sc} sc a fixar; pela lousa → {sc} sc a R$ {preço}; em depósito: {sc} sc", the payables and commissions created, and the "Acima do contrato" warnings. `apply_confirmed` sends exactly those lines; a changed free quantity answers 409. `finance_purchase_fix` (`write`) for the fixação. Closed until the enrichers exist (AC-13).

---

## 6. Slices, owners, and what runs in parallel

Module rule: one owner per module at a time, so all `finance` backend work is **one lane, in order**; `fiscal`, `weighing`, the frontend features and the integration tasks are other lanes. ADR 0037 Delta 7 §7.6 lists the sale slices; the whole plan is here so the order is in one place.

**Plan first (shared changes, one `backend-dev` Integration task, before the module lanes need them):**

| # | What | Files |
|---|---|---|
| I-0 | `shared_kernel::locks::purchase_ticket_notes(company_id, ticket_id)`, `purchase_notes(company_id, purchase_id)` (A3.2) and `sale_notes(company_id, sale_id)` (A3.1, ADR 0037 Delta 7 §7.4), each `-> String`; `FiscalNoteChanged` gains `sale_basis`, `sale_part_contract_id` (`#[serde(default)]`) and `OPERATIONS` gains `"purchase_ticket"`, with the events doc | `crates/shared_kernel/` |

**Lanes (each slice ≤ 1 day; QA by `backend-qa` / `frontend-qa` per slice; `security-qa` on the whole change):**

| Lane | Slice | Owner | What | Depends |
|---|---|---|---|---|
| UX | D-1 | `ux-ui-designer` | purchase split dialog on the ticket, "Compras deste ticket" panel (parts, "Em depósito", notes, alerts), the fixação dialog, "A fixar"; on the sale editor: the suggestion, "Contrato completo", the excess to the next contract, the note per part on sale and contract screens; the note issue dialog's basis and part | specs (now) |
| finance | B2, B3, B4 | `backend-dev` Owns: finance | ADR 0037 B2 (+ `complete`, `over_delivered`, `complete` filter, A2), B3 (+ `missing_invoice` for `sale_allocation` titles), B4 (+ `fill_in_order`, `GET /sales/{id}/allocation-suggestion`) | B1 (on main) |
| finance | B5a | same | ADR 0037 Delta 7 §7.4 locks per part; `FiscalNoteReader.sale_notes`; allocations' `note`; M-P2; `missing_invoice` per part | B4, I-0 |
| finance | P1a | same | M-P1; `ticket_id`; `TicketDirectory.purchase_tickets` (trait + fake); `POST`/`GET /purchase-splits`; `GET /purchases?ticket_id=`; link/unlink (without the note checks); ticket and purchase keys in A3.2's order (unlink: the old ticket's); `purchase_over_contract`; derived alerts; audit; export | I-0 (lock key); W-1 and IN-1 for the adapter only |
| finance | P1b | same | PS4: `awaiting_fixation`, `POST /purchases/{id}/fixation`, `fixed_on` in titles, `fixed`/`unpriced_delivered` of purchase contracts, `purchase_awaiting_fixation`, the totals test | P1a |
| finance | P2 | same | the split view's `candidates` and `suggestion` (A1, reusing ADR 0037 B4's function) | P1a, B4 |
| finance | P3-fin | same | `FiscalNoteReader.purchase_notes`; purchases' `note`; the link's note checks; competence source (a) with ticket notes and the link/unlink resolve; `missing_invoice` with ticket notes | P1a, M-P2 (B5a) |
| fiscal | FX1 | `backend-dev` Owns: fiscal | M-F1 (columns, no index change); `basis`/`part` on issue, preview, retry; recipient per part; the shared `sale_notes` lock held from the version re-read through the `processing` commit (`sale_changed`); the interim `sale_already_invoiced` mapping (A3.1); `FinanceDirectory.sale_part` (trait + fake); the event fields; public query `sale_notes` | I-0 (now, parallel to finance) |
| fiscal | FX2 | same | M-F2 (`purchase_ticket`); `InvoiceOperation::PurchaseTicket`; the basis rules on attach, update, import confirm, restore under the ticket and purchase keys (A3.2's order and re-read); `FinanceDirectory.ticket_purchases`, `purchase_ticket` (trait + fake); public query `purchase_notes` | FX1; **ships only with or after M-P2 (B5a)**, see Releases |
| fiscal | FX3 | same | the index swap of A-1 (**approved by the user 2026-12-11**; the release after FX1): the migration of A3.1 and the remapping of both index names (non-retryable; `sale_already_invoiced` / `sale_part_already_invoiced`) | A-1 (approved), FX1 in production |
| weighing | W-1 | `backend-dev` Owns: weighing | public query `find_purchase_tickets` (PS1), removed tickets included, ordered `(second_weighing_at, id)`, answers `stock_movement_id` (no harvest); the "removed at the scale" field once PR #11 is merged | now (built, `agent/w1-weighing` @ `9241c5e6`) |
| inventory | IN-1 | `backend-dev` Owns: inventory | public query `find_movement_harvests(pool, company_id, movement_ids)` (PS1), company-filtered, with a repository test (chosen harvest and harvest picked by date) | now |
| integration | B6 | `backend-dev` Integration | app adapters `FiscalNoteReader.sale_notes` ← fiscal, `FinanceDirectory.sale_part` ← finance; ADR 0037 B6 (MCP `finance_sale_allocations_set`); `openapi.json`, `schema.ts`; full backend validation | B5a, FX1 |
| integration | P4 | `backend-dev` Integration | app adapters `TicketDirectory.purchase_tickets` ← weighing + inventory (harvest from the entry movement, PS1), `FiscalNoteReader.purchase_notes` ← fiscal, `FinanceDirectory.ticket_purchases`/`purchase_ticket` ← finance; MCP `finance_purchase_split`, `finance_purchase_fix` (PS6); `openapi.json`, `schema.ts`; full validation | P3-fin, FX2, W-1, IN-1, B6 |
| frontend finance | F1, F2, F3 | `frontend-dev` Owns: finance | ADR 0037 F1 (+ suggestion, "Contrato completo", excess to next), F2, F3 (+ note per part) | B4/B5a contract (MSW), D-1 |
| frontend finance | FP1, FP2, FP3 | same | FP1 split dialog + "Compras deste ticket" panel component + purchase contracts' badges and purchases with ticket; FP2 fixação and "A fixar"; FP3 notes per part on purchases | P1a/P1b/P3-fin contract (MSW), D-1 |
| frontend fiscal | FF1, FF2 | `frontend-dev` Owns: fiscal | FF1 the issue dialog's basis and part (sale); FF2 linking a producer note "por ticket" (`purchase_ticket`) on attach/update | FX1 / FX2 contract (MSW), D-1 |
| frontend weighing | FW | `frontend-dev` Owns: weighing | mount the finance panel on the ticket page, with AC-9a's alert | FP1 |

**Runs in parallel now:** D-1, I-0, W-1, IN-1, FX1 (then FX2), and the finance lane from B2. Frontend lanes start from the API contract in this ADR and ADR 0037 with MSW as soon as D-1 is done. Capacity (Maestro's limit of 4 code writers): finance BE + fiscal BE + one frontend + W-1/IN-1/I-0 (short); `openapi.json`/`schema.ts` only in B6 and P4. Releases: R1 of ADR 0037 is out; R2 (B2+B3) stop-then-start as ADR 0037 R-2; this ADR's migrations are all forward-compatible and ride with their slices; FX3 at least one release after FX1. **FX2 never ships before M-P2:** a `purchase_ticket` note emits `FiscalNoteChanged` with `operation = 'purchase_ticket'`, which `finance.fiscal_notes`' operation `CHECK` rejects until M-P2, so finance's subscriber would fail on every outbox retry. FX2 goes in the same release as B5a (M-P2) or a later one; and from M-P2 on, the subscriber at least **stores** a `purchase_ticket` note (the row in `fiscal_notes`), even before P3-fin teaches the competence and `missing_invoice` to read it. The FF2 screen follows FX2.

## 7. Production data and the approval needed

| Migration | Kind | Approval |
|---|---|---|
| M-P1 `finance.purchases.ticket_id`, `fixed_on`, index | additive (nullable columns, new index on a small table) | none |
| M-P2 `finance.fiscal_notes.sale_basis`, `sale_part_contract_id` and their two `CHECK`s; operation check + `'purchase_ticket'` | additive (new nullable columns, checks every row passes, `DO` count); check widened by content (precedent `20261107120000`, ADR 0037 D3 R2) | none |
| M-F1 `fiscal.issued_invoices.basis` (`DEFAULT 'ticket'`), `part_contract_id`, their `CHECK`s | additive; the defaults are the existing rows' true meaning, `DO` count proves no row breaks the checks | none (the DBA confirms the column checks are part of the expand) |
| M-F2 `fiscal.invoice_operations` operation check + `'purchase_ticket'` | widened by content | none |
| **FX3 / A-1** drop `issued_invoices_active_sale_key`, create `issued_invoices_active_part_key` `UNIQUE (sale_id, basis, part_contract_id) NULLS NOT DISTINCT WHERE status IN ('processing','authorized')`, one transaction (A3.1) | **drops an index and adds a unique index over existing rows**: a looser rule (every existing row passes; a `DO` block proves it first), but the root `CLAUDE.md` and `backend/docs/production-data.md` require the user's explicit approval | **user: approved 2026-12-11** (section 8, A-1) |

No existing purchase, sale, note or title changes: no purchase gets a ticket, every existing note reads as "por ticket" (which it is), every contract's figures stay (A2 is a read). Rules apply forward (`production-data.md`): purchases registered before keep their date, price and payable.

## 8. Questions for the user (only where no sound default exists; answers of 2026-12-11 inline)

- **A-1 (approval, blocks only "Por sacas" with two or more notes on one sale).** Replace `fiscal`'s "one live note per sale" index by "one live note per sale and basis, or per part" (section 7). It loosens the database rule; the system's own check (A3.1, under a lock) stays the main guard. **Recommendation: approve**, the swap in the release after FX1 (the production-data rule: never drop in the release that introduces the replacement). Without it, the sale side ships "Por ticket" fully and "Por sacas" only for one part per ticket. **Answer (user, 2026-12-11): approved**, FX3 in the release after FX1 as designed.
- **Q-1 (does not block; built on the recommendation unless the user says otherwise).** A part a fixar is priced by its fixação **as a whole** (PS4). If the producer wants to fix only some of a part's sacas (e.g. 100 of a 300 sc part), the system cannot split that purchase without breaking "one purchase = one stock transfer". (a) **Recommended:** a fixação prices the whole part; to fix in lots, the clerk enters the ticket's part on that contract as several lines (each its own purchase) at the split; (b) partial fixations: purchase contracts get fixation records that price their parts oldest first, each with its own payable and withholdings (the sale side's model), a separate item of 2 to 3 days. **Not answered by the user (2026-12-11):** (a) is the design default and is what P1b builds (a fixação prices the whole part now); (b) stays an open question for the user, a later item that would not change what P1b stores.

## 9. Risks

- **R-1 Two modules, shared locks (A3.1, A3.2).** The ticket, purchase and sale keys are held by `finance` and `fiscal`, and each reads the other through a port on another connection; correctness needs the keys taken first, in A3.2's order, and held to commit on both sides. Concurrent tests in P3-fin and FX2 (link × attach on the same ticket and on the same purchase, both orders; link × `purchase_ticket` event), and in B5a/FX1 (allocations PUT × issue on the same sale, both orders).
- **R-2 Withholding competence with ticket notes.** A new source and two new triggers in ADR 0028's machinery; QA reruns the competence dry run on a ticket note linked, unlinked, and a purchase linked and unlinked.
- **R-3 Derived alerts read another module.** `GET /purchases` calls `TicketDirectory.purchase_tickets` per page (one batched call), like the names it already fetches; a `weighing` outage answers the alert `null`, never an error (the screen says nothing rather than something false).
- **R-4 The ticket's weight changes after the split.** Not prevented (another module's data); shown by `purchases_exceed_ticket` (PS1).
- **R-5 Readers of `purchases.contract_id` assuming "priced".** Anything that took a contract as proof of a price (margin, totals, harvest position, receiving capacity, commissions, `fixed`) must read the item's price; P1b's QA greps every read of `purchases.contract_id` and `ContractRepository` purchase sums.
- **R-6 `fiscal` event shape.** `FiscalNoteChanged` gains optional fields; outbox events already stored and the snapshot replay must still deserialize (`#[serde(default)]`, a test with an old payload).
