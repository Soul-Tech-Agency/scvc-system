# Documents attached to payables, receivables and settlements

Typed documents (nota fiscal, boleto, cupom, contrato, pedido, comprovante, recibo, outro) with structured fields, linked many-to-many to titles (contas) and settlements (baixas), with derived indicators and list filters. Design: ADR 0016 (`docs/adr/0016-document-attachments.md` at the repository root) with its Amendments 1–6; spec `docs/product/features/document-attachments.md` (AC-1..AC-59). The file rules (types from the bytes, limits, the device's photo reduction, private storage, purge) are the kernel's (`crates/shared_kernel/docs/file-storage.md`); this file is how `finance` applies them.

## Entities

- **`Document`** (`finance.documents`): id, company, `doc_type` (immutable), optional `description` (contrato, pedido, outro; ≤ 200), `version` (optimistic lock, bumped on edits and replaces), `created_by/at`, `updated_at`, `purged_at`. "Removed from the screens" is derived: a document with no **visible** link is hidden. `refund` marks the proof that the money of a reversed payment came back (below).
- **`DocumentVersion`** (`finance.document_versions`): one stored file; `number` 1, 2, 3…; media `photo` (JPEG, PNG; 10 MB), `pdf` (20 MB) or `xml` (NF-e, 1 MB); `size_bytes`, `sha256`; `original_name` (the user's file name, personal free text, searchable through `original_name_search`) and a photo's `captured_at`; `superseded_by/at` on replace; `purged_at`, `objects_deleted_at`. The object key is `finance/<company_id>/<version_id>` (and `.preview` for a photo). Exactly one current version.
- **`DocumentLink`** (`finance.document_links`): document → title or settlement, `linked_by/at`, `unlinked_by/at`. Append-only: an unlink sets `unlinked_*`; rows are deleted only by the company purge and the hard title purge.
- **Satellites** (one per shape, `source` `manual`/`xml`/`digitable_line`/`extracted`): `document_invoices` (nota fiscal: access key, number, series, issuer and recipient CPF/CNPJ, issuer name, issue date, total, `fiscal_invoice_id`, `signature`, `content_digest`: the kernel's recomputed `infNFe` digest, set only when the digest check passed, never the file's claimed `DigestValue`), `document_boletos` (digitable line, due date, amount, beneficiary), `document_payment_proofs` (comprovante and recibo: paid on, amount > 0, bank, `transaction_id` upper-cased), `document_receipts` (cupom: date, amount, establishment, NFC-e key).

### Field rules

- Texts trimmed, ≤ 200, no control characters; money in cents, capped at R$ 100 bilhões; CPF/CNPJ through the kernel `Document` (alphanumeric CNPJ included).
- Access keys: 44 characters `[0-9]{6}[0-9A-Z]{12}[0-9]{26}`, mod-11 over ASCII − 48 (NT Conjunta 2025.001); model `55` for a nota fiscal, `65` for an NFC-e.
- Boleto: 47 digits (three mod-10 fields, mod-11 general digit, amount from the last 10, due date from the factor with the 2025-02-22 reset, the date closest to today winning) or 48 digits starting with `8` (mod-10 or mod-11 by the third digit, amount only for `6`/`8`, no due date). With a line, the due date and amount come from it and cannot be typed (`field_read_from_file`).
- A nota fiscal read from an XML has every field locked (`field_read_from_file`); a replace by another XML re-reads them.
- Type vs target: titles take nota fiscal, boleto, cupom, contrato, pedido, outro; settlements and the payments of card bills take comprovante, recibo, outro (also a database CHECK). A comprovante or recibo on a barter offset is refused (`offset_has_no_payment`).

## Visible and counting links (Amendment 3, H1)

- **Visible**: not unlinked, the document not purged, the title (direct or the settlement's) not removed. A **reversed settlement stays visible** ("baixa estornada"), and so does an undone payment of a card bill (`card_bill_payment`, `docs/card-bills.md`), which has no title. Visible links drive the screens, "last link", the 10-per-target limit, retention and purge.
- **Counting**: a visible title link, or a visible link to an active receipt-bearing settlement (not reversed, `kind IN ('payment', 'intercompany')`: ADR 0025 Delta 8, AC-36; a barter `offset` never counts). Counting links drive the indicators. "Active payment" below means such a settlement.

## Proof of a refund ("Comprovante da devolução", user, 2026-12-29: CVR-30, CVR-P2, CON-27, BAL-30, FIS-09)

A `comprovante` with `refund = true` (`POST /documents`, `refund=true`; only at the upload, never changed later) proves that the money of a settlement came back. It is attached to the live settlement **before** the reversal and stays on it, visible in "Documentos" of the account. The rule that asks for it is in `docs/titles-and-settlements.md` (Settlement, `remove`). A payment kept as the customer's credit asks for none: its money didn't go back. When the credit is returned, the proof is attached to that reversed payment, the only case in which a reversed settlement takes a document; while no live return used it, a wrong file is unlinked, replaced or edited like any other.

- Who sends it: owner or `settlement:delete` (not `settlement:create`), only to settlements the rule covers, in open months (`refund_proof_not_asked`, `period_closed`).
- It never counts as the payment's receipt: the views `document_counting_links`, `payment_proof_balances`, `titles_missing_receipt` and `titles_receipt_mismatch`, and `receipt_missing`, leave it out.
- It is not the proof of the payment: a file with the bytes of any version of any other document ever linked to the settlement, unlinked ones included, doesn't count (`refund_proof_is_payment_proof`). A person who sends another picture of the same paper is not caught.
- Once the settlement was reversed on it, or a live return of the credit uses it, the proof is not unlinked, replaced nor edited (`refund_proof_kept`), checked again under the document's lock. Undoing the return frees it. Each link says so in `proves_refund`.
- One transfer may cover several payments: linking a proof to one more (`POST /documents/{id}/links`) answers 409 `possible_duplicate`, as the upload does, until `confirm_duplicate=true`.
- One proof per settlement has a place beyond the limit of 10 (`TargetInfo::is_full`): it is taken with 10 documents there, and never uses the place of a receipt.

## Indicators and filters (Decision 3)

Set-shaped views, never stored: `titles_missing_receipt`, `titles_missing_invoice`, `titles_receipt_mismatch`, `payment_proof_balances`, plus `document_visible_links`, `document_counting_links`, `payroll_titles`, `restricted_documents`, `document_retention`.

- `missing_receipt` ("sem comprovante"): an active payment without a counting comprovante/recibo.
- `missing_invoice` ("sem nota fiscal"): no counting nota fiscal on the title, no active fiscal note for its operation (`fiscal_notes.operation = titles.origin`, `operation_id = origin_id`), none linked to the title (`fiscal_notes.title_id`), and the title was not made from an active note (`fiscal_notes.invoice_id = titles.fiscal_invoice_id`, ADR 0018 M2: a fourth `NOT EXISTS`); the receivable of a sale's share (`sale_allocation`) is also covered by an active note of its sale, and a title's notes include it (#121).
- `receipt_mismatch` ("divergência"): a receipt's amount ≠ the sum of `amount + interest − discount` of its active payments ("juros e multa" is `interest`).
- `GET /titles` takes `receipt=with|without`, `invoice=with|without`, `mismatch=true`, appended only when set, and for the target picker `q` (description, case-insensitive) and `payroll=false` (payroll accounts left out). `receipt=with` needs at least one active payment, every one with a receipt.
- Every title in the list and the get carries `payroll`, `documents_restricted`, `indicators { missing_receipt, missing_invoice, receipt_mismatch }` and `documents_count`; each settlement of `GET /titles/{id}` carries `documents_count` and `receipt_missing`.
- The indicators are computed over every document, Folha-restricted ones included.

## Payroll (Decision 9)

- A payroll title: `origin = 'employee_payment'` or its category `is_payroll` (owner-only toggle on `PATCH /categories/{id}`, expense categories only).
- A document is **restricted** when `restricted_sticky` is set (a payroll title that was purged or changed to a category that is not payroll) or any link row it ever had (unlinked, reversed and removed included) targets a payroll title, one of its settlements, or a payment of a credit card's bill with the payroll in it (`docs/card-bills.md`); only the category toggle declassifies, and it does not reach `restricted_sticky`: that flag is never cleared (fails closed; the document goes at the end of its retention).
- A document of a payroll title stays restricted when the title changes category: the write of the title sets `restricted_sticky` on its documents, on those of its settlements, on those of the payments of the card bills that have its purchase or its refund, and on those of the inter-company titles of its payments and of their refunds, in both companies.
- The inter-company titles of a payment of a payroll title (ADR 0025) and of its refunds, and their settlements, count as payroll here, in both companies (every payment whose paid title or whose other company was purged counts too, whatever the title was): its documents are restricted and attaching to it needs `payroll:read`. The payment and the title themselves stay visible to people. The rule is one SQL text (`infra/database/payroll_records.rs`), shared with `find_payroll_record_ids`.
- For an assistant caller, a document with any link row to a title of an employee partner, or to one of its settlements, is restricted too (`PartnerDirectory.employee_ids`).
- Totals, `by_type`, `documents_count`, `links_count` and the duplicates' notice count only what the caller sees.
- Without the Folha permission (`payroll:read`, the owner always has it) a caller never sees a restricted document; an assistant caller (a token of an assistant connection) never has it, the owner's included (#111, AC-8c), so it never sees a restricted document nor attaches to a payroll account: not in lists, gets, files, duplicates; `documents_count` and the settlements' blocks are `null` and `documents_restricted` is true; the indicators stay. A nota fiscal whose key is held by a restricted document answers 409 `restricted_note`.

## Permissions (Decision 8)

| Action | Who |
|---|---|
| See an account's documents | owner or `title:read`; its settlements' also need `settlement:read` |
| See a settlement's documents | owner or `settlement:read` |
| Attach to an account | owner, `settlement:create` or `title:update` |
| Attach to a settlement | owner or `settlement:create` |
| Attach the proof of a refund | owner or `settlement:delete` |
| Link, unlink, edit fields, replace | owner or `settlement:create` (and attach permission on each new target) |
| Implicit link on upload, the same content as the holder (same content digest or same bytes) | the attach permission of each target (Erratum 1, AC-60) |
| Prior versions | owner only |
| Payroll accounts | every row above also needs `payroll:read` |

## Routes

`documents_router` (merged by `app`, which sets the upload limits on the two multipart routes):

- `POST /documents` — multipart: `type`, typed fields by name, `links` (JSON `[{target, id}]`, 1–50), optional `description`, `captured_at`, `confirm_duplicate`, `confirm_unverified_signature`, `link_existing`, `upgrade_existing`, then `file` last (or `upload_id` and `file_name` in its place, `docs/staged-uploads.md`); header `Idempotency-Key` (UUID). 201 created; 200 for a replay, the same bytes already on every target, or a nota fiscal already attached that was linked (`linked_existing: true`).
- `POST /documents/{id}/replace` — multipart `captured_at`, `confirm_unverified_signature`, `file` (or `upload_id` and `file_name`); `Idempotency-Key`.
- `POST /documents/xml-preview` — multipart `file` (NF-e XML): the fields, the real verdict of the shared verifier (`signature`, `verified`, and `signature_text`: the AC-35 text, `null` when verified), `fiscal_note`, `existing_document` (`null` when none or not visible, Folha included), `duplicates`, `restricted_count`. Stores nothing.
- `GET /documents/duplicates?sha256=&access_key=&transaction_id=` — `{ duplicates, restricted_count }`.
- `GET /documents?type=&from=&to=&title_id=&settlement_id=&q=&duplicate=` (paged ≤ 100; `q` searches the original name and the description, case- and accent-insensitive), `GET /documents/{id}`, `PATCH /documents/{id}` (flat fields, `description`, `version`).
- `POST /documents/{id}/links` `{ links }`, `DELETE /documents/{id}/links/{link_id}` → `{ data: { last_link, outcome: kept|retained|purged } }`.
- `GET /documents/{id}/file`, `/preview`, `/versions`, `/versions/{number}/file` — every byte route sends `Content-Disposition: attachment` with the system name, `X-Content-Type-Options: nosniff`, `Content-Security-Policy: default-src 'none'; sandbox`, the stored content type, `Cache-Control: private, no-cache` and `ETag`.
- `GET /titles/{id}/documents` — `{ own, settlements: [{ settlement_id, reversed, kind, net, settled_on, offset, documents }], by_type, documents_restricted }`.
- `GET /settlements/{id}/documents`.

The file's standardized name is `<tipo>-<ref>-<n>.<ext>` (`ref`: the note number, else the document's date, else the id's first 8 characters; `n`: the version number). The original name never reaches a header, a key, an export path or a log. The withholding competence (ADR 0028, `docs/withholdings.md`) reads it only to find an NF-e key (a maximal run of exactly 44 ASCII digits) on a nota fiscal linked to a purchase's payable; it is never logged, audited, or answered there (the dry run names the document's id). A nota fiscal created with a link, linked, unlinked, edited, or replaced on a purchase's payable resolves that purchase's competence in the same transaction (see Concurrency in `docs/integration.md`).

## Saving (Decision 4)

Checked before the body: permissions, targets alive, a settlement not reversed (`settlement_reversed`), the limit of 10 visible links (`attachment_limit`). The file streams to the bucket counting its size and SHA-256 (an XML is read whole and parsed first, a photo gets a preview); then, in one transaction, the targets' titles are locked in ascending id order, the idempotency row is inserted first, the targets and the limit are checked again, and the document, version, satellite, links and audit records are saved. Stored objects of a request that is not saved are deleted (the `Unsaved` guard). After a dropped request or a save that answered an error, they are deleted only once the repository, waiting for a commit in flight, answers that the version was not saved; when it can't tell (a lock timeout, a failed read), they are kept and a warning is logged.

- Same bytes on every target: 200 with the existing document. Same bytes elsewhere or the same transaction id: 409 `possible_duplicate` (resend with `confirm_duplicate=true`). Same access key: the existing nota fiscal is linked (Decision 6, Amendment 5 M8: known and different content digests answer 409 `conflicting_content`; an unverified note and a verified XML with a content digest answer 409 `verified_xml_available`, `upgrade_existing=true` replaces it; both need the link permission, without it `upgrade_existing` is ignored). Who may link (Erratum 1, AC-60): the same content needs only the attach permission; otherwise the link permission, and without it the answer is 409 `note_already_attached`, or `conflicting_content` without the offer, nothing kept. The proof is checked against the holder read before the write transaction; a concurrent replace of the holder is not rechecked (accepted). A note held only by fiscal has nothing to link: a different digest is always `conflicting_content` and `link_existing` is ignored.
- An NF-e XML goes through the one shared reader (`shared_kernel::nfe::read_verified`, adapter `documents::nfe::KernelNfeReader` with the `TrustAnchors` `app` hands to `documents_router`); anything but a verified chain answers 422 `signature_not_verified`, whose message is the verdict's text (invoice-import AC-35, `documents::nfe::signature_text`), unless `confirm_unverified_signature=true`, and is kept with its verdict. The verdict stored is the kernel's (`valid`, `valid_legacy_chain` — both verified — `valid_unchained`, `invalid`, `absent`); the verification runs in `spawn_blocking`. Two notes have the same content only by the kernel's `nfe::same_content` (both `ContentDigest`s known and equal, algorithm included); the column keeps its stored form, `sha1:<base64>` or `sha256:<base64>`.
- A JPEG with any APP1 (EXIF or XMP) or APP13 segment, a PNG with `eXIf` or a text chunk holding XMP or a raw EXIF/IPTC profile, or a photo whose segments cannot be walked, answers 422 `photo_has_metadata` (the device strips EXIF; this catches a bypass, it is no metadata guarantee: trailing bytes, JPEG COM/APP2 and PNG `iCCP` are not inspected). `captured_at` is untrusted: kept only for a photo, between 2000-01-01 and now, and never used for retention.

## Retention and purge

- Every type but `outro` is retained `shared_kernel::retention::FISCAL_DOCUMENT_YEARS` (5) from the document date (the job compares it with `retention::purgeable_through(today)`) (issue, due or payment date; else the upload day in Brasília), with a floor of 30 days after its last unlink. `outro` is purged when its last visible link goes (in the unlink transaction) or by the job.
- The daily job (`purge_expired_documents`, run by `app` at 03:00 Brasília) selects in keyset batches of 500, then per document locks with `SKIP LOCKED`, re-checks, marks the document and versions purged, clears the names and description, deletes the satellite and audits, commits, and only then deletes the objects and stamps `objects_deleted_at`; a second pass retries the deletes that failed. A document not purged, or a file still stored after the second pass, doesn't stop the others, and the job ends as failed and tries again the same day (`app/docs/jobs.md`, Failures). It also deletes idempotency rows older than 24 h.
- The hard title purge (and the removal of a fixation with its receivable) audits the links of the title and of its settlements, then in its transaction locks the title, refuses with a conflict if a link appeared after the audit, sets `documents.detached_at` (the retention floor) and `restricted_sticky` (when the title is payroll: the restriction survives the link rows), and deletes exactly the audited links.
- The company purge deletes `document_idempotency`, `document_links`, the satellites, `document_versions`, `documents`, `fiscal_notes` before settlements and titles; the `finance/<company_id>/` folder goes first.

## Export

`financeiro/documentos/<tipo>/<file_name>` for the current version of every document not purged, `.../versoes/<file_name>` for prior versions, and `financeiro/documentos.csv` (every field, original name, capture date, status, duplicate flag, "Comprovante da devolução"), `financeiro/documentos_vinculos.csv` (every link, unlinked ones included, with "baixa estornada"), `financeiro/documentos_versoes.csv`.

## Audit

`finance.document.create` (with its first link), `.link`, `.unlink`, `.update`, `.replace`, `.purge`, `.conflict_detected`. Metadata only, never content. Personal fields: the description, the original name, issuer/beneficiary/establishment names, the bank, every `*_document`. `subject_ids` are the targets' partners; `read_permission` is `payroll:read` for restricted documents, else `title:read`.

## Fiscal notes projection

`finance.fiscal_notes`, fed by the kernel's `FiscalNoteChanged` (subscriber `finance.FiscalNoteChanged`, `fiscal_note_subscriber`; upsert by `source_version`; `status = 'purged'` deletes the row and clears `fiscal_invoice_id`), with no unique key; an `operation = 'title'` note maps to `title_id`. The attach and the subscriber serialize per access key (`pg_advisory_xact_lock('finance-nfe:<company>:<key>')`), so `document_invoices.fiscal_invoice_id` is always filled.

## Errors

| Code | Status | When |
|---|---|---|
| `invalid` (`file`, a field, `links`) | 422 | type, size, empty, an XML that is not an NF-e or not a nota fiscal, homologation, a bad key or line |
| `attachment_limit` | 422 | the target already has 10 visible documents |
| `settlement_reversed` | 422 | a new link to a reversed settlement |
| `offset_has_no_payment` | 422 | a comprovante or recibo on a barter offset |
| `refund_proof_not_asked` | 422 | the proof of a refund on another type or target, or on a settlement the rule doesn't cover |
| `refund_proof_is_payment_proof` | 422 | the proof of a refund with the file of the payment |
| `payment_proof_is_refund_proof` | 422 | a receipt with the file already there as the proof of the refund |
| `refund_proof_kept` | 422 | unlinking, replacing or editing a proof a reversal or a live return of a credit was made on |
| `field_read_from_file` | 422 | editing a field read from the XML or the boleto line |
| `signature_not_verified` | 422 | an XML without a verified signature chain |
| `idempotency_key_reused` | 422 | the same key with another request |
| `photo_has_metadata` | 422 | a photo still carrying EXIF |
| `possible_duplicate` | 409 | same bytes elsewhere or same transaction id |
| `conflicting_content`, `verified_xml_available` | 409 | the same access key with another content, or a verified XML for an unverified note |
| `note_already_attached` | 409 | the key is held, no proof of the same content and no link right; nothing kept (AC-60) |
| `restricted_note` | 409 | the key is held by a Folha-restricted document (comes first, AC-59) |
| `access_key_in_use` | 409 | a typed key already held by another note |
| `conflict` | 409 | a concurrent change (`version`) |

## Tables

All in schema `finance`, each with `company_id` and company-scoped composite foreign keys (`(document_id, company_id, doc_type)`, `(title_id, company_id)`, `(settlement_id, company_id)`; `UNIQUE (id, company_id)` on titles and settlements), NO ACTION on titles and settlements: `documents`, `document_versions`, `document_links`, `document_invoices`, `document_boletos`, `document_payment_proofs`, `document_receipts`, `document_idempotency` (primary key `(company_id, caller_kind, caller_id, key)`, `caller_kind` `user` or `integration` from the actor: a key and a member may share an id, ADR 0018 G-7), `fiscal_notes`; `categories.is_payroll`; `contract_attachments.original_name`. Migration `20261105130000_add_documents`; its down refuses while any document, payroll category or kept original name exists. `documents.refund` (only true on a `comprovante`): migrations `20270215100000_add_documents_refund`, whose down refuses while a proof of a refund exists, and `20270215100100`.
