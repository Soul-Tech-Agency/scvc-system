# ADR 0043: The money of a contract part (existing receivables and lançamentos, linked, never altered), the assistant's split, and the integration order of #121

**Status:** **proposed (2026-12-14, America/Sao_Paulo)**, Software Architect. **User answers (2026-12-15):** U-1 to U-13 of section 13 accepted as recommended, **except U-6**, accepted only on a condition (the guide must be a derived value, not a stored entry changed in place); the facts and the options are in section 14. **U-6b decided 2026-12-15: option (b)** (section 14.4); slice 1-G2 is unblocked. **U-1 refined by the user (RAT-01, 2026-12-15 night):** the check is the lançamento's account close, not the month close (section 15). Track **Full** (money, titles, settlements, migrations). Reviews needed: Database Architect (D4, D5, D7, section 8), Code Reviewer, QA [Security] (D8 assistant writes, D4.4 guards, section 7). Nothing runs in production before the user's "pode aplicar" on a named dry run (section 8).

**Amendment A (2026-12-27):** existing money on contracts "a fixar", and loads posted as a producer's withdrawal: [0043-amendment-a](0043-amendment-a-existing-money-on-to-be-fixed.md). It replaces decision U-9.
- **Revision 2 (2026-12-14, review round 1 on `7afbfca7`: Database Architect F1–F20, QA [Security] M-1–M-7, L-1–L-8):** section 12 folds every finding and **wins over every earlier section where they differ**; the most visible changes are also made in place (D4.1, D4.2, D4.4, D8, sections 7 and 8).
**Companion:** [ADR 0044](0044-partner-fiscal-documents.md) (Part 3, partner documents with no default; revises ADR 0040). Route contracts: [0043-part-money-sources-and-assistant-split.openapi.yaml](0043-part-money-sources-and-assistant-split.openapi.yaml).
**Spec:** `docs/product/features/contract-reconciliation.md` on `agent/po-alloc` @ `0005628b` (Part 1 AC-1..AC-19, Part 2 AC-20..AC-33, AC-48; Decisions D-1..D-19, G-14; OQ-1). Module rules written by the PO: finance `purchases-sales-withdrawals.md` "The money of a part (#137)", `withholdings.md`, `contracts.md`.
**User decisions:** `docs/delivery/decisions.md` on `agent/delivery-1210`, "2026-12-14 (evening)", groups A, B, G-14, A-7 (= spec D-1..D-19).
**Builds on, never contradicts:** ADR 0037 and its R2 amendment (`agent/adr0037r2` rev 5, accepted 2026-12-12; approved 2026-12-13 with option (S), §13.1 option 1, §13.2 option 1); ADR 0042 with revision R (`agent/adr0042r`: D1 one no-bank mechanism = `offset` kind with a `purpose`, D2, D2.R, D9.R); ADR 0041 rev 6 (`agent/adr0041`); ADR 0022 (entry correction); ADR 0028 (withholdings). Gap analysis: `docs/architecture/gap-2026-12-14-allocation.md` (this branch, `85a13d53`).

## Context (short; the gap analysis has the facts and file references)

- The 13 corn sale contracts of the Cerealista show `delivered = 0`. The loads' money is already in the books as (1) imported receivables already settled, or (2) manual lançamentos with no receivable, some covering several loads. Allocating a load today creates a second receivable; settling it would invent a bank movement.
- `finance.transactions` has one `origin`/`origin_id`; a `payment` settlement owns exactly one transaction; `transactions_origin_category_check` nulls the category of non-manual rows. Re-pointing a manual row into a settlement rewrites a money row, moves its amount between categories in a possibly closed month, can't serve several parts, and turns an estorno into the deletion of the bank movement (gap (c)). The user chose: **link, never alter** (D-2).
- R2 (S) already links legacy `sale` receivables and commissions to their whole allocation through an insert-only table and one read path `allocation_money(X)` / view `finance.sale_allocation_money`. ADR 0042 already has one settlement shape that moves no account (`kind = 'offset'` + one `finance.offsets` row with a `purpose`). This ADR reuses both; it adds no settlement kind and does not touch `settlements_kind_check` (an ADR 0025 Delta 11 shared object).
- B4 as built soft-deletes an ended part's unsettled receivable. D-1 makes it "Estornado" (R2 §9.1, B4-item9). So B4 never reaches production without B4-item9 (section 9, slice 1-0).

## Decisions

### D1. A part, and its money source

A **part** is an active `finance.sale_allocations` row (sale side) or one purchase of a split ticket (purchase side, ADR 0041 PS0). Each part has exactly one **money source**, fixed when the part is created:

| `money_source` | pt-BR (screen, preview) | Own title of the part | Other money |
|---|---|---|---|
| `generate_title` (default) | Gerar conta a receber / Gerar conta a pagar | yes: origin `sale_allocation` (`purchase` for a purchase), value = quantity × contract price, due by the contract's terms (B3, today's) | none |
| `existing_titles` | Usar conta a receber existente / Usar conta a pagar existente | **none** (except a difference title, D6) | 1..N **title links** (D2) |
| `existing_transactions` | Usar lançamentos existentes | yes, amount = Σ of the uses (D3), settled at once from them | 1..N **lançamento uses** (D3) |

- **Immutable per part.** Changing a part's money is "the line changed": B4's engine ends the allocation and creates a new one (D0 invariant 6, ADR 0037), which is exactly how a quantity change already works. The PUT's diff treats `(contract_id, quantity, money)` as the line's identity. So a part's links and uses never end alone on the sale side; they end with their part (D4). On the purchase side the purchase is the part and survives a money change, so its links and uses end on their own (D4, end rows).
- **Stored** as `finance.sale_allocations.money_source` (new column, default `generate_title`, catalog only) and, in slice 1-G, `finance.purchases.money_source`. Every existing row reads as `generate_title`, its true meaning (each was created by generating a title or is a legacy whole allocation whose money comes through (S); see D5).
- **`ToBeFixed` contracts (AC-6):** in this ADR the two existing-money sources are **refused on a `ToBeFixed` part** (422 `money_source_unsupported`, "Contrato a fixar: use \"Gerar conta a receber\" por enquanto."). The fixation receivables (origin `fixation`, one per fixation, shared by the parts it prices) would need per-fixation-share links; the Cerealista's 13 corn sale contracts are `Fixed`. Open question Q-3 (section 11) plans it as a later slice.
- **Commission (D-5):** a part earns its broker's commission whatever its money source (B3, `CommissionOrigin::SaleAllocation` keyed by the allocation id). "A commission follows its part's receivable" (R2 rule (a)) reads "the part's money" (D5's read path): it is reversed when the part ends, as R2 §9.2/§12 say.

### D2. "Usar conta a receber existente": an insert-only link with an amount

- **What may be linked** to a sale part: a title of `kind = 'receivable'`, of the **sale's buyer partner**, of the same company, not removed (`deleted_at IS NULL`), not reversed (`reversed_by_offset_id IS NULL`, R2 §10.5), of an origin on an **allow-list** (revision 2, CR F-19): `manual`; the origin the invoice import writes (ADR 0018; the developer names it from `titles_origin_check`); and a legacy `sale` receivable **of the same sale** with no (S) link to an **active** allocation. Everything else is refused: another sale's `sale`/remainder receivable, `sale_allocation`, `fixation`, `withdrawal`, `service_statement`, the waiver shortfall charge, `employee_payment`, `monthly_withholding`, the intercompany origins, and any payroll title (`finance.payroll_titles`, M-6). This is narrower than AC-2's "any origin": the PO confirms (section 13). For a purchase part (1-G): a `payable` of the purchase's producer, `manual` or imported.
- **Amount:** chosen per link, above 0. **Σ of a title's active links ≤ the title's amount** (Σ of its installments' `amount`), across every part of every sale (D-4). The user may link one title to parts of several sales.
- **Nothing on the title changes.** No column of `finance.titles`, `finance.installments` or `finance.settlements` is written by a link or by its end (amount, partner, category, origin, due dates, settlements). The title keeps being settled as any title (a payment later is fine).
- **Received of a part from a linked title** (needed by "Recebido" and by the commission): the title's settled amount (every live settlement except purpose `reversal`) is attributed to its active links **oldest first** (`created_at`, then `id`), each up to its amount. Deterministic, no rounding; most linked titles are fully settled imported ones, where it doesn't matter.
- **Guards on the linked title** while it has an active link: removing it is refused (422 `title_linked`, "Esta conta está vinculada à venda {ticket} (contrato {nº}). Desvincule antes."); an edit or an ADR 0022 correction that lowers its amount below Σ of its active links, changes its partner or its kind is refused (`title_linked`); reversing it (R2) is refused while linked (a linked title belongs to no part's own lifecycle). Settling, correcting a settlement, attaching documents: unchanged.

### D3. "Usar lançamentos existentes": a no-bank settlement that refers to the lançamento

- **What may be used:** a `finance.transactions` row with `origin = 'manual'`, `deleted_at IS NULL`, same company, `direction = 'in'` for a sale part (`'out'` for a purchase part), whose category is of the matching kind. Any partner (a lançamento has none).
- **What is written, in one transaction, per part:**
  1. the part's own title (origin `sale_allocation`, `origin_id` = allocation id, the buyer as debtor, the contract's category and due terms as B3), with **amount = Σ of the part's uses** (so it never leaves an open residue for money already in the bank; the gap to the part's value is a difference, D6);
  2. **per use**, one `finance.offsets` row of the new purpose **`transaction_link`** ("Recebido por lançamento" / "Pago por lançamento"), `amount` = the use's amount, `settled_on` = the **lançamento's `occurred_on`** (the date the money really moved), `reason` = "Lançamento de {dd/mm/aaaa} · {conta} · R$ {valor}" (system text), `created_by` = the member; and its settlements of kind `offset` (no account, no transaction, interest = discount = 0) over the title's installments oldest `due_on` first (`Offset::settle_in_order`);
  3. per use, one `finance.transaction_uses` row (D4.2) tying the lançamento, the offset, the title and the part, with the amount.
- **The lançamento is never altered:** no column of `finance.transactions` is written (origin, `origin_id`, category, date, amount, account, description, version). The account balance and the statement are byte-identical before and after (INV-1, INV-4).
- **Σ of a lançamento's active uses ≤ its amount** (database guard, D4.4). The rest is its **"Valor não alocado"**, answered on the transaction (`unallocated_amount`) and usable by other parts. Above it: 422 `transaction_overused`, "Este lançamento tem só R$ {valor} não alocado."
- **Several lançamentos for one part** (partial payments): several uses, several offsets on the same title; the title is settled by their sum.
- **Why the `offset` kind with a new purpose and not a new settlement kind:** ADR 0042 D1. Every consumer that must treat it as "no account, no transaction, no correction, no receipt file of its own" already does so by kind (`has_settlements()`, `NO_RECEIPT_KINDS`, `settlement_is_offset`, the `account_id` filter of `GET /settlements`). The shape fits Q-A's approved non-barter branch of `offsets_purpose_shape` as it is (`contract_id`, `sale_id`, `allocation_id` NULL; `reason` and `created_by` set): only `offsets_purpose_check` is widened by content.
- **ADR 0042 D2 for `transaction_link`:** D2.1 holds (no money moves *now*; the money moved when the lançamento was recorded). D2.2 holds. D2.3: the date is the lançamento's, never typed; the lançamento's **account** must not be closed for that date (section 15, RAT-01). D2.4: the reason is the system's. D2.5 holds (`PATCH /settlements/{id}` → `settlement_is_offset`). D2.6: **not** reversible by `POST /offsets/{id}/reverse` or `DELETE /settlements/{id}` by a member: 422 `offset_is_transaction_link`, "Este recebimento vem de um lançamento. Desfaça pela divisão da venda." The only undo is the part's (D4.3), which uses the D2.6 mechanics internally (`deleted_at`, `reversed_by`, `reversal_reason` on the offset and its settlements; installments reopen). D2.7: a `transaction_link` never blocks undoing its own part (it is unwound with it, AC-15); it blocks nothing else. D2.9: audit rides in the part's action (D4.5). D2.10: `baixas.csv` type "Recebido por lançamento" / "Pago por lançamento"; `compensacoes.csv` purpose "Lançamento", with the `transaction_id` appended.
- **Guards on a used lançamento** while it has an active use: `PATCH /transactions/{id}` refuses a change of amount, account, date or direction, and `DELETE /transactions/{id}` refuses (422 `transaction_linked`, "Este lançamento está vinculado à venda {ticket} (contrato {nº}). Desvincule antes."). Description and category may change (they move nothing; the category only re-labels its "valor não alocado"). A database trigger backs this (D4.6).

