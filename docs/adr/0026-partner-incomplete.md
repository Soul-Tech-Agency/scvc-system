# ADR 0026: A partner without CPF/CNPJ and without phone (derived "incomplete" flag, fiscal guardrail)

**Status:** **accepted, pending gates** (2026-11-12). Not built.
- The user decided QA-1 to QA-6 (`docs/delivery/decisions.md`, entry "User decision (2026-11-12), #79"): every recommendation accepted, QA-3 adjusted.
- The remaining gates are:
  - the DBA reviews the committed B1 migration before merge;
  - QA Security reviews B1, B2 and B5;
  - the deploy conditions in D6 are met.

**Deltas:**
- **Delta 1 (2026-11-12):** the DBA approved D6 with changes (folded in), and D4 gained decode notes.
- **Delta 2 (2026-11-12):** the user's decisions are applied. D5 now has messages that name the role, the new code `carrier_incomplete`, and a check of past invoices. The QA-1 (b) variant is removed. Q-2 (b) has an owner. The slice briefs are added.
- **Delta 3 (2026-11-12):** the carrier check moves next to the buyer check, as built in B2 (`build/be-79-b2-fiscal` @ 7a0fb17c), instead of the freight branch. D5 states the full order of refusals and the older `recipient_incomplete` messages. The B2 and B4 briefs are updated, and B4 gains the integration notes of the B2 and B3 reports.
- **Delta 4 (2026-11-12):** ruling on ARQ-1 (design `build/design-79-partner-incomplete` @ 3341e661, AC-19b). F2's `carrier_incomplete` case may link to the carrier, which the frontend finds with `GET /freights?ticket_id={sale.ticket_id}&per_page=1`. This is the same freight `prepare()` uses (verified at `build/be-79-b2-fiscal` @ 7a0fb17c). No backend or contract change. Only the F2 brief changes.
- **Delta 5 (2026-11-12):** fixes a contract defect found at `build/be-79-b4-app` @ 82d9c92e. B1's party enum was registered as the OpenAPI schema `PersonKindData`, a name the tasks module already uses (`member|employee`). Utoipa kept only the party definition, so the tasks endpoints were documented with the wrong values. The party schema is renamed to **`PartnerPersonKindData`**, and the tasks schema keeps its name. B4 must now run the existing schema-collision guard before committing `openapi.json`. See "OpenAPI schema names" in D3.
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

### D2. Person type (PF/PJ): a new `person_kind`, stored only when it cannot be derived (QA-1 (a), decided)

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

**OpenAPI schema names (Delta 5):**
- The party enum for `person_kind` is the schema **`PartnerPersonKindData`** (`"individual" | "company"`). It is referenced by `PartnerData.person_kind`, `RegisterPartnerBody.person_kind` and `UpdatePartnerBody.person_kind`.
  - Only the Rust type or its `#[schema(as = …)]` changes, and the wire values are unchanged. The JSON never carries the schema name, so runtime behavior is the same.
