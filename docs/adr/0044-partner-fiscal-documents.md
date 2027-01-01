# ADR 0044: Partner fiscal documents (several CPF/CNPJ/IE per partner, none principal), one partner per contract, and merging partners with undo (revises ADR 0040)

**Status:** **proposed (2026-12-14, America/Sao_Paulo)**, Software Architect. **Revision 2** (same day, review round 1 on `7afbfca7`): the section "Revision 2" at the end wins over every earlier section where they differ. Track **Full** (fiscal, money references, merge of production rows). Reviews needed: Database Architect (sections 2, 5), Code Reviewer, QA [Security] (merge, company isolation, assistant exposure).
**Revises ADR 0040** (`agent/arch124` @ `8dda683d`, proposed 2026-12-02, never accepted): its inventory of readers (§1), its fiscal profile order (§2.5), its event plumbing (§2.6), its dry run (§3.0) and its merge mechanics (§3.3) are **reused as written** unless a section below replaces them. Replaced: every "default"/"Principal" establishment rule (§2.1 `is_default`, §2.2 "exactly one default", §2.7 fallbacks, §3.1 backfill name "Principal", §3.2 "NULL means the default"), "a partner without a document has one establishment without document", the merge's deletion of `inventory.stock_balances` rows and its "no undo when used" window, and the merge's refusal to the assistant is narrowed to "preview only". ADR 0040's economic group (§2.8) and Phase D (§3.5) are out of scope (spec, Out of scope). `agent/po124`'s spec does not merge as is (spec C-5).
**Companion:** [ADR 0043](0043-part-money-sources-and-assistant-split.md). Route contracts: [0044-partner-fiscal-documents.openapi.yaml](0044-partner-fiscal-documents.openapi.yaml).
**Spec:** `docs/product/features/contract-reconciliation.md` on `agent/po-alloc` @ `0005628b`, Part 3 (AC-34..AC-47), Decisions D-10..D-17; module rules: party `partners.md` "#139", finance `contracts.md`, fiscal `issuing.md`.

## Decisions

### D1. Names

`party.partner_documents` (API "documents", screen "Documentos fiscais"). Replaces ADR 0040's "establishment". A document is a CPF or a CNPJ, an IE (or `ISENTO`, or none), an address, a unit name ("Unidade Norte", "Fazenda A"), and its fiscal data (UF from the address, contribuinte from the IE).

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
-- revision 2 (DBA F12, CR F-12): the IE is stored normalized (digits, or 'ISENTO'), never blank
ALTER TABLE party.partner_documents ADD CONSTRAINT partner_documents_ie_check
  CHECK (state_registration IS NULL OR state_registration = 'ISENTO' OR state_registration ~ '^[0-9]{2,14}$');
CREATE UNIQUE INDEX partner_documents_cnpj_key ON party.partner_documents (company_id, document)
  WHERE removed_at IS NULL AND length(document) = 14;                       -- one active CNPJ per company, whatever its IE
CREATE UNIQUE INDEX partner_documents_cpf_ie_key ON party.partner_documents (company_id, document, COALESCE(NULLIF(state_registration, 'ISENTO'), ''))
  WHERE removed_at IS NULL AND length(document) = 11;                       -- a CPF: one per IE, at most one ISENTO/no-IE
CREATE INDEX partner_documents_cpf_idx ON party.partner_documents (company_id, document)
  WHERE removed_at IS NULL AND length(document) = 11;                       -- plain index for the domain rule "a CPF on one partner only" (round 2, DBA R-2)
CREATE INDEX partners_document_root_idx ON party.partners (company_id, document_root) WHERE document_root IS NOT NULL;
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
CREATE INDEX contract_documents_document_idx ON finance.contract_documents (company_id, document_id) WHERE removed_at IS NULL;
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
6. **Production:** the merge changes the partner of existing rows (titles, sales, purchases, contracts, aliases, profiles). The user approved the mechanism (D-15); **each group runs only after "pode aplicar" on that group's preview** (the first group the user names, slice 3-H), with a database backup taken by DevOps just before.