### D4. Data model (additive only)

Versions `<v>` are assigned at build time, after every `finance` migration on `main` and on open branches (ADR 0025 Delta 11 rule 1; R2 §14.6). Each migration starts with `SET LOCAL lock_timeout = '5s'`; each down refuses while a row it would lose exists (`DO` raises) and never touches a money row. Order: section 9.3.

#### 4.1 `<v>_add_part_money_links` (slice 1-A)

```sql
SET LOCAL lock_timeout = '5s';

-- composite keys by content (a key over the primary key rejects no row; the DO adds it only when missing,
-- raises when a constraint of that name has another definition, as 20261201100000 does for sales)
--   finance.titles        titles_id_company_key        UNIQUE (id, company_id)   (R2 step 2 adds it; idempotent here)
--   finance.purchases     purchases_id_company_key     UNIQUE (id, company_id)
--   finance.transactions  transactions_id_company_key  UNIQUE (id, company_id)
--   finance.offsets       offsets_id_company_key       UNIQUE (id, company_id)

ALTER TABLE finance.sale_allocations
  ADD COLUMN money_source TEXT NOT NULL DEFAULT 'generate_title';            -- catalog only
ALTER TABLE finance.sale_allocations
  ADD CONSTRAINT sale_allocations_money_source_check
  CHECK (money_source IN ('generate_title','existing_titles','existing_transactions')) NOT VALID;  -- names the new column only; VALIDATE in <v>_validate_part_money_links (no long lock; section 12, F16)

CREATE TABLE finance.part_title_links (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  part_kind     TEXT NOT NULL,
  sale_id       UUID,
  allocation_id UUID,
  purchase_id   UUID,
  title_id      UUID NOT NULL,
  amount        BIGINT NOT NULL,
  action_id     UUID NOT NULL,
  created_by    UUID NOT NULL,
  created_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT part_title_links_id_company_key UNIQUE (id, company_id),
  CONSTRAINT part_title_links_amount_check CHECK (amount > 0),
  CONSTRAINT part_title_links_part_check CHECK (
       (part_kind = 'sale_allocation' AND sale_id IS NOT NULL AND allocation_id IS NOT NULL AND purchase_id IS NULL)
    OR (part_kind = 'purchase' AND purchase_id IS NOT NULL AND sale_id IS NULL AND allocation_id IS NULL)),
  CONSTRAINT part_title_links_allocation_fkey FOREIGN KEY (allocation_id, sale_id) REFERENCES finance.sale_allocations (id, sale_id),
  CONSTRAINT part_title_links_sale_fkey FOREIGN KEY (sale_id, company_id) REFERENCES finance.sales (id, company_id),
  CONSTRAINT part_title_links_purchase_fkey FOREIGN KEY (purchase_id, company_id) REFERENCES finance.purchases (id, company_id),
  CONSTRAINT part_title_links_title_fkey FOREIGN KEY (title_id, company_id) REFERENCES finance.titles (id, company_id)
);
CREATE UNIQUE INDEX part_title_links_allocation_title_key ON finance.part_title_links (allocation_id, title_id) WHERE allocation_id IS NOT NULL;
CREATE INDEX part_title_links_title_idx ON finance.part_title_links (title_id);
CREATE INDEX part_title_links_purchase_idx ON finance.part_title_links (purchase_id) WHERE purchase_id IS NOT NULL;

CREATE TABLE finance.part_title_link_ends (
  link_id     UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  reason_code TEXT NOT NULL,
  action_id   UUID NOT NULL,
  ended_by    UUID,                -- NULL when an event ended the part (ticket reversal)
  ended_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT part_title_link_ends_link_fkey FOREIGN KEY (link_id, company_id) REFERENCES finance.part_title_links (id, company_id),
  CONSTRAINT part_title_link_ends_reason_check CHECK (reason_code IN ('part_ended','money_changed','ticket_reversed','sale_canceled'))
);
```

- The allocation-side unique index is safe because a sale part's money is immutable (D1): an allocation never links the same title twice. A purchase may re-link a title after an end; the use case refuses a second **active** link of the same `(purchase, title)`.

#### 4.2 `<v>_add_transaction_uses` and `<v>_add_offsets_transaction_link_purpose` (slice 1-B)

```sql
SET LOCAL lock_timeout = '5s';
CREATE TABLE finance.transaction_uses (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  transaction_id UUID NOT NULL,
  offset_id      UUID NOT NULL,
  title_id       UUID NOT NULL,          -- the part's own title the offset settles
  part_kind      TEXT NOT NULL,
  sale_id        UUID,
  allocation_id  UUID,
  purchase_id    UUID,
  amount         BIGINT NOT NULL,
  action_id      UUID NOT NULL,
  created_by     UUID NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT transaction_uses_id_company_key UNIQUE (id, company_id),
  CONSTRAINT transaction_uses_offset_key UNIQUE (offset_id),
  CONSTRAINT transaction_uses_amount_check CHECK (amount > 0),
  CONSTRAINT transaction_uses_part_check CHECK (
       (part_kind = 'sale_allocation' AND sale_id IS NOT NULL AND allocation_id IS NOT NULL AND purchase_id IS NULL)
    OR (part_kind = 'purchase' AND purchase_id IS NOT NULL AND sale_id IS NULL AND allocation_id IS NULL)),
  CONSTRAINT transaction_uses_transaction_fkey FOREIGN KEY (transaction_id, company_id) REFERENCES finance.transactions (id, company_id),
  CONSTRAINT transaction_uses_offset_fkey FOREIGN KEY (offset_id, company_id) REFERENCES finance.offsets (id, company_id),
  CONSTRAINT transaction_uses_title_fkey FOREIGN KEY (title_id, company_id) REFERENCES finance.titles (id, company_id),
  CONSTRAINT transaction_uses_allocation_fkey FOREIGN KEY (allocation_id, sale_id) REFERENCES finance.sale_allocations (id, sale_id),
  CONSTRAINT transaction_uses_sale_fkey FOREIGN KEY (sale_id, company_id) REFERENCES finance.sales (id, company_id),
  CONSTRAINT transaction_uses_purchase_fkey FOREIGN KEY (purchase_id, company_id) REFERENCES finance.purchases (id, company_id)
);
CREATE INDEX transaction_uses_transaction_idx ON finance.transaction_uses (transaction_id);
CREATE INDEX transaction_uses_allocation_idx ON finance.transaction_uses (allocation_id) WHERE allocation_id IS NOT NULL;
CREATE INDEX transaction_uses_title_idx ON finance.transaction_uses (title_id);
CREATE INDEX transaction_uses_purchase_idx ON finance.transaction_uses (purchase_id) WHERE purchase_id IS NOT NULL;

CREATE TABLE finance.transaction_use_ends (
  use_id      UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  reason_code TEXT NOT NULL,
  action_id   UUID NOT NULL,
  ended_by    UUID,
  ended_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT transaction_use_ends_use_fkey FOREIGN KEY (use_id, company_id) REFERENCES finance.transaction_uses (id, company_id),
  CONSTRAINT transaction_use_ends_reason_check CHECK (reason_code IN ('part_ended','money_changed','ticket_reversed','sale_canceled'))
);
```

`<v>_add_offsets_transaction_link_purpose` then `<v>_validate_offsets_transaction_link_purpose`: **by content**, with `'transaction_link'` added to `offsets_purpose_check` by the procedure of the R3-5 sentence below; prove `count(*) WHERE (<new>) IS NOT TRUE` = 0, then `VALIDATE`. `offsets_purpose_shape` is **not** touched: `transaction_link` rows take Q-A's non-barter branch as written. `offsets_reason_code_check` is not touched (`reason_code` stays NULL for this purpose). Down: refuses while any `transaction_link` row exists, then restores the text by content. Tests run both orders against S-P's widening. **ADR 0042 R3 (DBA R3-5):** this widening goes through `finance.assert_offsets_checks_known()` (#140 A11.1) in its up and down, before and after the change, instead of its own text list; `offsets_purpose_check` is dropped and re-added **under the same name** (never renamed: the shared guard refuses an unknown CHECK name), `NOT VALID` then validated, and its down re-adds the narrowed CHECK validated (ADR 0042 D9.R3, R3-2).

#### 4.3 The read path: one view, one function

`finance.part_money` (view, replaces nothing: `finance.sale_allocation_money` of (S) stays as R2 built it and is one of its branches):

| `source` | rows | `amount` | `active` |
|---|---|---|---|
| `own` | titles with `origin IN ('sale_allocation','purchase')` and `origin_id` = the part, `deleted_at IS NULL` | title amount | `reversed_by_offset_id IS NULL` |
| `legacy` | (S) links (`finance.sale_allocation_legacy_links`) to a title not removed | title amount | allocation active |
| `title_link` | `part_title_links` | link amount | no row in `part_title_link_ends` |
| `transaction_use` | `transaction_uses` (for display: the lançamento; its money is already inside `own`) | use amount | no row in `transaction_use_ends` |

The Rust `allocation_money(X)` (R2 §8.1) is widened to `part_money(PartRef)` and is the only reader used by figures, commission, difference and screens. Every query by origin keeps R2 §14.2's filters.

#### 4.4 Database guards

- **Insert-only** (`part_title_links`, `part_title_link_ends`, `transaction_uses`, `transaction_use_ends`): ADR 0042 D9.R's function pattern: `UPDATE` never, `TRUNCATE` never, `DELETE` only inside the company purge (`finance.purging_company` = `company_id:txid`, set by the first statement of `finance`'s `PURGE_ORDER`).
- **Σ guards, deferred constraint triggers** (`AFTER INSERT ... DEFERRABLE INITIALLY DEFERRED FOR EACH ROW`):
  - `check_part_title_link`: locks the title row (`SELECT ... FROM finance.titles WHERE id = NEW.title_id FOR UPDATE`), then requires: same company; `deleted_at IS NULL` and `reversed_by_offset_id IS NULL`; kind `receivable` for `sale_allocation` parts, `payable` for `purchase`; origin not in D2's exclusions; Σ active links ≤ Σ installments' `amount`.
  - `check_transaction_use`: locks the transaction row (`FOR UPDATE`, no update), then requires: same company; `origin = 'manual'`; `deleted_at IS NULL`; direction `in` for a sale part, `out` for a purchase part; Σ active uses ≤ `amount`; the offset has `purpose = 'transaction_link'`, `amount` = the use's amount, `settled_on` = the transaction's `occurred_on`, and Σ its live settlements = its amount; the offset's settlements are all on `title_id`.
  - `check_transaction_use_end` (on insert into `transaction_use_ends`): the use's offset has `deleted_at IS NOT NULL` at commit; and the reverse, on `finance.offsets` `AFTER UPDATE ... WHEN (OLD.deleted_at IS NULL AND NEW.deleted_at IS NOT NULL AND NEW.purpose = 'transaction_link')`: an end row of its use exists at commit. A use and its settlement always end together.
  - The row lock in the trigger serialises two concurrent links of one title or one lançamento at commit; the use case takes the same row locks first, in the one lock order of section 12 (F6: `sale_notes` → sale → titles by id → lançamentos by id), so the 422 comes from the use case and the trigger is the net.
- **Frozen while linked** (`BEFORE UPDATE OR DELETE` triggers on existing tables; these add refusals, they never change a row):
  - `finance.transactions`: when an active use exists, refuse a change of `amount`, `account_id`, `occurred_on`, `direction`, `origin`, `origin_id`, `deleted_at`, and any `DELETE` outside the purge.
  - `finance.titles`: when an active link exists, refuse a change of `partner_id`, `kind`, `deleted_at`, and setting `reversed_by_offset_id`. `finance.installments` (deferred, as R2 §14.1): Σ `amount` of the title's installments ≥ Σ of its active links at commit.
