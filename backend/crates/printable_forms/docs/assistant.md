# The assistant and the edit of a draft (ADR 0035 A3.9, AC-91 to AC-96)

An assistant only drafts: a person reviews and publishes on the screen. The classes are in `backend/assistant-operations.txt`: a "Somente consultar" connection reaches nothing of the module, and a test in `app` holds the exact table.

## The two guards

`guard` refuses assistants and integration keys. `guard_draft` refuses integration keys, and asks an assistant for `printable_form_template:manage` on reads too, even where a person needs only `read` or `issue`. Only these call it:

| Operation | What changes for an assistant |
|---|---|
| limits, catalog | nothing |
| template list, get | `issued_count` is `null`; the list holds documents only |
| published version | documents only |
| image list | only id, name, purpose, size in pixels and date |
| create | the draft is an empty `format: 2`; the answer is the receipt |
| draft start | documents only; the answer is the receipt |
| draft edit, its preview, image link | the same for a person |
| template texts | only for an assistant: 404 for anyone else |

A name in use is refused without `conflicting_template_id`. The receipt (`DraftReceiptBody`) holds the template's id and the draft's `number` and `row_version`, never its text. A template that isn't a document answers 404. While `designed_format` is false, create, draft edit and its preview answer an assistant 403. A test compares this table with every operation of the module's OpenAPI.

## The changes: `PATCH /printable-forms/templates/{id}/draft`

- The body holds the draft's identity (`number`, `row_version`, `definition_sha256`) and 1 to 30 changes, all or none, within 512 KB: `insert_block`, `replace_block`, `remove_block`, `set_data_source`, `set_style`, `set_header`, `set_footer`, `set_signatures`, `set_free_field`, `remove_free_field`, `convert_to_designed`.
- `apply_changes` (`application/definition/changes.rs`) is the one program that computes them, for the preview and for the saving. A position is always the one of the draft as it was read: an insertion goes before it, or at the end; insertions at one position keep their order. A block, a part or a free field changes at most once per request.
- `convert_to_designed` comes first or alone. On a `format: 1` draft without it, a change of the style, the header or the footer, and an image or a table, are refused.
- A change that doesn't fit answers 422 `invalid` on `changes.<index>`. The result then passes the validation of a draft save, whose paths are those of the resulting definition.
- **The identity:** the SHA-256 is of the definition as the database stores it, computed by the database (`convert_to(definition::text, 'UTF8')`). The number and the row version alone start again when a draft is discarded and another opened. It is compared after loading and again in the `UPDATE`; a difference answers 409. Publish compares the hash too, taken when it loaded the draft.
- The definition, the mark, the author and the audit event (`printable_forms.template.draft.edit`: the number, the row version and how many changes, never the text) go in one transaction, under the images' shared lock when the definition has images.
- It never publishes.

`POST .../draft/edit-preview` takes the changes and saves nothing. It answers the identity to send back, when and by whom the draft was last changed (`updated_by_another`, `updated_by_name`), and for each change what it takes out and puts in, whole.

## The mark

`template_versions.edited_by_assistant` is set by that `PATCH` and answered in the draft. A person's later save keeps it; a draft started from a published version begins without it; a copy made from a marked draft keeps it, and one made from a published version doesn't.

## The link to send an image

`GET .../{id}/image-link` answers `{APP_URL}/formularios/modelos/{id}/imagens/enviar?empresa={company_id}`, or `null` when the server has no `APP_URL`. It holds ids only and gives no access by itself; it is never logged. An archived template answers 422 `template_archived`.

## The texts, for the assistant's server

`GET /printable-forms/assistant/template-texts?ids=` (`assistant_router`, mounted only when the assistant is on) answers, for 1 to 100 document templates, every text of the draft and of the newest published version, once each: the name, the body, the cells, the header, the footer, the free fields' names, the signatures and the names of the images. `DocumentDefinition::joined_texts` joins the runs of a paragraph, an item, a cell or a label; a chip or a line break counts as a space.

- A template of another company, one that isn't a document, or one that can't be read whole (a newer format, an image that is gone) isn't in the answer.
- The texts of one answer go up to 900 KB; a template that doesn't fit comes with `texts: null`, and the server asks for it again. They are read in the order of the ids, 10 at a time, and the reading stops once something was answered and something didn't fit: the ones after it are `null` too.
- It is `internal`: the MCP server checks the employees' names over it and never shows it. It counts in the assistant's limits, and no text of it goes to a log.
