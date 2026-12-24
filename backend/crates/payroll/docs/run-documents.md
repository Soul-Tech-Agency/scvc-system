# The accountant's PDF (`POST /payroll/runs/{id}/documents`)

A multipart form with **exactly one** of:

| Field | What it is |
|---|---|
| `file` | the PDF in the request itself (single request) |
| `upload_id` | a file already sent in parts (ADR 0029, purpose `payroll_run_document`), with an optional `file_name` |

`document_date` goes with either. Both or neither of `file` and `upload_id` is 422 `invalid` on `file`; `file_name` with `file` is 400, as any unknown field. The original name is not kept, in either case.

## Checks

- Before the body, in both: `payroll:create` and `payroll:read`. The single request then reads the body and checks the run, the PDF (type, 20 MB, not empty) and the date.
- With `upload_id`, the run and the date are also checked **before the claim**, so a refusal there leaves the upload as it was.
- `RunDocumentPrecheck` (`payroll::run_document_precheck(pool)`), for `POST /uploads`, takes the target `{ "run_id": <uuid> }` and runs the same checks through the same function (`attachable_run`): the permissions and the run in the company; then the declared size, on `size_bytes`. Another shape of target is 422 on `target`. It writes nothing. The company kind (`COMPANY_KINDS`) is `app`'s to check, as for the routes.
- `run_document_key(run_id)` is the only place that builds the target's key; the precheck and the route both use it.

## With `upload_id`

1. The checks above, then `claim`. Its refusals are the kernel's: 404 and 422 on `upload_id`, 409 `upload_incomplete` and `upload_in_use`, 410 `upload_expired`, 403 outside a user session.
2. The whole staged body is read into memory, up to 20 MB. Nothing is stored before it ends without an error. The type, the size and the SHA-256 come from the bytes read, never from what the browser declared.
3. The file is stored under its own key, and `DocumentRepository::attach_once` writes the rows.
4. After the commit, `settle`. On any failure with nothing saved, `release`. `claim`, `settle` and `release` run with no connection or transaction open. A `settle` or `release` that fails is only logged, without the upload's id: the lease runs out by itself.

**The same bytes on the same run** are not attached again: the route answers **200** with the document already attached (its own date and author, whatever the new request says), and settles the upload. This is what makes a retry safe after a lost `settle`.

- The run's documents are read once before storing, so a plain retry stores nothing.
- `attach_once` decides: it locks the run's row (`FOR NO KEY UPDATE`), looks for the digest and inserts in the same transaction. Of two requests at the same time, the second finds the first's document and deletes the object it had stored.
- A detached or purged document doesn't count: the same bytes are then attached as a new document.
- The single request doesn't do this: it attaches a new document each time, as before.

**A commit that answers an error** may still have reached the database. The route looks for the document's row: found, it is a success; not found, the object is deleted; unreadable, the object stays (a row may point at it), and the retry finds the document if it was saved.
