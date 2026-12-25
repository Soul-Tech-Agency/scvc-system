# Templates

## Entities

- `Template`: `id`, `company_id`, `kind` (never changes), `name` (`TemplateName`: trimmed, 1–60 characters, no control or invisible characters; `name_key` = `normalize_for_search`, or the lowercased text when that is empty), `archived_at`, `copied_from_id`.
- `TemplateVersion`: `number`, `status` (`draft` or `published`), `definition` (`DocumentDefinition`), `layout_revision` (1, set at publish), `row_version` (draft concurrency).
- `DocumentDefinition.design` tells the format: absent is `format: 1`, present is `format: 2` (`DocumentDesign`: style, header, footer).
- At most one draft per template; a published version never changes (database guard).

## Validation (A2.3)

- Level 1 (hard 422 on draft save, builder preview and publish): shape and closed enums with positional paths, `TemplateLimits::CURRENT.document`, characters (`Cc`, `Cf`, `Zl`, `Zp` and font coverage through `FontCoverage`), unknown variable keys, `partner_role`, `purchase_contract` on a `Farm` (404). The free-field removal guard runs on draft save only.
- Incompleteness (saved; warned by the builder preview; refused at publish): empty body, variables the source doesn't offer, chips of missing free fields, empty or repeated free-field labels, signature lines without label.
- Publish also checks free-field ids against earlier published versions and the 10-page rule: past the 9th page break or over the render budget without compiling, else by one compile; every item at once under "O modelo tem itens incompletos.".

## The designed format, `format: 2` (ADR 0035 A3.2)

- **No route accepts it yet.** Every route, the repository and `check-printable-templates` read with `parse_document_definition`, which knows `format: 1` only. `parse_any_definition` reads both. A stored `format: 1` definition is written back as the same JSON.
- It adds `style` (required), `header`, `footer` (absent = none) and the body blocks `image` and `table`. `footer.company` is kept in the printed order. Images and columns align left, center or right.
- `check_any_level_one` runs level 1 on either format. It takes the ids of the company's images, and refuses any other image or logo. Limits are in `TemplateLimits::CURRENT.designed`; cells, header and footer count in the document's characters, and cells in its variables.
- Incomplete, beyond the list above: a header without title, or with a template logo not chosen.
- `convert_to_designed` turns `format: 1` into `format: 2` with the preset `classico` and changes nothing else.
- `build_render_tree` draws the first layout only: a `format: 2` definition never comes out of it whole (`CutReason::OtherFormat`).

## Usecases and routes

| Usecase | Route | Permission |
|---|---|---|
| limits, catalog | `GET /printable-forms/limits`, `/document-catalog` | M, I or R |
| list | `GET /printable-forms/templates` | M (all, `status`); I or R (usable only) |
| create | `POST /printable-forms/templates` | M (`kind: form` refused until slice 3) |
| get | `GET /printable-forms/templates/{id}` | M (with the draft); I or R (published; archived answers 200) |
| rename, delete | `PATCH`, `DELETE /printable-forms/templates/{id}` | M |
| draft save, start, discard | `PUT`, `POST`, `DELETE .../{id}/draft` | M |
| publish | `POST .../{id}/publish` | M |
| archive, reactivate, copy | `POST .../{id}/archive`, `/reactivate`, `/copy` | M |
| version | `GET .../{id}/versions/{n}` | M, I or R |
| builder preview | `POST /printable-forms/templates/document-preview` | M |

Rename, archive and reactivate write a single field on the row locked in their transaction; reactivate checks the name under that lock. Audit actions: `printable_forms.template.create`, `.rename`, `.archive`, `.reactivate`, `.copy`, `.delete`, `.publish`, `.draft.start`, `.draft.discard`; draft saves and previews are not audited.

## Errors

`invalid` (with `details`), `template_name_in_use` (409, with `conflicting_template_id`), `conflict` (409, a stale draft), `not_found`, `forbidden`, `render_busy` (503). Texts in ADR 0035 A2.11 and the usecases.
