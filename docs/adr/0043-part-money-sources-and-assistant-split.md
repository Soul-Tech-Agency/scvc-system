# ADR 0043: The money of a contract part (existing receivables and lançamentos, linked, never altered), the assistant's split, and the integration order of #121

**Status:** **proposed (2026-12-14, America/Sao_Paulo)**, Software Architect. Track **Full** (money, titles, settlements, migrations). Reviews needed: Database Architect (D4, D5, D7, section 8), Code Reviewer, QA [Security] (D8 assistant writes, D4.4 guards, section 7). Nothing runs in production before the user's "pode aplicar" on a named dry run (section 8).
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

- **What may be linked** to a sale part: a title of `kind = 'receivable'`, of the **sale's buyer partner**, of the same company, not removed (`deleted_at IS NULL`), not reversed (`reversed_by_offset_id IS NULL`, R2 §10.5), of any origin **except** `sale_allocation`, `fixation`, `broker_debit`, `employee_payment`, `monthly_withholding`, the intercompany and `credit` origins (each of those already belongs to a part or to another mechanism). A legacy `sale` receivable may be linked only when it has no (S) link to an **active** allocation (it already belongs whole to that part). For a purchase part (1-G): a `payable` of the purchase's producer, same exclusions.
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
- **ADR 0042 D2 for `transaction_link`:** D2.1 holds (no money moves *now*; the money moved when the lançamento was recorded). D2.2 holds. D2.3: the date is the lançamento's, never typed; the `PeriodGuard` is checked on that month (Q-1). D2.4: the reason is the system's. D2.5 holds (`PATCH /settlements/{id}` → `settlement_is_offset`). D2.6: **not** reversible by `POST /offsets/{id}/reverse` or `DELETE /settlements/{id}` by a member: 422 `offset_is_transaction_link`, "Este recebimento vem de um lançamento. Desfaça pela divisão da venda." The only undo is the part's (D4.3), which uses the D2.6 mechanics internally (`deleted_at`, `reversed_by`, `reversal_reason` on the offset and its settlements; installments reopen). D2.7: a `transaction_link` never blocks undoing its own part (it is unwound with it, AC-15); it blocks nothing else. D2.9: audit rides in the part's action (D4.5). D2.10: `baixas.csv` type "Recebido por lançamento" / "Pago por lançamento"; `compensacoes.csv` purpose "Lançamento", with the `transaction_id` appended.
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
  CHECK (money_source IN ('generate_title','existing_titles','existing_transactions'));  -- new column only; every row passes by its default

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

