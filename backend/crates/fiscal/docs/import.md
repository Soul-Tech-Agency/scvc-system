# fiscal: importing received notes (ADR 0018)

Members and integration keys import received NF-e by XML, PDF (DANFE) or `.zip` into a **batch**: the files are staged in the bucket, analysed, and kept as notes only on confirm. ADR 0018 (with Amendments 1 to 4 and K-F to K-H) is the source; this file is what the code does.

## Batch and creator

- A batch (`fiscal.invoice_imports`) belongs to its **creator**, `Creator { kind: user | integration, id }`, stored as `created_by_kind` / `created_by`. Every batch route needs the creator **and** owner, `invoice:create` **or `invoice_import:create`** ("Notas fiscais: importar notas recebidas", user decision K-2 (a); checked in the handler and in the use case, `import::may_import`); anyone else, the owner included, gets 404.
- `invoice_import:create` only imports: `POST /invoices` accepts it too, but issue and retry keep `invoice:create` only, and cancel keeps `invoice:update`. A caller whose only right is `invoice_import:create` that sends `operation`/`operation_id` on `POST /invoices` gets 403 `invoice_link_not_allowed` on `operation_id` before anything is stored (spec AC-41); linking is done later on the note screen. Ownership, the list and the open-batch count always filter by `(kind, id)`, never by the id alone.
- `source` (`screen`, `assistant`, `integration`) is derived: a key's batch is `integration`, an assistant batch is always a member's (`CHECK`).
- Status: `open` (24 h) → `confirming` → `confirmed`; or `expired` / `discarded`. `confirmed_by_kind` / `confirmed_by` are written together; the expiry job's resume confirms on behalf of the creator.
- Limits: 3 open batches per member, **1 per key** (also `invoice_imports_one_open_per_key`, whose 23505 answers 422 `invoice_import_limit`), 10 per company, 100 files and 200 MB staged per batch, XML 1 MB, PDF 5 MB, zip 50 MB, 5 zips expanding at once.

## Routes

| Route | Does |
|---|---|
| `POST /invoice-imports`, `GET /invoice-imports` | create; list the caller's own batches |
| `GET /invoice-imports/{id}`, `DELETE /invoice-imports/{id}` | the batch with its rows (read-time enrichment: partner, link suggestion, `attached_to`); discard |
| `POST /invoice-imports/{id}/files` | upload one file (multipart `file`); same bytes in the batch answer 200 with the existing row; a zip answers 202 |
| `PATCH` / `DELETE /invoice-imports/{id}/files/{file_id}` | PDF fields or key (A5); discard a row |
| `POST /invoice-imports/{id}/confirm`, `GET …/summary.csv` | confirm with `analysis_sha256` and one item per row; the per-file summary |
| `GET /invoices/{id}` | adds the A7 detail: `signature_problem`, `signature_kept_by(_name|_at)`, `protocol`, `duplicatas`, `title` (`{hidden: true}` without `title:read`, or a payroll title without `payroll:read`), `purchase` and `is_entry` (see The purchase registered from a note in `docs/invoices.md`), `link_suggestion` (owner or `invoice:update`; see Link suggestion), `purge_on_removal` |
| `GET /invoices/{id}/partner-draft` | the counterpart: the registered partner, or a draft from the stored XML (read again) or from the typed name and document; 422 on an issued note |
| `GET /invoices/{id}/future-delivery` | the sale for future delivery the note belongs to: see The notes of a sale for future delivery |
| `POST /invoices` (hand attach) | 201 `{restored: false}`; on a removed key, a member's attach restores it: 200 `{restored: true, ignored}` (A10); a retry with the same `Idempotency-Key`: 200, see Hand attach retries |

`Idempotency-Key` (a UUID header) on the upload is kept in `fiscal.invoice_import_idempotency`, keyed by `(company_id, import_id, caller_kind, caller_id, key)` with the file's SHA-256 as `request_hash`. The same key with the same file in the same batch answers that row; the same key with another file in the same batch answers 409 `idempotency_key_reused`. Keys are per batch (K-I L1, ADR 0018 Note 1): the same key in another batch is a new request, and an answer never returns a file of another batch.

