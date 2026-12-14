# ADR 0044: Partner fiscal documents (several CPF/CNPJ/IE per partner, none principal), one partner per contract, and merging partners with undo (revises ADR 0040)

**Status:** **proposed (2026-12-14, America/Sao_Paulo)**, Software Architect. Track **Full** (fiscal, money references, merge of production rows). Reviews needed: Database Architect (sections 2, 5), Code Reviewer, QA [Security] (merge, company isolation, assistant exposure).
**Revises ADR 0040** (`agent/arch124` @ `8dda683d`, proposed 2026-12-02, never accepted): its inventory of readers (§1), its fiscal profile order (§2.5), its event plumbing (§2.6), its dry run (§3.0) and its merge mechanics (§3.3) are **reused as written** unless a section below replaces them. Replaced: every "default"/"Principal" establishment rule (§2.1 `is_default`, §2.2 "exactly one default", §2.7 fallbacks, §3.1 backfill name "Principal", §3.2 "NULL means the default"), "a partner without a document has one establishment without document", the merge's deletion of `inventory.stock_balances` rows and its "no undo when used" window, and the merge's refusal to the assistant is narrowed to "preview only". ADR 0040's economic group (§2.8) and Phase D (§3.5) are out of scope (spec, Out of scope). `agent/po124`'s spec does not merge as is (spec C-5).
**Companion:** [ADR 0043](0043-part-money-sources-and-assistant-split.md). Route contracts: [0044-partner-fiscal-documents.openapi.yaml](0044-partner-fiscal-documents.openapi.yaml).
**Spec:** `docs/product/features/contract-reconciliation.md` on `agent/po-alloc` @ `0005628b`, Part 3 (AC-34..AC-47), Decisions D-10..D-17; module rules: party `partners.md` "#139", finance `contracts.md`, fiscal `issuing.md`.

## Decisions

### D1. Names

`party.partner_documents` (API "documents", screen "Documentos fiscais"). Replaces ADR 0040's "establishment". A document is a CPF or a CNPJ, an IE (or `ISENTO`, or none), an address, a unit name ("Unidade Cambará", "Fazenda Santa Rita"), and its fiscal data (UF from the address, contribuinte from the IE).

### D2. Rules (party)

