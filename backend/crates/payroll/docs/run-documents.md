# The accountant's PDF (`POST /payroll/runs/{id}/documents`)

A multipart form with **exactly one** of:

| Field | What it is |
|---|---|
| `file` | the PDF in the request itself (single request) |
| `upload_id` | a file already sent in parts (ADR 0029, purpose `payroll_run_document`), with an optional `file_name` |

`document_date` goes with either. Both or neither of `file` and `upload_id` is 422 `invalid` on `file`; `file_name` with `file` is 400, as any unknown field. `file_name` follows the rules of `storage::OriginalName` (path and hidden characters dropped, cut to 255); one with nothing left is 422 on `file_name`. The original name is not kept, in either case.

## Checks

- Before the body, in both: `payroll:create` and `payroll:read`. The single request then reads the body and checks the run, the PDF (type, 20 MB, not empty) and the date.
- With `upload_id`, the run and the date are also checked **before the claim**, so a refusal there leaves the upload as it was.
- `RunDocumentPrecheck` (`payroll::run_document_precheck(pool)`), for `POST /uploads`, takes the target `{ "run_id": <uuid> }` and runs the same checks through the same function (`attachable_run`): the permissions and the run in the company; then the declared size, on `size_bytes`. Another shape of target is 422 on `target`. It writes nothing. The company kind (`COMPANY_KINDS`) is `app`'s to check, as for the routes.
- `run_document_key(run_id)` is the only place that builds the target's key; the precheck and the route both use it.

## The same bytes on the same run

They are not attached again, sent as `file` or in parts: the route answers **200** with the document already attached (its own date and author, whatever the new request says), and settles the upload, if any. This is what makes a retry safe after a lost answer or a lost `settle`.

- The run's documents are read once before storing, so a plain retry stores nothing.
- `DocumentRepository::attach_once` decides: it locks the run's row (`FOR NO KEY UPDATE`), looks for the digest and inserts in the same transaction. Of two requests at the same time, the second finds the first's document and deletes the object it had stored.
- Only the run's own documents count: the same bytes on another run, or in another company, are another document.
- A detached or purged document doesn't count: the same bytes are then attached as a new document.
- No unique index holds this. When a run has the same bytes more than once, each document stays as it is, and the answer is the one attached first.

## With `upload_id`

1. The checks above, then `claim`. Its refusals are the kernel's: 404 and 422 on `upload_id`, 409 `upload_incomplete` and `upload_in_use`, 410 `upload_expired`, 403 outside a user session.
2. The whole staged body is read into memory, up to 20 MB. Nothing is stored before it ends without an error. The type, the size and the SHA-256 come from the bytes read, never from what the browser declared.
3. The file is stored under its own key, and `DocumentRepository::attach_once` writes the rows.
4. After the commit, `settle`. On any failure with nothing saved, `release`. `claim`, `settle` and `release` run with no connection or transaction open. A `settle` or `release` that fails is only logged, without the upload's id: the lease runs out by itself.

## A file stored without its record

The file is stored before its rows, so both ways guard it (`document/unsaved.rs`, `Unsaved`) until the commit is known.

- **The attach answered an error:** its commit may still have reached the database, or be in progress. `DocumentRepository::is_saved` locks the run (`FOR UPDATE`, which waits for an attach's lock, `lock_timeout` 5 s) and then looks for the document. Not found: the file is deleted. Found: it stays. The wait ran out or the read failed: it stays, with a warning.
- **The request was interrupted** (the client left, or the route's time limit) between storing the file and committing: dropping the guard runs the same confirmation in the background. The upload is released after the file is decided (`document/claimed.rs`, `Claimed`), at once when no file was stored yet, so the client can retry with the same `upload_id`. The 15-minute lease is only for a server that stops: that may also leave a file without a record, which the company purge deletes; no document is lost.
- **The answer:** a document found is a success, in both ways. When it can't be confirmed, the error is answered. With `upload_id`, the upload is released too. A retry is safe in both ways, because it recognises the same bytes if the document was saved.
- The warnings carry the document's id (an upload's too, once there is a document), never the upload's id, a name or a digest.
