# Request record: contract allocation without duplicated money, ticket split by the assistant, one partner with several CNPJs (2026-12-14)

**Status:** request record (verbatim, not edited) · **Relayed by:** the Maestro on 2026-12-14 · **Delta spec:** [contract-reconciliation](../features/contract-reconciliation.md), which reconciles this request with what is already decided, specified and built, and lists the questions. Where this text and an earlier user decision differ, the delta spec's conflict list says so; nothing here overrides a decision until the user answers.

---

# Spec — Contract allocation without duplicated money, ticket split via assistant, multi-CNPJ partners

(Request pasted by the user Luan on 2026-12-14, verbatim.)

**Company in scope:** SCVC Cerealista (`grain_merchant`, id `01a188d9-f7ae-71a6-8c9e-d1bb26fff122`).
**Goal:** the Cerealista's contracts in SCVC Sistemas must reconcile 1:1 with the "Controle de Estoque / Contratos / Fixações" spreadsheet (tabs CONTRATOS VENDA, CONTRATOS COMPRA, SAÍDA, TRANSFERÊNCIA, FIXAÇÕES), **with no workarounds**: no virtual accounts, no fake settlements, no opening-balance tweaks, no manual receivables created just to cancel others. Model reality.

Follow the repo conventions (they win over anything here): Next.js frontend, one DB schema per module, companies separated in application code (no Postgres RLS), code/identifiers in English, UI in PT-BR, `shared_kernel` for shared value objects. Roles: Product Owner → Software Architect (ADR + route contracts) → Database Architect (migrations) → Backend (tests first) → Frontend. **No data migration or recalculation runs in production until Luan says "pode aplicar".**

Units used by the API today: quantities in **grams** (1 saca = 60 kg = 60,000 g; e.g. 2,200 sc = `132000000`), prices in **centavos** per saca.

---

## Part 1 — Allocating past sales/purchases to contracts must not create duplicated money

### The problem (observed 2026-12-14)
- All 13 corn sale contracts exist and match the sheet (quantity, price, dates), but every contract shows `delivered = 0` because no sale (stock exit) is allocated to them.
- The money for those past loads **is already in the system**, in two shapes:
  1. **Imported titles already settled**, e.g. transaction "Venda milho NF-e 47 ticket 770 (importado)" (`origin = settlement`, has `title_id`).
  2. **Manual transactions without title**, e.g. "RK Transportes - Venda milho NF-e 72 ticket 876" (`origin = manual`, `title_id = null`), and aggregated ones like "Venda de grão - Cevamix (sem NF vinculada no sistema)" R$ 100.973,55 in account "Sicredi - Marco Filho" that covers several loads.
- `PATCH /sales/{id}` with `contract_id` prices the sale and **always generates a new receivable title**. Test done on ticket 658 → CTR1238/2026 (contract 003/2026) created title `01a274e9-0c59-7099-919f-f2e14b4e20ae` ("Venda de Milho em 25/08/2026", R$ 36.639,50, open, overdue) — a duplicate of money already received.
- Settling that title is impossible without inflating the bank balance (settlement requires `account_id` and creates a bank movement).
- Unallocating is blocked: `PATCH /sales/{id}` `{contract_id: null}` → `sale_not_pending` ("Esta venda já tem preço ou foi cancelada").

### What to build
1. **Allocation with existing receivable/payable.** When allocating a sale (or purchase) to a contract, the user chooses how its money is represented:
   - `generate_title` (current behavior, default for new operations);
   - `use_existing_title`: pick one or more existing titles of the same partner/company (imported or manual) — the sale becomes linked to them; no new title; amount difference (contract value vs title value) is shown as a reconciliation difference, not silently absorbed;
   - `use_existing_transactions`: pick one or more existing **manual** transactions (no title). The system creates the title for the sale **and** converts those transactions into its settlement(s) **without creating any new bank movement** (the transaction is re-pointed, its `occurred_on`, `amount` and `account_id` are preserved; account balances must be identical before/after).
   - One transaction may settle several sales' titles (aggregated payments) and one title may be settled by several transactions (partial payments). Allocation of a transaction across titles must sum exactly; leftovers stay visible as "valor não alocado".