- **`PersonKindData` stays the tasks schema** (`"member" | "employee"`). It is used by `PersonRefBody`, `PickablePersonData`, `ResponsibleData`, `ResponsibleFiguresData` and the `GET /tasks` query parameter `responsible_kind`. After regeneration, `openapi.json` must show it exactly as at 07001523.
- `MissingFieldData` (`"document" | "phone"`) is new and does not collide with any name at 07001523. It keeps its name.
- **Naming rule for new schemas** (all slices): a new `ToSchema` type takes its module's resource prefix (`Partner…Data` in party). A generic name such as `PersonKindData`, `KindData` or `StatusData` is likely to be taken already, because every module's components share one namespace in the merged document.
- **Guard (B4 and any slice that regenerates `openapi.json`):**
  - How the document is assembled: `backend/app/src/openapi.rs` `spec()` starts from the app `ApiDoc` and calls `merge` for each module's `ApiDoc` (`module_docs()`, party first). Utoipa's `merge` keeps the schema that is **already there** when a name repeats. So a collision silently loses the later module's definition, here the tasks one, and generation never fails.
  - The guard **already exists**: `openapi::tests::no_two_modules_define_different_schemas_under_one_name` (added in 34ae20af for the farming collision). It walks the app doc and every module doc **before** merging and fails when one name carries two different serialized schemas. It is the right design, and no second guard is added. At 82d9c92e it **fails** with `schema name collisions: ["PersonKindData (documents 1 and 9)"]` (party vs tasks), while `the_committed_spec_is_up_to_date` passes. So the spec was committed with the guard red.
  - **Rule:** `cargo test -p app` (at least its `openapi::tests`) runs **and passes** before `cargo run -p app -- export-openapi` output is committed. A failure of the collision test is fixed by renaming the newer type, never by editing `openapi.json`. B4's report lists that test by name with its result.
  - **Known limit (accepted):** the guard compares modules. Two types with one name inside the **same** module are already collapsed in that module's own components, so the guard cannot see them. Within a module, the module's reviewer catches this. Nothing is added for it now.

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
- **Errors** (QA-3 as adjusted by the user, Delta 2). Both are 422 `DomainError::Rule`. `{nome}` is the partner's name as registered.

