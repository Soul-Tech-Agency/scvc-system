# ADR 0016: Document attachments on payables, receivables and settlements (`finance` documents)

**Status:** Accepted (2026-11-05, user, on condition that every point below is in the ADR; none is missing), not built. The Database Architect approved it with conditions, applied in Amendment 3, and re-checks them at the S1, S2 and S6 gates. The security review of ADR 0018 binds it through Amendment 5.

**User approval traceability (2026-11-05):**

| # | Point | Where |
|---|---|---|
| 1 | Account documents and settlement receipts, N:N links | Decision 1; Decision 2 (`document_links`, the type-vs-target CHECK); Decision 4 "Upload and attach", "Unlink"; API sketch (`POST /documents` with `links`, `POST /documents/{id}/links`) |
| 2 | Required type and structured fields; NF-e XML auto-filled | Decision 2 (`doc_type NOT NULL`, satellites, field rules); Decision 6 (the kernel reader fills the NF fields); Amendments 4 and 5 (`read_verified`, confirm-to-keep) |
| 3 | Indicators derived from all sources, Folha-restricted documents included | Decision 3 (sources, including fiscal notes and `titles.fiscal_invoice_id`); Decision 9 "Indicators always see every document"; Amendment 3 H1 (counting links), M4 (set views), M7 (sticky restriction) |
| 4 | One note record across attachments and "Importar notas" | Decision 6 (the key identifies the note, `fiscal_invoice_id`, `FiscalNoteChanged`); Amendment 4 (shared interface and ports); Amendment 5 M8 (conflicting content, upgrade) |
| 5 | Access only when logged in, no signed links | Decision 5 (viewing, "No pre-signed URLs", user D-3); Amendment 5 M2 (byte-route headers) |
| 6 | Standardized download name plus stored original name, also for signed contracts (new uploads only) | Decision 5 "File names"; Decision 2 (`original_name`, `original_name_search`); Decision 14 (shared `OriginalName`, contract attachments with no backfill); Amendment 3 L1, L11 |
| 7 | HEIC → JPEG without location, capture date kept | Decision 5 "HEIC"; Decision 2 (`captured_at`); Amendment 3 L2 |
| 8 | Company deletion only after the .zip download; reminders at 7/30/60 days; platform-owner notice at 90 days | Decision 10 "Purge gated on download"; Decision 13 (blocked state, reminder job, `PLATFORM_OWNER_EMAIL` notice while #23 is parked, operator commands); Amendment 3 M6 (durable evidence in `data_export`) |
**Amendment 1 (2026-11-05):** folds in the user's answers D-1..D-6 (all "a", with notes; see [decisions](../delivery/decisions.md), "attachments ADR 0016 D-1..D-6"). It changes the following:
- the barter link on compensated accounts (Decision 3);
- the purge gated on a recorded download (Decision 10);
- no signed links, confirmed (Decision 5);
- the original file name stored and searchable (Decisions 2, 5, 7, 11);
- the HEIC conversion keeping the capture date (Decision 5);
- the existing export (Decision 10);
- the final payroll names `is_payroll` / `PAYROLL_READ` (Decision 9).

**Amendment 2 (2026-11-05):** folds in the user's follow-ups ("1a 2b", [decisions](../delivery/decisions.md), "ADR 0016 Amendment 1 follow-ups") and the design's API needs (`build/design-attachments` @ 8b30180f, section 12). It changes the following:
- the blocked company while the deletion .zip waits for a download, with reminders and the platform-owner notice (Decision 13);
- the original file name in the shared attachment layer, also for signed contracts (Decision 14);
- a single `POST /documents` with many targets;
- XML preview and duplicate checks before saving;
- `Idempotency-Key`;
- `net` per settlement;
- payroll flags for the frontend;
- indicator and filter names aligned with the design (Decision 3, API);
- the user's stock invariant: documents never move stock (Decision 6).

**Amendment 3 (2026-11-05):** applies the Database Architect's review of 6be57436 (`inbox/reports/dba-review-adr-0016.md`, approved with conditions):
- H1 visible vs counting links;
- H2 purge-job locking and ordering;
- M1–M7 as design rules;
- L1–L11 adopted.

The binding text is the section [Amendment 3: database rules](#amendment-3-database-rules), and the statements it replaces are corrected in place. The DBA re-checks H1, H2 and M1–M7 at the S1, S2 and S6 gates.

**Amendment 4 (2026-11-05):** aligns this ADR with ADR 0018, invoice import (`build/arch-invoice-import` @ 35520d63, report `inbox/reports/arch-invoice-import.md`, "Changes proposed to ADR 0016"). It adopts all six changes and the shared Rust interface without divergence:
- a confirm-to-keep signature policy, with a `signature` column and a real verdict in `xml-preview`;
- a verifier built from `rsa`, `x509-cert`, `sha1` and `sha2` with its own C14N and caller-supplied `TrustAnchors`;
- separate bytes in each module, so "finance points at fiscal's object" is dropped;
- `FiscalNoteChanged.operation = 'title'`, and `titles.fiscal_invoice_id` counting for "sem nota fiscal";
- `shared_kernel::retention::FISCAL_DOCUMENT_YEARS`;
- S0 split into S0a, S0b and S0c.

The binding text is in [Amendment 4: shared interface with ADR 0018](#amendment-4-shared-interface-with-adr-0018), and the affected statements are corrected in place.

**Amendment 5 (2026-11-05):** applies the QA [Security] review of ADR 0018, section "Interaction with ADR 0016" (`inbox/reports/sec-review-adr-0018.md`):
- H1: `valid_unchained` is not verified;
- one shared `read_verified`;
- M2: headers on the byte routes;
- M8: conflicting content and the upgrade to a verified XML.

The binding text is in [Amendment 5: security rules](#amendment-5-security-rules), with the corrections made in place.

**Amendment 6 (2026-11-05, compliance correction, the user's approval stands):** under NT Conjunta 2025.001, the access key carries the alphanumeric CNPJ.
- Every access-key CHECK (`document_invoices.access_key`, `document_receipts.nfce_access_key`) and the `AccessKey` value object use `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`, with mod-11 over 43 characters valued at ASCII−48.
- CPF/CNPJ fields accept the alphanumeric CNPJ through the kernel `Document`.
- The `finance.fiscal_notes.access_key` projection has no CHECK and copies fiscal's value. Fiscal's own `invoices` CHECK is ADR 0018's.
- S0a (`build/be-attach-s0a`) implements this in `AccessKey`.
**Spec:** [document-attachments](../product/features/document-attachments.md) (PO, `build/po-payment-receipts` @ 0cd9cbc0), from the user's brief `inbox/specs/user-attachments-spec-2026-11-05.md`.
**User decisions:** [decisions](../delivery/decisions.md), 2026-11-05 "document attachments Q-1..Q-6".
**Related:** [finance contract attachments](../../backend/crates/finance/docs/contract-attachments.md) (#68 slice 6, the pattern reused here), [kernel file storage](../../backend/crates/shared_kernel/docs/file-storage.md), [titles and settlements](../../backend/crates/finance/docs/titles-and-settlements.md), [company-data-export](../product/features/company-data-export.md), [invoice-import](../product/features/invoice-import.md) (`build/po-invoice-import` @ c0cc6887), ADR 0001/0004/0005 (assistant), ADR 0003 (offsets), ADR 0015 (scheduled salary), payroll ADR in progress (`build/arch-payroll`).
**Exploration report:** `inbox/reports/arch-attachments-exploration.md`, outside the repository.

## Context

The user wants typed, structured documents attached to finance titles (contas a pagar/receber) and to settlements (baixas). The documents must support derived indicators and list filters. This ADR uses these finance terms: a title is an account, a settlement is a baixa, and a settlement is "removed" when it is reversed (estorno).

What exists today, which this design keeps and reuses:

- **Titles, installments and settlements.**
  - The tables are `finance.titles`, `finance.installments` and `finance.settlements`.
  - A reversal sets `settlements.deleted_at` and also removes the settlement's transaction. No row is ever deleted.
  - A barter offset settlement (`kind = 'offset'`) has no account and no money movement.
  - Receivables are settled exactly like payables.
- **Files.**
  - The kernel `FileStorage` (S3-compatible, private, RustFS in production) is the only file store. Keys have the form `<module>/<company_id>/<file_id>`.
  - Files are viewed only through the API, behind the session. There are no pre-signed links.
  - The file type is read from the bytes (`MediaType::sniff_for` with a per-consumer `MediaPolicy`), and the SHA-256 is computed while the file is stored.
  - Contract attachments never store the original file name (their decision D-1). For documents, the user decided to store it (Amendment 1, D-4); contract attachments are unchanged.
  - A finance contract attachment follows this pattern: 10 per contract, PDF up to 20 MB, photo up to 10 MB.
- **Isolation.** Company isolation is done by `company_id` in every query. Postgres RLS is not used anywhere.
- **Export.** The company export is asynchronous, but it exists only as part of the company purge. It is a .zip of CSVs plus stored files, and the requester is notified by e-mail and WhatsApp.
- **Audit.** Audit records are `ActionPerformed`, written through the outbox in the same transaction as the change. They are append-only by convention.
- **Jobs.** Jobs run in `app` under advisory locks.
- **Fiscal.**
  - `fiscal` parses received NF-e and CT-e XML (`received_xml::read`, roxmltree, depth guard of 64 and DOCTYPE refused, 1 MB) and validates access keys (`AccessKey`, mod-11).
  - It keeps received XML and PDF files as BYTEA in `fiscal.invoice_files`.
  - It publishes no events about notes.

## Decision drivers

1. Derive, don't store. Indicators must be fast as list filters over paged titles.
2. Reuse the kernel storage, media sniffing, limits, upload middleware, export and purge. Do not add a parallel mechanism.
3. Keep the module boundary rules: no cross-module JOIN and no cross-module FK. Changes go through events and reads go through ports.
4. Keep one NF-e XML parser and one note record per access key, shared with invoice-import (user Q-4).
5. Append-only facts: links and removals are rows with timestamps plus audit records, never silent deletes.
6. Legal retention (user Q-1), and the payroll visibility exception (user Q-6).

## Decision 1: bounded context

**`finance` owns the documents**, as a new topic `documents` inside the crate. There is no new crate.

- The targets (titles, settlements) are finance aggregates. The indicators ("sem comprovante", "divergência") join settlements and links, and the list filters run inside `GET /titles`. A separate crate could not join finance tables (boundary rule 3), so every filter would need a port round-trip over unpaged data.
- The permissions involved (`title:*`, `settlement:*`) are finance's.
- Contract attachments (`finance.contract_attachments`) stay untouched. Converging them into `documents` later (type Contrato linked to a contract) is possible with expand/contract, but it is out of scope.
- The NF-e parser and the `AccessKey` value object move to `shared_kernel` (see Decision 6). `fiscal` remains the owner of the note record (`fiscal.invoices`).

## Decision 2: schema (schema `finance`, one additive migration)

All tables follow these rules:
- They carry `company_id UUID NOT NULL` and are always filtered by `actor.company_id()`.
- Ids are UUID v7, money is BIGINT cents, and times are TIMESTAMPTZ.
- Only one FK target lies outside these tables, and it is in the same module: `finance.titles` and `finance.settlements`.

### `finance.documents`: the document (identity, type, lifecycle)

| Column | Type | Rule |
|---|---|---|
| id | UUID PK | |
| company_id | UUID NOT NULL | |
| doc_type | TEXT NOT NULL | `CHECK IN ('nota_fiscal','boleto','cupom','contrato','pedido','comprovante','recibo','outro')`; immutable after creation |
| created_by | UUID NOT NULL | |
| created_at | TIMESTAMPTZ NOT NULL | |
| purged_at | TIMESTAMPTZ NULL | set when the files are physically purged; the row is kept as a tombstone, its satellite deleted |

- `UNIQUE (id, company_id, doc_type)` is the target of the composite FKs below (Amendment 3, M3: every child FK includes `company_id`).
- `version BIGINT NOT NULL DEFAULT 0` (optimistic lock, bumped on field edits and replaces) and `updated_at TIMESTAMPTZ NOT NULL` (Amendment 3, L9).
- Index `(company_id, created_at DESC, id DESC)`.
- "Removed from the UI" is **derived**, not stored: a document with no **visible** link (Amendment 3, H1) is hidden.

### `finance.document_versions`: one row per stored file (replace keeps prior versions)

| Column | Type | Rule |
|---|---|---|
| id | UUID PK | also names the object: `finance/<company_id>/<version_id>` (and `.preview` for a photo) |
| company_id | UUID NOT NULL | |
| document_id | UUID NOT NULL FK → documents | |
| number | SMALLINT NOT NULL | 1, 2, 3...; `UNIQUE (document_id, number)` |
| media | TEXT NOT NULL | `CHECK IN ('photo','pdf','xml')` |
| content_type | TEXT NOT NULL | `CHECK` tied to `media`: photo `image/jpeg`/`image/png`; pdf `application/pdf`; xml `application/xml` |
| size_bytes | BIGINT NOT NULL | `> 0` |
| sha256 | TEXT NOT NULL | `~ '^[0-9a-f]{64}$'` |
| uploaded_by / uploaded_at | UUID / TIMESTAMPTZ NOT NULL | |
| original_name | TEXT NULL | the name the user's file had (D-4), visible and searchable metadata; see "Original file name" in Decision 5; `CHECK (char_length(original_name) BETWEEN 1 AND 255)`; set to `NULL` when the version is purged |
| captured_at | TIMESTAMPTZ NULL | a photo's capture time (EXIF `DateTimeOriginal`), sent by the device (D-5); `NULL` for PDF/XML or when absent |
| superseded_by / superseded_at | UUID / TIMESTAMPTZ NULL | set together (`CHECK`) when replaced |
| purged_at | TIMESTAMPTZ NULL | |

- `UNIQUE (document_id) WHERE superseded_at IS NULL`, so a document has exactly one current version.
- Index `(company_id, sha256) WHERE superseded_at IS NULL AND purged_at IS NULL`, for the duplicate warning.
- Search on `original_name` (Amendment 3, L1, following party's `partners.normalized_name` pattern):
  - `document_versions.original_name_search TEXT NULL` is computed by the app, never by SQL. It uses the kernel normalizer, which is party's `NormalizedName` rule (NFD, lowercase, combining marks removed, alphanumerics and spaces kept, spaces collapsed), moved to `shared_kernel::text::normalize_for_search` with party delegating to it unchanged. Before normalizing, `.`, `_` and `-` become spaces, so "nota_123.pdf" is found by "nota 123".
  - `CHECK ((original_name IS NULL) = (original_name_search IS NULL))`.
  - `GET /documents?q=` normalizes `q` the same way and matches `original_name_search LIKE '%' || $q || '%'`. No escaping is needed, because the normalized text has no `%` or `_`. The match is case- and accent-insensitive, with no extension.
  - The search covers **current versions only**. It has no index: about 10⁴ current versions per company are reached through `documents (company_id, created_at)`.
- The same `finance/<company_id>/` folder as contract attachments, so the existing company purge `delete_prefix` already covers it.

### `finance.document_links`: the many-to-many junction

| Column | Type | Rule |
|---|---|---|
| id | UUID PK | |
| company_id | UUID NOT NULL | |
| document_id, doc_type | UUID, TEXT NOT NULL | composite FK `(document_id, doc_type)` → `documents (id, doc_type)` |
| target | TEXT NOT NULL | `CHECK IN ('title','settlement')` |
| title_id | UUID NULL FK → finance.titles | |
| settlement_id | UUID NULL FK → finance.settlements | |
| linked_by / linked_at | NOT NULL | |
| unlinked_by / unlinked_at | NULL | set together (`CHECK`) |

CHECKs:
- `(target = 'title' AND title_id IS NOT NULL AND settlement_id IS NULL) OR (target = 'settlement' AND settlement_id IS NOT NULL AND title_id IS NULL)`.
- **Type vs target**, enforced by the database through the copied `doc_type`:
  - `target = 'title'` requires `doc_type IN ('nota_fiscal','boleto','cupom','contrato','pedido','outro')`.
  - `target = 'settlement'` requires `doc_type IN ('comprovante','recibo','outro')`.

Indexes:
- `UNIQUE (document_id, title_id) WHERE unlinked_at IS NULL AND title_id IS NOT NULL`, and the same on `settlement_id`.
- `(title_id) WHERE unlinked_at IS NULL` and `(settlement_id) WHERE unlinked_at IS NULL`, which drive the indicators.
- `(document_id) WHERE unlinked_at IS NULL`.

Unlinking sets `unlinked_*`. A link row is never deleted, except by the company purge or the hard title purge (see Decision 4).

### Satellites: one per document type with fields

The PK is `document_id`. Each satellite has `company_id`, a composite FK `(document_id, doc_type)` → `documents`, and `CHECK (doc_type = '<its type>')`, so a satellite can never hang off a document of another type. Every field is nullable, because all fields are optional in phase 1. Each satellite also has `source TEXT NOT NULL CHECK IN ('manual','xml','digitable_line','extracted')` and `confirmed_by UUID NULL, confirmed_at TIMESTAMPTZ NULL`, which are phase-2 hooks set together.

| Table | Type(s) | Fields |
|---|---|---|
| `finance.document_invoices` | `nota_fiscal` | `access_key` (`~ '^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$'` (Amendment 6)), `number`, `series`, `issuer_document`, `issuer_name`, `recipient_document`, `issued_on DATE`, `total BIGINT >= 0`, `fiscal_invoice_id UUID NULL` (the `fiscal.invoices` record of the same key; no FK, another module) |
| `finance.document_boletos` | `boleto` | `digitable_line` (`~ '^[0-9]{47}$' OR ~ '^[0-9]{48}$'`), `due_on`, `amount`, `beneficiary_name`, `beneficiary_document` |
| `finance.document_payment_proofs` | `comprovante`, `recibo` (same fields; `CHECK doc_type IN (...)`, one table for two identical shapes) | `paid_on`, `amount BIGINT > 0`, `bank` (text, ≤ 200), `transaction_id` (≤ 64, trimmed, `[A-Za-z0-9]`) |
| `finance.document_receipts` | `cupom` | `issued_on`, `amount`, `establishment_name`, `establishment_document`, `nfce_access_key` (`~ '^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$'` (Amendment 6)) |

`contrato`, `pedido` and `outro` have no satellite in phase 1, because the brief gives them no fields.

Satellite indexes:
- `document_invoices (company_id, access_key) WHERE access_key IS NOT NULL` is **UNIQUE** among documents not purged. Finance keeps one nota fiscal document per key (see Decision 6).
- `document_payment_proofs (company_id, transaction_id) WHERE transaction_id IS NOT NULL`, non-unique (warning only).
- `document_invoices (company_id, issuer_document, issued_on)`, for "quanto pagamos ao fornecedor X com nota em outubro".

Field rules (domain):
- Texts are trimmed, ≤ 200 characters, with no control characters (finance rule).
- Money is capped at R$ 100 bilhões.
- Documents (CPF/CNPJ) go through the kernel `Document`.
- Access keys go through the kernel `AccessKey` (moved from fiscal).
  - **Amendment 6, NT Conjunta 2025.001** (in force since July 2026, alphanumeric CNPJ): a key is 44 characters, `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`. The 12 positions after cUF and AAMM are the first 12 characters of the issuer's CNPJ, which may hold letters. The CNPJ's two check digits and the rest are digits.
  - Input is upper-cased after spaces and dots are stripped.
  - The mod-11 check digit is computed over the first 43 characters, each valued at its ASCII code minus 48 (`'0'`–`'9'` → 0–9, `'A'`–`'Z'` → 17–42), with weights 2–9 from the right; a remainder of 0 or 1 gives 0. An all-digit key gives the same result as before.
  - The NFC-e key must have model `65` at positions 21–22, and the NF key model `55`.
  - `AccessKey::parts()` returns the issuer CNPJ root as text, never as a number.
- **Boleto line:**
  - 47 digits is a bank boleto. The three field check digits are mod-10, and the general check digit (barcode position 5) is mod-11. The amount comes from the last 10 digits. The due date comes from the factor (4 digits) with the **2025-02-22 factor reset**: factor 1000 = 2025-02-22, the old base is 1997-10-07. Factor `0000` means no due date.
  - 48 digits is an arrecadação/convênio slip: first digit `8`, four blocks of 11 digits plus a check digit, mod-10 when the third digit is `6`/`7` and mod-11 when it is `8`/`9`. The amount is read only when the third digit is `6`/`8`. There is no due date.
  - When a line is present, `due_on` and `amount` are recomputed from it on every save, with `source = 'digitable_line'`, and cannot be typed. They are stored so that they can be indexed and exported, but they always equal the line's values, and the domain is the single writer. **The Database Architect may prefer** SQL generated columns instead; the factor arithmetic is IMMUTABLE-safe.
- **Fields read from an XML** (`source = 'xml'`) cannot be edited (as fiscal `invoice_read_from_xml`). A replace by a new XML re-reads them.

### Change to an existing table (additive)

`finance.categories ADD COLUMN is_payroll BOOLEAN NOT NULL DEFAULT false`. In PG16 this changes metadata only, with no table rewrite. This is the one payroll-category flag shared with the payroll ADR (see Decision 9).

### Fiscal-note projection (read model fed by events, see Decision 6)

`finance.fiscal_notes`:
- Columns: `invoice_id PK`, `company_id`, `access_key` (**nullable**: issued notes have no key before authorization), `direction ('issued','received')`, `status ('active','inactive')`, `operation ('sale','purchase','freight','input_purchase') NULL`, `operation_id UUID NULL`, `title_id UUID NULL` (reserved for invoice-import linking a note directly to a manual title), `source_version BIGINT NOT NULL` (from fiscal's new `invoices.version`, Amendment 3, M5), `updated_at`.
- Indexes:
  - `(company_id, operation, operation_id) WHERE status = 'active'`;
  - `(company_id, title_id) WHERE status = 'active' AND title_id IS NOT NULL`;
  - a plain partial `(company_id, access_key) WHERE status = 'active' AND access_key IS NOT NULL`, **not unique**. A projection must not enforce the source's invariant, because events of two invoices can arrive out of order.
- This is a replicated fact (the boundary-legal way to read another module's data in SQL), not a stored flag.

## Decision 3: derived indicators (queries, never columns)

These definitions use the following terms:
- An **active settlement** is one with `deleted_at IS NULL AND kind = 'payment'`. Barter offsets (`kind = 'offset'`) move no money, so they never count as "sem comprovante" (user D-1).
  - Their proof is the operation's own record. The documents view of a compensated account shows, for each offset settlement, the link to the barter record, derived and never stored:
    - `offset: { id, contract_id, contract_number, sale_id }` from `finance.offsets`;
    - the sale's notes from `finance.fiscal_notes` (`operation = 'sale' AND operation_id = offset.sale_id`, active).
  - The screen labels it "Compensado na troca" and links to the contract and the note.
- **Amendment 3 (H1) replaces the single "live link" with two predicates.**
  - **Visible link:** `unlinked_at IS NULL`, the document has `purged_at IS NULL`, and the title (direct, or the settlement's title) has `deleted_at IS NULL`. A **reversed settlement stays visible**: its receipt is shown as "baixa estornada" and is never hidden, purged, moved to retention or declassified by the reversal.
    - This predicate drives the UI, "last link", retention and purge eligibility, and the 10-per-target limit.
    - The 10 count uses visible links. Which target counts is the PO's call; this is the default.
  - **Counting link:** a visible link whose settlement is active (`deleted_at IS NULL AND kind = 'payment'`), or a visible title link.
    - This predicate drives `sem_comprovante`, `divergencia`, `sem_nota_fiscal` and the `receipt`, `invoice` and `mismatch` filters.
  - Below, "live link" means a **counting link** in the indicator rows, and a **visible link** everywhere else.
- The **effective amount** of a settlement is `amount + interest - discount` (user Q-2; `interest` already holds "juros e multa").

| Indicator | Definition (per title unless stated) |
|---|---|
| `sem_comprovante` | `EXISTS` an active settlement of the title with `NOT EXISTS` a live link from a `comprovante`/`recibo` document |
| `sem_nota_fiscal` | `NOT EXISTS` a live title link to a `nota_fiscal` document **and** `NOT EXISTS` an active `fiscal_notes` row with `(operation, operation_id) = (title.origin, title.origin_id)` or `title_id = title.id` (an NF-e issued by the system for a sale, or an imported note linked to the operation or to the account) **and** `title.fiscal_invoice_id IS NULL` (a title created from a note's duplicatas, ADR 0018; Amendment 4) (user Q-5) |
| `divergencia` (per receipt document) | the proof's `amount` IS NOT NULL and `≠ SUM(effective)` over its live links to **active** settlements; a receipt with no active settlement linked is not divergent (reversed ones are excluded, AC-25) |
| `com_divergencia` (per title) | `EXISTS` a divergent receipt linked to an active settlement of the title |
| `possivel_duplicidade` (per document, warning) | another document of the company that is not purged has the same current `sha256` or the same `transaction_id` (user Q-4: access-key matches are *not* duplicates, they link to the same note) |

How the indicators are computed and kept fast:

- **One SQL definition.** The indicators live as views in schema `finance`.
  - **Since Amendment 3 (M4) they are set-shaped:**
    - `finance.document_visible_links`;
    - `finance.document_counting_links`;
    - `finance.payment_proof_balances (company_id, document_id, linked_net_total, active_settlements)`, `GROUP BY company_id, document_id`;
    - `finance.titles_missing_receipt (company_id, title_id)`;
    - `finance.titles_missing_invoice (company_id, title_id)`, written as two `NOT EXISTS` plus `t.fiscal_invoice_id IS NULL` (Amendment 4), one `NOT EXISTS` for the operation match and one for the `title_id` match;
    - `finance.titles_receipt_mismatch (company_id, title_id)`.
  - The boolean-column `title_document_flags` is dropped. They are plain views, never materialized. Both the list filter and the responses read them, so the two cannot drift. This follows the `signed` EXISTS filter precedent in `contract_repository.rs`.
- **Filters (names per Amendment 2).** `GET /titles` adds `receipt=with|without`, `invoice=with|without` and `mismatch=true`, combined with every existing filter (each is an `EXISTS`/`NOT EXISTS` on the views, correlated by `title_id`) and with the `meta.totals`.
  - `receipt=with` means the title has at least one active settlement and every active settlement has a receipt. A title with no settlement is in neither list (design open point 1, for the PO).
  - Each title in the list and in the get carries `indicators: { missing_receipt, missing_invoice, receipt_mismatch }`, `documents_count` and `documents_restricted` (see the API sketch). These are the SQL `sem_comprovante`, `sem_nota_fiscal` and `com_divergencia` above.
- **Speed.**
  - The partial indexes on visible links by `(title_id, doc_type)` and `(settlement_id, doc_type)`, plus the plain FK indexes (Amendment 3, M1).
  - A new `settlements (title_id) WHERE deleted_at IS NULL AND kind = 'payment'`.
  - `fiscal_notes (company_id, operation, operation_id)`.
  - A per-company volume of 10⁴–10⁵ titles keeps correlated `EXISTS` under a few ms per page.
  - Backend QA adds a seeded test (50k titles, 100k settlements) with an `EXPLAIN` that asserts index use and no sequential scan on `document_links`.
- **Immediate.** The indicators follow every change at once, with no job (AC-24).

## Decision 4: lifecycle (attach, link, unlink, replace, edit, removal, reversal, retention)

### Upload and attach

- **Routes:**
  - **Amendment 2:** one create route, `POST /documents` (see the API sketch), takes one file and **one or more targets** (`links`), so one PIX can be linked to 5 settlements in one request.
    - The checks before the body, the limit and the audit below apply to **every** target.
    - The title rows of all targets are locked in ascending id order, so two requests cannot deadlock.
    - It writes one `finance.document.create` plus one `finance.document.link` per extra target.
    - The per-target routes below are dropped.
  - ~~`POST /titles/{id}/documents` and `POST /settlements/{id}/documents`~~: multipart with the parts `doc_type`, optional `captured_at` (ISO 8601, photos only), and then `file`, one file per request.
  - The `file` part's `filename` (or `filename*`, RFC 5987) becomes `original_name`:
    - only the last path segment is kept;
    - it is NFC-normalized and trimmed;
    - control characters and bidi overrides are removed;
    - it is cut to 255 characters;
    - an empty result is `NULL`.
  - It is never logged and never used in a key, a path or a header (D-4).
  - `captured_at` must not be in the future and not before 2000-01-01, otherwise it is ignored.
  - `POST /documents/{id}/links` with `{ links: [ { target, id } ] }` (1 to 50 targets): links an existing document ("Ligar a mais contas").
- **Before reading the body:**
  - Permission (Decision 8).
  - The target exists in the company and is alive. A reversed settlement answers 422 `settlement_reversed`.
  - The target has fewer than **10 visible links** (`attachment_limit`, the contract's message adapted).
- **Media (kernel):**
  - A new `MediaType::Xml`: an optional UTF-8 BOM, optional whitespace, then `<?xml` or `<nfeProc`/`<NFe`. It is `MediaKind::Document`.
  - A finance `DOCUMENTS_POLICY` takes `Photo` (JPEG, PNG; 10 MB), `Document` PDF (20 MB) and XML (1 MB, fiscal's `MAX_XML_BYTES`).
  - The XML is read whole (≤ 1 MB) and parsed **before** anything is stored. An XML that is not an NF-e answers 422 on `file`, "Este XML não é de uma NF-e.". An XML is only accepted with `doc_type = nota_fiscal`.
  - HEIC: see Decision 5.
- **Storage:** the same steps as contract attachments `send.rs`:
  1. Stream to the bucket, counting the size and computing the SHA-256. A photo gets a preview; a PDF or XML gets none.
  2. In one transaction with the title row locked (`FOR UPDATE`, the title is the aggregate for its settlements too), insert the document, version 1, the satellite (from the XML or empty) and the link, and check the limit again.
  3. Enqueue the audit record.
  4. If the save fails, delete the stored objects (the `Unsaved` guard).
- **Same bytes on the same target** (a live link from a document whose current version has this `sha256`): the new objects are deleted and the answer is **200** with the existing document. A retry after a lost answer is therefore safe.
- **Duplicate in the company:**
  - **Same bytes on another target, or the same `transaction_id`:** the answer is **409 `possible_duplicate`** with the matching documents (`id`, type, system name, targets the caller can see), and nothing is kept. The screen offers "Vincular o mesmo documento" (`POST /documents/{id}/links`, so the file is stored once, AC-6) or "Anexar mesmo assim" (resend with `?confirm_duplicate=true`, which saves and keeps the warning visible). This is a warning, never a block (AC-21/AC-37).
  - **Same NF access key in finance:** the existing nota fiscal document is linked to the target (200, `linked_existing: true`), and the new file is discarded. Message: "Esta nota já estava anexada; vinculamos a mesma nota a esta conta."
- **Body limits, timeouts and concurrency** use `app`'s upload middleware as for `/contracts/{id}/attachments`: 21 MB body, 10 min, 36 KB/s, the shared counts.

### Settlement upload failure and retry (AC-3, AC-38)

- The settlement is registered by the existing `POST /settlements`, which does not change. Its files go afterwards, each in its own request, as the kernel rule requires. A failed file never touches the settlement.
- The settlement dialog keeps the failed `File` in memory and shows "Reenviar". If the dialog is closed, the receipt is attached later from the settlement row ("Anexar comprovante"), and the "sem comprovante" indicator reminds the user meanwhile.
- No server-side pending-upload state is needed.

### Unlink (user Q-3)

- `DELETE /documents/{id}/links/{link_id}` sets `unlinked_*` on that link only. It answers 200 `{ last_link: bool, outcome: "kept" | "retained" | "purged" }`, so the screen can say what happened.
- When the **last visible link** goes (an unlink, or the title being removed; never a settlement reversal), the document disappears from the UI:
  - For `outro`, its objects are purged right away: mark `purged_at` on the document and its versions, delete the satellite (none for `outro`), delete the objects after the commit, and log a failed delete at `warn` for the job to retry.
  - For every other type, it enters legal retention.
- The same happens when a target is removed: a title `remove` or the undoing of the operation that generated it. The links stay as they are, but they are no longer live.
- A hard title purge (owner, a manual title without **active** settlements) deletes, in the same transaction and audited, the links with `title_id = $id` **and** the links to that title's reversed settlements, which `ON DELETE CASCADE` removes with it (Amendment 3, M2).

### Replace and versions (AC-28)

- `POST /documents/{id}/replace` (multipart; it was `/versions` before Amendment 2) stores a new version and marks the previous one `superseded_*`. An XML re-reads the fields.
- Prior versions are listed and served only to the owner: `GET /documents/{id}/versions` and `GET /documents/{id}/versions/{vid}/file`. Members get 403, and the routes never show in the assistant.
- Prior versions follow the document's retention or purge.

### Field edit

- `PATCH /documents/{id}/fields` takes the fields of the document's type. Locked fields (`xml`, or a boleto line's due date and amount) answer 422 `field_read_from_file`.
- It takes `version` for optimistic concurrency, as titles do.

### Reversal labeling (AC-25)

- A reversal does not touch links. Responses carry `settlement_reversed: true` on the link, derived from `settlements.deleted_at`, and the screen labels it "baixa estornada".
- The indicators exclude reversed settlements (Decision 3).
- Unlinking from a reversed settlement is allowed. A new link to one is refused.

### Retention and purge job (user Q-1)

- **Constant:** `shared_kernel::retention::FISCAL_DOCUMENT_YEARS: i32 = 5`, shared with invoice import (Amendment 4; it was `finance::documents::RETENTION_YEARS`). It is a code constant like the kernel limits, documented as "confirmar com o contador".
- **Retained types:** every type except `outro` (`nota_fiscal`, `boleto`, `cupom`, `comprovante`, `recibo`, `contrato`, `pedido`).
- **Document date:** derived as `COALESCE(invoice.issued_on, boleto.due_on, proof.paid_on, cupom.issued_on, created_at::date in America/Sao_Paulo)`.
- **Retention end:** `retain_until = document_date + FISCAL_DOCUMENT_YEARS`. It is computed by the view `finance.document_retention`, never stored.
- **Job:** `PurgeExpiredDocumentsUseCase`, as `System`, in a daily `app` job "Expired documents" at 03:00 Brasília, under the usual advisory lock. "Today" is a parameter computed in Brasília, never `CURRENT_DATE`.
  - **Selection:** documents not purged with no **visible** link and either `doc_type = 'outro'` or `retain_until < $today`, in **keyset** batches of 500 (`ORDER BY id`, `id > $last`). A failing document is skipped and logged, so it never starves the rest.
  - **For each document, one transaction (Amendment 3, H2):**
    1. `SELECT … FROM finance.documents WHERE company_id = $1 AND id = $2 AND purged_at IS NULL FOR UPDATE SKIP LOCKED`.
    2. Re-check "no visible link" and the retention condition.
    3. Set `purged_at` on the document and its versions, set `original_name`, `original_name_search` and `description` to `NULL`, delete the satellite, and enqueue `finance.document.purge`.
    4. Commit.
  - **After the commit:** delete the objects and previews of every version, then stamp `document_versions.objects_deleted_at`, a new nullable column.
  - **Second pass of the same job:** it retries `purged_at IS NOT NULL AND objects_deleted_at IS NULL`, so a failed delete stays visible and is retried. A missing object counts as deleted.
  - **Links against purge:** every link use case (`POST /documents`, `POST /documents/{id}/links`, the access-key reuse) takes `FOR UPDATE` on the document row and refuses `purged_at IS NOT NULL` after the lock (404). The `outro` last-unlink path follows the same order: mark it purged and commit, then delete the objects and stamp them.
- **Company purge** deletes everything, retained documents included, only *after* the .zip holding them was generated **and downloaded**, with who and when recorded (user D-2; see Decision 10). The 5-year duty passes to the company with the delivered .zip.

## Decision 5: storage, viewing and the "signed URL" requirement

- **Same bucket, same gateway, same keys.** The prefix is `finance/<company_id>/`, and the version id names the object. Nothing a user typed goes into a key.
- **Viewing:**
  - `GET /documents/{id}/file` and `/preview` stream through the API behind the session and `X-Company-Id`.
  - Cache and disposition headers are as for contract attachments, with `ETag: "<sha256>"`.
  - **Every byte route** (`/documents/{id}/file`, `/preview`, `/versions/{n}/file`) sends, for every media (Amendment 5, M2):
    - `Content-Disposition: attachment; filename="<file_name>"`, ASCII only, with the system name. A photo is no longer `inline`: the screens fetch the bytes as a blob and display it from the blob, so the disposition never matters to them.
    - `X-Content-Type-Options: nosniff`.
    - `Content-Security-Policy: default-src 'none'; sandbox`.
    - A fixed `Content-Type` taken from the stored, sniffed media: `image/jpeg`, `image/png`, `application/pdf` or `application/xml`. The sent content type is never used.
  - `original_name` is never sent in a header (D-4).
  - The same headers apply to the contract attachment byte routes when S7 touches them, so the two features keep one rule.
  - Another company's document, a purged one, or one the caller cannot see answers **404**. Without a session the answer is 401, and without permission 403.
- **No pre-signed URLs (user D-3, decided: no signed links).** The platform rule is "never a pre-signed link". The bucket is RustFS on the internal compose network: a pre-signed link would require exposing it publicly, and the link would be a bearer token that works for anyone it is forwarded to, for its whole validity. API streaming meets the intent (private and short-lived: every request is checked against the session) more strictly.
- **File names (user D-4).**
  - Downloads always use the standardized name, `file_name`, computed in each response as `<tipo>-<ref>-<n>.<ext>`:
    - `<tipo>` is `nota-fiscal`, `boleto`, `cupom`, `contrato`, `pedido`, `comprovante`, `recibo` or `documento`;
    - `<ref>` is the note number, the date, or the first 8 characters of the id;
    - it is used in `Content-Disposition` and the export paths.
  - The **original name** (`original_name`) is stored as visible, searchable metadata. It is shown on the screens, filtered by `q`, included in the export CSV, and read by the assistant (Decision 11). It never reaches a header, a key, an export path or a log.
  - **LGPD:** the original name is user-controlled free text and may hold a person's name or CPF ("recibo João 123.456.789-00.jpg"). It is treated as a personal field:
    - it is marked in the audit `personal_fields`, so its **audit copies** are anonymized on a partner purge for the record's subjects. The live finance row keeps it, as titles keep `description`, under the fiscal retention duty (Amendment 3, L7);
    - it is cleared when the version is purged (retention job, `outro` removal, company purge);
    - it is escaped as text on every screen, and the export CSV applies the formula guard.
- **HEIC (user D-5, decided: converted on the device, keeping the capture date).**
  - Today the device reduces photos (2,048 px JPEG, metadata stripped) and converts HEIC only when the browser can decode it (Safari). Chrome and Edge cannot.
  - The frontend adds a WASM HEIC decoder (an exact version, audited by QA [Security]) so HEIC always becomes JPEG on the device. The server keeps refusing raw HEIC, because it has no decoder or preview for it and adding a native libheif increases the attack surface.
  - **Capture date kept, location removed.** Before re-encoding, the frontend reads the EXIF block of every photo (HEIC and JPEG):
    - It takes `DateTimeOriginal`, with `OffsetTimeOriginal` when present; otherwise it is read as Brasília time.
    - It sends that value as the `captured_at` part.
    - The re-encoded JPEG carries **no EXIF at all**, so GPS, location, the device serial and the thumbnail are all gone.
  - The server stores `captured_at` on the version and never parses EXIF itself.
  - This keeps the kernel rule (stored photos carry no metadata) while meeting "keep the date, remove only the location". Being kept as information, the capture date is not part of the bytes.
  - The capture date is shown as "Foto tirada em". It does not change the retention date, which stays the document's own date or the upload date (user Q-1).
  - The magic-byte check therefore validates the stored JPEG.
  - Photos stay ≤ 10 MB after reduction. The 20 MB limit applies to PDFs, as for the signed contract.

## Decision 6: NF-e XML, one parser, one note record (user Q-4, Q-5)

1. **One parser, in the kernel.**
   - Move `fiscal`'s `received_xml::read`, `xml_depth::within_limit` and `AccessKey` (with `check_digit`) into `shared_kernel::nfe`, a new feature `nfe` that is pure (roxmltree, no IO).
   - `fiscal` switches to it with identical behaviour, and its fixture tests (billion laughs, XXE, DOCTYPE, depth, size) move along.
   - The kernel module also holds, for invoice-import (user decision 2026-11-05):
     - **duplicatas:** `cobr/dup` → `Vec<Duplicata { number, due_on, amount }>`, for the later "criar conta a partir das duplicatas";
     - **`protNFe` status;**
     - the company check helper;
     - **digital-signature verification** (Amendment 4, ADR 0018 Decision 2): `read_verified(bytes, &TrustAnchors) -> Result<(NfeData, SignatureVerdict), DomainError>`. It checks XMLDSig enveloped over `infNFe` with the kernel's **own inclusive C14N**, the reference and anti-wrapping, the digest, and RSA over SHA-1/SHA-256 with the embedded certificate. It also checks that the certificate's e-CNPJ/e-CPF is the issuer, that it was valid at issue, and the ICP-Brasil chain. It is built from `rsa`, `x509-cert`, `sha1` and `sha2`, already in `Cargo.lock`, because `fiscal-crypto` only signs and has no verify API. The trust anchors are handed in by the caller (`TrustAnchors::from_der(roots, intermediates)`, built once by `app` from the bundled ICP-Brasil roots), so the kernel stays pure. QA [Security] reviews it.
   - One entry point, `nfe::read_verified`, serves import and attachments, under **one verdict policy** (ADR 0018):
     - `Valid` with `chain_checked = true` (`SignatureVerdict::is_valid()`) is kept as verified. `Valid` with `chain_checked = false` (`valid_unchained`) is **not verified** and goes the unverified path below (Amendment 5, H1).
     - `valid_unchained`, `Invalid` or `Absent` answers 422 `signature_not_verified`, "Não foi possível verificar a assinatura digital deste XML.", unless the request carries `confirm_unverified_signature=true`. The document is then kept and marked "Assinatura não verificada".
     - Refused always: homologation notes (`tpAmb = 2`), "Nota de homologação, sem valor fiscal.", and any model other than 55, "Este XML não é de uma NF-e.".
   - `finance.document_invoices` gains `signature TEXT NULL CHECK (signature IN ('valid','valid_unchained','invalid','absent'))` with `CHECK ((signature IS NULL) = (source <> 'xml'))`. It is nullable only because a nota fiscal typed by hand or from a PDF has no XML to verify; ADR 0018's values are used unchanged. A replace by a new XML re-verifies it.
2. **The note record is fiscal's.** The key identifies the note. On save of a nota fiscal document with a key (from the XML or typed), finance calls a new **read port** `FiscalNoteDirectory::by_access_key(company_id, key) -> Option<FiscalNoteRef { invoice_id, direction, active }>`, implemented in `app` over a fiscal public query.
   - If it finds one, `document_invoices.fiscal_invoice_id` is set: the attachment links to the existing record, and no duplicate warning is shown.
   - If none exists, finance keeps the document alone. When fiscal later keeps a note with that key (invoice-import, or an issue), finance's subscriber to `FiscalNoteChanged` fills `fiscal_invoice_id`.
   - Invoice-import's "Já importada/anexada" check can read finance's `DocumentDirectory::by_access_key` through a finance public query (for the PO to word).
   - No module ever creates the other's record.
3. **Events from fiscal (new, in `shared_kernel/events/fiscal.rs`).**
   - `FiscalNoteChanged { company_id, invoice_id, access_key, direction, status, operation, operation_id, version }` is published on attach, authorize, cancel, operation link change, remove and purge. `operation` may be `title` (Amendment 4): a note linked to a manual account, which finance maps to the projection's `title_id` with `operation` and `operation_id` left `NULL` in the row.
   - Finance upserts it into `finance.fiscal_notes`, idempotent by `version`.
   - A one-off fiscal usecase, `PublishFiscalNoteSnapshots`, run once at deploy by a startup `Job::once` (pattern of ADR 0015), back-fills the existing notes. It runs no migration over fiscal data.
4. **Extension points for the invoice-import ADR**, which reuses this model:
   - (a) the kernel `nfe` module above;
   - (b) `FiscalNoteChanged` with `title_id` (a note imported and linked to a manual account counts for "sem nota fiscal" with no finance document);
   - (c) finance's public query `DocumentDirectory::by_access_key` and the `document_invoices.fiscal_invoice_id` back-fill (one record per key);
   - (d) the storage keys and the kernel `FileStorage`: import's received files move to the bucket under `fiscal/<company_id>/<id>` by ADR 0018's own expand/contract (Q-11 settled). Finance never reads fiscal's prefix and fiscal never reads finance's;
   - (e) the duplicatas, for a future finance usecase fed by an event, where fiscal never writes finance.
   - Batches of up to 100 files or a .zip are import's own route in `fiscal`, not this feature: an attachment stays one file per request, 10 per target.
   - Import through the assistant with a preview is a `fiscal` write. The finance document routes stay `closed` to the assistant.
5. **Stock invariant (user rule, Amendment 2).** Attaching, linking, unlinking, replacing, editing or purging a document, of any type and including a Nota fiscal with its XML, **never moves stock**. Stock changes only through `inventory`'s own flows: tickets, purchases, sales, withdrawals, adjustments and transfers.
   - Finance's document usecases publish no event that `inventory` consumes. Their only events are `ActionPerformed` and, in phase 2, `DocumentVersionStored`.
   - They also never create or change a purchase, sale, withdrawal or input purchase.
   - The NF-e items and quantities in the XML are not read for stock. Invoice-import's own rules about notes and stock belong to its ADR, which must keep this invariant for attached notes.
   - Test: `attaching_or_linking_a_document_never_moves_stock`. It covers an NF-e XML attached to a purchase payable and linked to a sale receivable, with a replace and an unlink. It asserts that the outbox holds no event of the stock catalog (`MovementRegistered` or any `inventory` input event), and that finance's purchases, sales, withdrawals and input purchases are unchanged.
6. **The XML file.**
   - The attachment stores its own copy in the bucket. Fiscal's BYTEA copy (when the same note was imported) is fiscal's.
   - **Q-11 is settled by ADR 0018 (Amendment 4):** the bytes stay **separate** in each module, because modules never read each other's prefixes and the lifecycles differ (finance retention and unlink, fiscal's own removal). There is **one record** through `document_invoices.fiscal_invoice_id`. The earlier "finance later points at fiscal's object" step is dropped. This is accepted duplication of at most 1 MB per note.

## Decision 7: audit events

All records are written through the outbox in the same transaction. They carry metadata only: no content and no key. The original name is included and marked personal (Amendment 1).

| Action | Entity | When | `after` holds |
|---|---|---|---|
| `finance.document.create` | `document` | upload with its first link | id, type, version (number, media, content_type, size, sha256), system name, the link, the satellite fields |
| `finance.document.link` / `.unlink` | `document_link` | link / unlink | link id, document id, target, title/settlement id |
| `finance.document.update` | `document` | field edit | `before`/`after` of the satellite fields |
| `finance.document.replace` | `document` | new version | old and new version metadata |
| `finance.document.purge` | `document` | `outro` on last unlink, the retention job (`System`), the hard title purge cascade | id, type, versions purged; no `after` satellite |

- **`personal_fields`:** `issuer_name`, `beneficiary_name`, `establishment_name`, `bank`, every `version.original_name` (and `before`/`after` copies on replace), and every `*_document` holding a CPF. A CNPJ is not personal, but the paths are marked uniformly.
- **`subject_ids`:** the targets' `partner_id` values that are not null (a payable may have no payee, per `build/be-payables-payee`).
- **`read_permission`:** `title:read` (or `payroll:read` for a payroll title, see Decision 9).
- The access key, the note number and the transaction id are fiscal or banking identifiers and stay unmarked (finance's rule for `invoice_number`).

## Decision 8: permissions

| Action | Who |
|---|---|
| See a title's documents | owner or `title:read`; the documents of its settlements also need `settlement:read` (user Q-6) |
| See a settlement's documents | owner or `settlement:read` |
| Attach to a title | owner, `settlement:create`, or `title:update` |
| Attach to a settlement | owner or `settlement:create` (AC-39) |
| Link, unlink, edit fields, replace | owner or `settlement:create` (brief §6; **PO answer, spec @ 97d7c914: `title:update` attaches only**, and never unlinks, edits fields, replaces or links an existing document; Erratum 1 and AC-60 cover the implicit link) |
| A new document to several targets | the attach right on **each** target (PO, 97d7c914) |
| See prior versions | owner only |
| **Payroll titles** (Decision 9) | every row above also needs the payroll permission (or owner) |

No new `document:*` permissions are needed. Every check runs in the usecase before the body is read.

## Decision 9: payroll exception (user Q-6), the shared interface with the payroll ADR

This is one definition, agreed with the payroll Architect (`build/arch-payroll`).

- **What a payroll title is:** `title.origin = 'employee_payment'`, **or** its category has `is_payroll = true`.
  - The flag is a boolean on `finance.categories`, not `system_key = 'payroll'`. `system_key` is unique per company (`categories_system_key`) and system-created, and a system category cannot be removed (`categories_system_kept_check`). That would allow only one payroll category, while a company needs several: salaries, FGTS, INSS/DARF guides, payslips.
  - The owner sets the flag on the category ("Categoria de folha").
  - A payroll origin the payroll ADR adds later (for example a guide origin) joins the predicate in finance's `Title::is_payroll()` and the SQL view `finance.payroll_titles (title_id, company_id)`. That is the single definition, used by the documents' visibility and by the audit `read_permission`.
- **What "Folha" is:**
  - One kernel constant, `shared_kernel::value_objects::permission::PAYROLL_READ: &str = "payroll:read"`, checked as `actor.is_owner() || actor.has(PAYROLL_READ)`.
  - The payroll ADR names the module that exports it in its `PERMISSIONS`, which makes it grantable.
  - If attachments ships first, only owners see payroll documents until the permission becomes grantable. This is a safe default.
  - The user decided (payroll Q2, 2026-11-05) that "Folha" is a **new, separate permission** from `employee_payment:read`. This ADR uses only `PAYROLL_READ`.
  - The final names are agreed with the payroll Architect: `finance.categories.is_payroll` and `shared_kernel::value_objects::permission::PAYROLL_READ = "payroll:read"`.
- **Scope:** only the *documents* are hidden. The title itself stays visible to `title:read` (finance's current rule for employee-payment payables).
  - **Indicators always see every document (user condition, Amendment 2).** The indicator views (`title_document_flags`, `payment_proof_balances`, `document_live_links`) and the filters `receipt`, `invoice` and `mismatch` are computed over **all** documents, Folha-restricted ones included. Visibility never enters those views.
    - A member without `payroll:read` therefore sees correct `missing_receipt`, `missing_invoice` and `receipt_mismatch` on a payroll title.
    - Filtering by them includes payroll titles like any other.
    - The visibility filter applies only where documents are **listed or read**: `GET /titles/{id}/documents`, `/settlements/{id}/documents`, `/documents`, `/documents/{id}`, files, previews, duplicates and xml-preview.
  - **Restricted document (Amendment 3, M7: sticky).** A document is restricted when **any link row it ever had** (`unlinked_at` ignored, reversed and removed targets included) targets a payroll title or a settlement of one. The view is `finance.restricted_documents (company_id, document_id)`. Unlink, reversal and retention never declassify it. The only way to declassify is the owner's audited `is_payroll` toggle on the category, which is retroactive by design because the rule is derived. In short, it is restricted so one PIX paying a salary and another bill is restricted everywhere. A caller without `payroll:read` never sees a restricted document, not even under the non-payroll title it is also linked to. That title's indicators still count it.
  - **What a member without Folha sees on a title touched by restricted documents:** the title itself and its settlements (as today, `title:read`/`settlement:read`, including each settlement's `net`), the three indicator booleans, and `documents_restricted: true`.
  - **What that member never sees:**
    - restricted documents in any list;
    - their type, names, fields or links;
    - `documents_count`, which is `null` when any restricted document is linked, because a count would reveal how many there are;
    - the per-settlement document block, which is `null`;
    - the divergence detail, so no `amount`, no `linked_net_total` and no per-settlement breakdown;
    - duplicate matches with restricted documents, which do not appear in `duplicates` and do not count in `restricted_count`;
    - the restricted document in `xml-preview`'s `existing_document`, which is `null`.
  - **Side channels checked:**
    - `receipt_mismatch` reveals only that a receipt's amount differs from the `net` already visible on the settlements, not the receipt's amount.
    - `linked_net_total` would only repeat visible settlement values, but it is withheld because with `amount` it gives the receipt's value. The whole `warnings.divergence` object is `null` for this caller.
    - Duplicate warnings ignore restricted documents. A non-Folha member may therefore store a duplicate, which is a warning-only rule anyway.
    - **One residual case:** creating a Nota fiscal whose access key belongs to a restricted document cannot link to it, because that would expose a payroll document under a visible title. It also cannot create a second one (finance keeps one document per key). It answers 409 `restricted_note` "Esta nota já está anexada em uma conta restrita. Peça a quem acessa a Folha para vincular.". This reveals only that a note with a key the member already holds exists in a restricted account. Notes are rare on payroll titles (guides are boletos or DARFs). The leak is accepted as minimal and listed under Risks.
    - The audit records of restricted documents carry `read_permission: payroll:read`.
  - Test: `a_member_without_folha_sees_correct_indicators_on_a_payroll_account_with_a_restricted_receipt_and_an_empty_documents_list`.
    - Setup: a payroll title with two settlements, one with a restricted receipt whose amount differs from its `net`, and one without a receipt.
    - For a member with `title:read` and `settlement:read` but no `payroll:read`, it asserts:
      - `missing_receipt = true` and `receipt_mismatch = true`;
      - the title appears in `receipt=without` and `mismatch=true`;
      - `GET /titles/{id}/documents` has empty `own`, a null document block per settlement and `documents_restricted: true`;
      - `documents_count` is `null` and there is no `warnings.divergence`;
      - `GET /documents/{id}` and its file give 404, and the duplicates check by the receipt's SHA-256 returns no match and `restricted_count = 0`.
    - The same request by an owner and by a `payroll:read` member shows everything.
- **Payroll run PDFs** belong to the payroll module's own records. They follow the same kernel pattern (`FileStorage`, `MediaPolicy`, a table of its own), not finance's link table, because cross-module FKs are not allowed. Guides recorded as finance payables carry their PDF as finance documents (`boleto`/`comprovante`) under this ADR.

## New schema pieces in Amendment 2 (for the Database Architect)

| Piece | Module | Kind |
|---|---|---|
| `finance.document_idempotency (company_id, caller_kind TEXT CHECK IN ('user','integration'), caller_id UUID, key UUID, request_hash TEXT CHECK hex 64, document_id UUID, version_id UUID, created_at)`, PK `(company_id, caller_kind, caller_id, key)` (erratum, ADR 0018 K-H G-7), rows deleted after 24 h | finance | new table |
| `data_export.export_reminders (export_id, milestone SMALLINT CHECK IN (7,30,60,90), sent_at)`, PK `(export_id, milestone)` | data_export | new table |
| `data_export.export_downloads (id, export_id, company_id, user_id, downloaded_at, bytes_sent)`, append-only (from Amendment 1, listed again) | data_export | new table |
| `party.company_purge_requests`: status `CHECK` widened with `awaiting_download`; new nullable `export_ready_at`, `downloaded_by`, `downloaded_at`, and for the operator decision `forced_by_operator_at`, `forced_reason` | party | additive columns and a widened CHECK |
| `finance.contract_attachments.original_name TEXT NULL` with `CHECK (char_length BETWEEN 1 AND 255)`; no backfill | finance | additive column |
| `finance.documents.description TEXT NULL` (only if the PO keeps the free "Descrição") | finance | conditional additive column |

## Decision 10: export (AC-30, AC-41)

- **The existing asynchronous export, extended.** `finance`'s `export_company` pages add stored entries at `financeiro/documentos/<tipo>/<file_name>` for the current version of every document that is not purged, prior versions at `.../versoes/<file_name>`, and three CSVs:
  - `financeiro/documentos.csv`: one row per document with every satellite field flattened, plus the status (visible, retained after removal, purged) and the derived duplicate flag.
  - `financeiro/documentos_vinculos.csv`: every link, unlinked ones included, with `baixa estornada`.
  - `financeiro/documentos_versoes.csv`.
- A missing object fails the build as `source:financeiro/missing_file` (contract pattern).
- The build stays asynchronous (the `company_exports` job), and the notification stays e-mail and WhatsApp (`CompanyExportReady`). No in-app channel exists.
- `documentos.csv` carries `original_name` and `captured_at`. The paths inside the .zip use only `file_name`.
- **On-demand export:** not now (user D-6). The documents use the existing export.
- **Purge gated on download (user D-2).** This changes `data_export` and `party`, not finance; it is a separate slice, S6.
  - **Today** `party` publishes `CompanyPurged` on `CompanyExportReady`, before anyone downloads.
  - **Changed flow:**
    1. `data_export` records each successful download of a company export in a new append-only table `data_export.export_downloads (id, export_id, company_id, user_id, downloaded_at, bytes_sent)`. A row is written only when the response body was streamed to the end, and the download is audited (`data_export.company_export.download`).
    2. `data_export` publishes `CompanyExportDownloaded { export_id, company_id, user_id, downloaded_at }` on the first complete download.
    3. `party`'s `PurgeCompanyUseCase` starts on `CompanyExportDownloaded` instead of `CompanyExportReady`. The purge request keeps `export_generated_at`, `downloaded_by` and `downloaded_at`.
    4. Each module then runs its `CompanyPurged` handler as today: files first, then rows.
  - **While the company waits:** it is **blocked** (Decision 13). Its data and files are kept, and the export file is not expired by the 30-day job while its purge waits for a download.
  - **Spec impact:** `company-data-export.md` flow step 4 ("When the .zip is saved, the company's data is deleted") changes. The PO updates it.

## Decision 11: assistant (MCP)

- **New JSON GET routes classed `read`** in `backend/assistant-operations.txt`:
  - `finance_title_documents` (`GET /titles/{id}/documents`)
  - `finance_settlement_documents` (`GET /settlements/{id}/documents`)
  - `finance_document_get` (`GET /documents/{id}`)
  - `finance_document_list` (`GET /documents?doc_type=&from=&to=&title_id=&duplicate=&q=`, paged ≤ 100; `q` searches `original_name`)
- Each returns the type, system name, `original_name`, `captured_at`, satellite fields, links (target, ids, `settlement_reversed`), indicators and the duplicate warning. The `indicators` on titles come through `finance_title_list`/`_get`.
- **`closed`:** file, preview, versions, version file, upload, link, unlink, replace and fields PATCH. The brief says the assistant cannot attach, remove, edit or open content. This is stricter than contract attachments, whose remove is `write physical`.
- Byte routes can never become tools anyway, because the catalog keeps only JSON GETs.
- **Privacy.**
  - The API enforces the payroll rule with the member's own token, so the MCP inherits it.
  - Field names keep `*_document` deliberately: `privacy.rs` drops them from list items (CPF protection) and keeps them on a get, as for partners.
  - `uploaded_by.name` passes through the employee scrubbing as today.
  - Satellite free text and `original_name` go through the token-shape guard.
  - The key `original_name` ends in `name`, so `privacy.rs`'s employee scrubbing removes it when its value equals an employee's name. That is acceptable, and on the safe side.
  - The user decided the original name is visible metadata (D-4), so it is exposed like the other metadata: on gets and on list items. It is not a protected key in `privacy.rs`.
  - QA [Security] checks that a name holding a CPF is not considered a reason to block. It is the member's own data under `title:read`, as on the screen (AC-8 of mcp-assistant: reads return what the screens show).
  - The CI tests (`every_operation_of_the_spec_has_exactly_one_line…`, `the_catalog_equals_the_file_for_each_scope`) force the classification.
- Redeploying the api and the mcp is needed.
- **Amended by [ADR 0023](0023-assistant-document-upload.md)** (proposed, 2026-11-09):
  - `finance_document_link` becomes `write_s` (user Q-5 (a): link only, with a preview and "via assistente").
  - The new `GET /attach-targets` (`finance_attach_target_list`) is `internal`.
  - New files reach documents through the upload link and the `/anexar` page, which call `POST /documents` with the member's session. Every other line above is unchanged.

## Decision 12: phase-2 extension points (OCR, NFC-e QR), designed, not built

- Satellites already carry `source` (`extracted`) and `confirmed_by/at`. An extracted value is shown as a proposal until a member confirms it.
- A later `finance.document_extractions (version_id PK, engine, engine_version, proposal JSONB, created_at)` keeps raw proposals out of the satellites.
- A later kernel event `DocumentVersionStored { company_id, document_id, version_id, media, doc_type }`, published on create and replace, would let an extractor worker read the object and post a proposal.
- The NFC-e QR code carries the `chNFe`/`p=` key, so it lands in `document_receipts.nfce_access_key` through the same `AccessKey`.
- Phase 1 publishes nothing extra.

## Decision 13: blocked company while the deletion .zip waits for a download (Amendment 2, user "1a")

This decision is owned by `party`, `data_export`, `notification` and `app`, in slice S6. Finance is not involved.

- **State.** The purge request (`party.company_purge_requests`) gains the status `AwaitingDownload`, after `Exporting` (the row is deleted at purge, and the durable outcome is in `data_export`, Amendment 3, M6), plus the columns `export_ready_at`, `downloaded_by` and `downloaded_at`. The change is additive: one `CHECK` widened and nullable columns.
  - On `CompanyExportReady` the request becomes `AwaitingDownload`.
  - On `CompanyExportDownloaded` (Amendment 1) it records who and when, and publishes `CompanyPurged`.
- **Blocked means what a removed company already gets today, plus one route.** After the 24 h the company is already removed:
  - a member's request with `X-Company-Id` gets 403;
  - an integration key gets 401;
  - the assistant gets 403 through the same membership check (`app/src/middleware/mod.rs`, tests `a_member_of_a_removed_company…`, `a_key_whose_company_was_removed…`).
  - So no new gate is needed for "no use, no edits". The ADR adds only a regression test that every company-scoped route of the OpenAPI spec answers 403 for a blocked company: no read, no write, no file.
- **Routes that stay open** (they take the `Caller`, not the company):
  - `/auth/*`, `/me` and the user's own profile;
  - `GET /companies`, the user's companies, where the blocked one is listed with `status: "awaiting_download"` and `export_id`, so the screen shows "Companhia bloqueada: baixe o arquivo para concluir a exclusão" with the download button;
  - `GET /company-exports` and `GET /company-exports/{id}/download`.
  - Nothing else: no cancel (the 24 h to cancel have passed) and no other company route.
- **Who downloads.** Today only the requester can download. The reminders go to "the company owner", so the requester is the one who can download, and the reminders go to the requester.
  - If the requester is no longer a user (account purged), every owner at removal time may download, and the download is recorded with its user.
  - This is flagged to the PO for the spec wording.
- **Reminder job (`data_export`).** A new daily job, "Export download reminders" at 09:00 Brasília, runs `RemindExportDownloadsUseCase` as `System`. For each purge export `Ready` with no recorded download:
  - at **7, 30 and 60 days** after `ready_at`, it publishes `CompanyExportDownloadReminder { export_id, company_id, requester_id, days }`, and `notification` sends e-mail and WhatsApp with a new template, "A exclusão da companhia {nome} está aguardando o download do arquivo";
  - at **90 days**, it publishes `CompanyExportUndownloaded { export_id, company_id, ready_at }` for the platform owner.
  - It is idempotent through `data_export.export_reminders (export_id, milestone SMALLINT CHECK IN (7,30,60,90), sent_at, PRIMARY KEY (export_id, milestone))`, and it catches up on a missed milestone at the next run.
- **Platform-owner notice while #23 (platform admin) is parked.** No admin list exists yet. `notification` therefore sends `CompanyExportUndownloaded` to an operator contact from the environment:
  - `PLATFORM_OWNER_EMAIL` (required to enable the notice) and an optional `PLATFORM_OWNER_WHATSAPP`, both documented in `app/CLAUDE.md` and the deploy docs;
  - if unset, the job logs at `warn` once per milestone and the request keeps waiting.
  - When #23 lands, the recipients become the platform admins and the variables are dropped (forward-only change).
- **The platform owner decides** through two `app` console commands, run from the EasyPanel console like the other operator commands:
  - `app company-purge extend <request_id>` restarts the reminder clock;
  - `app company-purge without-download <request_id> --reason "<text>"` records `downloaded_by = NULL`, the operator decision, its reason and time, audits `party.company_purge.forced`, and publishes `CompanyPurged`.
  - Neither command exposes company data. A cancel (restoring the company) is not offered; it needs the user's decision if it is ever wanted.
- **Expiry.** `ExpireCompanyExportsUseCase` skips exports whose purge is `AwaitingDownload`. After the purge, the usual 30 days count from `downloaded_at`.

## Decision 14: original file name in the shared attachment layer (Amendment 2, user "2b")

- **Kernel.** A new `shared_kernel::storage::OriginalName` value object holds the cleaning rule of Decision 4: last path segment, NFC, trimmed, control and bidi characters removed, 1 to 255 characters, otherwise `None`.
  - It has a helper that reads it from a multipart part's `filename` or `filename*`.
  - Its `Debug` hides the value, so it never lands in logs.
  - One rule serves every module.
- **Documents** (`document_versions.original_name`) use it as described in Amendment 1.
- **Signed-contract attachments** (`finance.contract_attachments`) use it too:
  - Additive migration: `ADD COLUMN original_name TEXT NULL` plus the same `CHECK`, metadata-only in PG16. **No backfill**: existing rows stay `NULL`, and nothing tries to recover old names.
  - `send.rs` stores it on new uploads, and the response adds `original_name` (null for old ones).
  - The contract's downloads keep `contrato-<número>-<n>.<ext>`.
  - The export CSV `anexos_dos_contratos.csv` adds the column.
  - The audit (`finance.contract_attachment.create`) adds `original_name` marked personal. This changes the "no personal field" rule in `contract-attachments.md`.
  - The topic doc's decision D-1 is superseded for new uploads (finance backend-dev updates `contract-attachments.md` and the kernel `file-storage.md` "The original file name is never kept" line).
  - **Search:** visible on the contract's attachments. A contracts-list search by attachment name is not asked for, so it is not added.
  - **Assistant:** `finance_contract_get` exposes `original_name` with the other attachment metadata.
- **Tasks** (observation photos and videos) are unchanged. The kernel type makes adding it there a one-column change if the user asks.

## Amendment 3: database rules

These rules come from the Database Architect's review and bind S1, S2 and S6.

**H1. Visible vs counting links.**
- The two predicates are defined in Decision 3: visible links drive the UI, retention, purge and the limit, and counting links drive the indicators.
- A reversed settlement's receipt stays visible ("baixa estornada"). It is never purged, never put in retention and never declassified, and it does not count.
- Test: `a_receipt_whose_only_settlement_is_reversed_stays_listed_and_is_never_purged`. It reverses the only settlement of an `outro` receipt and of a `comprovante` on a payroll title. Both stay listed with `settlement_reversed`, the job leaves them, and the payroll one stays restricted.

**H2. Purge-job locking and ordering.** As in Decision 4: lock with `SKIP LOCKED`, re-check, set `purged_at` and commit; then delete the objects and stamp `objects_deleted_at`, with a retry pass; link use cases lock the document; keyset batches.
- Test: `a_relink_committed_during_the_purge_keeps_the_files`, using two connections.
- Test: `a_failed_object_delete_is_retried_by_the_next_run`.

**M1. FK indexes and company purge order.**
- Plain indexes: `document_links (title_id)`, `(settlement_id)` and `(document_id, company_id, doc_type)`.
- Hot-path partial indexes: `document_links (title_id, doc_type) WHERE unlinked_at IS NULL AND title_id IS NOT NULL` and `(settlement_id, doc_type) WHERE unlinked_at IS NULL AND settlement_id IS NOT NULL`.
- `document_versions (document_id, number)` is covered by its UNIQUE, and the satellites by their PK.
- The FKs to `titles` and `settlements` are `NO ACTION`, never `CASCADE`.
- **Company purge order** in `company_data_repository.rs`: `document_idempotency`, `document_links`, the satellites, `document_versions`, `documents`, `fiscal_notes`. All of them come **before** `settlements` and `titles`, and `categories` stays last.
  - Each is added to `CompanyFinanceCounts` and to `purges_every_record_of_the_company_and_only_of_it`.

**M2. `purge_title`** deletes the links of its cascaded reversed settlements (Decision 4).
- Test: `purging_a_title_with_a_reversed_settlement_that_has_a_receipt_unlinks_it`.

**M3. Company-scoped composite FKs.**
- `documents UNIQUE (id, company_id, doc_type)`.
- `document_versions (document_id, company_id) → documents (id, company_id)`, through a `UNIQUE (id, company_id)` on documents.
- Satellites `(document_id, company_id, doc_type)`.
- Links `(document_id, company_id, doc_type)`, `(title_id, company_id) → titles (id, company_id)` and `(settlement_id, company_id) → settlements (id, company_id)`.
- `UNIQUE (id, company_id)` on `titles` and `settlements` (Migration plan, item 4).
- The views join `fiscal_notes` with an explicit `fn.company_id = t.company_id`, every view exposes `company_id`, and every consumer filters on it.
- Test: `a_link_to_another_companys_title_is_refused_by_the_database`, a direct insert expecting an FK violation.

**M4. Set-shaped views and the list SQL.**
- Filters are `t.id IN (SELECT title_id FROM finance.titles_missing_receipt WHERE company_id = $1)` or `NOT IN …`, giving a hashed semi- or anti-join.
- Each filter clause is appended **only when its parameter is set**, with `sqlx::QueryBuilder`. The `($n IS NULL OR …)` form is not used for these filters.
- The page's indicators are computed for the ≤ 100 ids of the page (`WHERE title_id = ANY($ids)`).
- **EXPLAIN test:**
  - seed two companies (A: 50k titles, 100k settlements, 30k documents; B similar) and `ANALYZE`;
  - run the real list and totals SQL through `PREPARE … EXECUTE` with bound parameters under `SET plan_cache_mode = force_generic_plan`;
  - cover `receipt=without`, `invoice=without`, `mismatch=true` and one combination;
  - assert no `Seq Scan` on `document_links`, `settlements`, `document_versions` or the satellites, and that the partial indexes are used;
  - record the timings in the slice report, not as a CI assertion.

**M5. Fiscal projection.**
- **Version:** `fiscal.invoices.version` is the event's `version`. The upsert is `ON CONFLICT (invoice_id) DO UPDATE … WHERE fiscal_notes.source_version < EXCLUDED.source_version`.
- **Status mapping:**
  - an issued note is `active` only when `issued_invoices.status = 'authorized'`;
  - a received note is `active` while `deleted_at IS NULL`;
  - `processing`, `rejected`, `denied` and `canceled` are `inactive`.
- **Operation:** for an issued note it comes from `issued_invoices.sale_id` (`operation = 'sale'`), for a received note from `invoice_operations`.
- `access_key` is nullable, and the projection has no UNIQUE.
- A fiscal note purge deletes the projection row, the company purge deletes the rows (M1), and the projection is not exported.
- **Join confirmed:** `titles.origin = 'sale' AND titles.origin_id = sales.id`, and `issued_invoices.sale_id = sales.id`, so a sale receivable matches its note through `(operation 'sale', operation_id = origin_id)`.
  - Receivables with origin `fixation` or `withdrawal` (and payables of `purchase`, `freight` or `input_purchase` without an imported note linked to that operation) show `missing_invoice` until a note is attached or linked.
  - **Flag for the PO:** this is intended under Q-5, but a sale's fixation receivables do not inherit the sale's note.

**M6. S6 durable evidence in `data_export`** (Decision 13 is corrected by this).
- **The record of the handover lives in `data_export`,** which keeps its rows after the purge. The party columns are working state only, because the party row is deleted at purge.
- `data_export.export_downloads (id PK, export_id FK → company_exports, company_id, user_id, downloaded_at, bytes_sent CHECK (bytes_sent > 0))`, with an index on `(export_id, downloaded_at)`.
- `data_export.export_purge_outcomes (export_id PK, outcome CHECK IN ('downloaded','forced'), decided_by UUID NULL, decided_at, reason TEXT NULL, CHECK ((outcome = 'forced') = (reason IS NOT NULL)), CHECK (reason IS NULL OR char_length(reason) BETWEEN 10 AND 500))`.
- **Once-only event:** `company_exports.first_downloaded_at`, set by `UPDATE … SET first_downloaded_at = $t WHERE id = $id AND first_downloaded_at IS NULL RETURNING id`. `CompanyExportDownloaded` is published only when a row comes back, in the same transaction. Party's handler stays idempotent through its inbox.
- **Expiry:**
  - the expiry query adds `AND first_downloaded_at IS NOT NULL`;
  - the first download sets `expires_at = downloaded_at + 30 days`;
  - the `UserPurged` handler skips exports with `first_downloaded_at IS NULL` that belong to a pending purge;
  - no read of party's status is needed.
- **Reminder clock:** `company_exports.reminder_clock_from TIMESTAMPTZ NOT NULL` (set at ready, reset by `extend`), and `export_reminders` with PK `(export_id, cycle, milestone)`, which stays append-only.
  - Catch-up sends only the latest due milestone and records the skipped ones as `skipped`.
- **Party changes:**
  - The status CHECK is recreated (DROP plus ADD) with `awaiting_download`.
  - `company_purge_requests_purge_at_check` lists `awaiting_download` with `purge_at IS NOT NULL`.
  - The partial unique index `company_purge_requests_active_key` is **recreated** to include `awaiting_download`, with the DO-block proof of the production-data rule.
  - New CHECKs: `(downloaded_by IS NULL OR downloaded_at IS NOT NULL)` and `(forced_by_operator_at IS NULL) = (forced_reason IS NULL)`.
  - There is no "Purged" status: the row is deleted at purge, and the outcome survives in `export_purge_outcomes`.

**M7. Sticky restriction** over every link row ever made (Decision 9).
- Index support: `document_links (document_id, company_id, doc_type)`, plus the title and category PKs.
- Test: `unlinking_the_payroll_link_keeps_the_document_restricted`.

**Lows (adopted):**
- **L1.** Search through the stored, app-normalized `original_name_search`, over current versions only (Decision 2).
- **L2.** `document_versions` CHECKs:
  - `captured_at IS NULL OR media = 'photo'`;
  - `captured_at IS NULL OR captured_at >= '2000-01-01'`, with "not in the future" checked in the domain;
  - `purged_at IS NULL OR (original_name IS NULL AND original_name_search IS NULL)`;
  - `(superseded_by IS NULL) = (superseded_at IS NULL)`, with a self-FK `superseded_by → document_versions (id)`;
  - `number > 0`;
  - `documents.description`, if kept: ≤ 200 characters, and `NULL` when purged.
- **L3.** Boleto: the domain stays the single writer, with no generated columns (decoding the factor after the 2025 reset is not IMMUTABLE).
  - `CHECK (source <> 'digitable_line' OR digitable_line IS NOT NULL)`;
  - `digitable_line ~ '^[0-9]{47}$' OR digitable_line ~ '^8[0-9]{47}$'`;
  - `amount IS NULL OR amount >= 0`, where "valor livre" is stored as `NULL`.
- **L4.**
  - `transaction_id` is stored upper-cased.
  - `*_document` is stored in the kernel `Document`'s canonical form. `Document` already accepts the alphanumeric CNPJ (upper-cased, check digits over ASCII−48), so `issuer_document`, `recipient_document`, `beneficiary_document` and `establishment_document` take it with no change and no CHECK beyond the domain (Amendment 6).
  - A unique violation on `document_invoices (company_id, access_key)`, for example from a `PATCH`, maps to the domain answer ("link existing" or `restricted_note`), never a 500.
  - Money caps stay in the domain.
- **L5.** Retention:
  - the date fallback is `(created_at AT TIME ZONE 'America/Sao_Paulo')::date`;
  - `retain_until = (document_date + make_interval(years => $years))::date`, where 29 Feb rolls to 28 Feb;
  - "today" is a Brasília parameter;
  - **floor** `GREATEST(retain_until, last_unlinked_at::date + 30)`, so a date edited back and then unlinked is not purged the same night. `last_unlinked_at` is the max `unlinked_at` of its links. The PO and the accountant are informed.
- **L6.** A `comprovante` or `recibo` on an offset settlement is refused: 422 `offset_has_no_payment`, "Compensação na troca não tem pagamento; o comprovante é o próprio contrato ou a nota.". `outro` is allowed and never counts.
- **L7.** Partner purge: only the **audit** copies are anonymized (Decision 5 wording corrected). The company purge deletes the live data.
- **L8.** Migration ordering and the `CONCURRENTLY` note (Migration plan).
  - The down migration also refuses when any `categories.is_payroll = true`.
  - Optional `CHECK (NOT is_payroll OR kind = 'expense')`, adopted.
- **L9.** `documents.version` and `updated_at` added (Decision 2).
- **L10.** `document_idempotency`:
  - `request_hash ~ '^[0-9a-f]{64}$'`, and `document_id` and `version_id` NOT NULL;
  - an index on `(created_at)` for the 24 h sweep;
  - no FK to documents, and it goes first in the company purge;
  - it is inserted **first** in the save transaction, right after the title locks, so a concurrent loser fails fast on the PK and reads the winner's result in a new transaction;
  - a replay after 24 h is caught by the same-bytes rule.
- **L11.** `contract_attachments.original_name`: the additive column's CHECK validates trivially. It is set to `NULL` when the attachment is removed, because its file is deleted at once. `documents.description` gets the same personal-field and purge treatment as `original_name`.

## Amendment 4: shared interface with ADR 0018

This ADR adopts the exact shape of ADR 0018, Decision 2, which owns its definition:

```rust
// shared_kernel::nfe (feature "nfe")
pub const MAX_XML_BYTES: usize;
pub struct AccessKey; impl AccessKey { new, as_str, parts, model }
pub struct NfeData { kind, model, environment, direction, access_key, number, series, issued_on, issued_at,
                     issuer: Party, recipient: Option<Party>, total, duplicatas: Duplicatas, protocol: Option<Protocol> }
pub enum Duplicatas { None, Read(Vec<Duplicata>), Unreadable }
pub fn read(bytes) -> Result<NfeData, DomainError>;
pub fn read_verified(bytes, &TrustAnchors) -> Result<(NfeData, SignatureVerdict), DomainError>;
pub enum SignatureVerdict { Valid { signer, chain_checked }, Invalid(SignatureProblem), Absent }
pub struct TrustAnchors; // from_der(roots, intermediates) | empty()
pub enum CompanyRole { Recipient, Issuer }
pub fn company_role(&NfeData, &[Document]) -> Option<CompanyRole>;
// shared_kernel::storage: MediaType::Xml (0016), MediaType::Zip + MediaKind::Archive (0018), OriginalName (0016 D14)
// shared_kernel::events::fiscal::FiscalNoteChanged { company_id, invoice_id, access_key, direction, status, operation /* incl. "title" */, operation_id, version }
// shared_kernel::retention::FISCAL_DOCUMENT_YEARS = 5
// shared_kernel::text::business_name::suggest(&str) -> String
```

How attachments use it:
- **Reading the XML:** `read_verified` with the `TrustAnchors` that `app` hands to finance's document usecases. `SignatureVerdict` maps to `document_invoices.signature` as `valid`, `valid_unchained` (`chain_checked = false`), `invalid` or `absent`. The `valid_unchained` value is shown and treated as "Assinatura não verificada" (Amendment 5, H1).
- **Fields:** the NF fields come from `NfeData` (`access_key`, `number`, `series`, `issuer`, `recipient`, `issued_on`, `total`). `Duplicatas` are not stored by attachments; "criar conta a partir das duplicatas" is ADR 0018's.
- **Company role:** `company_role` with the company's documents (from party) gives the received/issued direction shown on the document. `None` is the PO's warning (exploration report, section 12).
- **Media:** `MediaType::Zip` is not accepted by `DOCUMENTS_POLICY`; .zip batches are fiscal's import route only.
- **Read ports and public queries:**

| Side | Port or query | Use |
|---|---|---|
| finance → fiscal | `FiscalNoteDirectory::by_access_key` | link an attached NF to the existing note (Decision 6) |
| fiscal → finance | `DocumentDirectory::by_access_key(company_id, key) -> Option<DocumentNoteRef { document_id, restricted, signature, signed_digest, xml_sha256 }>` | import sees a key held only by a finance document. `xml_sha256` is the SHA-256 of the document's current version when its media is `xml` (`NULL` otherwise); `signed_digest` and `signature` come from `document_invoices`. With them ADR 0018 (Amendment 1, 9a137b3b) detects conflicting content and upgrades on the attachment-only path. `restricted` follows Decision 9, so fiscal hides the document's details from a member without Folha |
| finance → fiscal | `FiscalNoteReader::note_for_title` (new, ADR 0018) | the documents view shows the note linked to a manual title, or the one that produced it from duplicatas |
| fiscal → finance | `FinanceDirectory::{matching_operations, title_by_fiscal_invoice, payroll_titles}` (new, ADR 0018) | `payroll_titles` reads this ADR's `finance.payroll_titles` view, so import never suggests or exposes a payroll account to a member without Folha |
| fiscal → party | `PartnerDirectory::by_documents` | ADR 0018 only |

- **One record per key:** a key held only by a finance document becomes a fiscal note when it is imported, and `FiscalNoteChanged` back-fills `fiscal_invoice_id` (Decision 6). The bytes may exist twice; the record is one.
- **`titles.fiscal_invoice_id`** is ADR 0018's column (a title created from duplicatas, unique per note). This ADR only reads it in `titles_missing_invoice`. Its migration belongs to ADR 0018's finance slice and must land before or with S2.

## Amendment 5: security rules

**H1. A chain not checked is not verified.**
- For attachments as for import, `valid_unchained`, `invalid` and `absent` take the confirm-to-keep path: 422 `signature_not_verified`, then a resend with `confirm_unverified_signature=true`, and the document is marked "Assinatura não verificada". The stored and audited value stays `valid_unchained`.
- `xml-preview` returns the real verdict, and the screen shows `valid_unchained` as not verified.
- `SignatureVerdict::is_valid()` is false without a checked chain.
- In a production build, `app` startup fails when the fiscal anchor bundle (roots and intermediates) is empty or does not parse, and the documents usecases receive the same `TrustAnchors` as fiscal. `TrustAnchors::empty()` exists only in tests.
- Test: `an_attached_xml_verified_without_the_chain_needs_confirmation_and_is_marked_not_verified`.

**One verifier, one code path.**
- Finance calls only `shared_kernel::nfe::read_verified`, the same function and policy as import. Finance has no XML reading, signature check or verdict mapping of its own beyond storing the verdict.
- `MediaType::Xml` sniffing hands the bytes to `read_verified`, whose hostile-input pre-scan (depth guard, DOCTYPE/entity refusal, size) and node-identity rules (ADR 0018 security H2: exactly one `infNFe`/`NFe`/`Signature` at the fixed path, reference resolved to the same node, every field except `protocol` from inside the signed `infNFe`) apply unchanged to attachments.
- The verifier is built from `rsa`, `x509-cert`, `sha1` and `sha2` with the kernel's own C14N, **not** on `fiscal-crypto`, which only signs (Decision 6 text corrected in Amendment 4; no other mention remains).
- The protocol (`protNFe`) is never used for any decision. If it is shown at all, it reads "Protocolo informado no arquivo (não consultado na SEFAZ)", only when `status == 100 && key_matches && digest_matches` (ADR 0018 security M1).
- Test: `attachments_and_import_share_read_verified`, a wiring test that finance's XML path calls the kernel function and has no other parser.

**M2. Byte routes.** Every byte route sends `attachment`, `nosniff`, `CSP: default-src 'none'; sandbox` and the fixed sniffed `Content-Type` (Decision 5).
- Test: `every_document_byte_route_sends_attachment_nosniff_sandbox_csp_and_the_stored_type`, which covers photo, PDF, XML, preview and a prior version.

**M8. Conflicting content and upgrade, for the same access key.**
- `document_invoices` gains `signed_digest TEXT NULL`, the `DigestValue` of the signed `infNFe` from `read_verified`. It is `NULL` for an NF typed by hand or from a PDF.
- `FiscalNoteDirectory::by_access_key` returns the fiscal note's `signed_digest` too.
- On an XML upload, or a typed key, matching an existing finance document or fiscal note with the same key:
  - **Same digest:** link the existing document, as before (Decision 4).
  - **Different digest:** 409 `conflicting_content`, "O conteúdo deste XML é diferente da nota já cadastrada com esta chave.".
    - The new file is not kept.
    - The answer offers to link the existing document (`link_existing=true`).
    - The audit records `finance.document.conflict_detected` (key, both digests, the existing record's ids; no content).
    - The same check runs against the fiscal copy, and a mismatch between the finance copy and fiscal's is flagged the same way.
  - **Existing record unverified** (`valid_unchained`, `invalid`, `absent`, or no XML, i.e. typed or PDF) **and the new XML verifies** (`is_valid()`): 409 `verified_xml_available`, "Este XML tem assinatura verificada. Substituir a nota anexada por ele?".
    - With `upgrade_existing=true`, the XML becomes a new version of the existing document, through the replace path (Decision 4).
    - The fields are re-read and locked, `signature` and `signed_digest` are updated, and the audit records `finance.document.replace` with `reason: "verified_xml"`.
    - The document then links to the target as well.
    - The fiscal note's own upgrade is ADR 0018's.
- Tests: `a_different_signed_digest_for_the_same_key_is_flagged_as_conflicting_content` and `a_verified_xml_upgrades_an_unverified_note_document_with_an_audited_replace`.

## API sketch (for parallel frontend work with MSW; Amendment 2)

### Endpoints

| Method and path | Purpose | Who | Assistant class |
|---|---|---|---|
| `POST /documents` | create: multipart, parts in this order: `type`, typed fields (flat, by the satellite names), `links` (JSON `[ { "target": "title" \| "settlement", "id" } ]`, 1 to 50), optional `captured_at`, optional `confirm_duplicate=true`, then `file` last; header `Idempotency-Key`. Answers 201 with the document (200 for a replay or the same bytes on the same targets) | per target (Decision 8) | closed |
| `POST /documents/xml-preview` | multipart `file` (XML ≤ 1 MB): parse and verify the signature through `nfe::read_verified`, **store nothing**. Answers `{ fields, signature: "valid" | "valid_unchained" | "invalid" | "absent" (the real verdict, Amendment 4), fiscal_note: { invoice_id } \| null, existing_document: { id, file_name } \| null, duplicates }`, or 422 as on create | anyone who may attach to some target (owner, `settlement:create` or `title:update`) | closed |
| `GET /documents/duplicates?sha256=&access_key=&transaction_id=` | non-blocking check before saving. The browser computes the SHA-256 with WebCrypto; at least one parameter is required. Answers `{ duplicates: [ { document_id, file_name, reason: "same_file" \| "same_access_key" \| "same_transaction", targets: [...] } ], restricted_count }`. Documents the caller cannot see for lack of `settlement:read` count only in `restricted_count`, never in detail; Folha-restricted documents are left out entirely for a caller without `payroll:read` (Decision 9) | same as xml-preview | closed |
| `GET /documents?type=&from=&to=&title_id=&settlement_id=&q=&duplicate=` | list, paged ≤ 100 | `title:read` (filtered by visibility) | read |
| `GET /documents/{id}` | one document | visibility | read |
| `PATCH /documents/{id}` | typed fields plus `version` (optimistic) | Decision 8 | closed |
| `POST /documents/{id}/replace` | new version: multipart (`captured_at`, `file`) plus `Idempotency-Key` | Decision 8 | closed |
| `POST /documents/{id}/links`, `DELETE /documents/{id}/links/{link_id}` | link more targets / unlink one (Decision 4) | Decision 8 | closed |
| `GET /documents/{id}/file`, `/preview` | bytes through the session (Decision 5) | visibility | closed |
| `GET /documents/{id}/versions`, `/versions/{n}/file` | prior versions | owner | closed |
| `GET /titles/{id}/documents` | the account's documents plus its settlements' | `title:read` (+ `settlement:read` for the settlements part) | read |
| `GET /settlements/{id}/documents` | one settlement's documents | `settlement:read` | read |

The same per-settlement block (`documents_count`, `receipt_missing`) is also embedded in each settlement of `GET /titles/{id}`, so the "Baixas" column needs no extra call.

### Idempotency-Key (uploads)

- The header is required on `POST /documents` and `POST /documents/{id}/replace`. It is a UUID made by the browser per attempt and kept for "Tentar enviar de novo". A missing or malformed key answers 400.
- **Table** `finance.document_idempotency (company_id, caller_kind, caller_id, key UUID, request_hash TEXT, document_id UUID, version_id UUID, created_at)`, `PRIMARY KEY (company_id, caller_kind, caller_id, key)`, with `CHECK (caller_kind IN ('user','integration'))` and `CHECK (request_hash ~ '^[0-9a-f]{64}$')`. The caller is a user or an integration key (`CallerKind`), so a key's id and a user's id never share a row. Erratum (2026-11-07): the first text keyed it by `user_id`; changed by ADR 0018 Amendment 4, K-H G-7, as built at 1a43f14a.
  - `request_hash` is the SHA-256 of `type`, links, fields and the file's SHA-256.
  - The row is inserted in the save transaction.
- **Replay:**
  - The same key with the same hash answers **200** with the saved document, and deletes the objects just stored.
  - The same key with another hash answers 422 `idempotency_key_reused` ("Esta tentativa já foi usada para outro arquivo.").
  - Two requests at once with one key: the loser hits the primary key, deletes its objects and answers the winner's result.
- Rows are deleted after 24 h by the daily documents job (Decision 4).
- This complements the same-bytes rule and makes a retry after a lost answer exact, including when one request has several targets.

### Settlement amount used by divergence

- The user's rule (Q-2) is value + interest + **fine (multa)** − discount. **Settlements have no separate fine field.** `finance.settlements.interest` is documented as "juros e multa" (`titles-and-settlements.md`, Settlement: "interest: cents (juros e multa)"), and the settlement screen has one field for both. So the fine is already inside `interest`.
- Every settlement in responses already carries **`net`** (`amount + interest − discount`, `settlement.rs`), which is therefore value + interest + fine − discount. That is the effective amount, the same figure as AC-44. No new field is added.
- **Proposal:** keep it so (treat the fine as part of `interest`, as the system already does).
  - If the user ever wants the two apart, the change is an additive `fine BIGINT NOT NULL DEFAULT 0` on `settlements` with `net = amount + interest + fine − discount`. The divergence would not change.
  - The PO states it in the spec ("juros e multa" as one figure).
- A receipt's `warnings.divergence` carries `{ amount, linked_net_total, settlements: [ { id, net } ] }`, so the screen's text is exact.

### Payroll flag and permission (how the frontend knows)

- A title (list and get) carries `payroll: bool` (`Title::is_payroll()`) and `documents_restricted: bool`. The second is true when `payroll` is set and the caller is neither owner nor holder of `payroll:read`.
  - When `documents_restricted` is true, the `indicators` are still present and correct (computed over all documents, Decision 9). Only the documents section, the fields, `documents_count`, the per-settlement document block and `warnings.divergence` are `null` or omitted. The screen shows the indicators and the design's line, or no line (design open point 3, PO).
- A category carries `is_payroll` and can be changed by the owner only, in `PATCH /categories/{id}`.
- The member's own permission comes from what the frontend already reads (`membership.permissions` in `src/lib/permissions.ts`, with the owner implied). The string is `payroll:read`, labelled "Folha" in `permissionLines`.
- Until the payroll ADR makes `payroll:read` grantable, the string never appears for a member, and only owners see payroll documents.

### Document object

```json
{ "id", "type", "file_name", "original_name", "captured_at", "version", "description": null,
  "current_version": { "id", "number", "media", "content_type", "size_bytes", "sha256", "uploaded_by": {"user_id","name"}, "uploaded_at" },
  "previous_versions_count",  /* owner only, else omitted */
  "fields": { /* per type, null when the type has none */ }, "fields_source": "manual|xml|digitable_line", "locked_fields": ["..."],
  "links": [ { "id", "target": "title|settlement", "title_id", "settlement_id", "settlement_reversed": false, "linked_by": {...}, "linked_at" } ],
  "links_count",
  "warnings": { "divergence": { "amount", "linked_net_total", "settlements": [ { "id", "net" } ] } | null, "duplicates": [ { "document_id", "reason": "same_file|same_transaction" } ] },
  "fiscal_invoice_id": null }
```

- `version` is the document's optimistic-lock counter. It is unrelated to file versions.
- `description` exists only if the PO keeps the design's free "Descrição" for Contrato, Pedido and Outro (design open point 5). If so, it is `documents.description TEXT NULL` (≤ 200, trimmed, personal in the audit), an additive column.
- `GET /titles/{id}/documents` answers `{ data: { own: [doc], settlements: [ { settlement_id, reversed, kind: "payment|offset", net, offset: { id, contract_id, contract_number, sale_id, fiscal_notes: [ { invoice_id, access_key } ] } | null, documents: [doc] } ], by_type: { <type>: count } } }`. This drives AC-4's grouping by type and the barter link (D-1).
- A document linking a payable and a receivable at once is allowed by the schema; the PO confirms (design open point 4).
- **Errors:**
  - `attachment_limit` 422 (it names the target);
  - `invalid` on `file`: type, size, empty, "Este XML não é de uma NF-e.", "Nota de homologação, sem valor fiscal.";
  - `signature_not_verified` 422: resend with `confirm_unverified_signature=true` (Amendment 4);
  - `invalid` on a field: "Chave de acesso inválida.", "Linha digitável inválida.";
  - `settlement_reversed` 422;
  - `possible_duplicate` 409 with `duplicates` (resend with `confirm_duplicate=true`);
  - `field_read_from_file` 422;
  - `idempotency_key_reused` 422;
  - `conflict` 409 (version).

## Slices and file ownership

The rule is one owner per module (repo `CLAUDE.md`). Shared files go through one integration task.

| Slice | Owner | Files | Depends on | Parallel with |
|---|---|---|---|---|
| **S0a Kernel reader + fiscal switch** (Amendment 4) | backend-dev (integration) | `shared_kernel/src/nfe/` (moved reader and depth guard, `AccessKey` with `parts()` and `model()`, `NfeData` with ADR 0018's fields, `Duplicatas`, `company_role` over a list of documents), `storage/media.rs` (`Xml`, `Zip` + `MediaKind::Archive`), `storage/original_name.rs`, `retention.rs`, `text::normalize_for_search`, `value_objects/permission.rs` (`PAYROLL_READ`), `events/fiscal.rs` (`FiscalNoteChanged` with `title`); `crates/fiscal/` switches to the kernel reader, adds `invoices.version`, publishes the event, adds the snapshot usecase and the public query `by_access_key` | ADR approval | S0b, S0c, S1 design, FE design |
| **S0b Signature verification** (top tier) | backend-dev (integration), a separate instance on its own files | `shared_kernel/src/nfe/signature/` (C14N, XMLDSig, `TrustAnchors`, `SignatureVerdict`), fixtures from both companies | S0a's `NfeData` types | S0a (after its types), S0c |
| **S0c Business name** | backend-dev (integration), a separate instance | `shared_kernel/src/text/business_name.rs` (`suggest`), used by ADR 0018 only | — | S0a, S0b |
| **S1 Finance documents core** | backend-dev A (`Owns: finance`) | `crates/finance/migrations/<ts>_add_documents.{up,down}.sql`, `enterprise/{entities,value_objects}/document*` (boleto line, e2e id), `application/usecases/document/*`, `repositories/*document*`, `infra/{database,http}/document*`, `docs/documents.md` | S0 merged | FE S4 (against the API sketch, MSW) |
| **S2 Finance indicators, retention, export, purge, projection** | same backend-dev A (same module, after S1) | views, `title_repository` filters, `fiscal_notes` subscriber, `company/purge.rs`, `export/documents.rs`, `PurgeExpiredDocumentsUseCase` | S1 | FE S5 |
| **S3 App integration** | backend-dev (integration) | `app/src/router.rs` (upload limits on the new routes), `adapters/` (`FiscalNoteDirectory`, `DocumentDirectory`), `jobs/expired_documents.rs` + snapshot `Job::once`, `assistant-operations.txt`, `openapi.json`, `docs/jobs.md`, deploy notes (proxy body timeout on the new upload routes) | S1, S2 | — |
| **S4 FE documents UI** | frontend-dev (`Owns: finance`) | `features/finance/components/{document-*,title-documents-section,settlement-documents}`, settlement-dialog retry, HEIC WASM decode (shared `src/lib/` change through FE integration) | designer spec, API sketch | S1/S2 |
| **S5 FE filters and indicators** | same frontend-dev | `titles-page` filters, badges, the `q` search, "Compensado na troca" links | S4 | — |
| **S6 Purge gated on download (D-2)** | backend-dev (`Owns: data_export`) + backend-dev (`Owns: party`), or one after the other; `notification` templates for reminders | `data_export` (`export_downloads` table, download recording, event, expiry exception), `party` (purge trigger, the recorded fields), the kernel event (integration), `notification` | PO update of company-data-export.md; Decision 13 | S1–S5 (independent of finance) |
| **S7 Original name in the shared layer** (Decision 14) | backend-dev (integration) for the kernel; finance backend-dev A for contract attachments | `shared_kernel/src/storage/original_name.rs`, `crates/finance` contract-attachment migration, send, response, export, audit, docs | S0 | S1 |
| Design | Product Designer | `frontend/docs/design/screens/finance/documents.md` | spec | S0–S2 |

Gates: QA [Backend] and QA [Frontend] per slice; Code Reviewer; QA [Security] (file upload, XML parsing, isolation, payroll visibility, new dependency); Database Architect on S1/S2 migrations and views; QA [Integration & E2E] for the settle-then-upload-retry journey and the export.

## Migration plan

Everything is additive and runs in one finance migration: `SET LOCAL lock_timeout = '5s'`.

1. `CREATE TABLE` `documents`, `document_versions`, `document_links`, the four satellites and `fiscal_notes`, plus `CREATE VIEW` for the derived views.
2. `ALTER TABLE finance.categories ADD COLUMN is_payroll BOOLEAN NOT NULL DEFAULT false` (metadata only).
3. `CREATE INDEX settlements_active_payment_idx ON finance.settlements (title_id) WHERE deleted_at IS NULL AND kind = 'payment'`. `settlements` is not on the large-tables list, so a plain `CREATE INDEX` within `lock_timeout = '5s'` is right. Otherwise the house pattern would be a separate `-- no-transaction` migration with `CONCURRENTLY` (production-data.md) (Amendment 3, L8).
4. Amendment 3 additions: `UNIQUE (id, company_id)` on `finance.titles` and `finance.settlements` (M3). They are supersets of the PK, cannot reject an existing row, and need no proof beyond that note. Also the plain FK indexes and the CHECKs of the rules section. The migration's timestamp sorts after `20261105120000_add_employee_payment_origin` and is picked when S1 is rebased onto the integrated branch (L8).
5. **Fiscal (additive, its own crate):** `fiscal.invoices ADD COLUMN version BIGINT NOT NULL DEFAULT 0`, bumped on every change that publishes `FiscalNoteChanged` (M5). It belongs to slice S0.

Down migration: it refuses with an exception if any document exists (as `allow_payables_without_payee.down.sql`), then drops the views, the tables, the index and the column.

There is no data movement: no existing row changes, and contract attachments stay where they are. The fiscal snapshot back-fill is an event replay by a one-off job, not a migration, and it is idempotent.

Possible later expand/contract steps, not part of this ADR: contract attachments as documents. Fiscal's own move of received files to the bucket is ADR 0018's; finance does not point at fiscal's objects (Amendment 4).

## Consequences

- Finance gains one topic, roughly 7 tables and 4 views. The derived indicators have exactly one SQL definition.
- The kernel gains `nfe`, `MediaType::Xml`, a permission constant and one event. Fiscal changes only by switching parsers and publishing an event.
- An NF-e XML may be stored twice (finance bucket, fiscal bucket after ADR 0018's move); the note record is one (Amendment 4).
- The assistant gets four read operations. It gets no writes and no content.

## Risks

1. **Legal retention counting.** The user's rule is "5 years from the document date". The accountant may count from the first day of the next fiscal year (CTN art. 173), which can be up to a year longer. The constant and the view make this a one-line change, so it is flagged for the accountant.
2. **Company purge erases retained documents.** This is accepted by the user (D-2): the duty passes to the company with the .zip, and the purge now requires a recorded download.
3. **List performance.** Correlated EXISTS over the views is covered by the partial indexes and a seeded EXPLAIN test. Materialized views are rejected because they would store derived state.
4. **XML attack surface.** The kernel parser keeps fiscal's depth guard, its DOCTYPE refusal and the 1 MB limit. QA [Security] reviews the move.
5. **HEIC WASM decoder and EXIF reader.** They are new frontend dependencies, with a supply-chain review. Without the decoder, HEIC from Android or Windows browsers is refused. The EXIF read must not ship the GPS anywhere, so a QA test asserts that the request carries only `captured_at`.
6. **Original name as personal free text** (D-4): it is visible to `title:read` members and the assistant. It is mitigated by the audit personal marking, clearing on purge and output escaping. Users should be told that file names are kept; the PO writes the copy.
7. **Purge waiting on a download** (D-2): the company is blocked until someone downloads the file. After 90 days the platform owner decides through an operator command (Decision 13). Without #23 there is no screen for this, only the console.
8. **Deadlocks** when one document is linked to many targets. Since Amendment 2, one request may carry several targets: their title rows are locked in ascending id order, so two requests cannot deadlock.
9. **Payroll permission.** `payroll:read` is not grantable until the payroll ADR assigns it to a module, so until then only owners see payroll documents.
10. **XML signature verification** in the kernel is new crypto code (own C14N, `rsa`, `x509-cert`). It must be reviewed by QA [Security]. A wrong verdict is soft, because the confirm-to-keep policy never refuses a valid note outright. It is tested against real authorized NF-e fixtures from both companies, plus tampered and wrapped variants.
11. **Restricted note by access key** (Decision 9): a non-Folha member who types or uploads the key of a note already in a payroll account learns that it exists there. This is accepted as minimal and needs QA [Security]'s look.
12. **Privacy heuristics in `privacy.rs`** are name-based. Backend QA must test that a list hides `*_document` values and a get shows them.

## Validation expectations

- Unit: access key mod-11 (valid, wrong check digit, wrong model; Amendment 6: an alphanumeric-CNPJ key from the NT 2025.001 examples, lower-case input upper-cased, a letter outside positions 7–18 refused, the ASCII−48 weighting), boleto 47 (field and general check digits, factor before and after the 2025 reset, factor 0000) and 48 (mod-10 and mod-11, value indicator), the E2E id shape, the XML parse fixtures (moved), the retention date.
- Repository and migration tests:
  - Composite-FK type-target CHECKs, one current version, unique key per company.
  - The indicators: one receipt across 3 settlements (AC-35), reversal (AC-36), offset excluded, divergence by effective amount.
  - The `sem_nota_fiscal` sources.
- HTTP:
  - Permissions per row of Decision 8 (AC-39); another company's document gives 404 on every route, the file included (AC-40); payroll titles.
  - Duplicate 409 / confirm (AC-37); the same bytes give 200; the 11th file gives 422.
  - Settlement saved when the upload fails (AC-38).
- Export: the ZIP has the files and the 3 CSVs (AC-41). Purge job: `outro` immediately, others after `retain_until`, idempotent.
- MCP: classification and catalog tests; no byte or write route is exposed.
- Stock invariant: `attaching_or_linking_a_document_never_moves_stock` (Decision 6, item 5).
- Payroll visibility: `a_member_without_folha_sees_correct_indicators_on_a_payroll_account_with_a_restricted_receipt_and_an_empty_documents_list` (Decision 9), plus `a_document_linked_to_a_payroll_and_a_normal_title_is_hidden_under_both_for_a_member_without_folha` and `a_note_key_held_by_a_restricted_document_answers_restricted_note`.
- Amendment 1:
  - `original_name` sanitation: path segments, control and bidi characters, 255 characters; it never appears in `Content-Disposition` or logs; `q` search with escaped wildcards; it is cleared on purge; it is marked personal and anonymized on a partner purge.
  - `captured_at` bounds; the stored JPEG has no EXIF (frontend test); the request carries no GPS.
  - An offset settlement shows the barter link and never counts as "sem comprovante".
  - S6: no `CompanyPurged` before a complete download is recorded, and an interrupted download records nothing.

## Erratum 1 (2026-11-06): the implicit "link existing" path and Decision 8

**Source.** The recheck of finance documents delta 1 @ 260b0f85 (`inbox/reports/cr-sec-be-attachments-s1.md`, "Recheck", finding 1; earlier S-2). `POST /documents` with an access key that an existing document already holds links that document to the upload's targets (`create.rs` `key_path` → `link_existing`). It is authorized on the **attach** right of each target, while Decision 8 gives "Link" to the owner or `settlement:create` only.

**What the code does today** (read at 260b0f85). The holder is linked in three cases:
1. **Proof of possession.** The upload is the same content: the same signed digest (`same_content`), or the same bytes (the `sha256` of the current version). This is AC-46's "one record per key" for someone who holds the file.
2. **No proof.** The new side has no digest: a typed key, or a photo or PDF of the DANFE, whose key matches. `create.rs` compares digests only when both are known, so this falls through to `KeyPath::Link`.
3. **Override.** The XML has a **different** digest, and the form sends `link_existing=true`, which the `conflicting_content` answer offers (Amendment 5, M8).

The recheck judged the path safe because "the caller must already hold the file and key". That holds for case 1 only. In cases 2 and 3, a member with only `title:update` who knows a key (the key is printed on every DANFE) links an existing document to a title they may attach to. Through that title they can then read the document's fields and file, even when its other links are on targets they cannot see (for example a settlement, without `settlement:read`). Restricted (Folha) holders are still refused, and every link is audited. This is a **read widening**, not only a policy inconsistency. It stays Low: the key is needed, it is limited to the company, and it is audited.

**Ruling for case 1 (decided here; nothing changes for a member).**
- Decision 8 gains a row: **"Implicit link on upload, when the upload is the same content as the holder (same signed digest or same bytes): the attach right of each target."** Holding the identical file is the proof that explicit linking otherwise needs. AC-46 requires the link, and the code already behaves this way.
- Decision 8's "Link" row applies to every other link: the explicit `POST /documents/{id}/links`, and cases 2 and 3 once the PO answers below.

**Cases 2 and 3: options for the PO.** These change what a `title:update`-only member can do, so this erratum does not decide them.
- **(1) Recommended: require the link right (owner or `settlement:create`).** With only the attach right, case 2 answers `409 note_already_attached` and keeps nothing. Case 3 answers `conflicting_content` without the `link_existing` offer.
  - Suggested texts, the PO's to word: "Esta nota já está anexada a outra conta. Quem pode vincular documentos consegue ligá-la a esta conta." Members with the link right see no change.
  - Cost: a member who only attaches to accounts, and wants a paper DANFE (photo or PDF) of an already attached note on a second account, must ask someone who can link.
- **(2) Keep today's behaviour.** The attach right links on the key alone, and Decision 8 is amended to say so. The read widening above is accepted and recorded as a risk.
- **(3) Rejected: link, but hide the document from the caller.** It would add a new visibility rule (a link the caller made but cannot read) for one path.

**Until the PO answers.** The slice is not blocked; the recheck approved it. If (1) is chosen, it is a small finance delta in `key_path`:
- `require_manage` before `KeyPath::Link` when there is no proof of possession, and before honouring `link_existing`;
- three tests: a typed key, a DANFE photo, and a `link_existing` override, each by a `title:update`-only member.

If (2) is chosen, nothing changes in the code, and this erratum is amended.

### Erratum 1, addition (2026-11-06): the PO's choice, and a key held only by a fiscal note

**The PO chose option (1)** (spec @ 3f7bb304, AC-60).
- Cases 2 and 3 above need the **link right**: owner or `settlement:create`.
- A member with only the attach right gets `409 note_already_attached`, with the PO's text. On a conflict, no `link_existing` offer is made.
- Case 1, same content, keeps the attach right.
- The finance delta is the one described above: `require_manage` in `key_path` before `KeyPath::Link` without proof of possession, and before honouring `link_existing`, plus the three tests.

**A key held only by a fiscal note** (imported or issued, with no finance document holding it). This is the PO's follow-up, read at `build/be-attachments-s1` @ 260b0f85, `create.rs` `key_path`, the `fiscal` branch.

**What the code does.** Finance does not link anything there. It **creates a new finance document** from the caller's own upload (their bytes, or their typed fields), and only sets `document_invoices.fiscal_invoice_id` to the note's id.

**No read widening.** Of the fiscal note, the caller receives only:
- its id (`fiscal_invoice_id` in the answer, `fiscal_note.invoice_id` in `xml-preview`);
- the fact that a note with that key exists.

The caller holds the key already. Every field, file and link of the fiscal note is still behind fiscal's own rules: `GET /invoices/{id}` and its byte routes need owner or `invoice:read`. A payroll-hidden note answers 404 there, as ADR 0018 Decision 12 says. The title's "sem nota fiscal" indicator turns off, which is the intended effect of attaching a note. AC-60's rule is therefore **not needed** on this path, and the attach right stays enough.

**One correctness gap on this path (no change to what a member can do).**
- **Today.** `create.rs` refuses a different signed digest with `conflicting_content` (`existing: None`) unless the form sends `link_existing=true`. With that flag it **keeps the conflicting XML** as a new document pointing at the fiscal note. Amendment 5, M8 says "the new file is not kept", so one key would end up with two different contents in one record.
- **Why it is not reachable from the screen.** The answer offers `link_existing` only when a finance document exists (`existing: Some`). Only a hand-made request reaches it.
- **Ruling.** When the holder is a fiscal note only, `link_existing` is **ignored**: a different digest always answers `409 conflicting_content` and keeps nothing. There is no finance document to link to.
- **Test:** `link_existing_on_a_fiscal_only_conflict_keeps_nothing`.
- **Delivery.** Same finance delta as AC-60.

**ADR 0018 does not change.** Its side, the import of a key held only by a finance attachment (AC-33, user decision 2a), needs `invoice:create`. It shows `attached_to` under Amendment 1, M3's visibility (a generic text without `title:read` or Folha), so the mirror case is already covered.
