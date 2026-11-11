# ADR 0026: A partner without CPF/CNPJ and without phone (derived "incomplete" flag, fiscal guardrail)

**Status:** proposed (2026-11-11, Software Architect), not built. **Delta 1 (2026-11-12):** D6 approved by the DBA with changes (folded in), D4 decode notes added. No decision below is approved until the user answers the open questions at the end (QA-1 to QA-6).
**Spec:** `docs/product/features/partner-incomplete.md` on `po/partner-incomplete` (backlog #79, AC-1 to AC-26 and AC-12a). The user's request is `inbox/request-1111-partner-incomplete.md`. The spec's questions Q-1 to Q-7 are referenced below.
**Base:** `build/first-round` @ 07001523.
**Supersedes:** in `backend/crates/party/docs/partners.md`, the rule "document: required" and "the document stays required" in `register`. The #74 phone rules (AC-48 to AC-51 and the deploy rules for the optional phone) are unchanged and reused here.
**Topic docs (linked, not copied):** `backend/crates/party/docs/partners.md`, `backend/crates/party/docs/integration.md`, `backend/crates/fiscal/docs/*` (issuing), `backend/crates/staff/docs/employees.md`, `backend/docs/production-data.md`.

## Context

The phone is already optional (#74, released). The document is not:

- `party.partners.document VARCHAR(14) NOT NULL` (`crates/party/migrations/20261014201725_create_party_tables.up.sql`).
  - `partners_company_document_key` is `UNIQUE (company_id, document) WHERE deleted_at IS NULL`.
  - `partners_company_document_removed_idx` is `(company_id, document) WHERE deleted_at IS NOT NULL` (`20261106120000`).
- The entity `Partner.document: Document` is not optional (`crates/party/src/enterprise/entities/partner.rs`).
- **There is no stored person type (PF/PJ).** The PO's spec (AC-1, AC-2) and the user ("Person type (PF/PJ) stays mandatory") assume one exists. In the code, PF/PJ is only `Document::kind()` (`shared_kernel::value_objects::document::DocumentKind`). Fiscal derives the default tax profile from it (`fiscal/.../partner_tax_profile/mod.rs::derived_key`). Removing the document therefore removes PF/PJ, unless a new field is added (Decision 2, QA-1).

What the code shows about fiscal emission. Q-1 of the spec assumed several fiscal documents, but only one emission path exists:

- **The only document the system emits is the NF-e of a sale.**
  - Every entry point goes through `prepare()` in `crates/fiscal/src/application/usecases/invoice/issuing.rs`: `issue.rs`, `preview.rs`, `retry.rs` and `check_processing.rs` (the job).
  - `prepare()` already refuses a buyer whose record is unfit for a note with 422 `recipient_incomplete`: no buyer, buyer not found, no address, or an unreadable state registration.
- **Not in the code:** CNAB remittance, boleto issuing, NF-e de entrada/produtor, CT-e, MDF-e, return and complement notes.
- A PIX key of kind CPF/CNPJ belongs to the payment account (`party/.../pix_key.rs`) and never reads `partners.document`.

## Decision

### D1. Document optional, derived flag

- `Partner.document` becomes `Option<Document>`. It is `None` when it is absent, `null`, or blank or only whitespace (AC-5). A non-blank value goes through `Document::new` exactly as today: invalid check digits → 422 `invalid` on `document` (AC-3).
- Uniqueness per company among partners not removed is unchanged and applies only when a document exists (409 `partner_document_in_use`). `None` is never a duplicate (AC-11, Q-2 default).
- `Partner::missing_fields() -> Vec<MissingField>` is a pure entity method and the only place the rule lives. It returns `Document` when `document` is `None` and `Phone` when `phone()` is `None`, in that order. `incomplete() = !missing_fields().is_empty()`. Nothing about the flag is stored (AC-6).

### D2. Person type (PF/PJ): a new `person_kind`, stored only when it cannot be derived [proposal, QA-1]

- A new nullable column `party.partners.person_kind TEXT CHECK (person_kind IN ('individual','company'))` and a table `CHECK (document IS NOT NULL OR person_kind IS NOT NULL)`.
- **Effective kind:** taken from the document when there is one (`Cpf` → `individual`, `Cnpj` → `company`); otherwise from the column.
- Every write stores the effective kind in the column, so a partner whose document is later cleared keeps its kind.
- Existing rows keep `NULL` (they all have a document), so **no backfill**.
- **API:**
  - The request field `person_kind` is required only when `document` is missing ("Informe se é pessoa física ou jurídica." on `person_kind`).
  - When both are present they must agree ("O CPF/CNPJ não corresponde ao tipo de pessoa." on `document`).
  - Responses always carry `person_kind` (never null).
- `derived_key` in fiscal is not affected, because it never runs without a document (D5 refuses first).

### D3. HTTP contract delta (party)

The `party` slice regenerates `openapi.json`. All changes are additive or loosen requirements, so the change is compatible for clients that send a document.

**`POST /partners` (`RegisterPartnerBody`)**
- `document`: removed from `required`. Type `string | null`. Omitted, `null` or blank means no document.
- `person_kind`: new, `"individual" | "company" | null`. Required when there is no document (D2).
- `phone` and `phones`: unchanged (#74).
- 201 → `PartnerBody`.

**`PATCH /partners/{id}` (`UpdatePartnerBody`, `deny_unknown_fields`)**
- `document` follows the existing `state_registration` and `address` pattern (`present` deserializer, `Option<Option<String>>`):
  - absent: keep;
  - `null` or blank: **clear** (AC-7: the partner becomes incomplete again, which is allowed);
  - a text: validate and set.
  - QA-2 asks whether clearing should be allowed at all.
- `person_kind`: new, same rules as on register, checked against the resulting state.

**`PartnerData` (get, list items, register/update response)**
- `document: string | null` (stays `required` in the schema, so it is always present).
- `person_kind: "individual" | "company"`.
- `incomplete: boolean`.
- `missing_fields: ("document" | "phone")[]`, in that order, `[]` when complete.
- Lists keep the #74 rule of never carrying the phone to the assistant (AC-25).

**`GET /partners` (`PartnerListQuery`)**
- New `incomplete: boolean`, optional, combined with `type` and `search` (AND). A value other than `true` or `false` → 400 `bad_request`, the kernel's query-parse error, as for `type` today. The spec says 422 on `incomplete`; QA-6.
- SQL: `AND ($8::bool IS NULL OR ((p.document IS NULL OR p.phone = '') = $8))`.
  - The phone half must read the **same source as `Partner::phone()`**. In #65 R1 that is the legacy `p.phone` column (`''` means no phone). When R3 drops that column, this predicate moves to `NOT EXISTS (… party.partner_phones … is_main)` in the same change.
- `search` is unchanged: `p.document LIKE $4 || '%'` is never true on NULL.
- No new index. The list already scans one company's rows, and nothing shows a need for one.

**Errors (party):** no new code.
- `invalid` on `document`, `person_kind` or `phone`.
- `partner_document_in_use` (409).
- `bad_request` for an unknown body field or a bad query value.

**Counter (AC-26, optional):** no new endpoint. `GET /partners?incomplete=true&per_page=1` gives `meta.total`, with the same permission (`partner:read`) and the same company isolation. This is cheap and recommended.

### D4. Party's public queries: tolerate `None`

All of these live in `crates/party/src/infra/database/queries.rs`.

| Query | Today | Change |
|---|---|---|
| `find_partner_details` → `PartnerDetails` (fiscal, staff) | `document: Document`; row `String` + `map_err(corrupt)` | `document: Option<Document>`; the row is `Option<String>`. A NULL is `None`. A non-null invalid value stays `corrupt`. |
| `find_partner_documents` → `PartnerDocument` (finance buyers) | already `Option<Document>`, but decodes `String` | decode `Option<String>` |
| `find_employee_partners` → `EmployeePartner` (app, MCP employee gate) | `document: String` | `Option<String>` |
| `find_partners_by_document` → `PartnerRef` (fiscal import) | `document = ANY($2)` | **unchanged**: NULL never matches, so `PartnerRef.document` stays `Document` |
| `export_company` `parceiros.csv` (`infra/database/export/mod.rs`) | `PartnerRow.document: String` | `Option`, empty cell (AC-12) |

**Main risk.** Without D4, one NULL document makes the whole batch query of that company fail with a 500. That includes the invoice list labels and the MCP write-confirmation employee gate (`app/src/middleware/assistant_confirmation.rs`). D4 is part of the same release as the migration, not a follow-up.

**Decode rules (Delta 1, DBA):**
- All three queries use runtime `sqlx::query_as`, so there is no `.sqlx` cache to regenerate.
- **No SQL text changes.** Only the tuple or row types change: `document` becomes `Option<String>`.
- **Each query gets a test with a NULL-document row.** A wrong type compiles and then fails at runtime.
- **`find_partner_documents`** keeps tolerating a corrupt value: `document.and_then(|d| Document::new(&d).ok())`. It does not use `transpose().map_err(corrupt)`.
- **`find_partner_details`** keeps `corrupt` only for a non-null invalid value.
- **`document_taken`** is called only with `Some`. A comparison with NULL never matches, so it would wrongly report the document as free.

### D5. Fiscal guardrail: in `fiscal`, on the existing `PartnerDirectory` port

- **Port.** `fiscal::PartnerInfo.document` becomes `Option<Document>` (`crates/fiscal/src/application/ports/partner_directory.rs`). The app adapter `app/src/adapters/party_partner_details.rs` passes it through.
  - No new port: completeness for fiscal purposes is a fiscal rule (a note needs the recipient's CPF/CNPJ, address and state registration).
  - `prepare()` already answers it for the address and the state registration. Party exposes the facts, and fiscal decides.
  - A "completeness" port in party would duplicate this and couple party to fiscal's legal needs.
- **Where.** In `prepare()` (`issuing.rs`), right after the buyer is loaded and **before** the address check and before `derived_key`:
  - `buyer.document.ok_or_else(|| partner_without_document(&buyer.name))?`
  - The four paths (issue, preview, retry, check_processing) all pass through it.
  - In `issue`, `prepare()` runs before a number is reserved and before the SEFAZ is called (AC-21). The `issue` slice must prove this with a test that asserts no number is consumed and no invoice row is written.
  - `retry` and `check_processing` work on a note that already has a number. They fail the same way they fail today when the address was removed after issue, and no new state is introduced.
- **Error.** 422, `DomainError::Rule`, code `recipient_incomplete` (reused; QA-3), message exactly **"Não é possível emitir NF-e: o parceiro {nome} está sem CPF/CNPJ."**, where `{nome}` is the partner's name as registered.
  - Reusing the code keeps the frontend's existing `invoice-refusal-fix.tsx` link to `/parceiros/{id}` working with no client change.
  - The OpenAPI descriptions of issue, preview and retry already list `recipient_incomplete`.
- **Carrier** (`issuing.rs` freight branch → `NfeCarrier.document`, `nfe_xml.rs` `transporta`): QA-4.
  - Recommended: refuse with "Não é possível emitir NF-e: o transportador {nome} está sem CPF/CNPJ.", same code. This keeps `NfeCarrier.document: Document` and the XML unchanged.
- **The phone never blocks anything** (AC-23). Stock, weighing, contracts and financial titles are never blocked (AC-12a).
- Fiscal readers that only need names, or that show the document, tolerate `None`: invoice list labels (`invoice/mod.rs`), partner tax profiles (`partner_tax_profile/{get,list,update}`, whose HTTP `partner_document` is already `Option`), and `derived_key` (returns `None` without a document; in issuing, D5 has already refused).

### D6. Migration (approved by the Database Architect with changes, Delta 1)

**Delta 1 (2026-11-12):** the DBA (Alicerce) approved D6 with changes. Source: `inbox/reports/alicerce-partner-incomplete.md`, section "Delta after ADR 0026". This version replaces the first D6.

**One `party` migration:** `20261112100000_make_partner_document_optional`.
- One sqlx transaction. It is not split: the table is small and the VALIDATEs run under the lock already held.
- If SRE wants the scans out of the exclusive window, there is an optional split: `20261112100100_validate_partner_document_constraints` (VALIDATE only).

```sql
-- up
SET LOCAL lock_timeout = '5s';
ALTER TABLE party.partners ALTER COLUMN document DROP NOT NULL;
ALTER TABLE party.partners ADD COLUMN person_kind TEXT;
ALTER TABLE party.partners ADD CONSTRAINT partners_person_kind_check
  CHECK (person_kind IN ('individual', 'company')) NOT VALID;
ALTER TABLE party.partners ADD CONSTRAINT partners_document_not_blank_check
  CHECK (btrim(document) <> '') NOT VALID;
ALTER TABLE party.partners ADD CONSTRAINT partners_document_or_person_kind_check
  CHECK (document IS NOT NULL OR person_kind IS NOT NULL) NOT VALID;
ALTER TABLE party.partners VALIDATE CONSTRAINT partners_person_kind_check;
ALTER TABLE party.partners VALIDATE CONSTRAINT partners_document_not_blank_check;
ALTER TABLE party.partners VALIDATE CONSTRAINT partners_document_or_person_kind_check;
```

```sql
-- down
SET LOCAL lock_timeout = '5s';
LOCK TABLE party.partners IN ACCESS EXCLUSIVE MODE;
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM party.partners WHERE document IS NULL) THEN
    RAISE EXCEPTION 'party.partners has partners without a document: the optional document migration cannot be reverted';
  END IF;
END $$;
ALTER TABLE party.partners DROP CONSTRAINT partners_document_or_person_kind_check;
ALTER TABLE party.partners DROP CONSTRAINT partners_document_not_blank_check;
ALTER TABLE party.partners DROP CONSTRAINT partners_person_kind_check;
ALTER TABLE party.partners DROP COLUMN person_kind;
ALTER TABLE party.partners ALTER COLUMN document SET NOT NULL;
```

**`NULL` is the only "no document".**
- `''` is never written.
- `partners_document_not_blank_check` turns a missed mapping into a loud error.
- Without it, a blank would be caught as a duplicate by the unique index (breaking AC-11).
- Without it, a blank would also satisfy `partners_document_or_person_kind_check` and bypass it.
- The domain (D1) already turns a blank into `None`. Every writer, including test inserts and exports, writes `NULL` and sets `person_kind` when the document is `NULL`.

**Other rules:**
- **Constraint names:** every constraint has an explicit, stable name (`<table>_<what>_check`). The down file and the tests use these names.
- **No CHECK ties `person_kind` to the document's length.** The kind is derived by `Document` (whose formats still change, for example the alphanumeric CNPJ), and some tests store corrupt documents. Agreement between the two is the application's rule (D2: 422 on `document`).
- **Uniqueness:** unchanged. `partners_company_document_key` treats NULLs as distinct (PG16), so a document is unique only when present. No index is rebuilt. The removed-partner index needs nothing.
- **No backfill:** every existing row has a non-blank document, written through `Document::new`, so all three CHECKs validate.
- **Down file:**
  - It locks the table first.
  - It refuses when any row has a NULL document, removed partners included (a soft-removed NULL row would break `SET NOT NULL`).
  - Otherwise it drops the three constraints and the column and restores `NOT NULL`. Dropping `person_kind` loses nothing, because every remaining row derives its kind from its document.
- **Locks:** the up file takes ACCESS EXCLUSIVE for the whole transaction. `ADD COLUMN` without a default and `DROP NOT NULL` are catalog-only, and the three VALIDATEs are scans of a small table. A 55P03 error on deploy means retry.
- **Deploy (Q-7):** unchanged.
  - The migration alone is compatible with the old binary.
  - There is no overlap of old and new API instances once a NULL document can be written.
  - There is no rollback below this revision after the first NULL.
- **Order:** independent of #71 S5 (`group_id`). Out-of-order application of the lower `202611101x` versions must be confirmed once on the integration database; this is still open with the DBA.

**Migration tests (B1, from the DBA's list):**
1. After up:
   - `document` is nullable.
   - `person_kind` is a nullable `text` column.
   - The three constraints exist and are validated.
   - The unique index is unchanged.
2. `person_kind` accepts `individual`, `company` and NULL (when a document exists). It refuses `other` and `''`.
3. `document NULL AND person_kind NULL` is refused, on insert and on an update that clears the document. `document NULL` with a kind inserts. A document with a NULL kind inserts (the legacy shape).
4. `''` and `'   '` are refused by `partners_document_not_blank_check`, even when `person_kind` is set.
5. Two active NULL-document partners in one company both insert. A duplicate present document still conflicts. The same document in another company is independent.
6. Down:
   - It refuses with an active or a soft-removed NULL-document partner, and the test asserts the message.
   - Otherwise it restores `NOT NULL` (a NULL insert then fails with `23502`) and drops the column and the constraints.
   - A row with a document and a kind survives.
7. Up on a database that already holds legacy rows validates.
8. Repository: `register` and `save` write the effective kind. A partner whose document is cleared keeps its kind.

**Variant for QA-1 (b) (no `person_kind`; kept until the user answers):**
- Remove `ADD COLUMN person_kind`, `partners_person_kind_check`, `partners_document_or_person_kind_check` and their VALIDATEs from the up file, and their drops from the down file.
- What remains is `DROP NOT NULL` plus `partners_document_not_blank_check`.
- Consequence: a partner without a document has no PF/PJ at all. The API returns `person_kind: null` for it, or omits the field. D2 does not apply.

### D7. Inventory: every place that assumes a partner document

Legend: **U** unaffected · **T** must tolerate `None` · **R** must refuse with the PT-BR message.

Backend paths are under `backend/` and frontend paths under `frontend/src/`.

| Place | What it does | Verdict | Slice |
|---|---|---|---|
| `crates/party/src/enterprise/entities/partner.rs` (`Partner`, `PartnerRecord`, `new`, `restore`, `document()`, `change_document`) | required `Document` | T (`Option`), plus `missing_fields`/`incomplete`, plus `person_kind` (D2) | B1 |
| `crates/party/src/application/usecases/partner/register.rs` | `Document::new(&request.document)?`; `document_taken` | T: blank → `None`; check uniqueness only when `Some` | B1 |
| `crates/party/src/application/usecases/partner/update.rs` | `document: Option<String>`; uniqueness when it changes | T: tri-state (D3); uniqueness only when the new value is `Some` | B1 |
| `crates/party/src/application/usecases/partner/list.rs`, `get.rs` | filter, response | T plus the `incomplete` filter | B1 |
| `crates/party/src/application/usecases/partner/mod.rs` (audit `personal_fields` `/document`) | redacts the pointer | T: verify the redactor accepts `null` (test) | B1 |
| `crates/party/src/infra/database/partner_repository.rs` (`PartnerRow.document: String`, `into_partner`, `register`, `save`, `document_taken`, `filter_partners!` search) | NOT NULL decode, binds `as_str()` | T: `Option<String>`; search unaffected on NULL; new filter `$8` | B1 |
| `crates/party/src/application/repositories/fakes/partner_repository.rs` | uniqueness in the fake | T: ignore `None` | B1 |
| `partners_company_document_key`, `partners_company_document_removed_idx` | unique/plain index | U (NULLs are distinct) | B1 / DBA |
| `crates/party/src/enterprise/entities/company_link.rs:46` (#61 link: `partner.document() != farm.document()`) | the farm's partner record in a cerealista must carry the farm's document | **R** with the existing 422 `link_partner_not_company` ("O cadastro escolhido na cerealista não tem o documento da fazenda."): compare `partner.document() != Some(farm.document())`; plus a test with a partner without a document | B1 |
| `crates/party/src/infra/database/queries.rs` (`find_partner_details`, `find_partner_documents`, `find_employee_partners`) | `String` decode | T (D4); `PartnerDetails.document: Option<Document>`, `EmployeePartner.document: Option<String>` | B1 |
| `crates/party/src/infra/database/queries.rs` `find_partners_by_document` | `= ANY` match | U | — |
| `crates/party/src/infra/database/export/mod.rs` (`parceiros.csv`) | `String` | T: empty cell | B1 |
| `crates/party/src/infra/http/partner.rs` (`RegisterPartnerBody`, `UpdatePartnerBody`, `PartnerData`, `PartnerListQuery`) | contract | T (D3) | B1 |
| `crates/party/docs/partners.md`, `crates/party/docs/integration.md` | rules | update in the same change | B1 |
| `crates/fiscal/src/application/ports/partner_directory.rs` `PartnerInfo.document` | `Document` | T → `Option` | B2 |
| `crates/fiscal/src/application/ports/partner_directory.rs` `PartnerRef.document` | `Document` | U (comes only from a match) | — |
| `crates/fiscal/src/application/usecases/invoice/issuing.rs` `prepare()` buyer (`recipient_document`, `NfeParty`, `IssuedDraft`) | NF-e recipient | **R** (D5) | B2 |
| `crates/fiscal/src/application/usecases/invoice/issuing.rs` carrier → `NfeCarrier.document` → `nfe_xml.rs` `transporta` | NF-e carrier | **R** (QA-4 recommendation) | B2 |
| `crates/fiscal/src/application/usecases/partner_tax_profile/mod.rs` `derived_key` | `document.kind()` | T (`None` → no derived profile) | B2 |
| `crates/fiscal/src/application/usecases/invoice/mod.rs` (list labels via `details()`) | names | T | B2 |
| `crates/fiscal/src/application/usecases/partner_tax_profile/{get,list,update}.rs`, `crates/fiscal/src/infra/http/partner_tax_profile.rs` | shows `partner_document` (already `Option` in HTTP) | T | B2 |
| `crates/fiscal/src/application/usecases/import/*` (ADR 0018 matching by `by_documents`), `invoice/detail.rs`, `partner_draft.rs`, DANFE `infra/gateways/danfe/data.rs`, fiscal export, `public_queries.rs` `find_note_for_title` | documents from the XML or the stored note | U (a partner without a document simply never matches) | — |
| `crates/fiscal/src/application/gateways/nfe_gateway.rs` `NfeParty.document`, `crates/fiscal/src/enterprise/entities/invoice.rs` `IssuedDraft.recipient_document` | note data | U (stays `Document`, guarded by D5) | — |
| `crates/finance/src/application/ports/partner_directory.rs` `PartnerSummary.document: Option<String>`; contract buyers (#71, ADR 0012), `finance/src/application/usecases/mod.rs` labels, `title/from_fiscal_note.rs`, `title/get.rs` primary accounts, finance documents/receipts | already optional or not the partner's document | U | — |
| Payment accounts, PIX key of kind CPF/CNPJ, holder document (`party/.../payment_account`, `pix_key.rs`) | the account's own fields | U | — |
| CNAB/remittance, boleto issuing | not in the code | U (nothing to guard) | — |
| `crates/staff/src/application/ports/partner_directory.rs` `DirectoryPartner.document: String`, its fake, `staff/.../employee/mod.rs::partner_document()`, `staff/.../time_sheet/mod.rs` | employee's partner document | T → `Option<String>` (HTTP already `Option`) | B3 |
| `crates/weighing` (participant alias `code` → `partner_id`), desktop scale app (`desktop/scale-app`) | no document | U (AC-12a) | — |
| `crates/inventory`, `crates/procurement`, `crates/drying`, `crates/farming`, `crates/tasks`, `crates/notification`, `crates/data_export` | no partner document (company documents only) | U | — |
| `crates/shared_kernel/src/nfe/*` | NF-e parties, not partners | U | — |
| `app/src/adapters/party_partner_details.rs` (`fiscal::PartnerInfo`, `by_documents`) | mapping | T (pass the `Option` through) | B4 (integration) |
| `app/src/adapters/party_partner_directory.rs` (staff `find`: `partner.document.as_str()`; finance `summaries` already `Option`) | mapping | T | B4 |
| `app/src/middleware/assistant_confirmation.rs` (`employee_partner_ids` via `find_employee_partners`) | MCP employee gate | T (critical, D4) | B4 |
| `app/src/router.rs` `AssistantEmployee.document: String` (`GET /assistant/employees`) | sent to MCP | T → `Option<String>` | B4 |
| `backend/openapi.json` (`RegisterPartnerBody.required`, `PartnerData`, `AssistantEmployee`, list params) | generated | regenerate | B4 |
| `mcp/src/catalog.rs`, `generic.rs` (`party_partner_list`/`get`, generated from openapi); `mcp/src/writes.rs` `PARTNERS` (`party_partner_register`/`update` inline openapi body) | tools | T: they follow openapi. The `PARTNERS` description must say that CPF/CNPJ and phone may be left blank and the partner is then "cadastro incompleto", instead of pushing the model to ask for them (AC-24). | B5 |
| `mcp/src/privacy.rs` (`insert` skips null; `is_personal` strips `document`) | privacy | U (test with null) | B5 |
| `mcp/src/enrichers.rs` (phone preview lines) | preview | U; optional line "Cadastro incompleto: faltam …" from `missing_fields` | B5 |
| `lib/api/schema.ts` (`PartnerData`, `RegisterPartnerBody`, `PartnerDraftFieldsData`, `operations["party_partner_list"]`), `lib/records/partners.ts` | generated types and aliases | regenerate; add `incomplete` to `PartnerListParams` | F2 (integration) |
| `components/shared/partner-combobox.tsx:124` `maskDocument(partner.document)` | **the only partner picker**: weighing link, contracts/buyers, titles, freights, purchases, inventory, payroll and others | T (crashes on null today) plus the warning icon with the accessible text "Cadastro incompleto" (AC-17) | F2 |
| `lib/masks.ts` `maskDocument`, `lib/formatters.ts` `documentTypeLabel` | not null-safe | T, or callers avoid them | F2 |
| `components/shared/issue-invoice-dialog.tsx`, `components/shared/invoice-refusal-fix.tsx` | NF-e issue and the `recipient_incomplete` fix link | U (works with D5's reused code) | — |
| `features/party/schemas/partner-schema.ts:77` `documentSchema()` | required | T → `optionalDocumentSchema()` (already exists in `lib/form-schemas.ts`), plus `person_kind` when there is no document (D2) | F1 |
| `features/party/components/partner-form.tsx` (`registerBody`, `updateBody` diff, field label, read-only view) | form | T: send `null` or omit; normalize `""`/`null` in the diff; notice AC-14; banner AC-16 | F1 |
| `features/party/components/partners-page.tsx` (filters, table, mobile rows) | list | badge AC-15, filter "Só incompletos" → `incomplete=true` | F1 |
| `features/party/components/link-farm-dialog.tsx:107` `onlyDigits(partner.document)` | farm link | T (`?? ""`) | F1 |
| `features/staff/api/employees.ts:112` `partner.document.toUpperCase()` | employee lookup by document | T (`?.`) | F3 |
| `features/finance/components/contract-buyers-editor.tsx:94` (picker record typed `document: string`) | #71 buyers | T (widen the type) | F3 |
| Other finance buyer views, staff employee views, tax profiles, payment-account forms, prints (expense report, time sheet), company/user documents | already nullable or not the partner's document | U | — |
| Home counter (AC-26): pattern `features/finance/components/unsigned-contracts-card.tsx`, mounted in `app/(app)/page.tsx` | optional | new card in `features/party`, mounted by integration | F1 + F2 |

## Slices (contract-first, disjoint ownership)

**Contract to freeze first: this ADR's D3 and D4 types.** With them fixed, B1, B2 and B3 build in parallel against fakes. B4 joins them.

| Slice | Owns | Content | Depends on | QA [Security] |
|---|---|---|---|---|
| **B1 backend party + migration** | `backend/crates/party/**` | D1 to D4 and D6; docs `partners.md`, `integration.md`; the user's tests (create without document/phone → incomplete; invalid CPF → 422; duplicate CNPJ → 409; filling both → `incomplete=false`); filter; export; audit with null | DBA review of D6 | **yes**: external input parsing (blank, null, tri-state PATCH, `person_kind`, query bool) and uniqueness |
| **B2 backend fiscal guardrail** | `backend/crates/fiscal/**` | D5: `PartnerInfo.document: Option`; refusal in `prepare()` with the exact message; carrier per QA-4; tolerant readers; tests on issue (no number, no row, no SEFAZ call), preview, retry; NF-e issue after the document is filled works (AC-22) | D3 and D4 types only | **yes**: fiscal emission |
| **B3 backend staff** | `backend/crates/staff/**` | `DirectoryPartner.document: Option<String>` and the fake; no rule change | D4 types | no |
| **B4 backend integration** | `backend/app/**`, `backend/openapi.json`, `Cargo.lock` if needed | adapters (`party_partner_details.rs`, `party_partner_directory.rs`), `assistant_confirmation.rs`, `router.rs` `AssistantEmployee`; regenerate openapi; workspace tests; an app test with one partner without a document, covering the fiscal labels, the employee gate and the company export | B1, B2, B3 approved | no (covered by B1 and B2) |
| **B5 MCP** | `backend/mcp/**` | `PARTNERS` description (AC-24), optional preview line, privacy test with null; embedded openapi from B4 | B4 | **yes**: assistant write input |
| **F1 frontend party** | `frontend/src/features/party/**`, routes `src/app/(app)/parceiros/**` | schema, form notice, badge, filter, banner (with the edit button hidden without `partner:update`, AC-19), `person_kind` field, `link-farm-dialog`, counter card component | F2's `schema.ts`; Traço's layout | no (standard frontend QA) |
| **F2 frontend integration** | `frontend/src/lib/**`, `frontend/src/components/**`, `src/app/(app)/page.tsx` | regenerate `schema.ts`, `records/partners.ts`, `partner-combobox` (null-safe plus icon), null-safe masks, mount the counter | B4 openapi | no |
| **F3 frontend finance + staff touch-ups** | `frontend/src/features/finance/components/contract-buyers-editor.tsx`, `frontend/src/features/staff/api/employees.ts` | type widen and `?.` | F2 | no |

**Order and parallelism.**
1. B1 ∥ B2 ∥ B3.
2. B4.
3. B5 ∥ F2.
4. F1 ∥ F3.
5. A full QA pass.

F1 can start its form and list work against the D3 contract before B4, but merges only after F2 regenerates `schema.ts`.

**Release:** D6's deploy rule (no overlap, no rollback once a NULL exists). B1, B2, B3 and B4 ship together. The frontend can follow, but until F2 ships, the old picker crashes on a partner without a document, so F2 goes in the same release as B1.

## Validation expectations

- B1: `cargo test -p party`, including `sqlx::test` for the migration (up/down guard, CHECK) and a list with a NULL-document row.
- B2: `cargo test -p fiscal`, including issue/preview/retry refusal tests asserting the exact message and that nothing is persisted.
- B4: whole workspace tests, plus the openapi up-to-date check.
- F1, F2, F3: `pnpm test`, `pnpm build`. One e2e test: create without document/phone → badge → banner → complete → badge gone. Picker icon.
- QA Security on B1, B2 and B5.

## Open questions (decisions needed)

- **QA-1 PF/PJ without a document.** The user said "Person type (PF/PJ) stays mandatory", but it does not exist as a field; it is derived from the document.
  - (a) D2: a new `person_kind`, stored and required only when there is no document; always returned.
  - (b) No PF/PJ until the document is filled (`person_kind: null`); simplest, but it contradicts the user's sentence and AC-2.
  - (c) `person_kind NOT NULL` for every partner, with a backfill from the document; this contradicts "no backfill".
  - **Recommendation: (a).**
- **QA-2 Clearing a document that was filled.**
  - (a) Allowed (spec AC-7): `null` or blank in PATCH clears it.
  - (b) Once filled, it can only be changed, never cleared.
  - **Recommendation: (a)**, as the spec says. Issued notes keep their own `recipient_document`, so history is not affected.
- **QA-3 Error code of the guardrail.**
  - (a) Reuse `recipient_incomplete` with the user's exact message; the frontend fix link works as is.
  - (b) A new code `partner_document_missing`.
  - **Recommendation: (a).**
- **QA-4 Carrier (transportador) without a document on the NF-e.**
  - (a) Refuse: "Não é possível emitir NF-e: o transportador {nome} está sem CPF/CNPJ."
  - (b) Issue the note without the carrier's CPF/CNPJ in `transporta`; needs an XML change and the Fiscal specialist's legal confirmation.
  - **Recommendation: (a).**
- **QA-5 The spec's Q-1 list.** In the code, the only document the system emits is the sale NF-e (issue, preview, retry, processing check). Boleto, CNAB, NF-e de entrada/produtor, CT-e and MDF-e do not exist, so the guardrail covers **only the NF-e (buyer and carrier)**. Every later fiscal emitter must call the same check. Prints, reports, previews and #71 buyers never block.
  - Confirm, or name an existing action to add.
  - **Recommendation: confirm.**
- **QA-6 An invalid `incomplete` query value.** The spec (AC-8) says 422 on `incomplete`. Today a bad query value is 400 `bad_request` from the kernel's `ApiQuery` (`party/src/infra/http/mod.rs` test `an_unknown_partner_type_is_a_400`).
  - (a) 400 `bad_request`, consistent with the rest of the API.
  - (b) A custom 422.
  - **Recommendation: (a).** The PO adjusts AC-8.
- **For the PO, aligned with the spec:**
  - Q-2 (duplicates without a document): technically (a) and (b) are both cheap. (b) is a client-side warning using `search` by name and needs no backend change.
  - Q-3 (the company's own partner): the only such link in the code is #61, a farm ↔ its partner record in a cerealista (`company_link.rs`). It already requires the partner's document to equal the farm's, so a partner without a document is refused with the existing `link_partner_not_company`. That matches the PO's recommendation "no", with no new rule.
  - Q-5 (employees): the staff employee form still requires a document (`staff-schemas.ts`), so nothing changes there.