| Who has no document | Code | Message (exact) |
|---|---|---|
| Recipient (the sale's buyer) | `recipient_incomplete` (existing) | **"Não é possível emitir NF-e: o destinatário {nome} está sem CPF/CNPJ."** |
| Carrier (the freight's `carrier_id`, when the partner exists) | **`carrier_incomplete`** (new) | **"Não é possível emitir NF-e: o transportador {nome} está sem CPF/CNPJ."** |

- **Why a new code (the user delegated the choice):** a new code is the smaller and safer contract change.
  - The error envelope (`shared_kernel::http::ErrorDetail`: `code`, `message`, optional `field` and `reason`) needs no change.
  - The frontend's fix (`components/shared/invoice-refusal-fix.tsx`) receives only `(code, message)` and sends `recipient_incomplete` to the **buyer's** page.
  - Reusing `recipient_incomplete` for the carrier would point an unchanged screen to the wrong partner. Reusing it safely would need a new role attribute **and** a change to the fix signature.
  - With `carrier_incomplete`, an unchanged screen falls to `default` and shows only the message, which is safe.
- **What each slice adds:**
  - **B2:** adds `carrier_incomplete` to the OpenAPI descriptions of issue, preview and retry.
  - **F2:** adds a `carrier_incomplete` case. The line "Peça a quem cadastra parceiros para completar o CPF/CNPJ do transportador." is the default. When the carrier can be found (Delta 4, below), the case links to the carrier's page instead.
- **The carrier link (Delta 4, ARQ-1).** The error stays `(code, message)`. The frontend finds the carrier itself:
  - **Lookup:** `GET /freights?ticket_id={sale.ticket_id}&per_page=1`. Send no other filter (`from`, `to`, `carrier_id`, `company_pays`) and keep the default order. Then read `items[0].carrier_id` and `carrier_name`.
  - **Why it is the same freight:** `prepare()` takes `sale.freight` from finance's sale summary (`finance/.../database/queries.rs`). That query is `DISTINCT ON (ticket_id) … WHERE company_id = $1 AND ticket_id = ANY($2) AND deleted_at IS NULL ORDER BY ticket_id, created_at DESC, id DESC`. `GET /freights` (`freight_repository.rs`) applies the same company, the same not-removed rule and the same ticket filter, ordered `created_at DESC, id DESC`. So its first item is the freight `prepare()` checked.
  - **A ticket can have more than one freight.** No unique key exists, only `freights_ticket_idx`. The rule is "the newest freight not removed", not "the only one". The design spec's "one non-removed freight per ticket" is wrong, but `per_page=1` with the default order is correct.
  - **Show the link only** when the user has `partner:update` (as in the design), the sale has a `ticket_id`, the user has `freight:read`, and the lookup returns 2xx with an item. In every other case, show the default line, never a guessed link. Never fall back to the buyer.
  - **A freight can change after the refusal.** If it is edited or removed before the lookup, the link goes to the carrier that the next attempt will check. That is the right partner to fix. The label uses the `carrier_name` from the lookup, so the link and its label always name the same partner.
  - **Company isolation:** `GET /freights` is scoped to the active company and needs `freight:read`. The partner page keeps its own `partner:read` check. So the client only ever sees an id the caller could already read.
  - **Rejected, (b) carrier id in `ErrorDetail`:** issue, preview and retry need only `invoice:create` or `invoice:update`. Putting the id in the error would show a partner id to a user who has neither `freight:read` nor `partner:read`. It would also misuse `field`/`reason`, which name a request field and a validation reason. And it would reopen B2 (or move work into B4) while B2's gates run. Option (b) also gains nothing for `recipient_incomplete`, because the sale's `buyer_id` is already in the client.
  - **Rejected, (c) no link:** it drops AC-19b, and the safe lookup above already exists.
- **Carrier check placement (Delta 3):** right after the buyer check, before the buyer's address and state-registration checks, `derived_key`, `ensure_defaults` and the freight branch.
  - `prepare()` loads the buyer and the freight's `carrier_id` (only when the sale has freight, the same condition as the freight branch) in one `details()` call.
  - When the carrier partner is found and `document` is `None`, `prepare()` refuses. The freight branch then only maps the already-checked carrier.
  - `NfeCarrier.document` stays `Document`, and the XML is unchanged. A carrier that is not found keeps today's behavior (no `transporta` identity).
  - **Why not the freight branch:** the freight branch runs after the tax-rule choice, which may call `ensure_defaults` (a write). Checking both documents first refuses before any write and keeps every document refusal in one place for future issuers.
  - **Consequence:** when the carrier has no document **and** a later check also fails (buyer address or state registration, product, NCM, tax rule or profile), the carrier's error is shown first. Each error is still fixed one at a time, and no state differs.
- **Order inside `prepare()`:** (1) no buyer or buyer not found; (2) buyer without document; (3) carrier without document; (4) buyer address and state registration; (5) product, tax rule and profile; (6) freight mapping. So when both documents are missing, the buyer's message is shown. The B2 tests fix (2) before (3) and (2) before (4).
- **Older `recipient_incomplete` messages are unchanged:** "O cadastro do cliente está incompleto: …" still covers no buyer, buyer not found, no address and an unreadable state registration. They all point to the buyer, so the frontend's route for `recipient_incomplete` stays correct. Clients show the server's `message` as given and never parse it.
- **The number:** `issue` only peeks (`profile.next_number()`) before `prepare()` and reserves (`issued_number()`) after it, so a refusal consumes no number (verified in `issue.rs`).

#### Past invoices are not affected by clearing a document (QA-2 condition, verified in code at 07001523)

**Stored snapshot:**
- `IssuedDraft.recipient_document` and `issuer_document` are persisted in `fiscal` (`recipient_document TEXT` in `20261015140000_create_fiscal_tables.up.sql`, written by `note_writes.rs` and `invoice_repository.rs`).
- The signed or authorized XML is stored as a file (`FileKind::SignedXml`).

| Path | Re-reads the partner's current document? | Verdict |
|---|---|---|
| DANFE reprint (`infra/gateways/danfe/data.rs`) | no: reads the stored XML | U |
| Download (`invoice/download.rs`, `file_content.rs`) | no: stored files and stored documents | U |
| Invoice detail (`invoice/detail.rs`, `partner_draft.rs`) | no: matches a partner **from** the note's stored document | U |
| Invoice get and list labels (`invoice/get.rs`, `invoice/mod.rs` `partners(...)`) | reads the buyer's **name** only, through `details()` | T (D4 makes it tolerate `None`) |
| Fiscal export (`infra/database/export/mod.rs`) | no: stored `recipient_document` | U |
| Cancel (`invoice/cancel.rs`) | no: works on the stored note | U |
| Finance title from a note (`public_queries.rs::find_note_for_title`, `finance/.../title/from_fiscal_note.rs`) | no: stored `counterpart_document`, then `partner_id` and names | U |
| `check_processing` with an access key and a signed XML | no: queries or re-sends the **stored** signed XML | U |
| `check_processing` without an access key or signed XML (numbered, never signed or sent) | **yes**: calls `prepare()` again | **R** |
| `retry` of a **rejected** note (not authorized) | **yes**: calls `prepare()` again | **R** |

- **`check_processing`, R row:** no authorized XML exists yet. The job logs a warning, counts the note as `failed`, and leaves it unchanged for the next run, as it does today when an address was removed. Filling the document resolves it. B2 adds a test for this.
- **`retry`, R row:** the member sees D5's message. This is correct, since the note was never authorized.

**Conclusion:** no authorized note is ever rebuilt from the partner's current data. The user's condition holds.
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
| `crates/fiscal/src/application/usecases/invoice/issuing.rs` carrier → `NfeCarrier.document` → `nfe_xml.rs` `transporta` | NF-e carrier | **R** (QA-4 decided; `carrier_incomplete`) | B2 |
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

## Decisions taken (user, 2026-11-12; `docs/delivery/decisions.md`)

| # | Decision |
|---|---|
| QA-1 | (a) a new `person_kind`, required only when there is no document, always returned (D2, D6). Rejected: (b) and (c). |
| QA-2 | (a) a filled document may be cleared, and the partner becomes incomplete again. The user's condition (past invoices unaffected) is verified in D5, "Past invoices". |
| QA-3 | Messages name the role ("o destinatário" / "o transportador"). The code was left to the Architect: `recipient_incomplete` for the recipient and the new `carrier_incomplete` for the carrier (D5). Rejected: the generic "o parceiro {nome}". |
| QA-4 | (a) refuse when the carrier has no CPF/CNPJ. |
| QA-5 | The guardrail covers only NF-e issuance (recipient and carrier). Prints, reports, previews and #71 buyers never block. Every future issuer reuses it. |
| QA-6 | (a) 400 `bad_request` for an invalid `incomplete` value (the PO adjusts AC-8). |
| Q-2 (PO) | (b) a non-blocking warning, "Já existe um parceiro com este nome. Continuar?" (see below). |
| Q-5 (PO) | Every partner type may lack a document. The staff employee form keeps requiring it. |
| Q-6 (PO) | No periodic reminder. |

**Q-2 (b), the duplicate-name warning: client-side only, no contract change, owned by F1.**
- **Trigger:** on the partner form's save when the document is empty. F1 then calls the existing `GET /partners?search=<name>&per_page=100` and compares each item's name with the typed one, after lowercasing, removing accents and collapsing spaces (the frontend's approximation of the kernel's `normalize_for_search`).
- **On a match:** F1 asks "Já existe um parceiro com este nome. Continuar?" before sending.
- **Accepted limits:**
  - `search` is a *contains* match on the normalized name, paged newest first, so a match beyond the first 100 results can be missed.
  - The frontend normalization can differ from the kernel's on punctuation.
  - Both only cost a missed warning, never a wrong block.
- **Out of scope:** no backend uniqueness, and no warning in the MCP tools (the user asked for the form).
- **When it would need a contract:** an exact-name lookup endpoint. Not needed now.

**Deploy conditions accepted by the user** (for DevOps and the Maestro):
- no overlap of old and new API instances (procedure and EasyPanel service checks to be given to the user);
- a database backup right before the deploy;
- the deploy outside office hours;
- a post-deploy smoke checklist run by the user;
- no deploy by the team.

## Slice briefs (inputs; B1, B2, B3 may start now)

Every slice:
- branches from `build/first-round` @ 07001523 (or the integration head when the Maestro says);
- reads this ADR (D1 to D7 and the decisions above), the spec `docs/product/features/partner-incomplete.md` (`po/partner-incomplete`), and its module's `CLAUDE.md` and topic docs;
- does not push.

**B1, backend party and migration.**
- **Owns:** `backend/crates/party/**`.
- **Builds:**
  - D1 (`Option<Document>`, blank → `None`, `missing_fields`/`incomplete` on the entity).
  - D2 (`person_kind`: required only without a document, "Informe se é pessoa física ou jurídica."; must agree with the document, "O CPF/CNPJ não corresponde ao tipo de pessoa." on `document`; always returned; the effective kind is stored on every write).
  - D3 (register/update bodies, tri-state PATCH `document`, `PartnerData` with `document|null`, `person_kind`, `incomplete`, `missing_fields`, list `incomplete` filter with the phone half reading `p.phone = ''`).
  - **Delta 5:** the `person_kind` enum is registered under the schema name `PartnerPersonKindData`, never `PersonKindData` (that name belongs to tasks).
  - D4 (the three queries plus the export, as the decode rules say).
  - D6 (migration `20261112100000_make_partner_document_optional`, exactly as written).
  - `company_link.rs:46` compares with `Some(farm.document())`.
  - Docs: `partners.md` (the document is optional, AC-48's sentence superseded, the incomplete rule, the filter) and `integration.md` (the query types).
- **Tests:**
  - the user's five tests;
  - the 8 migration tests in D6;
  - one NULL-row test per query;
  - an audit record with `document: null`;
  - a company export with an empty cell;
  - the #61 link refused for a partner without a document;
  - `incomplete=foo` → 400.
- **Shared changes to request:** none (openapi is regenerated in B4).
- **Gates:** the DBA reviews the migration, then QA Security.

**B2, backend fiscal guardrail.**
- **Owns:** `backend/crates/fiscal/**`.
- **Builds:**
  - `PartnerInfo.document: Option<Document>` (`PartnerRef` unchanged).
  - In `prepare()`, the buyer check right after loading, before the address check and before `derived_key`, giving `recipient_incomplete` with the exact message.
  - The carrier check right after the buyer check (one `details()` call for both), giving `carrier_incomplete` with the exact message (Delta 3).
  - Tolerant readers: labels, partner tax profiles, `derived_key`.
  - The OpenAPI descriptions list `carrier_incomplete`.
  - Fiscal docs: the guardrail, a rule that every future issuer reuses it, and the two codes.
- **Tests:**
  - **issue:** refused for the recipient and for the carrier, asserting the exact message, no number consumed, no invoice row and no gateway call;
  - **preview:** refused;
  - **retry of a rejected note:** refused;
  - **`check_processing` without a signed XML:** the note is left unchanged and counted as failed;
  - **after the document is filled:** the note is issued (AC-22);
  - **past invoices:** an authorized note's get, download and DANFE are unaffected after the partner's document is cleared;
  - **both missing:** the buyer's error comes first.
- **Gate:** QA Security.

**B3, backend staff.**
- **Owns:** `backend/crates/staff/**`.
- **Builds:** `DirectoryPartner.document: Option<String>` and its fake, `employee/mod.rs::partner_document()` and the `time_sheet` header made tolerant. There is no rule change; the employee form keeps requiring a document.
- **Tests:** an employee whose partner has no document reads with `partner_document: null`.

**B4, backend integration** (after B1, B2 and B3 are approved).
- **Owns:** `backend/app/**`, `backend/openapi.json`.
- **Builds:**
  - **Integration first (Delta 3):** merge the approved B1, B2 and B3 heads into one integration branch before any `app` change. `app` does not compile with B2 or B3 alone against base `party` (the adapters map `party`'s document into the new `Option` fields), so gates on B2 and B3 run per crate (`-p fiscal`, `-p staff`) and the workspace build is B4's.
  - the adapters:
    - `party_partner_details.rs`: `details()` and `by_documents()` pass the `Option` through; the adapter tests that read `document.as_str()` or compare it with a `Document` are updated;
    - `party_partner_directory.rs` (staff `find`): `document: partner.document.map(|d| d.as_str().to_string())`, and a partner without a document is **kept** in the map (never dropped by the `filter_map`), so the employee reads with `partner_document: null` (B3 report);
  - `assistant_confirmation.rs`;
  - `router.rs` `AssistantEmployee.document: Option<String>`;
  - **Delta 5:** before regenerating, B1's rename to `PartnerPersonKindData` is merged. After regenerating, the diff against 07001523 shows `PersonKindData` unchanged (`member|employee`) and `PartnerPersonKindData` new, and `openapi::tests::no_two_modules_define_different_schemas_under_one_name` passes;
  - openapi regenerated; it must list `carrier_incomplete` and the no-document `recipient_incomplete` in the issue, preview and retry 422 descriptions (B2 report);
  - the `staff_employee_directory.rs` test insert writes a document or sets `person_kind`.
- **Tests:**
  - the whole workspace **including the DB-backed suites** of `party`, `fiscal`, `staff` and `app` (B3 could not run its 34 sqlx tests and its HTTP integration tests). The B4 worktree needs a Postgres port in `env.sh`/`pgw.sh` (shared file: requested from DevOps through the Maestro before B4 starts). No test is skipped for a missing `DATABASE_URL`;
  - the openapi up-to-date check;
  - an app test with one NULL-document partner covering the fiscal labels, the MCP employee gate and the company export;
  - through the real adapters: an employee whose partner has no document reads with `partner_document: null`, and the invoice **preview** of a sale whose buyer has no document returns 422 `recipient_incomplete` with D5's exact message (proves `None` reaches the guardrail; nothing is written).

**B5, MCP** (after B4).
- **Owns:** `backend/mcp/**`.
- **Builds:** the `PARTNERS` description (CPF/CNPJ and phone may be blank, and the partner is then "cadastro incompleto"; ask for `person_kind` when there is no document), an optional preview line built from `missing_fields`, and a privacy test with a null document.
- **Gate:** QA Security.

**F2, frontend integration** (after B4).
- **Owns:** `frontend/src/lib/**`, `frontend/src/components/**`, `src/app/(app)/page.tsx`.
- **Builds:**
  - `schema.ts` regenerated, and `records/partners.ts` gains `incomplete`;
  - `partner-combobox.tsx`: null-safe, with the warning icon and the accessible text "Cadastro incompleto";
  - null-safe `maskDocument`/`documentTypeLabel`;
  - the `carrier_incomplete` case in `invoice-refusal-fix.tsx`. **Delta 4:** the link to `/parceiros/{carrier_id}` comes from the D5 lookup (`GET /freights?ticket_id=…&per_page=1`, no other filter). It shows only with `partner:update`, a sale `ticket_id`, `freight:read` and a 2xx response with an item; otherwise the default line. Pass the sale's `ticket_id` to the component without parsing `message`. **Tests:** the link appears from the first item; the line shows with no `ticket_id`, without `freight:read`, on an empty list and on an error; never the buyer's page;
  - the counter mounted.

**F1, frontend party** (after F2's `schema.ts`, with Traço's layout).
- **Owns:** `frontend/src/features/party/**`, `/parceiros` routes.
- **Builds:**
  - the schema, with `optionalDocumentSchema` and `person_kind` required when there is no document;
  - the AC-14 notice, the badge and the "Só incompletos" filter, and the banner with AC-19;
  - `link-farm-dialog.tsx` null-safe;
  - the counter card;
  - the **Q-2 (b) duplicate-name warning**.

**F3, frontend touch-ups** (after F2).
- **Owns:** `features/finance/components/contract-buyers-editor.tsx`, `features/staff/api/employees.ts`.
- **Builds:** the type widening and `?.`.