1. A partner has **0..N** active documents. **None is principal, primary, default or first**: no column, no index, no ordering rule says so; lists order by `unit_name`, then document (display only). A partner with none stays "Cadastro incompleto" (#79, unchanged).
2. **Same root (D-10):** every CNPJ document has the partner's root (`partners.document_root`, first 8 characters); a CPF partner's documents all carry its CPF and differ by numeric IE (at most one `ISENTO`/no IE). "O CNPJ deve ter a mesma raiz (8 primeiros dígitos) do parceiro." / "Este CPF já tem um documento com esta inscrição estadual."
3. A full CNPJ (or CPF + IE) is **one active document per company** (unique index, D4). A partner without a document may receive its first document of either kind; that sets `document_root`.
4. **Removing** a document is a soft remove (`removed_at`), refused while it is the recipient of a `processing` note or is listed on an open contract (`document_in_use`, "Este documento está em uso no contrato {nº}."). Notes, settlements and fixations that named it keep naming it.
5. **Scope of "no principal" (D-12):** documents and contract buyers only. `partner_payment_accounts.is_primary` and the phones' `is_main` keep their mark; nothing changes there.
6. Audit `party.partner_document.register/update/remove`, `subject_ids` = the partner, personal fields as the partner's (`/document`, `/state_registration`, `/address/*`).

### D3. Which document, per operation

| Operation | Field | Rule |
|---|---|---|
| NF-e issued by the system (`fiscal`) | `recipient_document_id` | **Required** to issue. The preview (`/invoices/issue/preview`) answers `recipient_document` when the buyer has **exactly one** active document (shown prefilled on the screen and in the assistant's preview; the member confirms) and answers `recipient_document_required` (422, "Escolha o CNPJ do comprador para esta nota.") when it has two or more and none was sent. A document suggested by the ticket's alias is answered as `suggested_recipient_document_id`, never applied. On a split sale, the document must be allowed on **every** contract of the sale (D5): 422 `recipient_not_allowed_on_contract`. Recipient data (`indIEDest`, UF, address) come from that document. |
| Imported NF-e | match | Counterpart matched by full CNPJ (or CPF + IE) to a **document**; root known, CNPJ not registered → proposed "Adicionar como documento de {parceiro}", never a new partner; no match never picks a document (ADR 0040 §2.5, adapted) |
| Settlement (payment, receipt) | `partner_document_id` (optional) | One of the title's partner's documents; `NULL` = "Não informado"; never filled by the system |
| Fixation (sale contract; purchase part's fixação, ADR 0041 PS4) | `partner_document_id` (optional) | One of the contract's partner's documents; `NULL` = "Não informado" |
| Scale participant alias | `partner_document_id` (optional) | One of the alias's partner's documents; travels as a **suggestion** only (D6) |
| Contract | `document_ids` (optional list) | See D5 |
| Tax profile set by hand | document or partner | `fiscal.document_tax_profiles` override → `partner_tax_profiles` override → derived from the **chosen** document (ADR 0040 §2.5 with "establishment" read "document") |

### D4. Data model (additive only; drops listed in D9)

`party` migration `<v>_add_partner_documents`:

```sql
SET LOCAL lock_timeout = '5s';
ALTER TABLE party.partners ADD COLUMN document_root VARCHAR(14);
ALTER TABLE party.partners ADD COLUMN merged_into_partner_id UUID;   -- composite FK (merged_into_partner_id, company_id) NOT VALID, then validated

CREATE TABLE party.partner_documents (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  partner_id         UUID NOT NULL,
  unit_name          TEXT,
  document           VARCHAR(14) NOT NULL,
  state_registration TEXT,
  created_at         TIMESTAMPTZ NOT NULL,
  removed_at         TIMESTAMPTZ,
  version            BIGINT NOT NULL DEFAULT 0,
  CONSTRAINT partner_documents_partner_fk FOREIGN KEY (company_id, partner_id) REFERENCES party.partners (company_id, id),
  CONSTRAINT partner_documents_id_company_key UNIQUE (id, company_id),
  CONSTRAINT partner_documents_document_check CHECK (document <> ''),
  CONSTRAINT partner_documents_unit_name_check CHECK (unit_name IS NULL OR length(unit_name) BETWEEN 1 AND 200)
);
CREATE UNIQUE INDEX partner_documents_fiscal_key ON party.partner_documents (company_id, document, COALESCE(state_registration, ''))
  WHERE removed_at IS NULL;
CREATE INDEX partner_documents_partner_idx ON party.partner_documents (company_id, partner_id);

CREATE TABLE party.partner_document_addresses (
  document_id UUID PRIMARY KEY, company_id UUID NOT NULL,
  street TEXT NOT NULL, number TEXT NOT NULL, complement TEXT, district TEXT NOT NULL,
  city TEXT NOT NULL, city_code VARCHAR(7) NOT NULL, state VARCHAR(2) NOT NULL, zip VARCHAR(8) NOT NULL,
  CONSTRAINT partner_document_addresses_document_fk FOREIGN KEY (document_id, company_id) REFERENCES party.partner_documents (id, company_id)
);
```

- No `is_default`, no "first", no NOT NULL document reference anywhere (D-11).
- **Backfill in the same migration** (additive, D-14's step 1): one document per partner that has a `document` (removed partners included, inserted with `removed_at = partners.deleted_at`, so history resolves and the unique index, which covers active rows only, can't fail), `unit_name` NULL, `document`/`state_registration` copied, address copied from `partner_addresses`; `document_root` filled. `DO` checks: documents = partners with a document; addresses = `partner_addresses` rows of those partners; per company the multiset `(document, state_registration)` equal on both sides; every active partner's root unique per document kind is **not** required (several partners per root exist today and are what the merge resolves). Raises otherwise.
- **Old single fields stay** (`partners.document`, `state_registration`, `partner_addresses`, `partners_company_document_key`): written by the aggregate only for a partner with exactly one document (so `staff`, `payroll`, `parceiros.csv`, `find_partner_documents` keep working), **never read by a new rule**. For a partner with two or more documents they keep the value they had (history), and `GET /partners/{id}` answers `documents[]` as the truth. The unique key on `partners.document` keeps holding: a second CNPJ lives only in `partner_documents`, whose own unique index covers every CNPJ (backfilled ones included).

Other modules (all nullable, no cross-module FK, checked through ports with `company_id`, ADR 0040 boundary rule):

| Module | Column / table | Slice |
|---|---|---|
| fiscal | `issued_invoices.recipient_partner_id UUID`, `recipient_document_id UUID`; `fiscal.document_tax_profiles (company_id, document_id, profile_id, PK (company_id, document_id))` | 3-B |
| finance | `settlements.partner_document_id UUID`; `fixations.partner_document_id UUID` (and ADR 0041 PS4's purchase fixação table if separate); `finance.contract_documents` (below); `sales.suggested_buyer_document_id UUID` | 3-C |
| weighing | `participant_aliases.partner_document_id UUID` | 3-D |
| inventory | `movements.counterparty_document_id UUID` (carries the alias suggestion to finance) | 3-D |

```sql
CREATE TABLE finance.contract_documents (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  contract_id UUID NOT NULL,
  document_id UUID NOT NULL,
  added_by    UUID NOT NULL,
  added_at    TIMESTAMPTZ NOT NULL,
  removed_by  UUID,
  removed_at  TIMESTAMPTZ,
  CONSTRAINT contract_documents_contract_fkey FOREIGN KEY (contract_id, company_id) REFERENCES finance.contracts (id, company_id),
  CONSTRAINT contract_documents_removed_check CHECK ((removed_at IS NULL) = (removed_by IS NULL))
);
CREATE UNIQUE INDEX contract_documents_active_key ON finance.contract_documents (contract_id, document_id) WHERE removed_at IS NULL;
```

`settlements` is an ADR 0025 Delta 11 shared object for its CHECKs only; adding a nullable column touches no CHECK.

### D5. One partner per contract (D-13), documents allowed on it

- `finance.contracts.partner_id` stays and means **the contract's partner** (no "principal buyer" meaning). `Contract::is_buyer(p)` becomes `p == partner_id`.
- `document_ids` (register/update): the partner's documents allowed on the contract, all equal, unordered; empty = any active document of the partner. Each must belong to the contract's partner (`invalid` on `document_ids[i]`).
- **`additional_buyer_ids` and `finance.contract_buyers`:** slice **3-C0** first: a read-only query lists, per company, the contracts with rows in `contract_buyers` and whether each additional buyer shares the contract partner's root. Then:
  - additional buyers of the **same root**: they become documents of the partner only through the merge (D7); until merged, 3-C keeps answering them as allowed buyers through the old table (read only), so no live contract loses a buyer;
  - additional buyers of **another root**: listed to the user, who decides per contract (D-13: one partner per contract); 3-C does not ship while one is undecided.
  - From 3-C on, `additional_buyer_ids` is no longer accepted (400 `bad_request`, unknown field) and `contract_buyers` is never written; its rows' values go into the audit `before` of the first contract update after 3-C (D-14 step 1). Answers drop `buyers[].principal`, `additional_buyers_count`, and the texts "comprador principal"; they answer `partner` and `documents[]`. The MCP privacy filter (`privacy.rs`) drops `principal` and keeps `documents[].document`/`unit_name` under the same rule as `partner.document`.
- **The sale's checks:** ADR 0037 D10 / ADR 0041 A3 "the recipient a buyer of every contract" reads: the recipient document's partner is every contract's partner, and the document is allowed on every contract (empty list = any).

### D6. The alias suggestion (ADR 0040 §2.6, renamed)

`TicketStockRequested.counterparty_document_id` and `MovementRegistered.counterparty_document_id` (`Option<Uuid>`, `#[serde(default)]`, `shared_kernel`) carry the alias's document to `inventory.movements` and to `finance.sales.suggested_buyer_document_id`. `fiscal` reads it through `FinanceDirectory.sales` as the suggestion of D3. `NULL` means "no suggestion", never "a default". `PartnerDocumentRemoved` (party) lets `weighing` mark the alias for review (it keeps the link).

### D7. Merge (owner only, preview → apply on the screen; undo from its record)

Reuses ADR 0040 §3.3 with these changes:

1. **Who:** owner only, on the screen. `POST /partner-merges/preview` is a read (writes nothing) and the assistant may call it (class `full_read`, label "Prévia de unificação de parceiros"); `POST /partner-merges` and `POST /partner-merges/{id}/undo` are `closed` for the assistant (D-16).
2. **Same root required** (D-10); CPF partners never merge.
3. **party:** each source's documents move to the target (`partner_id` changes; **document ids never change**, so every document reference elsewhere stays valid); phones and payment accounts move with their marks cleared on the source side as ADR 0040 §3.3.3; sources get `deleted_at` and `merged_into_partner_id`. `party.partner_merges`, `party.partner_merge_sources`, and **`party.partner_merge_log`** record every changed row.
4. **Per module on `PartnersMerged`** (inbox, idempotent), as ADR 0040's table, with:
   - a **merge log per module** (`<module>.partner_merge_log (merge_id, table_name, row_id, column_name, old_value, new_value, logged_at)`, insert-only) for every row whose partner reference moves;
   - **stamping documents (D-17):** a source's rows that reference no document get the source's document **only when the source had exactly one active document** (certain); otherwise they stay `NULL` ("Não informado"). Notes keep the CNPJ in their XML; `recipient_document_id` is set only by the same rule;
   - **stock balances, no deletion (D-15):** `inventory` does **not** sum and delete `stock_balances` rows. It posts, per `(product, harvest)` with a non-zero balance of a source, one movement of a new kind `partner_merge` that moves the whole balance from the source owner to the target owner (both lines in one movement; `movement_kinds` widened by content). The balance rows are then moved by the ordinary movement posting. `movement_lines.owner_id` of history is **not** repointed: history stays the source's, readable through `merged_into`;
   - `contract_buyers` rows whose partner becomes the contract's partner are not deleted; they become meaningless and are ignored (D5).
5. **Totals equal before and after** per company: Σ titles open by kind, Σ grams per (product, harvest) over the merged group, counts of sales, purchases, contracts, notes; the handler raises on a difference (nothing half-written; the outbox retries and alerts).
6. **Production:** the merge changes the partner of existing rows (titles, sales, purchases, contracts, aliases, profiles). The user approved the mechanism (D-15); **each group runs only after "pode aplicar" on that group's preview** (Frangos Pioneiro first, slice 3-H), with a database backup taken by DevOps just before.

**Undo** (`POST /partner-merges/{id}/undo`, owner only): each module restores the logged rows whose current value still equals `new_value`; `inventory` posts the inverse `partner_merge` movement for the logged quantities; party restores sources (`deleted_at = NULL`, `merged_into_partner_id = NULL`, their documents back to them, phones and accounts back). Rows recorded on the target **after** the merge (a new title, sale, note, contract, movement) are not moved: the undo answers them in `later_records[]` (module, kind, id, label, date) and the screen asks the owner, per record, to which partner it belongs (`assignments`), then completes. An inverse movement that the target's balance can't afford (grain moved out after the merge) is listed the same way. Nothing is ever deleted.

### D8. Invariants (tests)

| Id | Statement |
|---|---|
| PD-1 | No row of any table gets an `is_default`/`principal`/`primary` meaning about a document; a partner with two documents and no choice never yields a recipient (422) |
| PD-2 | A partner with exactly one document: the issue preview answers that document; the issue without `recipient_document_id` is refused only when two or more exist |
| PD-3 | Every CNPJ document of a partner has its root; a full CNPJ (+IE) is active on at most one document per company (index) |
| PD-4 | The backfill changes no existing value: partners, notes, titles, sales, aliases byte-identical before/after; counts per `DO` |
| PD-5 | A settlement or fixation document is `NULL` unless a member chose it or D7's certainty rule stamped it |
| PD-6 | A merge leaves per-company totals equal (D7.5); an undo right after it restores every logged row and every balance exactly (row hashes) |
| PD-7 | No merge or undo deletes a row in any module (row counts of every table never decrease) |
| PD-8 | The assistant can preview a merge and can never apply or undo one (class `closed`; test in `mcp`) |
| PD-9 | Company isolation: a document of another company is `not_found` on every route that takes a document id |

### D9. Drops and narrowings (each a **later release**, each needs the user's **explicit approval** with the list; D-14 approved the sequence, no drop is approved)

1. `finance.contract_buyers` table (and `contracts`' `additional_buyer_ids` code paths).
2. `party.partners.document`, `state_registration`, `party.partner_addresses`, and `partners_company_document_key` (staff, payroll, exports must move to documents first).
3. A unique `(company_id, document_root)` on active partners (ADR 0040 Phase D) — a narrowing, not planned.
4. Any `NOT NULL` on the new reference columns — not planned.

## Slices (each ≤ 1 day)

| # | Slice | Owner | Depends on |
|---|---|---|---|
| 3-0 | dry run (ADR 0040 §3.0 adapted: groups by root, conflicts, money and stock per side, documents to be created, IEs failing their UF); read-only | backend-dev (ops query) | none |
| 3-C0 | contracts with additional buyers by root (read-only) | backend-dev (ops query) | none |
| 3-A | `party`: D4 migration + backfill, aggregate, CRUD routes, search by any document, `document_root` | backend-dev `Owns: party` | this ADR approved |
| 3-A2 | Integration: `shared_kernel` events (D6, `PartnersMerged`, `PartnerMergeUndone`, `PartnerDocumentRemoved`), party port for documents, `openapi.json` | backend-dev Integration | 3-A |
| 3-B | `fiscal`: recipient document required (D3), import match, `document_tax_profiles` | backend-dev `Owns: fiscal` | 3-A2 |
| 3-C | `finance`: D5 (after 3-C0 decided), settlement and fixation document, `suggested_buyer_document_id`, `principal` out of answers | finance lane | 3-A2, 3-C0; queued after ADR 0043's 1-C |
| 3-D | `weighing` alias document; `inventory` movement column and event field | weighing and inventory lanes | 3-A2 |
| 3-E | merge preview (party + read ports of each module) | party lane | 3-A..3-D |
| 3-F1..n | merge apply + undo: party, then one subscriber per module (finance, inventory with `partner_merge` movements, weighing, fiscal), each 1 day | each module's lane | 3-E |
| 3-G | screens (documents, CNPJ choice on NF-e/settlement/fixation, contract documents, merge and undo) | ux-ui-designer, then frontend-dev | 3-A.. by fragment with MSW |
| 3-H | Frangos Pioneiro merge | the owner, on the screen | 3-F, "pode aplicar" on its preview |
| 3-I | D9 drops | finance and party lanes | the user's explicit approval |

## Questions left open

- **Q-P1.** A partner with **two or more** documents that today receives notes from an automatic path (none known; every issue is a member's action): confirm there is no unattended issue that would now stop. **Recommendation:** the dry run 3-0 counts notes issued per partner per path; nothing else to ask if it is zero.
- **Q-P2.** The partner screen's single "CPF/CNPJ" field for a partner with one document: edit the document in place (it is the only one) or always through "Documentos fiscais"? **Recommendation:** through the documents list only (one place, no hidden default); for the PO and the designer.
- **Q-P3.** Undo after later records: the owner assigns each record (D7). Should the undo be refused instead when there are more than N later records? **Recommendation:** no limit; the list is the safety.
