# Issue

## Issue preview and issue (A2.10)

Order (`IssueDocumentUseCase`), never changed without the ADR:

1. Same `(company, request_id)` already issued: 200 with it.
2. Template by company and id, read without its draft (404), a document, not archived (`template_archived`), the newest published version (`template_version_changed`).
3. Record permission from the version, before any record is read: `partner:read` for a partner, `contract:read` for a contract, plus `partner:read` when the version prints a `partner.*` key other than `partner.name` (M-25).
4. The record through its port: unknown or another company's is 404, a contract of the other kind is 404, a removed one is `record_unavailable`; a contract's partner prints even when removed.
5. Free values (`check_free_values`); empty required fields: `invalid` "Corrija os campos marcados." (warnings in the issue preview).
6. Variables resolved and checked for the fonts; the tree bounded: over the budget or past the 9th page break, `document_too_long` without compiling.
7. Render permit (10 s; else 503 `render_busy`), before the transaction.
8. Transaction: template `FOR SHARE` and recheck; counter (`form_counters`, gap-free); `issued_at` taken after the counter; `date.*` and `document.number` resolved again with `issued_at` in Brasília.
9. Render: over 10 pages, `document_too_long` with `page_count`, rolled back.
10. PDF stored through `PdfStore` (10 s; failure 503 `render_busy`, rolled back).
11. Insert, `ActionPerformed` (`printable_forms.form.issue`, ids only, `subject_ids` the printed partner and the broker), commit. A concurrent double click answers the first document.

**A repeated `request_id`** answers 200 only with the same template version, record and free values as the stored ones, compared as stored (`1.50` is `1.5`, a blank text is no value). With other data it answers 422 `idempotency_key_reused`, and nothing is issued.

**At most 60 documents per person in 10 minutes**: above that, 429 `too_many_requests` ("Cada pessoa emite no máximo 60 documentos em 10 minutos. Espere alguns minutos e tente de novo."), before the usecase. What counts, and what gives its request back, is in Rate limit per user in `app/docs/middleware.md`.

## Snapshot and search

- `field_values` holds `DocumentValues`: only the variables the version uses (`null` = blank in the register, `""` = doesn't apply), today, the record label, every free field.
- `search_text` holds only the partner's name, the partner's document when the version prints it, the contract number and the free-field texts, normalized.

**A contract by value** (#149, AC-16) prints "—" as "Quantidade (sacas)" and "Quantidade (kg)", its value as "Valor total" and "Valor total por extenso", and "Lousa do dia" (or the fixed price) as "Forma de preço", "Preço por saca" and "Preço por saca por extenso". The contract picker answers it with `quantity_grams: null` and its value in `quantity_text`. Documents already issued keep their stored values.

## Reads

| Usecase | Route | Permission |
|---|---|---|
| contract picker | `GET /printable-forms/templates/{id}/contracts` | I + `contract:read`, plus `partner:read` when the version prints a `partner.*` key other than `partner.name` (M-25) |
| issue preview | `POST /printable-forms/templates/{id}/issue-preview` | I + the record permissions |
| issue | `POST /printable-forms/issued` | I + the record permissions |
| list, get | `GET /printable-forms/issued`, `/{id}` | R (all), or I (only their own) |
| PDF | `GET /printable-forms/issued/{id}/pdf` | R (all), or I (only their own); the stored bytes, never re-rendered |

**Who reads the issued documents** (user decision 2026-12-22): `printable_form:read` reads every issued document of the company. A member with `printable_form:issue` but without `printable_form:read` reads only the documents they issued themselves (`issued_by` = their user id): the list holds only those rows (and its `meta.total` counts only them), and another member's document is 404 `not_found` on get and PDF, the same as another company's, so nothing leaks. Assistants and integration keys stay refused. `printable_form:issue` implies nothing in `IMPLIED_PERMISSIONS`.

**The issued list** (`GET /printable-forms/issued`), newest first (`issued_at DESC, id DESC`), filters by `template_id`, `number`, `kind`, `search` (the minimal `search_text`, at most 200 characters) and the issue date `from` / `to` (`yyyy-MM-dd`, inclusive, on `issued_at` in Brasília time, America/Sao_Paulo). Either date may come alone; each one present must be from 01/01/2000 to 31/12/2100, else 422 `invalid` on its field (`from` or `to`), "Informe uma data entre 01/01/2000 e 31/12/2100."; with both, `to` before `from` is 422 `invalid` on `to`, "A data final não pode ser antes da inicial.", and a period longer than 366 days is 422 `invalid` on `to`, "Escolha um período de até um ano.". A malformed date is 400 `bad_request`.

**Issuer name.** Each row of the list, the issued document and the issue's answer carry `issued_by` and `issued_by_name`: the issuer's name through `MemberNames` (the company's current members only), `null` when the issuer is not a member of the company any more (the same rule as `emitidos.csv`, `docs/export.md`). The name is read at each answer, never stored. The usecases resolve it (`IssueDocumentUseCase` after the commit, `GetIssuedFormUseCase`, `ListIssuedFormsUseCase`); after an issue's commit a failed name lookup answers the document with `issued_by_name: null` (a warning with ids only), never an error.

**The issued document** (`GET /printable-forms/issued/{id}`, and the issue's answer) adds `document_values` (the snapshot as printed) and `file_size` (the stored PDF's size in bytes).
