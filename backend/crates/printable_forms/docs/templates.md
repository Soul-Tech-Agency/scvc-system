# Templates

## Entities

- `Template`: `id`, `company_id`, `kind` (never changes), `name` (`TemplateName`: trimmed, 1–60 characters, no control or invisible characters; `name_key` = `normalize_for_search`, or the lowercased text when that is empty), `archived_at`, `copied_from_id`.
- `TemplateVersion`: `number`, `status` (`draft` or `published`), `definition` (`DocumentDefinition`), `layout_revision` (1 for `format: 1`, 2 for `format: 2`, set at publish from the definition being published), `row_version` (draft concurrency), `definition_hash` (the content that was read; publish and the draft edit compare it), `edited_by_assistant` (`docs/assistant.md`).
- `DocumentDefinition.design` tells the format: absent is `format: 1`, present is `format: 2` (`DocumentDesign`: style, header, footer).
- At most one draft per template; a published version never changes (database guard).

## Validation (A2.3)

- Level 1 (hard 422 on draft save, builder preview and publish): shape and closed enums with positional paths, `TemplateLimits::CURRENT.document`, characters (`Cc`, `Cf`, `Zl`, `Zp` and font coverage through `FontCoverage`), unknown variable keys, `partner_role`, `purchase_contract` on a `Farm` (404). The free-field removal guard runs on draft save only.
- Incompleteness (saved; warned by the builder preview; refused at publish): empty body, variables the source doesn't offer, chips of missing free fields, empty or repeated free-field labels, signature lines without label.
- Publish also checks free-field ids against earlier published versions and the 10-page rule: past the 9th page break or over the render budget without compiling, else by one compile; every item at once under "O modelo tem itens incompletos.".

## The designed format, `format: 2` (ADR 0035 A3.2)

- **The switch:** `app` gives `router` one value, `designed_format`: true with `APP_ENV=development`, false in production until the build V-11 (ADR 0035 A3.10). While it is false, the repository and the draft save read `format: 1` only, so nothing in `format: 2` is saved, published, previewed for issue or issued, and a stored template of a newer format answers 422 `template_newer_format` on open, copy and issue (a newer draft over a published version that can be read keeps the template open and issuable). `GET /printable-forms/limits` answers the value, and in `designed` the limits of images and tables. The builder preview, which stores nothing, and `check-printable-templates` read both formats with either value.
- A new template starts in `format: 1` with either value, until the screen offers the design.
- A draft takes the company's images and logos (`docs/images.md`). Every other route looks them up again.
- A stored `format: 1` definition is written back as the same JSON.
- It adds `style` (required), `header`, `footer` (absent = none) and the body blocks `image` and `table`. `footer.company` is kept in the printed order. Images and columns align left, center or right.
- `check_any_level_one` runs level 1 on either format. The images are checked apart, by `DocumentImages`. Limits are in `TemplateLimits::CURRENT.designed`; cells, header and footer count in the document's characters, and cells in its variables.
- Incomplete, beyond the list above: a header without title, or with a template logo not chosen.
- `convert_to_designed` turns `format: 1` into `format: 2` with the preset `classico` and changes nothing else.
- `StylePreset::style` and `table_look` hold the four ready-made styles.

### The two layouts (ADR 0035 A3.1, A3.3)