- **Purge order** (R2 §14.5 extended): after `finance.purging_company` is set: `transaction_use_ends` → `transaction_uses` → `part_title_link_ends` → `part_title_links` → then R2's order (decisions, proposals, reversals, legacy links) → commissions, titles (installments, settlements, offsets), allocations, transactions. A purge test covers every new row kind.

#### 4.5 Export (data portability)

New files, appended to `financeiro/`: `vinculos_contas_partes.csv` (part, title, amount, created, ended, reason) and `usos_lancamentos.csv` (part, lançamento, offset, amount, created, ended, reason). `lancamentos.csv` gains `valor_nao_alocado` (appended). `data_export/docs/contents-and-format.md` lists them (integration task).

### D5. Figures, counted once

- **Delivered, priced, unpriced** stay as B2 built them (active allocations).
- **"Recebido" (sale contract) / "Pago" (purchase contract)**, derived at the request, never stored (AC-10): Σ over the contract's active parts of the part's received amount, where a part's received = its own title's live settlements except `reversal` (this includes `transaction_link`) + its legacy titles' settled amount + its title links' FIFO share (D2). Answered on `GET /contracts/{id}` and the contracts list as `received_amount` / `paid_amount`.
- **The category report (`categories-and-report.md`), the DRE and the cash flow by category:**
  - a `transaction_link` settlement counts in `done` under **its title's category**, on its `settled_on` (= the lançamento's date);
  - a manual lançamento counts in `done` under **its own category** for its **"valor não alocado"** only (amount − Σ active uses);
  - so a link or an unlink moves the used amount between two categories **within the lançamento's month**, and the month's total is unchanged (INV-7);
  - a linked title counts as it always did (its own settlements); the part reads it, nothing is counted again;
  - account-based reports (balance, statement, cash flow by account, conciliation) read `finance.transactions` only and are unchanged by construction.
- **Received figures elsewhere** (receipt views, "Caixa"): `transaction_link` is an `offset`-kind settlement, so every by-kind consumer already leaves it out of cash; the received-by-purpose readers of ADR 0042 D3 add `transaction_link` to "recebido" and never to "caixa".

### D6. The reconciliation difference (AC-5, D-3, OQ-1)