`<v>_add_offsets_transaction_link_purpose` then `<v>_validate_offsets_transaction_link_purpose`: **by content**, exactly as ADR 0042 D9.R's widening: read `pg_get_constraintdef` of `offsets_purpose_check`, accept only the known texts (Q-A's, with S-P's values, with `reversal`, and each of those with `transaction_link` for idempotence), rename-add `NOT VALID`-drop with `'transaction_link'` added, prove `count(*) WHERE (<new>) IS NOT TRUE` = 0, then `VALIDATE`. `offsets_purpose_shape` is **not** touched: `transaction_link` rows take Q-A's non-barter branch as written. `offsets_reason_code_check` is not touched (`reason_code` stays NULL for this purpose). Down: refuses while any `transaction_link` row exists, then restores the text by content. Tests run both orders against S-P's widening.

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
  - The row lock in the trigger serialises two concurrent links of one title or one lançamento at commit; the use case also takes `pg_advisory_xact_lock` on `finance-money:<company_id>:<title|transaction>:<id>` for every target, sorted, after the sale's keys (ADR 0041 A3 `sale_notes`, then the sale row), so the 422 comes from the use case and the trigger is the net.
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
1. **Blocking check** (AC-14, D-6): the own title has a live settlement of any purpose **other than** `transaction_link` and `reversal`, or a live non-barter offset, or a paid commission (R2 Q-19d) → refused, 422 `title_has_settlements` with `title_id` and `contract_id` (built text: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão."). A linked title's settlements never block (the linked title is not the part's).
2. **Unwind its uses:** each active use's offset and its settlements are marked removed (D2.6 mechanics, `reversed_by` = the member or NULL for an event, `reversal_reason` = "Parte encerrada na divisão"), and one `transaction_use_ends` row is inserted (`reason_code` by cause). The lançamento's "valor não alocado" grows back.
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
| `finance_sale_allocations_get` | `GET /sales/{id}/allocations` (new; the parts with contract, quantity, price, value, unpriced, NF cover per part once B5a, money with links/uses, difference, `unallocated_quantity`) | `read` | Ver partes da venda | 2-B (money fields 1-A/1-B) |
| `finance_sale_allocation_suggestion` | `GET /sales/{id}/allocation-suggestion?contract_ids=` (built; `contract_ids` added by 2-C) | `read` | Sugerir divisão da venda | 2-B, 2-C |
| `finance_sale_allocations_set` | `PUT /sales/{id}/allocations` (built; `money` per line by 1-A/1-B) | `write` (`write_s` when it is a correction of a covered part, ADR 0037 D12) | Dividir venda entre contratos | 2-B |
| `finance_sale_update` | `PATCH /sales/{id}` (built; one-part shortcut) | `write` (unchanged) | Atualizar venda | — |
| `finance_part_money_candidates` | `GET /sales/{id}/money-candidates?kind=title\|transaction&q=` (new) | `read` | Buscar dinheiro já registrado para a venda | 1-F |
| `finance_transaction_uses_list` | `GET /transactions/{id}/uses` (new) | `read` | Ver usos do lançamento | 1-F |
| `finance_reconciliation_difference_list` | `GET /reconciliation-differences` (new) | `read` | Listar diferenças de conciliação | 1-F |
| `finance_part_difference_receivable` | `POST /sales/{id}/allocations/{allocation_id}/difference-receivable` (new) | `write` | Gerar conta a receber da diferença | 1-F |
| `finance_purchase_split` / `finance_purchase_split_get` | ADR 0041 PS6 | `closed` until its enricher, then `write` / `read` | Dividir ticket de compra entre contratos / Ver partes do ticket de compra | 2-E |

- **One atomic PUT** for "register, update, remove a part" (AC-29, decided 2026-12-01). The enricher compares the request with the sale's current parts and shows, per part, "parte adicionada / alterada / removida", the contract, sacas, price, value, the money source and, for existing money, each receivable or lançamento with its amount, the "Valor não alocado" left after the change, the "Diferença de conciliação", the receivables "Estornado", the commissions reversed and the "Acima do contrato" warnings. Text shape: "Venda do ticket {código} ({sc} sc): contrato {nº} → {sc} sc a R$ {preço} ({origem}); …; sem contrato: {sc} sc".
- **`apply_confirmed` refuses** when anything shown changed since the preview: the sale's `version` (built), and, new, a **money fingerprint** the enricher stores in the confirmation: for every title or lançamento shown, its `version` and its free amount. Changed → the generic `preview_stale` refusal, a new preview needed (mcp-assistant AC-13, AC-24..AC-27).
- **The suggestion with an ordered list (AC-30, G-14, AC-21):** `contract_ids` (comma-separated, ≤ 20, no repeats) fills **those contracts in that order**, each up to its `remaining`. A contract failing AC-23 is answered in `refused: [{ contract_id, code }]` (`contract_mismatch`, `contract_harvest_mismatch`, `contract_closed`, `not_found`) and skipped; it never fails the whole read. What no contract takes is answered as `left` with `warning: "no_next_contract"` when the list (or the automatic order) has no further open contract; the user (or the assistant, after asking) may put it on the last contract and save with `confirm_over_contract: true` ("Acima do contrato"), which is G-14's "allowed with a warning".
- **Permissions:** reads `sale:read` (+ `contract:read` for the suggestion, group B; + `title:read` for the money candidates and link values, owner always, group B); the PUT `sale:update`, plus `title:read` when any line uses existing money, plus `settlement:create` when a line uses lançamentos (it writes settlements); the difference route `title:create`.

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
| INV-15 | The acceptance tickets: 832, 876, 1006 (31.939,8 kg in one PUT), 1014 (R$ 51.500,00 and R$ 1.792,00, two receivables, nothing averaged; "Acima do contrato" on 013 after 1006; ordered suggestion "014 depois 013") | use case (2-A) |

## 7. Security notes (for QA [Security])

- Company isolation: every new table carries `company_id` and composite FKs to its parents' `(id, company_id)`; candidates and links are read only within the active company; a title of another partner is refused (`invalid` on `money[i].title_id`, no existence leak beyond the company, as `not_found` elsewhere).
- Link values (amounts of receivables, lançamentos' descriptions) are shown only with `title:read` (owner always), group B.
- The assistant never writes a settlement without the preview showing it; the money fingerprint closes the time-of-check gap.

## 8. Migration, backfill and dry runs (production)

- **No backfill.** Every new column has a default that is its true meaning; every new table starts empty. No existing row is changed by any migration of this ADR. The only CHECK widened over existing rows is `offsets_purpose_check` (by content, a widening; no approval needed, `production-data.md`). The new triggers on `transactions`, `titles`, `installments`, `offsets` only refuse; they fire on no existing row until a link exists.
- **Dry run 1-D** (`docs/ops/checks/reconciliation-dry-run.sql`, run by DevOps inside `BEGIN TRANSACTION READ ONLY … ROLLBACK`, per company; the sheet's tabs loaded from CSV into **temporary** tables, which a read-only transaction allows):

  | Id | Check |
  |---|---|
  | RC-0 | every account's balance and statement fingerprint (count, Σ in, Σ out, hash of ordered rows): printed before; must be identical after any apply (INV-1) |
  | RC-1 | per sheet load (ticket, sacas, contract), the sale found (by ticket code), its status (`pending`/`priced`/`canceled`/`reverted`), its buyer; "ticket não encontrado", "contrato não encontrado", "comprador diferente" (AC-33), "venda já precificada" |
  | RC-2 | per contract: delivered/priced/received **before** (today's figures) and **after** (computed from the proposed parts and money, through the same formulas as D5, inlined) |
  | RC-3 | candidate money per part by the matching rule (shown to the user, free text): receivables of the buyer and lançamentos `in` with amount within ± R$ 1,00 of the part's value or of Σ of several parts, date within 0..60 days after the load, and `NF-e {n}` or `ticket {código}` in the description; each candidate with its free amount; ambiguous matches listed, never chosen |
  | RC-4 | per lançamento and per title: amount, Σ proposed uses/links, "valor não alocado" after; any proposed Σ above the amount (must be 0) |
  | RC-5 | per part: "Diferença de conciliação" |
  | RC-6 | counts: sales `pending` vs `priced` of the company (B5a needed for priced); generated receivables that would be "Estornado" (with settled ones, which block, listed) |
  | RC-7 | excluded by rule: loads of HIPERAGRO-I (015) and CTR2610 (006), ticket 994, and the Cevamix R$ 100.973,55 of "Sicredi - Marco Filho" (D-18) |
  | RC-8 | ticket 658: sale `01a1c655-…`, its allocation, the duplicate title `01a274e9-…` (must have no settlement, no offset, no note, no (S) link to an active allocation other than the sale's own) |

- **Apply (slice 1-H), only after "pode aplicar" on a named RC run:** (1) the audited script for the 658 duplicate (D-1): one transaction, sets `deleted_at` on the title (the only title delete the user approved, once), writes an `audit` `ChangeRecord` (`finance.title.remove_duplicate`, actor = the member running it, `before` = the row and its installments, reason "duplicada no teste de 14/12/2026"); it refuses unless RC-8's conditions hold; it runs **before** the reallocation, so B4's engine never reverses it as "Estornado"; (S)'s link to it, if present, stays as history and `part_money` skips removed titles. (2) The reallocations through the screens or the assistant (each PUT audited), contract by contract. (3) RC-0 and RC-2 again; any difference stops the run.

## 9. Slices, owners, order

### 9.1 Slices (each ≤ 1 day)

`finance` has one owner at a time (root `CLAUDE.md`); "finance lane" below is one `backend-dev` with `Owns: finance`, top tier (money). Every backend slice: `backend-qa` + Code Reviewer in parallel; QA [Security] on 1-A, 1-B, 2-B, 1-F.

| # | Slice | Owner | Size | Depends on | Tests (INV) |
|---|---|---|---|---|---|
| 1-0a | R2 B4-item9 step 1 = ADR 0042 M1-schema (D9.R) | finance lane | 1 d | B3, B4 integrated on the integration branch | R2 §14 |
| 1-0b | R2 step 2 (titles pointer, R2 §14.1–14.3) | finance lane | 1½ d → two branches: 2a pointer + triggers, 2b readers' filters | 1-0a | R2 §14.2 test |
| 1-0c | R2 step 3 (commission reversals, broker debit, §13.1/§13.2 option 1) + B4's removal → reversal | finance lane | 1 d | 1-0b | R2 |
| 1-0d | R2 step 5 (S) links + view | finance lane | 1 d | 1-0c | R2 DR-11..16 |
| 2-A | acceptance tests 1006, 1014, 876 | backend-qa (finance) | ½ d | B4 integrated | INV-15 |
| 2-B | MCP: routes into `openapi.json`, classes and labels (D8 table), split enricher, `GET /sales/{id}/allocations` | backend-dev Integration (`openapi.json`, `assistant-operations.txt`, mcp) | 1 d | B4 + 1-0 on `main` | mcp tests per class |
| 2-C | `contract_ids` on the suggestion, `refused`, `warning` | finance lane | ½ d | B4 | 1014-c |
| 2-D | B5a (ADR 0041 A4; FX3 approved 2026-12-11) | finance lane (+ fiscal FX3) | 1 d | B4, FX1, I-0 | ADR 0041 |
| 1-A | D1, D2, D4.1, D4.3, D4.4 (links), D6 per part, money in the PUT for `existing_titles`, guards on titles | finance lane | 1 d | 1-0d, D-0 approved | INV-3,4,5,6,8,9,11 |
| 1-B1 | D3 write path: `transaction_uses`, purpose widening, offsets, triggers, guards on transactions | finance lane | 1 d | 1-A | INV-1,2,4,9,10,12 |
| 1-B2 | D7.1 unwind, D5 reports (category report, DRE, cash flow by category), export files | finance lane | 1 d | 1-B1 | INV-1,7 |
| 1-C | contract `received_amount`/`paid_amount`, `difference_total`, `GET /reconciliation-differences`, difference route (D6 predicate) | finance lane | 1 d | 1-B2; OQ-1 for the predicate body | INV-5 |
| 1-D | dry run SQL (section 8) | backend-dev (ops query, no `Owns`) | 1 d | can start now as a read over `main`'s schema for RC-0/1/3/6/7/8; RC-2/4/5 after 1-B1; the sheet from the user | read-only |
| 1-E | screens: "Origem do dinheiro", pickers, differences; then fe-split's sale editor | ux-ui-designer, then frontend-dev (finance) | 1 d design + 2 × 1 d | 1-A, 1-B (contract from the fragment, MSW earlier) | frontend-qa |
| 1-F | MCP: money in the preview, fingerprint, the new reads, difference write | backend-dev Integration (mcp) | 1 d | 1-B2, 2-B | mcp tests |
| 1-G | purchase money source + D7.4 contract change | finance lane | 2 × 1 d | 1-B2, ADR 0041 P1a/P1b/P2/P3-fin (2-E); #106 for the net (Q-5) | INV-1..12 purchase side |
| 1-H | apply: 658 script, then the corn contracts | Maestro + backend-dev (script); the member on the screen | ½ d | "pode aplicar" on a named 1-D run | INV-14 |
| 2-E | ADR 0041 purchase split backend + `finance_purchase_split` | finance lane + mcp | per ADR 0041 | ADR 0041 slices | ADR 0041 |

### 9.2 Integration order of the pending #121 branches (replaces gap analysis (f) where they differ)

All are based on `13ec207d`; each gets a merge of `main` first (conflicts back to the owner).

1. **Now, independent of every decision:** I-0 (`agent/i0-shared`), IN-1 (`agent/in1-inventory`), W-1/W-2 (`agent/w2-weighing`), FX1 (`agent/fx1-fiscal`), B2 (`agent/b2-finance`). They can go to `main` and production as they are.
2. **B3** (`agent/b3-finance`): to `main` after B2.
3. **B4 + b4qa** (`agent/b4-finance`, `agent/b4qa`) go to an **integration branch, not to `main` alone**: B4 as built soft-deletes an ended part's receivable, which D-1 forbids. It reaches `main` (and production) **together with 1-0a..1-0c** in one PR (R2's release rule "M1 lands before or with B4"). 1-0d ((S)) may follow in the next PR, before 1-A.
4. **2-C, 2-D (B5a + FX3), 2-A, 2-B** on top, in that order of need; 2-B goes last of them because it regenerates `openapi.json` with every route of this train.
5. **Held:** `agent/fe-split` until 1-E's design (its purchase screens call routes that don't exist yet); B6 is replaced by 2-B/1-F.
6. Then Part 1 (1-A → 1-B1 → 1-B2 → 1-C → 1-F), then 1-H after "pode aplicar". Part 3 (ADR 0044) runs on the `party`, `fiscal`, `weighing` lanes in parallel; its `finance` slice (3-C) queues on the finance lane after 1-C, or between Part 1 slices if the Maestro prefers (it touches different files except `contract.rs`).

### 9.3 `finance` migration order (extends R2 §14.6)

B1 → main's later → S0 (if first) → B2 → B3 → M1-schema (1-0a) → R2 step 2 (1-0b) → R2 step 3 (1-0c) → R2 step 5 (S) (1-0d) → `add_part_money_links` (1-A) → `add_transaction_uses`, `add_offsets_transaction_link_purpose`, `validate_offsets_transaction_link_purpose`, `add_money_link_guards` (1-B1) → `add_purchase_money_source` and `add_offsets_contract_changed_reason` (1-G) → ADR 0044's finance columns (3-C). ADR 0042 S-P's widening may land anywhere after M1-schema: both content guards accept the other's values (tests in both orders).

## 10. What changes in other ADRs (each owner folds it; listed so nothing contradicts)

- **ADR 0037 R2:** `allocation_money(X)` becomes `part_money(PartRef)` with two more branches (D4.3); its purge order gains D4.4's tables first; B4's removal is the reversal of §9.3 (no change, now mandatory before B4's release).
- **ADR 0042:** D1 gains a purpose `transaction_link` (D3 above); D2.6's member reverse is refused for it; D3 reports gain D5's rule; D2.R's reason codes gain `contract_changed` and D2.R 1's full reversal allows a `purchase` payable (D7.4).
- **ADR 0041:** PS0/PS3 for purchases with a ticket: D7.4; A1's candidates read "the contract's partner" once ADR 0044 slice 3-C ships (no principal); PS6 tools as D8's table.
- **ADR 0028:** #106's amendment (D7.5).

## 11. Questions the decisions leave open (for the user through the Maestro, with a recommendation)

- **Q-1 (closed month).** A lançamento used by a part moves its used amount from the lançamento's category to the receivable's category **in the lançamento's month** (D5). Once the month close (#129) exists, if that month is closed: (a) refuse the use ("O mês do lançamento está fechado."), the user reopens or doesn't link; (b) allow it, since no balance and no month total changes, only the split between categories. **Recommendation (a)**, the same as every write in a closed month; the corn reconciliation runs before any close.
- **Q-2 (OQ-1, the PO's reading).** "Gerar a diferença": money-source reading (never for parts with existing money) or a cut-off date? D6 supports both; **recommendation:** the money-source reading.
- **Q-3 (`ToBeFixed`).** Existing money on a part of a contract "a fixar" is refused for now (D1). Needed before the PIONEIRO contract? **Recommendation:** a later slice, when PIONEIRO enters (A-18 keeps it out for now).
- **Q-4 (FIFO).** When one existing receivable covers parts of several sales and is only partly received, the received amount is credited to the oldest link first (D2). **Recommendation:** accept (proportional splits give cents of rounding and the same total).
- **Q-5 (#106).** Funrural only with the producer's note changes every purchase (D7.5): it needs its own ADR 0028 amendment and its own dry run before the purchase side of Part 1 (1-G). **Recommendation:** run #106's design next on the finance lane after 1-C.
- **Q-6 (for the PO, not the user).** AC-30 says "the rest 'Não alocado'" and G-14 says "allowed with a warning": D8 answers `left` + `warning: no_next_contract` and lets the save put it on the last contract with confirmation. The PO confirms that this is the reading.