**Undo** (`POST /partner-merges/{id}/undo`, owner only): each module restores the logged rows whose current value still equals `new_value`; `inventory` posts the inverse `partner_merge` movement for the logged quantities; party restores sources (`deleted_at = NULL`, `merged_into_partner_id = NULL`, their documents back to them, phones and accounts back). Rows recorded on the target **after** the merge (a new title, sale, note, contract, movement) are not moved: the undo answers them in `later_records[]` (module, kind, id, label, date) and the screen asks the owner, per record, to which partner it belongs (`assignments`), then completes. An inverse movement that the target's balance can't afford (grain moved out after the merge) is listed the same way. Nothing is ever deleted.

### D8. Invariants (tests)

| Id | Statement |
|---|---|
| PD-1 | No row of any table gets an `is_default`/`principal`/`primary` meaning about a document; a partner with two documents and no choice never yields a recipient (422) |
| PD-2 | A partner with exactly one document: the issue preview answers that document; the issue without `recipient_document_id` is refused only when two or more exist |
| PD-3 | Every CNPJ document of a partner has its root; a full CNPJ is active on at most one document per company whatever its IE; a CPF is active on one partner only, once per numeric IE and at most once without IE/`ISENTO` (AC-35; indexes + domain rule) |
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
| 3-A1 | `party`: D4 migration and backfill (`person_kind` fill, `DO` checks), indexes | backend-dev `Owns: party` | this ADR approved |
| 3-A2-party | `party`: aggregate (mirror rule, second document closed until 3-B), CRUD routes (path pairing 404), search by any document, `document_root` | backend-dev `Owns: party` | 3-A1 |
| 3-A2 | Integration (after 3-A2-party): `shared_kernel` events (D6, `PartnersMerged`, `PartnerMergeUndone`, `PartnerDocumentRemoved`), party port for documents, `openapi.json` | backend-dev Integration | 3-A |
| 3-B | `fiscal`: recipient document required (D3), import match, `document_tax_profiles` | backend-dev `Owns: fiscal` | 3-A2 |
| 3-C | `finance`: D5 (after 3-C0 decided), settlement and fixation document, `suggested_buyer_document_id`, `principal` out of answers | finance lane | 3-A2, 3-C0; queued after ADR 0043's 1-C |
| 3-D | `weighing` alias document; `inventory` movement column and event field | weighing and inventory lanes | 3-A2 |
| 3-E | merge preview (party + read ports of each module) | party lane | 3-A..3-D |
| 3-F1..n | merge apply + undo: party, then one subscriber per module (finance, inventory with `partner_merge` movements, weighing, fiscal), each 1 day | each module's lane | 3-E |
| 3-G | screens (documents, CNPJ choice on NF-e/settlement/fixation, contract documents, merge and undo) | ux-ui-designer, then frontend-dev | 3-A.. by fragment with MSW |
| 3-H | the first merge group the user names (in the private ops note) | the owner, on the screen | 3-F, "pode aplicar" on its preview |
| 3-I | D9 drops | finance and party lanes | the user's explicit approval |

## Questions left open (superseded: asked in pt-BR in ADR 0043 section 13 as U-10, U-11, U-12)