- **Per part:** `difference = money_total − value`, where `value` = quantity × contract price (B4's `allocation_value`) and `money_total` = own title amount (if active) + legacy titles' amounts + Σ active title links. A `generate_title` part has difference 0 by construction. Answered per part (`difference`, signed cents; the screen writes "R$ X a menos" / "a mais"), per contract (`difference_total`), and listed by `GET /reconciliation-differences` (filters: contract, buyer; only parts with `difference ≠ 0`).
- **"Gerar conta a receber da diferença"** = `POST /sales/{id}/allocations/{allocation_id}/difference-receivable`. It creates the part's **own** title (origin `sale_allocation`) for `−difference` when the part has none (`existing_titles`), or, for `existing_transactions`, re-issues the own title for Σ uses + `−difference` (unwind the uses' offsets, full `reversal` of the old title, new title `origin_seq + 1`, new offsets, all no-bank, one transaction; R2 §14.3's write order). No new money table, no new origin.
- **Who may:** one domain predicate, `Part::difference_receivable_allowed()`, answered on the part as `difference_receivable_allowed: bool`; the route refuses otherwise (422 `difference_receivable_not_allowed`, "Esta parte usa dinheiro já registrado; a diferença não gera conta a receber."). **Both readings of OQ-1 fit without a schema choice now:**
  - *Money-source reading (PO's, recommended):* `false` whenever `money_source ≠ generate_title`. Since a `generate_title` part has no difference, the action is in practice never offered; the route still exists for reading B.
  - *Cut-off reading:* `true` only when the part's contract was registered on or after `finance.settings.difference_cutover_on` (a nullable `DATE` column added in the same slice **only if** this reading is chosen; additive). Old contracts never qualify.
  - The PO's confirmation of OQ-1 picks the predicate body; nothing else changes.
- A surplus (`difference > 0`) is never written anywhere: the excess stays "não alocado" on the title or lançamento for another part.

### D7. Ending, undoing and reversing (D-1, D-6, AC-13..AC-17)

#### 7.1 A sale part that ends (line removed, quantity, contract or money changed, buyer changed, sale canceled, ticket reversed)

In B4's engine, after R2's B4-item9, per ended part, in one transaction, in this order:
1. **Blocking check** (AC-14, D-6): the own title has a live settlement other than `transaction_link` and `reversal` (any payment, `barter`, `encontro`, `waiver`), or the part's commission is paid (R2 Q-19d) → refused, 422 `title_has_settlements` with `title_id` and `contract_id` (built text: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão."; reversing a payment is today's soft-remove path, append-only later with #136). A linked title's settlements never block a member's change (the linked title is not the part's). For a **ticket reversal** see section 12 (CR F-8).
2. **Unwind its uses:** each active use's offset and its settlements are marked removed (D2.6 mechanics, `reversed_by` = the member, or the system actor for an event (section 12, CR F-1), `reversal_reason` = "Parte encerrada na divisão"), and one `transaction_use_ends` row is inserted (`reason_code` by cause). The lançamento's "valor não alocado" grows back.
3. **Retire the own title:** full `reversal` (ADR 0042 D2.R; `reason_code` by cause; pointer set; "Estornado"). Never a soft delete (replaces B4's removal; slice 1-0).
4. **End its title links:** one `part_title_link_ends` row per active link. The linked titles are untouched.
5. **Commission:** R2 §9.2/§12 (reversal entry; broker debit proposal if paid; §13.1 option 1 shrinks the brokerage payable in place, audited; §13.2 option 1 status `reversed`).
6. Then B4 creates the new parts (with their money) as today.

Undoing step 2 before step 3 matters: `titles_reversed_by_valid` requires the reversal to be the full reversal of a title with no other live settlement (R2 §14.1, D2.R 1).

#### 7.2 A ticket reversal (event) and a sale cancel

Same steps, `ended_by` NULL for an event, `reason_code` `ticket_reversed` / `sale_canceled`. A ticket reversal is never refused (D2.R 2); a part blocked by step 1 stays as R2 §9.4 says (sale `Reverted`, worklist slice W).

#### 7.3 A priced sale (D-19, AC-12)

B5a (ADR 0041 A4, slice 2-D) lifts B4's `sale_not_pending` guard with the locks per note; this ADR adds nothing to it. A part covered by a live note (`ticket` basis: every part; `sacas`: the covered part) cannot change money either (`sale_invoiced_value_change`), since its value is the note's.

#### 7.4 A priced purchase part changing contract (D-8, AC-17; replaces ADR 0041 PS0/PS3's "a priced purchase never changes contract" for purchases with a `ticket_id`)

- `PATCH /purchases/{id}` accepts `contract_id` on a priced purchase **with a ticket** while: its payable has no live settlement of any purpose other than `transaction_link`, **and** the month withholding payable of each of its withholdings (ADR 0028, `MonthlyWithholding`) has no live settlement. Otherwise 422 `purchase_contract_locked` ("Esta compra já tem pagamento ou Funrural recolhido; estorne antes de trocar o contrato.", proposed).
- Effect, one transaction: the new contract's checks (producer, product, harvest; over-contract with confirmation, AC-21); the old payable's uses unwound and the payable fully reversed (`reversal` with a new `reason_code` **`contract_changed`**, "Contrato alterado"); a new payable (`origin_seq + 1`) priced by the new contract with its withholdings recomputed; each affected month withholding payable shrinks or grows **in place, audited** (`amount_before`/`amount_after`, the R2 §13.1 option 1 pattern approved 2026-12-13); the purchase's own `contract_id` and price change (the purchase row is an operational record, not a money row). **No inventory transfer is reversed or posted** (D-8).
- Widenings, by content, no approval needed: `offsets_reason_code_check` gains `contract_changed`; `Title::reverse` allows a full reversal of a `purchase` payable (D2.R 1 list).
- A purchase without a ticket keeps PS3 as written.

#### 7.5 Funrural only with the producer's note (A-7, D-7, E-12)

This is backlog #106's rule and changes ADR 0028 for **every** purchase, not only split parts. It is **not designed here**: it needs its own ADR 0028 amendment (when the withholding appears if the note arrives after pricing or after a payment; the month and competence it lands in; what happens to purchases already withheld). This ADR depends on it only for slice 1-G: an existing payable or lançamento covers the purchase's **net**, whatever #106 decides the net is. Q-5 (section 11).

### D8. The assistant (Part 2, D-19 first delivery)

All writes go through the generic `preview_write` → `apply_confirmed` (ADR 0004); the class and pt-BR label live in `backend/assistant-operations.txt`; each write has an enricher in `backend/mcp/src/enrichers.rs` that turns ids into names and shows the effect. None reads or returns staff, time-clock or payroll data (P-016, H-5).

| operationId | Route | Class | Label (pt-BR) | Slice |
|---|---|---|---|---|
| `finance_sale_get` | `GET /sales/{id}` (built; its `allocations[]` (`SaleAllocationData`) gain `money` and `note`, CR F-7; no new route) | `read` (unchanged; its label becomes "Consultar venda e suas partes") | Consultar venda e suas partes ("Ver partes da venda") | 2-B (money 1-A2/1-B1) |
| `finance_sale_allocation_suggestion` | `GET /sales/{id}/allocation-suggestion?contract_ids=` (built; `contract_ids` added by 2-C) | `read` | Sugerir divisão da venda | 2-B, 2-C |
| `finance_sale_allocations_set` | `PUT /sales/{id}/allocations` (built; `money` per line by 1-A/1-B) | `write_s` (section 12, M-2) | Dividir venda entre contratos | 2-B |
| `finance_sale_update` | `PATCH /sales/{id}` (built; one-part shortcut) | `write` (unchanged) | Atualizar venda | — |
| `finance_part_money_candidates` | `GET /sales/{id}/money-candidates?kind=title\|transaction&q=` (new) | `read` | Buscar dinheiro já registrado para a venda | 1-F |
| `finance_transaction_uses_list` | `GET /transactions/{id}/uses` (new) | `read` | Ver usos do lançamento | 1-F |
| `finance_reconciliation_difference_list` | `GET /reconciliation-differences` (new) | `read` | Listar diferenças de conciliação | 1-F |
| `finance_part_difference_receivable` | `POST /sales/{id}/allocations/{allocation_id}/difference-receivable` (new) | `write_s` | Gerar conta a receber da diferença | 1-F |
| `finance_purchase_split` / `finance_purchase_split_get` | ADR 0041 PS6 | `closed` until its enricher, then `write_s` / `read` | Dividir ticket de compra entre contratos / Ver partes do ticket de compra | 2-E |

- **One atomic PUT** for "register, update, remove a part" (AC-29, decided 2026-12-01). The enricher compares the request with the sale's current parts and shows, per part, "parte adicionada / alterada / removida", the contract, sacas, price, value, the money source and, for existing money, each receivable or lançamento with its amount, the "Valor não alocado" left after the change, the "Diferença de conciliação", the receivables "Estornado", the commissions reversed and the "Acima do contrato" warnings. Text shape: "Venda do ticket {código} ({sc} sc): contrato {nº} → {sc} sc a R$ {preço} ({origem}); …; sem contrato: {sc} sc".
- **Stale data is refused by the API, not only by the MCP** (section 12, M-2): every `money.titles[j]` carries `expected_version` and `expected_free_amount`, every `money.uses[j]` carries `expected_version` and `expected_unallocated_amount`; the use case compares them **after taking its locks** and answers 409 `preview_stale` ("Os valores mudaram desde a prévia. Gere a prévia de novo.") on any difference. The enricher fills them from what it showed; the screen from what it read.
- **The suggestion with an ordered list (AC-30, G-14, AC-21):** `contract_ids` (comma-separated, ≤ 20, no repeats) fills **those contracts in that order**, each up to its `remaining`. A contract failing AC-23 is answered in `refused: [{ contract_id, code }]` (`contract_mismatch`, `contract_harvest_mismatch`, `contract_closed`, `not_found`) and skipped; it never fails the whole read. What no contract takes is answered as `left` with `warning: "no_next_contract"` when the list (or the automatic order) has no further open contract; the user (or the assistant, after asking) may put it on the last contract and save with `confirm_over_contract: true` ("Acima do contrato"), which is G-14's "allowed with a warning".
- **Permissions:** section 12, M-1 and L-2 (they replace the earlier text of this bullet).

### D9. Invariants (each a test; INV-n is cited by the slices)

| Id | Statement | Test level |
|---|---|---|
| INV-1 | No allocation, reallocation, link, use, unlink, end, difference receivable or purchase contract change changes any account's balance or statement: for every account, `Σ in − Σ out` of live transactions and the ordered list of `(id, occurred_on, amount, direction)` are identical before and after | Postgres, per write path |
| INV-2 | For every lançamento, Σ amount of its active uses ≤ its amount, also under two concurrent requests (one gets 422 `transaction_overused` or the trigger's 409) | Postgres, concurrency |
| INV-3 | For every title, Σ amount of its active links ≤ Σ of its installments' `amount`, also concurrently | Postgres, concurrency |
| INV-4 | No row of `finance.transactions` is updated or deleted by any path of this ADR (row hash before = after); no column of a linked title, its installments or its settlements changes on link or end | Postgres |
| INV-5 | Delivered, priced, unpriced, received/paid and difference of a contract are computed from active parts through `part_money` only; no stored column holds them; deleting nothing and recomputing gives the same figures | unit + Postgres |
| INV-6 | Every change of a part's money writes one audit `ChangeRecord` with actor, time, and before/after containing the parts, each part's `money_source`, links, uses with amounts, titles generated or "Estornado", offsets written or unwound | use case |
| INV-7 | For any link or unlink of a lançamento, the category report's total `done` of its month is unchanged; the used amount appears under the title's category and leaves the lançamento's | Postgres |
| INV-8 | A used lançamento can't be edited in amount, account, date or direction, nor removed; a linked title can't be removed, re-partnered, reversed, or lowered below Σ links (use case 422 and trigger) | use case + Postgres |
| INV-9 | Links, uses and their ends are insert-only: `UPDATE`, `DELETE` (outside the purge) and `TRUNCATE` are refused by the database | Postgres |
| INV-10 | A use ends iff its offset is removed (both directions, at commit) | Postgres |
| INV-11 | A part's money source never changes; changing it ends the part and creates a new one (new allocation id) | use case |
| INV-12 | An `existing_transactions` part's own title amount = Σ its active uses, and it is fully settled by them | use case + Postgres |
| INV-13 | A reversed title is never linked and never reopens (R2 §14.1 holds with the new purposes) | Postgres |
| INV-14 | Every money row the dry run (section 8) reports "before" equals the "after" of a rolled-back apply, except the new rows the run lists | ops |
| INV-15 | The acceptance tickets: 732, 776, 2006 (30.839,8 kg in one PUT), 2014 (two receivables priced by their own contracts, nothing averaged, with the test's own prices; "Acima do contrato" on 043 after 2006; ordered suggestion "044 depois 043") | use case (2-A) |

## 7. Security notes (for QA [Security])

- Company isolation: every new table carries `company_id` and composite FKs to its parents' `(id, company_id)`; candidates and links are read only within the active company; a title of another partner is refused (`invalid` on `money[i].title_id`, no existence leak beyond the company, as `not_found` elsewhere).
- Link values (amounts of receivables, lançamentos' descriptions) are shown only with `title:read` (owner always), group B.
- The assistant never writes a settlement without the preview showing it; the expected versions and amounts in the request close the time-of-check gap in the API itself (M-2). More in section 12.

## 8. Migration, backfill and dry runs (production)

- **No backfill.** Every new column has a default that is its true meaning; every new table starts empty. No existing row is changed by any migration of this ADR. The only CHECK widened over existing rows is `offsets_purpose_check` (by content, a widening; no approval needed, `production-data.md`). The new triggers on `transactions`, `titles`, `installments`, `offsets` only refuse; they fire on no existing row until a link exists.
- **Dry run 1-D** (`docs/ops/checks/reconciliation-dry-run.sql`, per company; how it runs safely: section 12, F3/M-5. In short: in one `psql` session, create the temporary tables and `\copy` the sheet's CSVs **before** `BEGIN TRANSACTION READ ONLY`, then the RC checks, then `ROLLBACK`):

  | Id | Check |
  |---|---|
  | RC-0 | every account's balance and statement fingerprint (count, Σ in, Σ out, hash of ordered rows): printed before; must be identical after any apply (INV-1) |
  | RC-1 | per sheet load (ticket, sacas, contract), the sale found (by ticket code), its status (`pending`/`priced`/`canceled`/`reverted`), its buyer; "ticket não encontrado", "contrato não encontrado", "comprador diferente" (AC-33), "venda já precificada" |
  | RC-2 | per contract: delivered/priced/received **before** (today's figures) and **after** (computed from the proposed parts and money, through the same formulas as D5, inlined) |
  | RC-3 | candidate money per part by the matching rule (shown to the user, free text): receivables of the buyer and lançamentos `in` with amount within ± R$ 1,00 of the part's value or of Σ of several parts, date within 0..60 days after the load, and `NF-e {n}` or `ticket {código}` in the description; each candidate with its free amount; ambiguous matches listed, never chosen |
  | RC-4 | per lançamento and per title: amount, Σ proposed uses/links, "valor não alocado" after; any proposed Σ above the amount (must be 0) |
  | RC-5 | per part: "Diferença de conciliação" |
  | RC-6 | counts: sales `pending` vs `priced` of the company (B5a needed for priced); generated receivables that would be "Estornado" (with settled ones, which block, listed) |
  | RC-7 | excluded by rule: the producers' withdrawal contracts, the ticket under separate data review, and the aggregated lançamento the user assigned to a sócio (D-18); their ids are passed as psql variables from the private ops note, never written in the repository |
  | RC-8 | the ticket-558 test residue: the sale, its allocation and the duplicate title (ids passed as psql variables from the private ops note) (must have no settlement, no offset, no note, no (S) link to an active allocation other than the sale's own) |

- **Apply (slice 1-H), only after "pode aplicar" on a named RC run:** (1) the one-off removal of the ticket-558 duplicate (D-1) through a use case run by an ops command (section 12, F13), never a raw SQL script: it sets `deleted_at` on the title (the only title delete the user approved, once), emits `ActionPerformed` through the outbox (`finance.title.remove_test_duplicate`, actor = the member who runs it, `before` = the row and its installments, reason "duplicada no teste de 14/12/2026"); it refuses unless RC-8's conditions hold under the locks; it runs **before** the reallocation, so B4's engine never reverses it as "Estornado"; (S)'s link to it, if present, stays as history and `part_money` skips removed titles. (2) The reallocations through the screens or the assistant (each PUT audited), contract by contract. (3) RC-0 and RC-2 again; any difference stops the run.

## 9. Slices, owners, order

### 9.1 Slices (each ≤ 1 day)

`finance` has one owner at a time (root `CLAUDE.md`); "finance lane" below is one `backend-dev` with `Owns: finance`, top tier (money). Every backend slice: `backend-qa` + Code Reviewer in parallel; QA [Security] on 1-A, 1-B, 2-B, 1-F.

| # | Slice | Owner | Size | Depends on | Tests (INV) |
|---|---|---|---|---|---|
| 1-0a | R2 B4-item9 step 1, **shrunk** (ADR 0042 amendment #140 A11): only `add_offsets_reversal_purpose` + validation and `OffsetPurpose::Reversal`; `generalize_offsets`/`validate_offsets`, the domain field, the decodes and the barter filters are #140's N1a, already on `main` | finance lane | ½ d | B3, B4 integrated on the integration branch | R2 §14 |
| 1-0b1 | R2 step 2a: titles pointer, triggers (R2 §14.1, §14.3) | finance lane | 1 d | 1-0a | R2 §14.1 |
| 1-0b2 | R2 step 2b: readers' filters (R2 §14.2) | finance lane | ½ d | 1-0b1 | R2 §14.2 test |
| 1-0c1 | R2 step 3: commission reversals, broker debit, §13.1/§13.2 option 1 | finance lane | 1 d | 1-0b2 | R2 §14.4 |
| 1-0c2 | R2 step 4: B4's removal → reversal; ticket reversal per part (R2 §9.3, §9.4) | finance lane | 1 d | 1-0c1 | R2 §9 |
| 1-0d1 | R2 step 5a: (S) table, trigger, guard `DO` | finance lane | ½ d | 1-0c2 | R2 DR-12, DR-13 |
| 1-0d2 | R2 step 5b: (S) link insert with its `DO` checks, view, export file | finance lane | 1 d | 1-0d1 | R2 DR-11, DR-14..16 |
| 1-0e | R2 step 6: docs and OpenAPI of the train | finance lane | ½ d | 1-0d2 | — |
| 2-A | acceptance tests 2006, 2014, 776 | backend-qa (finance) | ½ d | B4 integrated | INV-15 |
| 2-B | MCP: routes into `openapi.json`, classes and labels (D8 table), split enricher (`write_s`), privacy tests | backend-dev Integration (`openapi.json`, `assistant-operations.txt`, mcp) | 1 d | the R2 release (9.2) on `main` | mcp tests per class |
| 2-C | `contract_ids` on the suggestion, `refused`, `warning` | finance lane | ½ d | B4 | 2014-c |
| 2-D | B5a (ADR 0041 A4; FX3 approved 2026-12-11) | finance lane (+ fiscal FX3) | 1 d | B4, FX1, I-0 | ADR 0041 |
| 1-A1 | schema and guards: D4.1, D4.4 for links, F1/F4/F5 triggers, frozen-title trigger | finance lane | 1 d | 1-0e, D-0 approved | INV-3,8,9 + concurrency |
| 1-A2 | PUT with `existing_titles` (expected versions, F-2 keep-money rule), read path D4.3, `money` on `SaleAllocationData`, D6 per part | finance lane | 1 d | 1-A1 | INV-4,5,6,11,16 |
| 1-B1 | D3 write path: `transaction_uses`, purpose widening, offsets, triggers, guards on transactions | finance lane | 1 d | 1-A2 | INV-1,2,4,9,10,12 |
| 1-B2 | D7.1 unwind, every reader of section 12 (CR F-4) except the expense report's purchase side, export files | finance lane | 1 d | 1-B1 | INV-1,7 |
| 1-C | contract `received_amount`/`paid_amount`, `difference_total`, `GET /reconciliation-differences`, difference route (D6 predicate) | finance lane | 1 d | 1-B2; OQ-1 for the predicate body | INV-5 |
| 1-D | dry run SQL (section 8) | backend-dev (ops query, no `Owns`) | 1 d | can start now as a read over `main`'s schema for RC-0/1/3/6/7/8; RC-2/4/5 after 1-B1; the sheet from the user | read-only |
| 1-E | screens: "Origem do dinheiro", pickers, differences; then fe-split's sale editor | ux-ui-designer, then frontend-dev (finance) | 1 d design + 2 × 1 d | 1-A, 1-B (contract from the fragment, MSW earlier) | frontend-qa |
| 1-F | MCP: money in the preview, the new reads, difference write (`write_s`) | backend-dev Integration (mcp) | 1 d | 1-B2, 2-B | mcp tests |
| 1-G1 | purchase money source + the expense report's rule (CR F-4) | finance lane | 1 d | 1-B2, 2-E; #106 (Q-5) | INV-1..12 purchase side |
| 1-G2 | D7.4 purchase contract change, guide append-only per section 14.4 (decided option (b)) | finance lane | 1½ d → two branches: 1-G2a contract change and payable re-issue (1 d), 1-G2b guide installment/partial reversal and the D2.8 exception (½ d) | 1-G1 (section 13, U-6) | INV-1 |
| 1-H0 | the one-off use case and ops command for the 558 duplicate (F13) | finance lane | ½ d | 1-0d2 (RC-8 reads the (S) links) | its own tests |
| 1-H | apply: the 558 duplicate, then the corn contracts | Maestro + DevOps (ops command); the member on the screen | ½ d | "pode aplicar" on a named 1-D run | INV-14 (rehearsed on a restored backup only) |
| 2-E | ADR 0041 purchase split backend + `finance_purchase_split` | finance lane + mcp | per ADR 0041 | ADR 0041 slices | ADR 0041 |

### 9.2 Integration order of the pending #121 branches (replaces gap analysis (f) where they differ)

All are based on `13ec207d`; each gets a merge of `main` first (conflicts back to the owner).

1. **Now, independent of every decision:** I-0 (`agent/i0-shared`), IN-1 (`agent/in1-inventory`), W-1/W-2 (`agent/w2-weighing`), FX1 (`agent/fx1-fiscal`), B2 (`agent/b2-finance`). They can go to `main` and production as they are.
2. **Before it (ADR 0042 amendment #140):** B2 merges to `main` first (step 1 of the urgent path), then #140 N1 and N2 on the finance lane; the R2 integration branch then merges `main` and rebases its 1-0a.
3. **The R2 release (revision 2, CR F-5).** The user's rules of 2026-12-12/13: R2 ships **only with B3**, and a release carrying R2 is applied in production **only after "pode aplicar" on a named run of `docs/ops/checks/r2-dry-run.sql`** (`agent/prodchecks`). D-1 adds: B4 never ships without its reversals. So **B3, B4 + b4qa and 1-0a..1-0e** are built on one integration branch and reach `main` in **one PR**; that PR is merged only when DevOps has the user's "pode aplicar" on the named r2 dry run of the production data. B3 never reaches `main` or production apart from R2.
   - **Two releases (coordinator, 2026-12-27; the two-release rule of `backend/docs/production-data.md` wins over the one PR above).** The parts that only read go out one release before the rest: B3's reads of the `sale_allocation` origin, 1-0a, 1-0b1 and 1-0b2. Nothing in that release writes a new origin, purpose, reason code or pointer. B3's writes, B4 + b4qa and 1-0c1..1-0e follow in a later release, together, so B4 still never ships without its reversals. The first release carries R2's schema, so it too is applied in production only after "pode aplicar" on the named r2 dry run.
   - **Before 1-0c2 (coordinator, 2026-12-27).** (a) One more reading release goes out first: a partial reversal (`fixation_released`) must not read as settled money in the title (`settled_amount`, `settled_money`, status), the title filters, the shareholder position, nor stay in the expected amount (`due`). 1-0c2 can then roll back to that release. (b) A reversed title is not "settled": it has its own status, "Estornado", and its own filter. This is the coordinator's decision, open to the user's change. (c) The expected amount already leaves a reversed title out, so the "Estornado" deduction of ADR 0042 must not be taken from it a second time. Built on 2026-12-28 (patches 8 and 9 of the reading release), with 1-0c1's reading half: the migration `20270109120000`, the commission status `reversed`, the title origin `broker_debit`, and the purge and export of both tables. 1-0c2, first patch of the writing release (2026-12-28): sales reverse instead of removing, the commission's writing half, the drop of `commissions_origin_key` (`20270110120000`), and a brokerage with a reversed commission is ended, not removed. Then B3 and B4 over it: every removal of the split, the PATCH and the ticket's reversal per part is a reversal (R2 §9.3, §9.4). Left: `broker_debit_decisions`, whose purge and export must be live one release before anything writes it.
   - **1-0d in two releases (2026-12-28).** R2 §8.3's "all in one release" and its guard change.
     - *Reading release:* the empty link table with its triggers and purge (`20270109130000`), the view (`20270109130100`) and the export file. No guard: an empty table has nothing to protect.
     - *Linking release:* the link insert. It is a backfill: it waits for the user's approval and a new dry run. Its selection leaves out a reversed remainder receivable of a sale later given whole to a contract. Its migration opens with the guard below, which lists the sales it finds; the dry run runs the same three queries first. A split sale is valid, and DR-1c/DR-1d (items and offsets) don't stop it, since they aren't money links.
     - *Index:* the view reads the active commissions through `commissions_origin_active_key`. Its reversed ones, and the second half of `of_deliveries`, read `commissions_inactive_origin_idx (origin, origin_id) WHERE status IN ('canceled', 'reversed')`, which `20270110110000` adds in the writing release before `20270110120000` drops `commissions_origin_key`; the drop refuses to run without it.

     ```sql
     DO $$
     DECLARE
       found TEXT;
     BEGIN
       SELECT string_agg(s.id::text, ', ' ORDER BY s.id) INTO found
       FROM finance.sales s
       LEFT JOIN finance.sale_allocations a
         ON a.sale_id = s.id AND a.ended_at IS NULL AND a.quantity = s.quantity
       WHERE a.contract_id IS DISTINCT FROM s.contract_id;
       IF found IS NOT NULL THEN
         RAISE EXCEPTION 'sale_allocation_legacy_links: sales whose contract is not the one of their whole allocation: %', found;
       END IF;

       SELECT string_agg(s.id::text, ', ' ORDER BY s.id) INTO found
       FROM finance.sales s
       JOIN finance.sale_allocations a
         ON a.sale_id = s.id AND a.ended_at IS NULL AND a.quantity = s.quantity
       WHERE EXISTS (SELECT 1 FROM finance.titles t
                      WHERE t.origin = 'sale' AND t.origin_id = s.id
                        AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL)
         AND EXISTS (SELECT 1 FROM finance.titles t
                      WHERE t.origin = 'sale_allocation' AND t.origin_id = a.id
                        AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL);
       IF found IS NOT NULL THEN
         RAISE EXCEPTION 'sale_allocation_legacy_links: whole sales with receivables under both origins: %', found;
       END IF;

       SELECT string_agg(s.id::text, ', ' ORDER BY s.id) INTO found
       FROM finance.sales s
       JOIN finance.sale_allocations a
         ON a.sale_id = s.id AND a.ended_at IS NULL AND a.quantity = s.quantity
       WHERE EXISTS (SELECT 1 FROM finance.commissions c
                     JOIN finance.brokerages b ON b.id = c.brokerage_id
                      WHERE c.origin = 'sale' AND c.origin_id = s.id
                        AND b.contract_id = a.contract_id
                        AND c.status NOT IN ('canceled', 'reversed'))
         AND EXISTS (SELECT 1 FROM finance.commissions c
                      WHERE c.origin = 'sale_allocation' AND c.origin_id = a.id
                        AND c.status NOT IN ('canceled', 'reversed'));
       IF found IS NOT NULL THEN
         RAISE EXCEPTION 'sale_allocation_legacy_links: whole sales with commissions under both origins: %', found;
       END IF;
     END $$;
     ```
4. 2-C and 2-A can be built on the integration branch while 1-0 is in progress (they don't touch the retire path).
5. **2-D (B5a + FX3) and 2-B** on top of the R2 release; 2-B goes last because it regenerates `openapi.json` with every route of the train. Consequence the user should know (section 13, U-5): the assistant's split (D-19's first delivery) reaches production with the R2 release, not before.
6. **Held:** `agent/fe-split` until 1-E's design (its purchase screens call routes that don't exist yet); B6 is replaced by 2-B/1-F.
7. Then Part 1 (1-A1 → 1-A2 → 1-B1 → 1-B2 → 1-C → 1-F; 1-H0 any time after 1-0d2), then 1-H after "pode aplicar". Part 3 (ADR 0044) runs on the `party`, `fiscal`, `weighing` lanes in parallel; its `finance` slice (3-C) queues on the finance lane after 1-C, or between Part 1 slices if the Maestro prefers (it touches different files except `contract.rs`).

### 9.3 `finance` migration order (extends R2 §14.6)

B1 → main's later → S0 → B2 → **#140 N1a** (`generalize_offsets`, `validate_offsets`, `add_offsets_not_charged_reason`, the shared guard function) → #140 N2a (`add_intercompany_settlements`) → B3 → R2's `add_offsets_reversal_purpose` (1-0a) → R2 step 2 (1-0b1, whose migration also recreates the view `finance.titles_missing_invoice` with R2 §14.2's active-only filter `AND t.reversed_by_offset_id IS NULL`, its down restoring B3's definition; 1-0b2 has no migration, ADR 0042 R3) → ADR 0046 G3b's `add_offsets_reason_code_grain_debt_charge` + validate (ADR 0042 D9.R3, R3-16) → R2 step 3 (1-0c1; 1-0c2 has no migration) → #140 N1d's `commission_reversals_reason_check` widening with `not_charged` and the `offset_id` link (versioned after 1-0c1's; ADR 0042 amendment #140 A12.2, R3-16) → R2 step 5 (S) (1-0d1 table and guard, 1-0d2 links and view) → `transactions_id_company_idx` concurrently, then `add_part_money_links`, `validate_part_money_links`, the link guards (1-A1) → `add_transaction_uses`, `add_offsets_transaction_link_purpose`, `validate_offsets_transaction_link_purpose`, `add_money_link_guards` (1-B1) → `add_purchase_money_source` (1-G1) → `add_offsets_contract_changed_reason` (1-G2) → ADR 0044's finance columns (3-C). ADR 0042 S-P's widening may land anywhere after M1-schema: both content guards accept the other's values (tests in both orders).

**The view `finance.titles_missing_invoice` in 1-0b1 (ADR 0042 R3; DBA R3-17 to R3-20).**
- **Order (R3-17).** Up: `ADD COLUMN titles.reversed_by_offset_id` first, then the view. Down: B3's view restored first, then `DROP COLUMN`, **never** `CASCADE` (a dependent object left over makes the down fail, which is wanted).
- **Same columns (R3-18).** `CREATE OR REPLACE VIEW` with the same column names, types and order as B3's; only the `WHERE` gains `AND t.reversed_by_offset_id IS NULL`. Never `DROP VIEW` + `CREATE VIEW`.
- **Guard by content, a Delta 11 shared object (R3-19).** Up and down read `pg_get_viewdef('finance.titles_missing_invoice'::regclass, true)` and accept only B3's text (frozen from a database migrated on production's Postgres major; both texts captured on **PostgreSQL 16.16**) or 1-0b1's; anything else raises, naming the text found. From now on the view has one owner (the finance lane task named by the Maestro) and a strict version chain: every later change states the definition it replaces, guards for it, and its down restores it exactly.
- **Tests (R3-20):** a reversed title never listed, an active title without a note listed as before; the columns (names, types, order) identical before and after; up, down, up again; the down restores B3's `pg_get_viewdef` text exactly and drops the column without `CASCADE`; an unknown view text raises in up and in down; DR-9's count unchanged on a database with no reversed title; tests on production's Postgres major.

## 10. What changes in other ADRs (each owner folds it; listed so nothing contradicts)

- **ADR 0037 R2:** `allocation_money(X)` becomes `part_money(PartRef)` with two more branches (D4.3); its purge order gains D4.4's tables first; B4's removal is the reversal of §9.3 (no change, now mandatory before B4's release).
- **ADR 0042:** D1 gains a purpose `transaction_link` (D3 above); D2.6's member reverse is refused for it; D3 reports gain D5's rule; D2.R's reason codes gain `contract_changed` and D2.R 1's full reversal allows a `purchase` payable (D7.4).
- **ADR 0041:** PS0/PS3 for purchases with a ticket: D7.4; A1's candidates read "the contract's partner" once ADR 0044 slice 3-C ships (no principal); PS6 tools as D8's table.
- **ADR 0028:** #106's amendment (D7.5).

## 11. Questions the decisions leave open (superseded by section 13, kept for the record)

- **Q-1 (closed month).** A lançamento used by a part moves its used amount from the lançamento's category to the receivable's category **in the lançamento's month** (D5). Once the month close (#129) exists, if that month is closed: (a) refuse the use ("O mês do lançamento está fechado."), the user reopens or doesn't link; (b) allow it, since no balance and no month total changes, only the split between categories. **Recommendation (a)**, the same as every write in a closed month; the corn reconciliation runs before any close.
- **Q-2 (OQ-1, the PO's reading).** "Gerar a diferença": money-source reading (never for parts with existing money) or a cut-off date? D6 supports both; **recommendation:** the money-source reading.
- **Q-3 (`ToBeFixed`).** Existing money on a part of a contract "a fixar" is refused for now (D1). Needed before the HORIZONTE contract? **Recommendation:** a later slice, when HORIZONTE enters (A-18 keeps it out for now).
- **Q-4 (FIFO).** When one existing receivable covers parts of several sales and is only partly received, the received amount is credited to the oldest link first (D2). **Recommendation:** accept (proportional splits give cents of rounding and the same total).
- **Q-5 (#106).** Funrural only with the producer's note changes every purchase (D7.5): it needs its own ADR 0028 amendment and its own dry run before the purchase side of Part 1 (1-G). **Recommendation:** run #106's design next on the finance lane after 1-C.
- **Q-6 (for the PO, not the user).** AC-30 says "the rest 'Não alocado'" and G-14 says "allowed with a warning": D8 answers `left` + `warning: no_next_contract` and lets the save put it on the last contract with confirmation. The PO confirms that this is the reading.

## 12. Revision 2: review round 1 on `7afbfca7` (wins over every earlier section)

Reviewers: Database Architect (F1–F20), QA [Security] (M-1–M-7, L-1–L-8), Code Reviewer (CR F-1–F-24). Findings about ADR 0044 are folded there (its section "Revision 2"); this section lists only what lands in 0043. A finding → change table closes the section.

### 12.1 Locks and guards (F4, F5, F6, F15, L-4, F1)

- **One lock order for every write of this ADR:** `sale_notes(company, sale)` advisory key (ADR 0041 A3) → the sale row `FOR UPDATE` → every title involved (the ended parts' own titles **and** the linked targets) `FOR UPDATE` in `id` order → every lançamento involved `FOR UPDATE` in `id` order → inserts (offsets, settlements, links, uses, ends). The advisory `finance-money:*` keys of the first version are withdrawn: row locks are enough and are what the triggers take. The purchase side uses `purchase_ticket_notes` → `purchase_notes` → the purchase row → titles → lançamentos.
- **No path locks a title and then a sale.** 1-A1's developer lists every path that takes a `finance.titles` row lock and then a `finance.sales` (or `purchases`) row lock (settlement register/update/remove, ADR 0022 correction, barter, documents, ticket-reversal subscriber) and proves none does; a deadlock test runs a link and a settlement of the same title concurrently, 50 times, with no deadlock and both outcomes valid.
- **Deferred triggers lock first, then sum, each sum a separate statement after the lock:**
  - `check_part_title_link` and the installments guard (`installments_link_floor`, `AFTER INSERT OR UPDATE ON finance.installments DEFERRABLE INITIALLY DEFERRED`) both start with `SELECT 1 FROM finance.titles WHERE id = $title FOR UPDATE`, then read Σ installments `amount`, then Σ active links, in separate statements (READ COMMITTED takes a new snapshot per statement, so the sums see every committed competitor).
  - `check_part_title_link` also requires (F5, L-4): `titles.partner_id` = the part's sale `buyer_id` (purchase: `producer_id`); the origin on D2's allow-list; no (S) link of the title to an **active** allocation (checked under the same title lock; the (S) migration's guard `DO` symmetrically refuses a title with a `part_title_links` row, so the rule holds in both orders); for a purchase part, no other **active** link of the same `(purchase, title)`.
  - `check_transaction_use` also requires (L-4) that `title_id` is the part's own title (`origin IN ('sale_allocation','purchase')`, `origin_id` = the part) and that the lançamento's category is not a payroll category (M-6).
  - A new deferred trigger on `finance.titles` (`AFTER UPDATE OF partner_id ... WHEN (OLD.partner_id IS DISTINCT FROM NEW.partner_id)`) re-checks at commit, for every active link of the title, partner = the part's buyer/producer (F1).
- **Frozen-while-linked triggers get `WHEN` clauses (F15)**, so they cost nothing on ordinary updates: on `finance.transactions` `WHEN (OLD.origin = 'manual' AND (OLD.amount, OLD.account_id, OLD.occurred_on, OLD.direction, OLD.origin, OLD.origin_id, OLD.deleted_at, OLD.category_id) IS DISTINCT FROM (NEW.amount, NEW.account_id, NEW.occurred_on, NEW.direction, NEW.origin, NEW.origin_id, NEW.deleted_at, NEW.category_id))` (a category change passes unless the new category is a payroll one, round 2 Sec R-5); on `finance.titles` `WHEN ((OLD.partner_id, OLD.kind, OLD.deleted_at, OLD.reversed_by_offset_id) IS DISTINCT FROM (NEW.partner_id, NEW.kind, NEW.deleted_at, NEW.reversed_by_offset_id))`; the body then looks for an active link or use.
- **The merge exception (F1, M-3):** the titles trigger allows a change of `partner_id` on a linked title **only** inside a partner merge or undo: `finance`'s `PartnersMerged` / `PartnerMergeUndone` handler sets, as its first statement, `SELECT set_config('finance.merging_partners', '<merge_id>:' || txid_current(), true)` (transaction-bound, exactly the `finance.purging_company` pattern), and the trigger accepts the change only when the setting matches `<merge_id>:<current txid>` and `finance.partner_merges_applied` (ADR 0044 revision 2) has that merge with `OLD.partner_id` a source and `NEW.partner_id` the target (merge), or the reverse (undo). The deferred re-check above then proves partner = buyer at commit (the handler moves `sales.buyer_id` in the same transaction). Test: merge and undo with a linked title and a used lançamento on a part of the source; links stay valid; nothing else can re-partner a linked title.
- **INV-3 concurrency tests (F4):** link vs installment correction (ADR 0022) on the same title; link vs re-partner; two links of the last free amount; each run 50 times, never Σ links > Σ installments.

### 12.2 Keys and indexes (F14, F16, F17)

- `transactions_id_company_key`: `finance.transactions` is a large table (`production-data.md`), so it is built by `CREATE UNIQUE INDEX CONCURRENTLY transactions_id_company_idx ON finance.transactions (id, company_id)` in a migration of its own (no transaction, the repository's pattern for concurrent indexes), then `ALTER TABLE ... ADD CONSTRAINT transactions_id_company_key UNIQUE USING INDEX transactions_id_company_idx` in the next one (instant). `offsets`, `titles`, `purchases` keep the by-content `ADD CONSTRAINT` (small tables).
- `sale_allocations_money_source_check` is added `NOT VALID` and validated in `<v>_validate_part_money_links` (D4.1 changed in place). It names only the new column, whose every row holds the default, so it is not a narrowing; the split only avoids holding the table lock during the scan.
- Added indexes: `transaction_uses (title_id)`, `transaction_uses (purchase_id) WHERE purchase_id IS NOT NULL` (D4.2 changed in place).

### 12.3 Who may see and do what (M-1, M-2, M-6, L-1, L-2, L-3)

| Read or field | Needs |
|---|---|
| `allocations[].money` on `finance_sale_get` / the PUT answer | `sale:read`; `money.links[]` amounts, `title_amount`, `title_free_amount`, `description`, `received`, `difference`, `money_total` are **null without `title:read`** (owner always) |
| `money.uses[]` | `transaction:read` (else the array is answered empty with `uses_hidden: true`) |
| `GET /sales/{id}/money-candidates?kind=title` | `sale:read` + `title:read` |
| `GET /sales/{id}/money-candidates?kind=transaction`, `GET /transactions/{id}/uses`, `unallocated_amount` on `finance_transaction_get`/`list` | `transaction:read` (+ `sale:read` for the candidates) |
| contract `received_amount`, `paid_amount`, `difference_total` (get and list) | `contract:read` + `title:read`; null otherwise |
| `GET /reconciliation-differences` | `sale:read` + `contract:read` + `title:read` |

Each field has a test with and without the permission.

| Write | Needs |
|---|---|
| PUT, any line with existing money | `sale:update` + `title:read`; + `transaction:read` and `settlement:create` for lançamentos |
| PUT that unwinds uses or reverses an own title carrying `transaction_link` settlements (any line change of an `existing_transactions` part) | + `settlement:delete` (L-2) |
| difference route | `sale:update` + `title:create` |

- **Stale data in the API (M-2):** `expected_version` + `expected_free_amount` per title, `expected_version` + `expected_unallocated_amount` per lançamento, **required** whenever a line names existing money (screen and assistant alike), compared after the locks → 409 `preview_stale`. The class of `finance_sale_allocations_set` and `finance_part_difference_receivable` is **`write_s`** (static; the generic mcp test that every `write_s` has an enricher, and only those, holds; CR F-3). `finance_purchase_split` becomes `write_s` when its enricher exists.
- **A used lançamento's category (round 2, Sec R-5):** while it has an active use, changing it to a payroll (`is_payroll`) category is refused (422 `transaction_linked`), by the use case and by the transactions trigger.
- **Payroll never enters (M-6, P-016/H-5):** lançamentos of a payroll category (`categories.is_payroll`) and titles in `finance.payroll_titles` are excluded from candidates, refused by the use case (`invalid`) and by `check_transaction_use` / `check_part_title_link`. `GET /assistant/employees` (the MCP's privacy feed) also answers the ids of payroll-category transactions, so the privacy filter drops them from any answer; mcp tests: a payroll lançamento never appears in a candidate list, a use, a preview or an error detail.
- **Order of checks (L-3):** `allocation_id` must belong to the sale of the path (else 404 `not_found`); a title or lançamento that is not visible to the caller (other company, other partner, payroll) is refused with `invalid` **before** any amount check, so `details.free_amount` / `unallocated_amount` only ever describe money the caller may already read.
- **Audit (L-1):** `subject_ids` = the sale's buyer plus the partner of every linked title; `personal_fields` add the lançamentos' and titles' `description`, `reason`, `reversal_reason`, account and partner names.

### 12.4 Events, defaults and the PATCH (CR F-1, F-2)

- **The system actor (CR F-1):** an unwind or reversal started by an event (ticket reversal) writes `reversed_by` = `shared_kernel::SYSTEM_ACTOR_ID`, a fixed id named in `shared_kernel` (added by the integration task of 1-B1 if it doesn't exist; it is also the actor ADR 0042 D2.R uses for event-made reversals). So ADR 0042's `offsets_reversal_shape` (`reversed_by` and `reversal_reason` set on a removed non-barter row) holds as approved; no widening. The audit shows it as "Sistema".
- **A line without `money` keeps its part's money (CR F-2):** in the PUT, a line with no `money` that matches an **active** part by `(contract_id, quantity)` keeps that part unchanged, whatever its money source; only a line that matches no active part defaults to `generate_title`. So a client resending unchanged lines (fe-split, the assistant, an old client) never recreates a receivable for money already linked.
- **The PATCH shortcut and existing money:** `PATCH /sales/{id}` with `contract_id`, `buyer_id`, or a price that would end allocations is refused 422 `part_money_choice_required` ("Esta venda tem partes pagas com dinheiro já registrado. Use a divisão da venda para alterar.") while **any** active part uses existing money.
- **INV-16:** resending the current list without `money` changes nothing (no title, link, use or audit row); a PATCH that would end a part with existing money is refused.

### 12.5 A ticket reversal of a part whose money was really received (CR F-8)

The first version unwound such a part silently. Revision 2: on a **ticket reversal** (event), a part counts as **received** when its own title has a `transaction_link` settlement or any of its linked titles has a settled amount attributed to it (D2 FIFO). Such a part is **not** unwound: it is handled as a settled part of R2 §9.4 (the sale becomes `Reverted`, the part stays with its money, and it is listed in the worklist "Vendas estornadas com recebimento", slice W). A member's split change keeps 7.1 (uses unwound, links ended), because the member sees the preview. To be confirmed by the user (section 13, U-8).

### 12.6 Every reader of settlements and manual lançamentos (CR F-4)

| Reader | Rule after this ADR |
|---|---|
| Category report (`categories-and-report.md`, `done`) | `transaction_link` counts under its title's category on its `settled_on`; a manual lançamento counts only its "valor não alocado" under its own category |
| Expense report `GET /finance/reports/expenses` (`paid`, `offset_paid`, `suppliers`, `previous`, `year_before`) | `transaction_link` on a payable counts in `paid` (not in `offset_paid`), under the payable's supplier and category; the manual `out` lançamento counts only its "valor não alocado"; the comparison periods use the same rule. Built with 1-G1 (sale-side parts never touch it) |
| Receipt views (`titles_missing_receipt`, `titles_receipt_mismatch`, `payment_proof_balances`, `document_counting_links`) | unchanged: `offset` kind is a no-receipt kind; the lançamento's own documents stay on the lançamento |
| Account balance, statement, conciliation | unchanged (transactions only) |
| Contract and harvest totals (B2 figures, harvest position) | through `part_money` (D5); `transaction_link` is "recebido/pago", never "caixa" |
| Export (`baixas.csv`, `compensacoes.csv`, `lancamentos.csv`, the two new files) | D3 and D4.5 |
| Month close (#129, not built) | the close's totals use the category and expense rules above; Q-1 decides whether a use is allowed in a closed month |
| DRE, cash flow by category | **no such route exists today**; whoever builds one uses the category rule |

**INV-7 (extended):** for any link, use or end, the totals of the month of the lançamento are unchanged in the category report **and** the expense report (all its blocks and comparison periods), and the used amount appears exactly once.

### 12.7 Dry run and the 558 removal (F3, M-5, F13, CR F-23)

- **How 1-D runs:**
  - one `psql` session on the **primary** (temporary tables can't be created on a standby), **off-peak**, as a dedicated role `scvc_dryrun` that has only `CONNECT`, `TEMPORARY` on the database and `SELECT` on the schemas it reads;
  - `SET statement_timeout = '60s'`; then `CREATE TEMP TABLE` for the sheet's tabs and `\copy` their CSVs (client side); **then** `BEGIN TRANSACTION READ ONLY`; the RC checks; `ROLLBACK`. Temporary tables can't be created inside a read-only transaction; created before, they can be read in it;
  - every input is a psql variable (`:'company_id'`, ids of RC-7/RC-8) used as a bound literal, never string-built SQL; every CTE filters `company_id = :'company_id'`; the matching rule escapes `\`, `%` and `_` before `ILIKE` through one SQL function in the script;
  - output goes to a file with mode `0600` in a directory outside every worktree (`~/private/dryruns/`), shared with the user privately and deleted after 1-H; the script's header says "never commit output"; the repository holds only the script;
  - proven once on a development database with the same steps before the first production run.
- **The 558 duplicate (F13):** a one-off use case `finance::RemoveTestDuplicateTitle` (owner or `System`), run by a Rust ops command in `app` (`ops remove-test-duplicate --company … --title … --member …`), never raw SQL. It takes the sale and then the title `FOR UPDATE` (lock order 12.1), checks RC-8's conditions (no settlement, offset, note, link or use; the title's (S) link, if any, only to that sale's own allocation), sets `deleted_at`, and emits `ActionPerformed` through the outbox like every finance write. RC-8 reads the (S) links, so it needs 1-0d2 in production (CR F-23).
- **INV-14** is rehearsed only on a database restored from a backup, never as an apply-then-rollback on production.

### 12.8 Purge (F2, F20, M-7)

`finance`'s `PURGE_ORDER` (after `finance.purging_company`, before R2's tables): `transaction_use_ends` → `transaction_uses` → `part_title_link_ends` → `part_title_links` → (ADR 0044) `partner_merge_log`, `partner_merges_applied`, `contract_documents` (before `contracts`). A purge test fills every new table and leaves none. Both title delete paths answer 422 `title_linked` for a linked title (F20; round 2, CR R-2): `finance_title_remove` (`DELETE /titles/{id}`) and `finance_title_purge` (`POST /titles/{id}/purge`, the admin path of 2026-12-12).

### 12.9 Deviations and items raised to the user

- **`ToBeFixed` (CR F-10):** D1's refusal narrows AC-6 (which allows existing money on a part's priced quantity). It is a deviation, raised as U-9 in section 13.
- **Funrural month payable changed in place (CR F-6):** D7.4 shrinks or grows `MonthlyWithholding` payables in place. That is a new exception to the append-only rule (the user approved it only for the brokerage payable, R2 §13.1). Raised as U-6; 1-G2 waits for it.
- **AC-18 for the PO (CR F-24):** a lançamento has no partner, so the lançamento picker can't be "filtered by the buyer"; it filters by date, amount, account and the text search, and says so on the screen.

### 12.10 Finding → change

| Finding | Change |
|---|---|
| DBA F1, Sec M-3 (0043 side) | 12.1 merge exception; deferred partner re-check; test |
| DBA F2, Sec M-7, F20 | 12.8; ADR 0044 revision 2 |
| DBA F3, Sec M-5, CR F-9 | section 8 changed in place; 12.7 |
| DBA F4 | 12.1 lock-then-sum, concurrency tests |
| DBA F5, Sec L-4 | 12.1 trigger checks |
| DBA F6 | 12.1 lock order, no title→sale path, deadlock test; D4.4 changed in place |
| DBA F13 | section 8 changed in place; 12.7; slice 1-H0 |
| DBA F14 | D4.2 indexes in place; ADR 0044 for the others |
| DBA F15 | 12.1 `WHEN` clauses |
| DBA F16 | D4.1 in place; 12.2 |
| DBA F17 | 12.2 |
| DBA F7–F12, F18, F19 | ADR 0044 revision 2 |
| Sec M-1 | 12.3 tables; fragment |
| Sec M-2, CR F-3 | 12.3; D8 changed in place; fragment (`expected_*`, `write_s`) |
| Sec M-6 | 12.3; D2 allow-list |
| Sec L-1, L-2, L-3 | 12.3 |
| Sec L-5 | real names, ids and amounts replaced by synthetic ones in both ADRs and fragments |
| Sec M-4, L-6, L-7, L-8, CR F-12..F-18 | ADR 0044 revision 2 |
| CR F-1 | 12.4 system actor |
| CR F-2 | 12.4, INV-16 |
| CR F-4 | 12.6, INV-7 extended; 1-G1 |
| CR F-5 | 9.2 changed in place; U-5 |
| CR F-6 | 12.9; U-6; slice 1-G2 gated |
| CR F-7 | D8 table in place: no new route, `money` on `SaleAllocationData`; fragment |
| CR F-8 | 12.5; U-8 |
| CR F-10 | 12.9; U-9 |
| CR F-11 | 9.1 split: 1-0b1/b2, 1-0c1/c2, 1-0d1/d2, 1-0e, 1-A1/A2, 1-G1/G2, 1-H0 |
| CR F-19 | D2 allow-list in place; PO confirms (section 13) |
| CR F-21 | D7.1 step 1 reworded |
| CR F-22 | D7.1 step 1 cites #136 |
| CR F-23 | 12.7; 1-H0 depends on 1-0d2 |
| CR F-24 | 12.9 note for the PO |

## 13. Perguntas para o usuário (pt-BR, linguagem de negócio; substitui a seção 11 e as perguntas da ADR 0044)

Cada uma com a recomendação. Nenhuma bloqueia a primeira entrega (assistente + vendas já com preço), exceto U-5, que é só para você saber.

- **U-1. Lançamento de um mês já fechado.** Quando você usa um lançamento antigo para pagar uma parte de contrato, o valor muda de categoria (de "lançamento avulso" para a categoria da venda) dentro do mês daquele lançamento; o total do mês e o saldo do banco não mudam. Se esse mês já estiver fechado (fechamento mensal, ainda não construído): (a) não deixar usar, você reabre o mês se precisar; (b) deixar, porque o total não muda. **Recomendo (a).**
- **U-2. "Gerar a diferença".** Quando o dinheiro já registrado for menor que o valor da parte: (a) nunca gerar conta a receber da diferença para partes pagas com dinheiro já registrado (a leitura do PO); (b) só para contratos registrados depois de uma data de corte. **Recomendo (a).**
- **U-3. Conta a receber que cobre várias cargas e só foi paga em parte.** O valor recebido vai primeiro para a carga vinculada há mais tempo. **Recomendo aceitar** (dividir proporcionalmente dá diferenças de centavos e o mesmo total).
- **U-4. Funrural só com a nota do produtor (item #106).** Isso muda todas as compras, não só as divididas; precisa de um desenho próprio e de um relatório de teste antes de mexer no lado das compras desta entrega. **Recomendo** desenhar o #106 logo depois do "Recebido/Pago" dos contratos.
- **U-5. Ordem de liberação (para você saber).** Pelas suas regras de 12 e 13/12, a mudança das partes com "Estornado" (R2) só entra em produção junto com a versão anterior (B3) e depois do seu "pode aplicar" no relatório de teste do R2. A divisão de tickets pelo assistente vem nessa mesma liberação. **Recomendo manter** a regra; o relatório de teste do R2 já existe e pode rodar assim que você quiser.
- **U-6. Guia mensal do Funrural ao trocar o contrato de uma compra.** Trocar o contrato de uma compra já com preço muda o valor do Funrural do mês. (a) Ajustar o valor da guia do mês no próprio registro, com histórico de antes/depois (como você aprovou para a comissão do corretor); (b) não mexer na guia: registrar um estorno parcial e um lançamento novo. **Recomendo (a)**, desde que a guia ainda não tenha sido paga (se foi, a troca já é recusada).
- **U-7. Comprador adicional de outra raiz de CNPJ.** Contratos que hoje têm um comprador adicional de outra empresa (outra raiz) não cabem em "um parceiro por contrato". A consulta somente-leitura lista quais são; para cada um você escolhe: contrato próprio para o outro comprador, ou manter como está até decidir. **Recomendo** rodar a consulta primeiro; se vier vazia, não há nada a decidir.
- **U-8. Ticket estornado de uma carga que já tinha sido paga com dinheiro já registrado.** (a) A parte não é desfeita sozinha: a venda fica "Estornada com recebimento" e entra na lista de pendências que você aprovou em 12/12, para você decidir (devolver, crédito do cliente, relançar); (b) desfazer o vínculo automaticamente e o lançamento volta a ficar "não alocado". **Recomendo (a)**: dinheiro recebido nunca some de uma venda sem você ver.
- **U-9. Contratos "a fixar" com dinheiro já registrado.** Nesta entrega, uma parte de contrato a fixar só aceita "Gerar conta a receber"; usar conta ou lançamento existente fica para quando o contrato HORIZONTE entrar. **Recomendo aceitar** (os 13 contratos de milho são de preço fixo).
- **U-10. Notas emitidas sem ninguém escolher o CNPJ.** Com dois ou mais CNPJs, a nota só sai depois que alguém escolhe. Vamos conferir se existe alguma emissão automática hoje (acreditamos que não). **Recomendo** só confirmar o resultado da consulta.
- **U-11. Tela do parceiro com um só documento.** Editar o CPF/CNPJ sempre pela lista "Documentos fiscais", mesmo quando há só um. **Recomendo sim** (um lugar só, sem "principal" escondido).
- **U-12. Desfazer uma unificação com muitos registros novos.** Sem limite de quantidade: o sistema lista tudo o que foi lançado depois e você diz de quem é cada um. **Recomendo sem limite.**
- **U-13. Unificação "definitiva".** Para poder excluir (LGPD) um parceiro que foi unificado, a unificação precisa antes ser marcada como definitiva (não pode mais ser desfeita). **Recomendo** esse botão, só para o dono.

Para o PO (não para o usuário): CR F-19 (a lista de origens de conta a receber que podem ser vinculadas é mais estreita que o AC-2: manual, importada e a antiga da própria venda), CR F-24 (o seletor de lançamentos não filtra por comprador), Q-6 (AC-30 × G-14, resolvido por `warning: no_next_contract`).

## 14. U-6 revisited: the monthly Funrural guide is a stored title changed in place (2026-12-15)

**The user's condition:** U-6 (D7.4 adjusts the monthly Funrural guide in place) is accepted **only if the guide is a derived value, not a stored ledger entry** (the append-only rule of 2026-12-12).

### 14.1 The facts on `main`

- **The withheld amounts are per purchase:** `finance.purchase_withholdings` (one row per purchase and tax: `amount`, `status` `Withheld`/`Canceled`/`Reverted`).
- **The guide is a stored title.** Each `finance.monthly_withholdings` row (company, tax, month, payee, due date) has **one payable in `finance.titles`** (origin `monthly_withholding`, category "Impostos retidos", described "Funrural retido em mm/aaaa") with stored installments. Its total is *defined* as the sum of the month's `Withheld` and `Reverted` amounts (`withholdings.md`, The payable to the government), but it is **not computed at read**: it is kept in the installments' `amount` column.
- **That stored amount is already updated in place, today, on every path:** `Title::grow` / `shrink` / `adjust` (`enterprise/entities/title.rs`) change the **last installment's `amount`** when a purchase is priced (`commercial.rs`), when a purchase's taxes change, when a purchase is canceled, and when ADR 0028's competence moves and recompute move a purchase between months (the forced recompute shrinks the open parts of several installments, last to first). The brokerage payable works the same way (`brokerage.rs` `payable.adjust`); for that one the user approved in-place changes, audited, on 2026-12-13 (R2 §13.1 option 1).
- **So the answer to the user's condition is no:** the guide is a stored title whose amount changes in place. It is *consistent* with a derived value (the stored total always equals Σ withholdings, and every change is audited before/after), but it is not derived. D7.4 as written would be one more path of the same kind.

### 14.2 Append-only options for D7.4

| | (a) Keep D7.4 as written | (b) Append-only for D7.4 only | (c) Append-only for every change of the guide |
|---|---|---|---|
| Growth (the new contract withholds more) | last installment grows in place | **a new installment** is inserted on the guide (amount = the difference, due on the month's `due_on`); no existing row changes | same as (b), and also for pricing, tax changes and competence moves into the month |
| Shrink (it withholds less) | last installment shrinks in place | a **partial `reversal`** (ADR 0042 D2.R) on the guide's open installments, last first, `reason_code` **`withholding_left_month`** ("Retenção saiu do mês: compra trocada de contrato"), system-written, never sets the retire pointer; the guide keeps its amount and shows "Estorno parcial" | same as (b), and also for cancels, tax changes and competence moves out of the month (the recompute's multi-installment shrink becomes partial reversals) |
| What the guide shows | one amount | amount = Σ installments; **to pay** = amount − settled (the reversal counts as settled, shown apart, never as paid) | same as (b), on every guide |
| Guards | as today (`purchase_contract_locked` when the guide has a settlement) | same; a shrink never reverses below what is settled (impossible here: D7.4 already requires the guide to have no settlement) | same, plus today's "never below what was paid" rules of ADR 0028, now as reversal amounts |
| Exceptions needed | none beyond the user's acceptance | ADR 0042 **D2.8** excludes `MonthlyWithholding` titles from no-bank settlements (meant for "Não cobrar" and encontro: nobody waives a tax). (b) adds one narrow exception: the system's partial `reversal` with `withholding_left_month`, never a member's action; `offsets_reason_code_check` widened by content | the same exception, used by every path |
| Reports | unchanged | category report: the `reversal` is not "pago"; the month's tax due = amount − reversed | same |
| Mixed history on one guide | — | a guide may hold both in-place changes (pricing, cancels, recompute) and appended rows (D7.4) | one mechanism on every guide |
| Cost | 0 | about ½ day more in 1-G2 | a new `finance` slice (≈ 1½–2 days: pricing, cancel, tax change, moves, recompute and its dry run) before 1-G2, plus tests of ADR 0028's guards rewritten as reversal amounts |
| Existing data | none | none | none (rules change forward; existing guides keep their history) |

- **Rejected: a truly derived guide** (the amount computed at read from `purchase_withholdings`, with no stored installment amount). A settlement needs a stored `amount` to check `settled ≤ amount`, the guide is split into installments by the user, and every title reader (lists, aging, export, reports) reads stored installments. It would be a special kind of title across the whole module.
- **How the existing recompute fits the user's rule:** it doesn't, strictly. ADR 0028's pricing, cancel and recompute paths change the stored guide in place (built, in production since before the 2026-12-12 rule), with a full audit and with the guide's total always equal to Σ withholdings. Under (a) and (b) they stay as they are. Only (c) brings them under the rule.
- **Recommendation: (b) now**, so D7.4 (the only new path) follows the rule; **(c)** as a separate item only if the user wants the rule applied to the guide everywhere. For the user, (b) and (c) look the same on screen ("Estorno parcial" lines on the guide instead of a smaller amount).
- Slice 1-G2 waits for the answer. With (b), 1-G2 adds the D2.8 exception, the reason code widening and the tests; with (c), a new slice "guide append-only" comes first.

### 14.3 Question for the user (pt-BR)

- **U-6b. A guia mensal do Funrural hoje é um registro gravado, não um valor calculado.** Quando uma compra entra ou sai do mês, o sistema já aumenta ou diminui o valor da guia no próprio registro, com histórico de antes e depois (é assim desde a guia mensal; a conta do corretor funciona igual, como você aprovou em 13/12). Para a troca de contrato de uma compra já com preço:
  - (a) fazer igual ao que já existe: ajustar o valor da guia no registro, com histórico;
  - (b) não alterar o registro: se a retenção aumenta, entra uma parcela nova na guia; se diminui, entra um "estorno parcial" com o motivo; só para a troca de contrato;
  - (c) como (b), mas para tudo que mexe na guia (compra com preço, cancelamento, mudança de mês), deixando todas as guias só com inclusões.
  - **Recomendação: (b)** agora; (c) se você quiser a regra "só inclusão" também nas guias, como um item próprio (mais ou menos dois dias de trabalho).

### 14.4 Decided (user, 2026-12-15): option (b)

**Status: decided.** For a priced purchase part that changes contract (D7.4), the monthly withholding guide is changed **append-only**; every other path that changes a guide (pricing, tax change, cancel, ADR 0028 competence moves and recompute) keeps today's in-place behaviour (options (a)/(c) not chosen). Section 14.2's column (b) is the design; D7.4's bullet "each affected month withholding payable shrinks or grows in place, audited" is replaced by:

- **Withholding grows** (the new contract's price withholds more): one **new installment** is inserted on that month's guide, amount = the difference, due on the month's `due_on`, number = last + 1. No existing installment row changes.
- **Withholding shrinks:** a **partial `reversal`** (ADR 0042 D2.R) on the guide's open installments, last first, for the difference: one `finance.offsets` row `purpose = 'reversal'`, `reason_code = 'withholding_left_month'`, `reason` = "Retenção saiu do mês: compra trocada de contrato" (system text), `created_by` = the member, plus its settlements of kind `offset`. It **never sets** the guide's `reversed_by_offset_id` (the guide stays active) and never reverses below what is settled on the guide (D7.4 already refuses when the guide has any settlement, so the floor is never reached; the use case still checks it).
- **Same transaction** as the purchase's payable reversal and re-issue (D7.4), lock order: the purchase's keys and row → the producer payable and every affected guide `FOR UPDATE` in global id order → inserts.
- **Widening (by content, no approval):** `offsets_reason_code_check` gains `withholding_left_month` (and D7.4's `contract_changed`), through the shared guard (ADR 0042 amendment #140 A11.1); D2.R 1's list of titles allowed a **partial** reversal gains the `monthly_withholding` guide, for this reason code only.
- **Reads:** the guide answers `amount` (Σ installments), `reversed_amount` and "a pagar" = amount − settled (the reversal counts in `settled`, shown apart as "Estorno parcial", never as paid). The category report and the withholdings list count the reversal as neither paid nor due. Invariant: for every guide, Σ installments − Σ live `withholding_left_month` reversals = Σ of the month's `Withheld` and `Reverted` withholdings.
- **Tests:** contract change that raises the withholding → one new installment, no installment row updated (row hash), invariant holds; that lowers it → one partial reversal, guide amount unchanged, "a pagar" lower, pointer unset, invariant holds; guide with a settlement → 422 `purchase_contract_locked`, nothing written; the D2.8 exception is unreachable by a member (`POST /titles/{id}/not-charged`, encontro, `POST /offsets/{id}/reverse` on a guide all still refused).

**ADR 0042 D2.8 exception (text for ADR 0042's owner to fold in):**

> *Exception (ADR 0043 §14.4, user 2026-12-15, U-6b (b)):* a `MonthlyWithholding` title may receive a **partial `reversal`** with `reason_code = 'withholding_left_month'`, written only by the system inside the purchase contract change of ADR 0043 D7.4, never through a member's route, never as a full reversal (the guide is never retired), and never below what is settled on the guide. Every other no-bank purpose (`encontro`, `not_charged`, `creditor_forgave`, the inter-company purposes, `transaction_link`) stays refused on `MonthlyWithholding` and `EmployeePayment` titles.

## 15. U-1 refined (RAT-01, user, 2026-12-15 night): the lançamento's account close decides

**Status: decided.** Replaces Q-1 (section 11) and U-1 (section 13) as the rule, and D3's "the `PeriodGuard` is checked on that month".

- **Rule.** A lançamento can't be used as a part's money, and an existing use can't be ended, when **its account is closed for the lançamento's date** under ADR 0045's per-account close (`agent/arch-close`, `docs/adr/0045-period-close.md`, R2.1 "the closed horizon", Q-31 answered (a)): an account is locked for **every date up to the end of its last live closed month**. A month reopened alone ("Reabrir mês", ADR 0045 D7.1) does **not** unlock it; only reopening the account does.
- **Text:** 422 `transaction_account_closed`, "Este lançamento está numa conta fechada nesse mês. Para usá-lo, o dono precisa reabrir a conta." (the user's text), with `field` on the use (`allocations[i].money.uses[j].transaction_id`) or, for an end, on the line that ends it.
- **Where it is checked (ADR 0045 D3's layers):**
  1. **Use case pre-check** (and the assistant's preview): `PeriodState::check(account_id, occurred_on)` of the lançamento, for every use created and every use ended in the request (D7.1 step 2, D6's re-issue, a ticket reversal's unwind).
  2. **Unit of work, authoritative:** the use case adds `PeriodTouch { company_id, month: occurred_on's month, account_id: Some(lançamento.account_id) }` to `Changes.periods` for each such use, so `PgUnitOfWork::commit` takes the period key and runs the horizon probe (`EXISTS (… account_period_closes WHERE account_id = $1 AND month >= date_trunc('month', $2) AND reopened_at IS NULL)`) after the lock, exactly as for a transaction row. A use writes **no** `finance.transactions` row, so ADR 0045's transactions trigger never fires for it: the touch is what makes the check authoritative. `PeriodClosed` from the unit of work for such a touch is mapped to `transaction_account_closed` (not the generic `period_closed`).
  3. **Database backstop:** `check_transaction_use` (D4.4) and a new branch on `transaction_use_ends`' insert run the same horizon probe on the lançamento's account and date and raise `SC001`; a writer that forgets the touch fails loudly.
- **The lock order** (section 12.1) gains ADR 0045's period key and account `FOR SHARE` **before** the title and lançamento row locks: `sale_notes` → sale → period keys (sorted by month) and accounts `FOR SHARE` (by id) → titles → lançamentos → inserts. This matches ADR 0045's order for any writer that touches an account's period.
- **Events.** A ticket reversal whose unwind would end a use on a closed account does **not** fail the event (ADR 0045: an event is never refused for a closed period where it can avoid it): the part goes to the "Vendas estornadas com recebimento" worklist (section 12.5) with the reason "conta fechada", and nothing is unwound until the owner reopens the account.
- **Not affected:** the own title's `transaction_link` offset and settlements move no account, so they are not account writes; the rule is about the lançamento's account only. Title links (D2) involve no lançamento and no account: unchanged.
- **Tests:** a use of a lançamento dated in the account's last closed month → 422 `transaction_account_closed`; dated in an earlier month of the same account (under the horizon, Q-31 (a)) → refused too; after "Reabrir mês" only → still refused; after the account's reopen → allowed; ending a use on a closed account (PUT changing the part) → refused, nothing written; a forgotten touch (direct insert) → `SC001` from the trigger; concurrency: a use against the account's close of that month, many runs, never a committed use inside a committed close; the ticket-reversal event with a closed account → worklist, no dead letter.
- **Slices:** part of 1-B1 (create) and 1-B2 (end, unwind, event); both now depend on ADR 0045's S1 (the account-close tables, `PeriodState`, `PeriodTouch`) being on `main`. If ADR 0045's S1 is not there yet when 1-B1 starts, 1-B1 builds the pre-check and the touch behind ADR 0045's interface and the backstop lands with ADR 0045's migration; the Maestro sequences the two on the finance lane.