- `LayoutRevision::of(definition)` chooses the layout and `LayoutRevision::limits` its pages, page breaks and render budget. An issue whose version was stored with another revision than its format's is an internal error.
- `build_document_tree` gives a `DocumentTree`: `First` (`RenderTree`, `tree_json.rs`, `document.typ`) or `Designed` (`DesignedTree`, `designed_tree_json.rs`, `document_v2.typ`). The first layout's program, serializer and faces are never edited, and its reference files never change.
- The designed layout draws the style: font (a character the font doesn't draw comes from DejaVu Sans), accent on the titles, section look, spacing. "Em caixa" groups a Título and what follows it until the next Título, a page break, the closing or the signatures. The closing (`DesignedTree::closing_start`) is the right-aligned paragraphs right before the signatures, usually the place and date, with the empty ones between and right before them: it stays out of the box and on the page of the signatures, in every style. The end of the last paragraph or list before it (`DesignedTree::last_text`) goes to that page too: whole up to 5 lines, else its last two lines. Punctuation never passes the right margin. "R$" and "CEP" are joined to their number with a no-break space.
- **Tables:** looks "Linhas", "Grade" and "Faixas"; the first row, when it is a header, takes the accent color and repeats on every page unless it is taller than a third of the page. A column's width is its share of the text's width, never under 11 mm. A row that fits on a page is kept whole; a taller one continues on the next.
- **Long words:** `designed_tree_json.rs` marks the words that could pass their width and the program measures them. Only one that passes it gets break opportunities between its characters: a zero space between letters and digits, which leaves no character in the PDF, and a zero-width space beside punctuation and in a text whose long words pass 500 bytes. A CPF, CNPJ, number, money or date that fits its line alone stays whole.
- **Column check:** the bracketed tree carries the widest accepted value (`widest_value.rs`) of each document, number, money and date in a table. The preview answers the ones that don't fit (`PreviewPages::narrow_columns`, in the builder preview's `details`) and publish refuses them with "Coluna estreita demais para {campo}. Aumente a largura.". A CNPJ is measured with digits; with letters it only warns (`tight_columns`, in the builder preview's `warnings`): "Um CNPJ com letras ocupa duas linhas na coluna de {campo}. Para evitar, aumente a largura.".
- **Header:** title and subtitle above the text of the first page, in the page's flow. A logo prints at the left, scaled to fit 45 × 18 mm with its proportions, and takes only its own width: the title starts 12 pt after it, or at the margin when there is none.
- **Footer:** the lines come from `render_tree_builder.rs`: name; CPF/CNPJ and inscrição estadual; address; typed text. An item missing in the register is left out, with no blank line. The program measures the block and raises the bottom margin from 25 mm as needed. The items are frozen with the variables of the text (`DocumentDefinition::printed_variables`), so `missing_labels` lists them.
- **Page starts:** both previews answer in `page_starts`, for each page they draw, the path of the first block that begins on it (`body.<i>` or `signatures`), or none, in both layouts.
- **Images** (`docs/images.md`): the width in mm of the definition, the height by the print file's pixels, both computed in Rust; the program only reduces one that passes the width of its section or the height of the page. An image is never split. A tree rendered without its images fails, so none leaves a hole. In the budget a cell weighs 60 plus its text, an image 500 and the header 200.
- **The editor's page:** `frontend/src/features/printable_forms/components/page/page-surface.css` and `page-surface.tsx` (`METRICS`, `SPACING`) repeat the measures of `document_v2.typ`: margins, sizes, distances, line weights, the fonts' cap heights. A change to the designed layout changes them in the same work and requires the real-server run: `gh workflow run e2e-real-backend.yml --ref <branch>`, whose `real-backend-designed-editor.spec.ts` compares the page with the issued PDF. No other workflow runs it.
- Reference files: `tests/golden/documents/revision_2/`, the definition and the tree of each ready-made style, from invented data.

## Usecases and routes

| Usecase | Route | Permission |
|---|---|---|
| limits, catalog | `GET /printable-forms/limits`, `/document-catalog` | M, I or R |
| list | `GET /printable-forms/templates` | M (all, `status`); I or R (usable only) |
| create | `POST /printable-forms/templates` | M (`kind: form` refused until slice 3) |
| get | `GET /printable-forms/templates/{id}` | M (with the draft); I or R (published; archived answers 200) |
| rename, delete | `PATCH`, `DELETE /printable-forms/templates/{id}` | M |
| draft save, start, discard | `PUT`, `POST`, `DELETE .../{id}/draft` | M |
| draft edit, its preview, image link | `PATCH .../{id}/draft`, `POST .../{id}/draft/edit-preview`, `GET .../{id}/image-link` (`docs/assistant.md`) | M |
| publish | `POST .../{id}/publish` | M |
| archive, reactivate, copy | `POST .../{id}/archive`, `/reactivate`, `/copy` | M |
| version | `GET .../{id}/versions/{n}` | M, I or R |
| builder preview | `POST /printable-forms/templates/document-preview` | M |
| conversion to the designed format | `POST /printable-forms/templates/convert-definition` (stores nothing) | M |
| images: upload, list, thumbnail, delete | `POST`, `GET /printable-forms/images`, `GET .../{id}/thumbnail`, `DELETE .../{id}` (`docs/images.md`) | M |

Rename, archive and reactivate write a single field on the row locked in their transaction; reactivate checks the name under that lock. Audit actions: `printable_forms.template.create`, `.rename`, `.archive`, `.reactivate`, `.copy`, `.delete`, `.publish`, `.draft.start`, `.draft.discard`, `.draft.edit`; draft saves and previews are not audited.

## Errors

`invalid` (with `details`), `template_name_in_use` (409, with `conflicting_template_id`), `conflict` (409, a stale draft), `template_archived`, `not_found`, `forbidden`, `render_busy` (503). Texts in ADR 0035 A2.11 and the usecases.