2. **Unallocate / reallocate a priced sale or purchase.** Allowed when its generated title has no settlements: the title is removed (soft-delete with audit), pricing reverted. If the title has settlements, block with a clear message and offer reallocating the settlements first. Linked existing titles/transactions are simply unlinked (never deleted).
3. **Fix the test residue**: after the feature exists, reallocate sale `01a1c655-0f80-7304-a729-28655f8adc66` (ticket 658) using existing money and remove duplicate title `01a274e9-0c59-7099-919f-f2e14b4e20ae`. Only after "pode aplicar".
4. **Invariants (tests):**
   - Account balances never change because of an allocation/reallocation.
   - A transaction's amount is never counted twice (sum of its allocations ≤ amount).
   - Contract `delivered`, `fixed`, received/paid totals derive from allocations — nothing stored redundantly.
   - Full audit trail (who, when, before/after) for every allocation change.

---

## Part 2 — Ticket split across contracts, usable by the AI assistant (MCP)

Splitting tickets between contracts is supposed to exist in the app already, but the assistant cannot do it: the only write is `finance_sale_update` with a single `contract_id`, and `finance_purchase_update` with a single `contract`. Luan wants the assistant to handle these cases.

### Business rules (Luan, 11 Dec 2026)
- Fill contracts **in sequence**: close one contract, the rest of the ticket goes to the next.
- **Each split part must show explicitly which NF covers it** (NFs are issued per sacas or per ticket; the same NF may cover several parts).
- Works for **sales and purchases**.
- Part 1 options (existing title / existing transactions) apply **per part**.

### Real cases to use as acceptance tests (Milho safrinha 2026, from the SAÍDA tab)
| Ticket | Parts (sacas → contract) |
|---|---|
| 832 | 330.33 → RKTRANSPORTES-I (007/2026) · 981.67 → RKTRANSPORTES-II (008/2026) |
| 876 | 144.00 → RKTRANSPORTES-II (008) · 154.66 → CTR1250 (009) · 596.01 → CTR1253 (010) |
| 1006 | 367.34 → CTR1263 (012) · 164.99 → CTR1264 (013) |
| 1014 | 824.00 → CTR1268 (014) · 28.00 → CTR1264 (013) |

Note: part prices can differ inside one ticket (1014: R$ 62,50 and R$ 64,00).

### MCP / API requirements
- Read: list a sale's/purchase's allocations (part qty, contract, price, NF, title/transactions linked, remaining unallocated qty).
- Write (all through the existing preview → apply flow): register, update and remove allocation parts; "suggest sequential split" read endpoint that, given a ticket and an ordered list of contracts, proposes the parts by remaining contract balance.
- Validation in preview: sum of parts = ticket net quantity (or explicitly leaves a remainder unallocated); contract product/harvest/partner must match; over-delivery allowed but flagged (the sheet has contracts at 100–122%).
- Keep `finance_sale_update {contract_id}` working as the "whole ticket, one part" shortcut.

---

## Part 3 — One partner entity with several CNPJs (no "principal")

Replaces the earlier rule "each CNPJ of a multi-branch company is its own entity". First case: **Frangos Pioneiro** — today three separate partners named "Frangos Pioneiro Indústria e Comércio de Alimentos Ltda" (ids `01a1a2e4-f5c2-70d9-9f87-5dd1e23619db`, `01a1a2e4-f5a9-74bd-b1cc-4cb710337c7c`, `01a1a2e4-f57e-70c8-ad14-72b1f1a12825`).

