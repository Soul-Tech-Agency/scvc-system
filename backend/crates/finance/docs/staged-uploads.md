# Files sent in parts

ADR 0029 (`docs/adr/0029-chunked-resumable-upload.md` at the repository root), slice S1-F. `app` receives the parts; this module only uses a whole staged file, through the kernel's `StagedUploads` (`crates/shared_kernel/docs/file-storage.md`).

## Routes and targets

| Purpose | Route | `target` object |
|---|---|---|
| `finance_document` | `POST /documents` | `{ type, links: [{ target, id }] }` |
| `finance_document_replace` | `POST /documents/{id}/replace` | `{ document_id }` |
| `finance_contract_attachment` | `POST /contracts/{id}/attachments` | `{ contract_id }` |
| `finance_partner_contract_attachment` | `POST /partner-contracts/{id}/attachments` | `{ partner_contract_id }` |
| `finance_service_contract_attachment` | `POST /service-contracts/{id}/attachments` | `{ service_contract_id }` |

`POST /documents/xml-preview` stays a single request.

- **The target's key** comes from one place, `application/usecases/staged_upload.rs` (`document_key`, `record_key`), used by the precheck and by the route. It holds the purpose, and the type and the sorted targets of a document, or the record's id.
- **Precheck** (`upload_prechecks`, one per purpose): a member's session, never a key or the assistant; then the route's own `authorize`, so both refuse with the same code and text; then the declared size, on `size_bytes`. An object of another shape answers 422 `invalid` on `target`.

## Using the file

The form carries the text parts `upload_id` (a UUID) and `file_name` in place of `file`; the other parts don't change.

1. The route's checks before the body run as for `file`.
2. On the two documents' routes, an `Idempotency-Key` already used answers its replay, without a claim: the digest of the version it stored stands for the file's. The upload named by the retry is not compared with the first one.
3. The file is claimed. A refused claim passes through (404, 409, 410, 422) with nothing stored.
4. Its bytes go where the request's go: type, size and SHA-256 are always read from them, never from what the browser declared, and nothing is saved before the last byte was checked.
5. A saved answer settles the upload: a new record, the same bytes already there, or a nota fiscal linked. Any other one releases it, `possible_duplicate`, `conflicting_content` and `verified_xml_available` included, so the confirmed resend uses the same `upload_id`. A settle or release that fails is logged, without ids, and never changes the answer.

No claim, settle or release runs inside a database transaction.

| Form | Answer |
|---|---|
| both `file` and `upload_id`, or neither | 422 `invalid` on `file`, "Envie exatamente um arquivo." |
| `upload_id` not a UUID, or without `file_name`; `file_name` with `file` | 400 `bad_request` |

## Wiring

`app` wraps the finance routers with `with_staged_uploads(router, uploads)` and hands `upload_prechecks(...)` to its upload routes (slice S1-A). A router not wrapped takes `upload_id` as an unknown part (400) and works as before.