- **Q-P1.** A partner with **two or more** documents that today receives notes from an automatic path (none known; every issue is a member's action): confirm there is no unattended issue that would now stop. **Recommendation:** the dry run 3-0 counts notes issued per partner per path; nothing else to ask if it is zero.
- **Q-P2.** The partner screen's single "CPF/CNPJ" field for a partner with one document: edit the document in place (it is the only one) or always through "Documentos fiscais"? **Recommendation:** through the documents list only (one place, no hidden default); for the PO and the designer.
- **Q-P3.** Undo after later records: the owner assigns each record (D7). Should the undo be refused instead when there are more than N later records? **Recommendation:** no limit; the list is the safety.

## Revision 2: review round 1 on `7afbfca7` (wins over every earlier section)

Reviewers: Database Architect (F1, F2, F7–F12, F14, F18, F19), QA [Security] (M-3, M-4, M-7, L-6, L-7, L-8, Info), Code Reviewer (CR F-12–F-18). The user questions are in ADR 0043 section 13 (U-7, U-10..U-13).

### R2.1 Documents (F11, F12, CR F-12, CR F-17)

- **Uniqueness** (D4 changed in place): one active CNPJ per company whatever its IE; a CPF lives on **one partner only** (domain rule under the partner rows' locks: a CPF already active on another partner answers `document_taken`), once per numeric IE, at most once without IE or `ISENTO`. IEs are stored normalized (digits or `ISENTO`).
- **`partners.document` while it is a mirror (F11; round 2, DBA R-1, R-3, CR R-1):** the aggregate writes:
  - exactly one active document: `partners.document` and `state_registration` = that document (today's meaning);
  - a **CPF partner** whose active documents all share one CPF (several IEs, a producer's farms): `partners.document` = the CPF, `state_registration` = NULL;
  - a **CNPJ partner** with two or more active documents, or a partner with none: `partners.document` = NULL and `state_registration` = NULL.
  So the old unique key never holds a document the partner no longer has, and never blocks another partner. Before the aggregate changes the mirror, the audit `before` of that write records its previous `document` and `state_registration` (personal fields).
  - **`person_kind`:** partners registered before 2026-11-12 may have it NULL. The backfill migration (slice 3-A1) first fills NULL `person_kind` from the document's length (11 → individual, 14 → company; a partner with no document keeps NULL), then its `DO` compares: partners with a document = partners with a document and a `person_kind`. From then on the aggregate keeps `person_kind` whenever it nulls `document`.
  - **No old reader loses a document in production before fiscal reads documents (CR R-1):** adding a second document to a partner stays refused (422 `partner_documents_not_open`, "Mais de um documento por parceiro estará disponível em breve.", proposed) until slice 3-B (`fiscal` reading the chosen document) is in production; 3-A1, 3-A2-party and 3-B may ship together instead, in which case the refusal is never released. Old readers of a two-document partner see an empty document, as for a partner without one (#79); `parceiros.csv` gains `documentos_fiscais.csv` (data export). A merge undo that would restore a source's `partners.document` while another active partner now holds it lists the conflict in `later_records` (kind `document_conflict`).
- **Reads (CR F-17, AC-37):** `GET /partners/{id}` answers `documents[]`; `GET /partners` answers `documents_count` (the screen shows "{n} documentos" when above 1); search by any active document answers `matched_document: { id, unit_name, masked }`.
- **Class (CR F-18):** the document writes are `write_pt`, like the partner writes (personal data). **Employees (CR F-13, P-016/H-5):** the `party_partner_document_*` operations refuse a partner that is an employee (the same refusal the partner operations have), every document of an employee partner is loaded into the MCP privacy set, and an mcp test asserts an employee's document never reaches the assistant.

### R2.2 Merge: tables, status, recovery (F1, F7, F9, F10, F18, F19, M-3, M-4, L-8, CR F-14)

```sql
-- party (insert-only by trigger, purge exception; the finance pattern with party.purging_company)
CREATE TABLE party.partner_merges (id UUID PRIMARY KEY, company_id UUID NOT NULL, target_partner_id UUID NOT NULL,
  plan_hash TEXT NOT NULL, created_by UUID NOT NULL, created_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT partner_merges_id_company_key UNIQUE (id, company_id));
CREATE TABLE party.partner_merge_sources (merge_id UUID NOT NULL, company_id UUID NOT NULL, partner_id UUID NOT NULL,
  PRIMARY KEY (merge_id, partner_id), FOREIGN KEY (merge_id, company_id) REFERENCES party.partner_merges (id, company_id));
CREATE TABLE party.partner_merge_events (id UUID PRIMARY KEY, company_id UUID NOT NULL, merge_id UUID NOT NULL,
  module TEXT NOT NULL, phase TEXT NOT NULL CHECK (phase IN ('merge_applied','undo_requested','undo_applied','finalized','failed')),
  counts JSONB, at TIMESTAMPTZ NOT NULL, FOREIGN KEY (merge_id, company_id) REFERENCES party.partner_merges (id, company_id));
CREATE INDEX partner_merge_events_merge_idx ON party.partner_merge_events (company_id, merge_id);
-- every module that moves rows: <module>.partner_merge_log
--   (id UUID PK, company_id, merge_id, table_name, row_id, column_name, old_value, new_value, logged_at), index (company_id, merge_id), insert-only
-- finance also: finance.partner_merges_applied (merge_id, company_id, target_partner_id, source_partner_ids UUID[], phase, txid, at), insert-only (ADR 0043 12.1 reads it)
ALTER TABLE party.partners ADD CONSTRAINT partners_merged_into_check
  CHECK (merged_into_partner_id IS NULL OR (merged_into_partner_id <> id AND deleted_at IS NOT NULL)) NOT VALID;  -- new column only; VALIDATE next migration
```

- `partner_merges` has no `undone_at` (no update): the status is derived from `partner_merge_events`. A merge is **applied** when every module that subscribes has a `merge_applied` row; **undone** when every module has `undo_applied`; **finalized** after a `finalized` row (U-13).
- **Status and recovery (M-3, CR F-14):** each module's handler publishes `PartnerMergeStepDone { merge_id, module, phase, counts }` (shared_kernel) after its commit; party records it. A handler that fails keeps retrying through the inbox (idempotent: every statement is `WHERE <col> = source`); after 3 failures it records `failed` and the owner sees "Unificação incompleta em {módulo}" on the merge screen with "Tentar de novo" (re-publishes the event) and "Desfazer" (allowed once every module has either `merge_applied` or no row: modules that never applied have nothing to undo). A second merge involving any partner of a merge that is not applied, undone or finalized is refused (`partner_merge_in_progress`); an undo is refused until every module reports `merge_applied` (or the failure path above).
- **Totals scoped to the group (F7):** each handler locks the rows it will move (`FOR UPDATE`, ordered by `id`, sources' and target's rows of each table), computes the group's totals (counts, Σ amounts, Σ grams) on those rows, moves them, recomputes, and raises on a difference. Company-wide totals are not used (other partners change concurrently).
- **The finance titles (F1):** the handler sets `finance.merging_partners` and inserts `finance.partner_merges_applied` first, so ADR 0043's frozen-title trigger lets it re-partner linked titles; `sales.buyer_id` moves in the same transaction, and the deferred re-check proves every link's partner = buyer.
- **Late events (F9):** events and write paths that name a merged source **resolve it** through the party port (`PartnerDirectory::current(company_id, id) -> { id, merged_from: Option<Uuid> }`): an inbox event (a ticket's stock movement, a fiscal note) naming a source is applied to the target and written in the module's merge log with `table_name = 'late'`, so the undo lists it in `later_records`. A member's write naming a source answers 404 (ADR 0040 §3.3, kept). The preview also lists open tickets and `processing` notes of the sources.
- **Rows that keep a source's id (F10):** insert-only tables are never repointed: `finance.shareholder_reference_prices`, the R2 tables (`commission_reversals`, `broker_debit_proposals.broker_id`, `broker_debit_decisions`), `audit` records, `payroll.run_employees` (CPF partners never merge, so none expected). Their readers resolve the partner through `merged_into`; the preview lists their counts under "fica no histórico do parceiro unificado".
- **Undo assignments (M-4):** `POST /partner-merges/{id}/undo` recomputes `later_records` under the locks; `assignments` must equal that list exactly (same records, each in the company and currently on the target, each `partner_id` ∈ {target} ∪ sources), else 422 `merge_undo_assignments_mismatch` with the recomputed list. Each module re-validates links and uses (ADR 0043) on undo: a link or use whose part would end up on a different partner than its title is listed in `later_records` (kind `money_link`), never moved silently.
- **Plan hash (L-8):** the apply takes `party`'s advisory keys `partner:<company>:<id>` for every partner of the group (sorted), recomputes the plan and its hash, and answers 409 `preview_stale` when it differs from `preview_fingerprint`.
- **Audit (F19):** `party.partner.merge`, `party.partner.merge_undo`, `party.partner.merge_finalize`; per module `<module>.partners_merged` and `<module>.partner_merge_undone` with the counts per table; `subject_ids` = the target and the sources.

### R2.3 Stock moved by movements (F8, CR F-14, Info)

- New movement kind `partner_merge`: `shared_kernel` `MovementKind` gains it (integration slice 3-A2), and `inventory`'s `movements_kind_check`, `movements_origin_check` and `movements_origin_kind_check` are widened **by content** (rename, add `NOT VALID`, drop old, then `VALIDATE` in the next migration; the down refuses while a `partner_merge` row exists).
- Per `(product, harvest)` with a non-zero balance of a source: one movement with two lines, the source's line taking the whole balance out and the target's line putting it in, **quantity and value (cost) both moved**, so per-group Σ grams and Σ value are unchanged. A **negative** balance (grain debt) flips the signs: the debt moves to the target. Locks: the group's `stock_balances` rows `FOR UPDATE` in key order `(product_id, harvest_id, owner_id)` before posting.
- **Undo** posts the movement's **`reversal`** (existing kind; `movements_reversal_key` makes it idempotent). If the target no longer has the grain (moved out after the merge), the reversal is listed in `later_records` (kind `stock`), not forced.
- `partner_merge` is refused on `POST /movements`, the batch route and the assistant's stock preview (only the merge handler posts it). Readers that must **exclude** it: storage fees and service statements, receipts/exits lists and their reports, the harvest position's "entradas/saídas", and the producers' statements (it is neither an entry nor an exit of grain).

### R2.4 Purge (F2, M-7)

- `party.partner_document_addresses` references `partner_documents` **`ON DELETE CASCADE`**. Both party purge paths (company purge `PURGE_ORDER`, and the single partner purge) delete the partner's documents **before** the partner.
- A partner that is a source or target of a merge that is not undone and not finalized can't be purged: 422 `partner_merge_open` ("Desfaça a unificação ou marque-a como definitiva antes de excluir este parceiro."). Finalizing (`POST /partner-merges/{id}/finalize`, owner, class `closed`) makes it non-undoable; then the purge is allowed, and an undo after a purge is impossible by construction.
- Before purging a partner, party asks `fiscal` and `finance` through their ports whether a row names one of its documents (`settlements`, `fixations`, `issued_invoices`, `contract_documents`, `document_tax_profiles`); on `PartnerPurged`, `fiscal` deletes its `document_tax_profiles` and `finance` its `contract_documents` of those documents; other naming rows keep today's purge precondition (`partner_in_use`).
- Company purge orders: party `partner_merge_events` → `partner_merge_sources` → `partner_merges` → `partner_merge_log` → `partner_document_addresses` (cascade) → `partner_documents` → `partners`; finance as ADR 0043 12.8; inventory, weighing, fiscal: their `partner_merge_log` first. A purge test per new table.

### R2.5 Contracts during the transition (CR F-15)

One rule until the merge of a group: a contract's buyers are its partner **plus** its existing `contract_buyers` rows of the **same root** (read only, never written after 3-C); an additional buyer of another root is decided per contract by the user (U-7) before 3-C ships. Test: a sale whose buyer is a same-root additional buyer, allocated to the contract after 3-C, still passes AC-23 and its NF-e recipient check; after that group's merge it passes through the partner.

### R2.6 Assistant (L-6, L-7, PD-8)

- `party_partner_merge_preview` is an allow-listed **POST** with class `full_read`: the API checks the owner, and the MCP privacy filter applies to its answer. It answers ids, names, `unit_name` and **masked** documents (`11.222.***/0002-**`), never raw CPF/CNPJ, in `sources`, `stamped` and every error detail.
- PD-8 is asserted at the API gate too: an assistant token calling `party_partner_merge_apply`, `_undo` or `_finalize` gets 403, whatever the MCP class.

### R2.7 Small corrections (and round 2)

- **Path pairing (Sec R-1):** `PATCH`/`DELETE /partners/{id}/documents/{document_id}` answer 404 `not_found` when the document is not partner `{id}`'s, or is of another company; tested.
- **Personal fields (Sec R-2):** `/unit_name` is a personal field in `party.partner_document.*`; the merge, undo and finalize audit records list `personal_fields` for every document, name and address they carry.
- **No late move after an undo request (Sec R-3):** every module's `PartnersMerged` handler is a no-op (it records nothing and moves nothing) once the merge has an `undo_requested` event; "Tentar de novo" is refused after an undo request (422 `partner_merge_undo_requested`). Test: a module fails, the owner requests the undo, the failed handler's late retry moves nothing.
- **`document_taken` details (Sec R-4):** only `partner_id` (no name, no document).

- The fixation route is `POST /fixations` (`finance_fixation_register`), not `/contracts/{id}/fixations` (CR F-16; fragment fixed).
- Slice 3-A2 carries the `shared_kernel` changes: `MovementKind::PartnerMerge`, `PartnerMergeStepDone`, the document fields of D6.

### R2.8 Finding → change

| Finding | Change |
|---|---|
| DBA F1, Sec M-3 | R2.2 (finance handler, status, recovery); ADR 0043 12.1 |
| DBA F2, Sec M-7 | R2.4 |
| DBA F7 | R2.2 group-scoped totals |
| DBA F8, CR F-14 (stock) | R2.3 |
| DBA F9 | R2.2 late events resolved |
| DBA F10 | R2.2 tables and kept-id list |
| DBA F11 | R2.1 mirror rule |
| DBA F12, CR F-12, Sec I-2 | D4 indexes and PD-3 changed in place; R2.1 |
| DBA F14 | D4 indexes in place (`contract_documents (company_id, document_id)`, `partners (company_id, document_root)`) |
| DBA F18 | R2.2 `partners_merged_into_check` |
| DBA F19 | R2.2 audit actions |
| Sec M-4 | R2.2 undo assignments |
| Sec L-6, L-7 | R2.6; fragment examples masked |
| Sec L-8 | R2.2 plan hash |
| Sec Info (movements) | R2.3 |
| CR F-13 | R2.1 employees |
| CR F-14 (recovery) | R2.2 |
| CR F-15 | R2.5 |
| CR F-16 | R2.7; fragment |
| CR F-17 | R2.1 reads; fragment |
| CR F-18 | R2.1 `write_pt`; fragment |

## Amendment 1 (2026-12-31): the note's recipient as built (`customer-branches.md`, slice 3)

Wins over D3 (NF-e row), D4 (`fiscal` row) and the fragment's `/invoices/issue` where they differ.

- `recipient_document_id` is required only when the buyer has several documents in use (`recipient_document_required`, on that field, with no list in the error). With one it may be left out (PD-2), and the preview answers it in `recipient_document`.
- One the sale's buyer doesn't use (removed, of another customer, of another company) is 404 `not_found` on that field, not `invalid` (AC-10 of the spec, PD-9).
- `GET /invoices/issue/recipients?sale_id=` lists the documents in use to who has `invoice:create`, without `partner:read`; the assistant reads it to ask, and never chooses.
- The retry goes to the note's own `recipient_document`, so `issued_invoices` gains no column. When the buyer doesn't use it anymore: the corrected number of the same branch, the only one in use, or 422 `recipient_document_removed` with several. Once several are open, a corrected CNPJ stays as a removed document with the creation date of the one in use, so `partner_documents` gains no column either. The 5-minute check follows a corrected number too, and also takes a removed one.
- A carrier's document isn't chosen: one with several refuses the note (`carrier_incomplete`). So a carrier has one document per registration (`carrier_single_document`), and several open only for CNPJs.
- `document_in_use` (D2.4) also refuses another number, not only the removal, and only while the partner has several documents: with one, the note follows the registration. Open contracts don't refuse anything, because they list no documents.
- Not built: `suggested_recipient_document_id` (slice 10), `recipient_not_allowed_on_contract` (contracts list no documents: any branch takes any contract of the customer), and `document_tax_profiles` (a profile set by hand is of every branch).