## Hand attach retries

`POST /invoices` takes an optional `Idempotency-Key` (`crates/shared_kernel/docs/register-retries.md`), kept in `fiscal.write_idempotency` for 7 days. The request's hash is of the typed fields and the SHA-256 of each file, not of the multipart body; it is never logged, audited or exported.

- The same key, fields and files again answer 200 with the note the first request attached or restored, as it is now, always `restored: false` and `ignored: []`, and save nothing. Removed since: 422 `idempotency_record_removed`.
- A refusal (`AttachRefusal` or any other error) keeps no key.
- A caller without `invoice:read` gets the note only while its data and its operation are the ones he sent; otherwise `data` has only its `id`, as right after a restore (see Hand attach restore).

## Stored objects

The upload and the zip job store an object before its row. When the save answers an error, the object is deleted only after a check under the batch's lock (waits up to 5 s) finds neither a row, a note file nor a pending deletion for its key: a COMMIT can succeed and lose its answer. If the check fails, the object is kept with the `import_object_unconfirmed` warning, which carries only ids: the file's (the zip's, for its entries) and those of the kept objects. An upload that stops before its save (an earlier error, or the request was interrupted) gets the same check in the background. When the server itself goes down mid-upload, the object stays until the company's purge. The upload still answers the error; sending the same bytes again answers the saved row.

## Confirm

- Each XML is analysed again on confirm. New verified notes are kept; an unverified signature is kept only with `keep_unverified_signature` (the member's word, stored as `signature_kept_by`); a removed key comes back only with `restore`, linked to its purchase or to nothing (`docs/invoices.md`, The purchase registered from a note); `upgrade` replaces a typed or unverified note's XML with a verified one (once).
- **Integration keys (K-B, user decision K-1 (a)):** a key's stored decisions never hold `keep_unverified_signature` or `restore`; they are stripped when the confirm writes them and again on resume (G-3). A key batch's row that needs one ends `refused` with `signature_not_verified` or `removed_note_needs_member`; the member re-sends those files in a batch of their own.
- The same rule on the hand attach (G-1): from a key, `keep_unverified_signature` is ignored, a **new** note whose XML signature is not valid answers 422 `signature_not_verified` on `xml` with `reason` (nothing stored), and a removed key answers 409 `removed_note_needs_member`, restoring nothing. A member's hand attach of a new note does not check the signature (unchanged).
- Audit: `fiscal.invoice_import.create` and `.confirm` carry `source`; each note's `fiscal.invoice.import` / `.restore` carries `batch_source` (its `source` field is the note's: `xml` or `pdf_typed`), and `.restore` the link before and after.

## Hand attach restore (A10, members only)

The answer shows the restored note to a caller with `invoice:read`, or when its data and its operation are the ones he just sent. For anybody else `data` has only its `id`, and `ignored` never says `xml` nor `pdf`: it would tell what the removed note had.

| Sent | Restored note has | Result |
|---|---|---|
| XML | an XML with the same content: the same signed digest, or the same bytes when one of them has none | not stored again, `ignored: ["xml"]`. The note comes back whatever its XML is: a CT-e, a note of the test environment, or one that names no document of the company, as at the first attach |
| XML | an XML with another content | 409 `conflicting_content` on `xml`; nothing restored |
| XML | no XML | an NF-e the import would take (model 55, production, naming the company): added with its details; unverified needs `keep_unverified_signature=true`, else 422 `signature_not_verified` on `xml` with `reason`. Any other: 422 `invalid` on `xml`, nothing restored; the note comes back with its PDF and its key |
| PDF | a PDF / none | `ignored: ["pdf"]` / added |
| typed fields | any | `ignored: ["fields"]` |
| `operation` + `operation_id` | no purchase | applied, or refused with `invoice_has_title`; a refusal restores nothing |
| `operation` + `operation_id`, or none | a purchase not canceled | comes back linked to it; another operation is refused with `invoice_has_purchase`, and nothing is restored |

## Link suggestion

`link_suggestion` is the one operation the note seems to belong to: `kind` (`purchase`, `input_purchase`, `freight` or `sale`), `id`, `label` ("Compra", "Compra de insumos", "Frete" or "Venda") and `date`. It is computed at each read, on the note's page and in the rows of an import, before and after the confirm. It is never stored and never applied: a person links the note, with `PATCH /invoices/{id}`.

- **Which:** of the note's partner (registered, not removed), for exactly its total, up to 30 days before or after its date, not canceled or undone, and with no live note. Exactly one, or none. An account is neither suggested nor counted: a note can't be linked to one.
- **To whom:** whoever may read that kind (`purchase:read`, `input_purchase:read`, `freight:read`, `sale:read`), a member or an integration key. It is asked after counting: two that match are two, also when he may read only one of them.
- **None** when the note is linked, removed, already made an account from its duplicatas, or is held by the purchase registered from it (the same for who doesn't see purchases); on a row that was not imported; on every row of a batch that would get the same operation (two equal notes, one purchase: the person chooses which one is its); and when 20 operations are that near, the most `finance` answers, because there may be others. The answer to one upload or to one `PATCH` of a file doesn't look at the other rows; the batch does.
- **Never in the way:** when the search fails, or takes more than 3 seconds, the reason goes to the log and nothing is suggested. The note's page, the batch and the confirm answer as usual.

## The notes of a sale for future delivery

One sale has the **invoice note**, of the whole value, and a **trip note** with each delivery (backlog #109, `docs/product/features/future-delivery-note.md`).

- **Which one a note is** comes from the codes of its items (`crates/shared_kernel/docs/nfe.md`). A normal exit note (`finNFe` 1) with other codes is a trip note too when its XML names an invoice note of the same issuer that the company has (AC-10), and at most 20 notes of that issuer. A complementary note (`finNFe` 2) is neither, whatever its codes: it charges something more, and makes its account (AC-14). The rule is in one place, `usecases/invoice/future_delivery.rs`, for the account from the duplicatas, the purchase a note fills, and this route. Nothing is stored: the kept XML is read at each request.
- `GET /invoices/{id}/future-delivery` (owner or `invoice:read`, any company) answers five fields, all empty for a note without an XML that can be read and, for any other note, all but `company_role`:
  - `kind`: `invoice`, `trip`, or `null`;
  - `company_role`: `recipient` or `issuer`, by the documents in the XML; `null` when neither is the company's. `GET /invoices/{id}` answers the one kept by the import, so a note attached by hand has it only here;
  - `invoice_note` `{ id, number }`: the note of the whole value that a trip note names. `id` is `null` when the company doesn't have it: never imported, removed, or of another company. It is `null` when the file names none of the issuer's, or only notes that are something else, and, without `payroll:read`, when the note is linked to a payroll account. Of several, the first the company has, among the first 20 of the file;
  - `link_suggestion` `{ kind, id }`: the purchase that the invoice note is in, of inputs or of grain, not canceled, even with a note already. For who has `invoice:update` and reads that kind, while the trip note has no link, no purchase, and no account of its own. The screen shows it before the one of `GET /invoices/{id}`, and links with `PATCH /invoices/{id}`, by its rules;
  - `another_input_purchase`: the two notes are in different purchases of inputs. Each load of grain has its own purchase, so grain is never told.

## The account from the duplicatas

Importing or linking a note never creates an account. On the page of a received note whose XML has duplicatas, a person may start one already filled in, "Criar conta a pagar a partir das duplicatas" ("a receber" when the company is the note's issuer). Nothing is saved before the confirmation; then the note has one account, with one installment per duplicata, and confirming again answers that same account.

- **Who:** the owner, or whoever has both `title:create` and `invoice:read`, a member or an integration key. Not the assistant: the two operations are `closed` to it.
- **Before:** the note is not an entry one (`tpNF` 0: its issuer's purchase, be it the company or a customer) nor one of a sale for future delivery (above), its other side is a registered partner, it is linked to no operation, and the months of the note and of the installments are open. The routes (`GET /fiscal-notes/{invoice_id}/title-draft` and `POST /titles/from-fiscal-note`), the refusals and the warnings are `finance`'s, in `crates/finance/docs/titles-from-fiscal-notes.md`; it reads the note through `find_note_for_title` and `find_note_reading` (`docs/integration.md`).
- **After:** `title` in `GET /invoices/{id}` is that account (looked for in every received note, with duplicatas or not), and linking the note to an operation answers 422 `invoice_has_title` while the account lives.

## Jobs (bodies here, scheduled by `app`)

- `expand_invoice_import_zips`: opens staged zips under the Amendment 1 M4 caps, one per run, fewest failed attempts first (`expand_attempts`), so a failing zip never blocks other zips of any company. A failed expansion releases the objects it stored that have no row (see Stored objects), counts an attempt and tries the next candidate (up to 3 per run); a zip that failed is tried again 1, 3, 8 and 15 minutes after its upload (`EXPAND_AGAIN_AFTER`), and after 5 attempts it is refused `zip_invalid` and its object released (SEC-M2). A zip whose last failure was the storage's, or whose stored object is missing or changed, has `failed_here` in its analysis, and its `message` says that the problem is the system's; any other refused `zip_invalid` is called "danificado".
- `expire_invoice_imports` (hourly): releases tombstoned objects; **stops revoked keys' batches first** (G-4): `IntegrationKeyDirectory::is_active` false → the batch is discarded and a `confirming` batch's remaining rows end `refused` / `key_revoked`; a key that cannot be checked leaves its batch untouched and unresumed. Every open/confirming key batch is checked (keyset pages of 50 by id), and a stalled key confirm is checked again right before its resume (SEC-L1). Then resumes stalled confirms and expires open batches past their day.
- `move_invoice_files`, `publish_fiscal_note_snapshots`: the E2/B move and the `FiscalNoteChanged` snapshots. Each snapshot bumps the note's `version` and carries `replay: true` and the note's `issued_on`; every other write publishes `replay: false` (ADR 0028 D6).
- `purge_expired_fiscal_notes`: retention purge, **off** (`RETENTION_PURGE_DEFAULT = false`) until the accountant confirms U-1 in writing; `app` does not register it while off.

## Ports wired in `app`

`DocumentDirectory::by_access_key`, `MemberDirectory::names`, `PartnerDirectory::by_documents` and `IntegrationKeyDirectory::is_active` are real adapters. `FinanceDirectory::title_by_fiscal_invoice`, `payroll_titles` and `matching_operations` read finance's public queries. `FinanceDirectory::operation_ids(title)` is fail-closed until S5: it answers 500 `internal` (`NotIntegrated` inside `RepositoryError::Unexpected`), never 502, so linking a note to a title refuses instead of guessing. When it opens, the change history and a ticket's links follow the payroll rule too.

## Tables

`invoice_imports`, `invoice_import_files`, `invoice_import_idempotency`, `received_invoice_details`, `invoice_duplicatas`, `pending_object_deletions` (migration `20261107120000_add_invoice_import`). `write_idempotency` (migration `20270101120000_add_write_idempotency`) holds the keys of the hand attach. The company purge deletes the idempotency rows first, then the batches, then the notes.

## Errors

| Code | Status | When |
|---|---|---|
| `invoice_import_limit` | 422 | open-batch, file, size or zip limits |
| `invoice_import_closed` / `invoice_import_in_progress` / `invoice_import_changed` | 422 / 409 / 409 | the batch no longer changes / is confirming / changed since `GET` |
| `idempotency_key_reused` | 409 | see Routes |
| `conflicting_content`, `removed_note_needs_member` | 409 | hand attach on a removed key |
| `signature_not_verified` | 422 | hand attach adding an unverified XML without the member's word |
| `invoice_link_not_allowed` | 403 | `operation_id` on `POST /invoices` from an import-only caller (AC-41) |