### Model
- `partner` 1—N `partner_tax_document` (CPF/CNPJ, IE, address, fiscal data per establishment). **No primary flag and no implicit default.** A partner may have zero documents (incomplete registration rule still applies).
- Operations reference the partner **and**, where the real action was done by a specific establishment, the chosen `partner_tax_document_id`:
  - **NF-e** (issued and imported): required; issuer/recipient data comes from that document.
  - **Settlements / payments / receipts**: optional but selectable (which CNPJ paid/received).
  - **Fixations**: selectable (which CNPJ fixed the price).
  - Contracts stay at partner level (a contract can be fulfilled by several CNPJs).
- **Remove the existing "principal" concept.** Today a contract's buyers list carries `principal: true` (e.g. `GET /contracts/{id}` → `buyers: [{ document, name, partner_id, principal: true }]`, plus `additional_buyer_ids` on create/update). Luan does not want any principal/main buyer or main CNPJ anywhere:
  - Drop the `principal` flag (DB column, API fields, UI badges) from contract buyers. A contract has a partner (the customer/seller entity) and, optionally, a list of that partner's `partner_tax_document`s allowed to act on it — all equal, no ordering, no default.
  - Replace `additional_buyer_ids` with a neutral `buyer_document_ids` (or equivalent) — no "main + additional" split.
  - Audit the codebase for any other "principal / primary / main / default" document or buyer logic (partners, NF-e, titles, settlements, fixations, reports) and remove it; where code relied on it to pick a CNPJ, it must now ask the user (or the assistant must ask Luan).
  - Migration: existing contracts keep their buyers as plain allowed documents; the `principal` value is simply discarded (record it in the audit trail before dropping).
- When a partner has more than one document, the UI and the assistant **must ask which CNPJ** for NF-e; for payments and fixations they offer the choice. Never pick one silently.
- Imported NF-e: match recipient/issuer CNPJ to the document, not just the partner.
- Scale participant aliases may map to a partner and optionally to a specific document.

### Merge of existing duplicates
- Provide a "merge partners" operation (preview → apply, owner only): moves every reference (tickets/aliases, sales, purchases, contracts, titles, settlements, NF-e, fixations, withholding profiles) from the merged partners to the surviving one, turning each merged partner's CNPJ into a `partner_tax_document`, and stamping existing NF-e/settlements with the document they really used. Merged partners are soft-deleted with an audit link to the survivor. Must be reversible from the audit record.
- Do **not** merge Frangos Pioneiro in production before "pode aplicar". The PIONEIRO sale contract (25,000 sc, a fixar, 8 fixações in the FIXAÇÕES tab) will be created only after this part ships.

### Fiscal profile
- Tax profile (`fiscal_partner_tax_profile`) moves to document level where it depends on the establishment (IE, UF, contribuinte), partner level otherwise.

---

## Deliverables and order
1. ADR covering the three parts (allocation as the single source for delivered/received; transaction re-pointing without bank movement; partner documents with no principal/primary anywhere).
2. Migrations (new tables/columns, no destructive changes to existing data).
3. Backend with tests for every invariant above and the four real split cases.
4. MCP exposure: every new read/write available to the assistant with clear PT-BR labels and descriptions, using preview → apply. Staff/payroll data stays out of the MCP (P-016).
5. Frontend: allocation dialog on sale/purchase and on contract screens (sequential split suggestion, NF per part, money source choice); partner screen with N documents; CNPJ selector on NF-e, settlement and fixation forms.
6. A dry-run report (read-only) listing, for every Milho 2026 contract, what allocations would be created from the sheet and which existing titles/transactions would be reused — for Luan to review before "pode aplicar".

## Out of scope / already decided
- HIPERAGRO-I and CTR2610 loads are **producer withdrawals** (Marco / Marco Filho), not Cerealista sales — do not convert them.
- Ticket 994 (RK/L. Agro posted as *producer* withdrawal, leaving L. Agro at −46,360 kg) is a data issue to review separately.
