# Templates

## Entities

- `Template`: `id`, `company_id`, `kind` (never changes), `name` (`TemplateName`: trimmed, 1–60 characters, no control or invisible characters; `name_key` = `normalize_for_search`, or the lowercased text when that is empty), `archived_at`, `copied_from_id`.
- `TemplateVersion`: `number`, `status` (`draft` or `published`), `definition` (`DocumentDefinition`), `layout_revision` (1, set at publish), `row_version` (draft concurrency: saving and publishing send the one they read, else 409 `conflict`; one more at each save; a draft opened over a published version starts at the instant, in microseconds, so it never matches a page still open on a draft discarded or published before).
- At most one draft per template; a published version never changes (database guard).

## Validation (A2.3)

- Level 1 (hard 422 on draft save, builder preview and publish): shape and closed enums with positional paths, `TemplateLimits::CURRENT.document`, characters (`Cc`, `Cf`, `Zl`, `Zp` and font coverage through `FontCoverage`), unknown variable keys, `partner_role`, `purchase_contract` on a `Farm` (404). The free-field removal guard runs on draft save only.
- Incompleteness (saved; warned by the builder preview; refused at publish): empty body, variables the source doesn't offer, chips of missing free fields, empty or repeated free-field labels, signature lines without label.
- Publish also checks free-field ids against earlier published versions and the 10-page rule: past the 9th page break or over the render budget without compiling, else by one compile; every item at once under "O modelo tem itens incompletos.".

## Contracts by value (#149, AC-16)

- `contract.quantity_or_value` ("Quantidade ou valor") prints the sacas, or the value in reais of a contract by value. It has been open since 2026-12-31 (`QUANTITY_OR_VALUE_OPEN`, `variable_key.rs`), so going back is only to a release that reads it. Closed, a key is still read and printed, but the catalog leaves it out and level 1 refuses it. Revision 1 was frozen before it, so a render test compares its document with the pinned one of the key it stands for.
- `contract.premium_per_sack` ("Adicional por saca") is offered to sale contracts too (2026-12-27; ADR 0035, note in A2.5): it prints for a sale contract at the lousa, and nothing for any other sale contract. It is open at once: the release before reads a sale template that has it (known key, only refused at publish), and doesn't print contracts by value.
- `uses_quantity`, in the list and in a template, says whether the **published** version prints "Quantidade (sacas)" or "Quantidade (kg)", in the body or in a signature; the screen warns before issuing it for a contract by value.

## Usecases and routes

| Usecase | Route | Permission |
|---|---|---|
| limits, catalog | `GET /printable-forms/limits`, `/document-catalog` | M, I or R |
| list | `GET /printable-forms/templates` | M (all, `status`); I or R (usable only) |
| create | `POST /printable-forms/templates` | M (`kind: form` refused until slice 3) |
| get | `GET /printable-forms/templates/{id}` | M (with the draft); I or R (published; archived answers 200). A stored draft this version can't read answers `has_draft: true` and `draft: null`, and the template still opens and issues |
| rename, delete | `PATCH`, `DELETE /printable-forms/templates/{id}` | M |
| draft save, start, discard | `PUT`, `POST`, `DELETE .../{id}/draft` | M |
| publish | `POST .../{id}/publish` | M |
| archive, reactivate, copy | `POST .../{id}/archive`, `/reactivate`, `/copy` | M |
| version | `GET .../{id}/versions/{n}` | M, I or R |
| builder preview | `POST /printable-forms/templates/document-preview` | M |

Rename, archive and reactivate write a single field on the row locked in their transaction; reactivate checks the name under that lock. Audit actions: `printable_forms.template.create`, `.rename`, `.archive`, `.reactivate`, `.copy`, `.delete`, `.publish`, `.draft.start`, `.draft.discard`; draft saves and previews are not audited.

## Errors

`invalid` (with `details`), `template_name_in_use` (409, with `conflicting_template_id`), `conflict` (409, a stale draft), `not_found`, `forbidden`, `render_busy` (503). Texts in ADR 0035 A2.11 and the usecases.
