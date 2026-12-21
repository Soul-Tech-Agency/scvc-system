# Issue

## Issue preview and issue (A2.10)

Order (`IssueDocumentUseCase`), never changed without the ADR:

1. Same `(company, request_id)` already issued: 200 with it.
2. Template by company and id (404), a document, not archived (`template_archived`), the newest published version (`template_version_changed`).
3. Record permission from the version, before any record is read: `partner:read` for a partner, `contract:read` for a contract, plus `partner:read` when the version prints a `partner.*` key other than `partner.name` (M-25).
4. The record through its port: unknown or another company's is 404, a contract of the other kind is 404, a removed one is `record_unavailable`; a contract's partner prints even when removed.
5. Free values (`check_free_values`); empty required fields: `invalid` "Corrija os campos marcados." (warnings in the issue preview).
6. Variables resolved and checked for the fonts; the tree bounded: over the budget or past the 9th page break, `document_too_long` without compiling.
7. Render permit (10 s; else 503 `render_busy`), before the transaction.
8. Transaction: template `FOR SHARE` and recheck; counter (`form_counters`, gap-free); `issued_at` taken after the counter; `date.*` and `document.number` resolved again with `issued_at` in Brasília.
9. Render: over 10 pages, `document_too_long` with `page_count`, rolled back.
10. PDF stored through `PdfStore` (10 s; failure 503 `render_busy`, rolled back).
11. Insert, `ActionPerformed` (`printable_forms.form.issue`, ids only, `subject_ids` the printed partner and the broker), commit. A concurrent double click answers the first document.

## Snapshot and search

- `field_values` holds `DocumentValues`: only the variables the version uses (`null` = blank in the register, `""` = doesn't apply), today, the record label, every free field.
- `search_text` holds only the partner's name, the partner's document when the version prints it, the contract number and the free-field texts, normalized.

## Reads

| Usecase | Route | Permission |
|---|---|---|
| contract picker | `GET /printable-forms/templates/{id}/contracts` | I + the record permissions |
| issue preview | `POST /printable-forms/templates/{id}/issue-preview` | I + the record permissions |
| issue | `POST /printable-forms/issued` | I + the record permissions |
| list, get | `GET /printable-forms/issued`, `/{id}` | R |
| PDF | `GET /printable-forms/issued/{id}/pdf` | R (the stored bytes, never re-rendered) |
