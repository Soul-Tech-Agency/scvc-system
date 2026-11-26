# ADR 0035: Printable forms: Typst engine, user-built block templates, issued-form record

**Status:** **proposed, revision 4** (2026-11-26), **ready for the user's approval**: no question remains. Not built. Approved together with spec #87 v4; no DBA, no code before it.
- **Revision 4 (2026-11-26, afternoon), the user's answers folded:** Q-A3 (a), owner or `company:update` sets the company logo (D14); Q-PO-17 (a), `logo.source = none` kept; **Q-PO-18 and Q-A4 (a): a fixed list whose options don't fit one line of its cell (field row) or column (table) is refused at publish on that block**, so every row keeps the grid's height (rev 3 wrapped field-row options; D2, D3, D4 changed); **Q-PO-19 (a): a required table column must be filled in every filled row**, the table may stay empty (D2, D11); the company-logo rule (a later logo change reaches previews, later issues and the blank print without a new version; issued PDFs never change) confirmed. Every question is decided.
- **Revision 3 (2026-11-26, ~12:45 CET), the user's answers folded:** Q-A1 (a) and Q-A2 (a); **Q-PO-9 changed to a company default logo, optionally overridden per template** (new: the company logo in `party`, D14; the header's `logo` source, D2; the logo resolved at render, D3); Q-PO-10 limits approved as initial values and kept as constants changeable without a new ADR (D2); Q-PO-1, 4, 5, 7, 11..15 decided (a). The questions moved to "Decided by the user"; new questions at the end.
- **Revision 2 (2026-11-26), scope change by the user:** users build their own forms with a block-based builder; templates belong to a company and are stored in the database, not in repo folders; no pre-built template in this delivery. This replaced revision 1's D2 (one template = one package in the repo, one `.typ` per template) with a **template definition (blocks as JSON, per version)** read by **one generic renderer**. Kept from revision 1: D1 engine (Typst, the user's Q-4 (a)), the issued-form record with the stored PDF, gap-free numbering, one page with per-field overflow, determinism. The decisions are the spec's D-1..D-14 and are not repeated here.
- **Revision 1 (2026-11-26):** folded spec v1's dose/L. BOMBA rules; superseded by v2's generic computed column (D11 below).
- **License constraint (decisions 2026-11-23):** no AGPL/GPL/SSPL code without the user's approval; MPL/LGPL need approval. The engine adds no license outside `backend/deny.toml`'s allow-list (measured, D1).

**Spec:** `docs/product/features/printable-forms.md` v4 (backlog #87, `agent/fa-po` @ d3810930, 49 AC, D-1..D-32, no open question), cited as AC-n.
**Source:** `inbox/specs/ficha-aplicacao/request.md`, the user's scope change of 2026-11-26 and the user's answers of 2026-11-26 ~12:45 CET and afternoon (relayed by the Maestro).
**Reference files:** `docs/product/features/printable-forms/` (`ficha-aplicacao-talhao-a.pdf` filled, `ficha-aplicacao-tratorista.pdf` blank, `logo-scvc.png`); measured layout `docs/adr/0035-printable-forms-reference-layout.txt`.
**Related:** kernel File storage (`backend/crates/shared_kernel/docs/file-storage.md`, #33); `party` companies (`backend/crates/party/docs/companies-and-members.md`, `company-purge.md`, `integration.md`); `fiscal`'s DANFE (`krilla` 0.8); backlog #67 (contract print, the next consumer of the engine and of the company logo); ADR 0033 A14 (license gate).
**Contract fragment:** `docs/adr/0035-printable-forms.openapi.yaml`.

## Context

- **The reference PDF** (ReportLab, A4 595.28 × 841.89 pt, one page) uses **DejaVu Sans** Regular, Bold and Oblique, embedded, one PNG logo (306 × 374 px), and the colors (RGB): green `31,107,58`, band fill `241,247,242`, body `17,17,17`, caption `85,85,85`, grid `122,122,122`, light rule `176,176,176`, **filled values `26,58,138`**. Labels bold 10.5 pt, captions 6.5 pt, values 11 pt (fields) and 10.5 pt (table).
- **Its geometry is a grid** (measured, reference-layout file): left margin 36 pt and content width 523.28 pt; field rows every **26 pt**; 2 columns start at x = 36 and 307.6, 3 columns at 36, 217.1, 398.2, i.e. equal columns with a **20 pt gutter**; table rows every **23 pt**; title right-aligned at the right margin. A generic block layout with these metrics reproduces it (D3, AC-45).
- **No template engine exists.** `fiscal`'s DANFE is ~1,000 lines of hand-placed `krilla` code.
- **No company has a logo today.** `party.companies` holds name, document, kind, `assistant_enabled`; `company:update` changes only the name.
- **File storage** keeps company files at `<module>/<company_id>/<file_id>`, served only through the API (PDF as `attachment`), deleted by `delete_prefix` on `CompanyPurged`.
- **The server is shared** (12 vCPU, EasyPanel; one API container, `debian:bookworm-slim`, no fonts).

## Decision drivers

1. The recreated Ficha matches the reference (AC-45, Q-PO-15 (a)).
2. Preview = paper, in the builder and when filling (AC-21, AC-23).
3. One page always, with the offending block or field named (AC-22, AC-27).
4. A template is **user data**: it can never become code (D10).
5. Issued forms never change; a template edit or a logo change never touches them (D-3, D-7, Q-PO-9).
6. Determinism, embedded fonts, no new container, licenses inside `deny.toml`.
7. Releases only add data: every table and column here is new; nothing existing is dropped or narrowed (`backend/docs/production-data.md`).

## D1. Engine: Typst embedded in the backend (decided by the user, Q-4 (a))

Typst 0.15 as a library (`typst`, `typst-pdf`, `typst-svg`, `typst-layout`; Apache-2.0), versions pinned exactly in `[workspace.dependencies]`, compiled in-process through a `World` of our own. The evaluation of revision 1 stands:

| Criterion | Typst embedded (chosen) | HTML/CSS + Chromium (Gotenberg) | Low-level crate (`krilla`/`printpdf`/`pdf-writer`) |
|---|---|---|---|
| Fidelity | absolute pt placement, the reference's fonts and RGB | good, but Chromium's writer and fontconfig | exact, every box hand-coded |
| Determinism | same inputs + fonts + `PdfOptions { ident, timestamp }` = same bytes | Chromium writes its own dates/object order | yes |
| One page, overflow | page count + per-field `measure` reported as queryable metadata | page count; per-field needs JS | manual |
| Generic block layout | a Typst program iterating the blocks (D3) | an HTML generator | a layout engine to write |
| Preview | the same compile answers SVG (screen) and PDF | browser ≠ Chromium print | needs a second renderer |
| Deployment | no container; ~150 new crates (424 today; `krilla` 0.8 and `image` 0.25 shared); binary +20–30 MB (estimate, measured in slice 2) | extra ~1.5 GB container | nothing |
| Licenses | `cargo deny check licenses` passes (2026-11-26) for `typst*` 0.15.1 incl. `typst-render` | image carries LibreOffice (MPL-2.0) | MIT/Apache |

- **Where it lives:** `shared_kernel::typeset`, behind a new opt-in feature `typeset` (a module can't depend on another module, and #67 will reuse it): the `World`, the font book (DejaVu Sans Regular/Bold/Oblique, Bitstream Vera license, embedded with `include_bytes!`), `compile`, `pdf`, `svg`, `page_count`, metadata query, and the render semaphore. The generic form renderer (D3) lives in `printable_forms`.
- An engine upgrade is a deliberate change with the golden test re-approved (D9); issued forms are unaffected (their reprint is the stored file).

## D2. The template definition (block model)

A template version is one JSON document, `definition`, validated by the backend (D4) and stored per version (D5). It is **data**: the renderer reads it; nothing in it is ever evaluated (D10). Shape, `format: 1`:

```json
{
  "format": 1,
  "blocks": [
    { "id": "b_hdr", "kind": "header", "logo": { "source": "company" }, "title": "FICHA DE APLICAÇÃO",
      "subtitle": "Preencher no campo · entregar no escritório ao terminar o talhão" },
    { "id": "b_r1", "kind": "field_row", "columns": 1, "cells": [
      { "id": "f_talhao", "label": "TALHÃO:", "caption": "nome do talhão",
        "type": "system_list", "list": "fields", "free_text": false, "required": false, "clear_on_duplicate": true } ] },
    { "id": "b_r2", "kind": "field_row", "columns": 2, "cells": [
      { "id": "f_trat", "label": "TRATORISTA:", "caption": "nome de quem aplicou", "type": "system_list", "list": "current_employees", "free_text": true },
      { "id": "f_qb", "label": "Q/BOMBA:", "caption": "alqueires por bomba", "type": "number", "decimals": 2, "min_exclusive": "0", "max": "999.99", "suffix": "alq" } ] },
    { "id": "b_s1", "kind": "section_title", "text": "HORÁRIOS BONS PARA APLICAR",
      "side_note": "Ideal: temp. abaixo de 30 °C · umidade acima de 55% · vento de 3 a 10 km/h" },
    { "id": "b_r5", "kind": "field_row", "columns": 3, "cells": [
      { "id": "f_manha", "label": "MANHÃ:", "type": "time_range" }, { "id": "f_tarde", "label": "TARDE:", "type": "time_range" },
      { "id": "f_noite", "label": "NOITE:", "type": "time_range" } ] },
    { "id": "b_t1", "kind": "table", "rows": 13, "columns": [
      { "id": "f_prod", "label": "PRODUTO", "type": "system_list", "list": "inputs", "free_text": true, "width": 4 },
      { "id": "f_lalq", "label": "L. ALQ", "caption": "dose por alqueire", "type": "quantity", "units": ["ml", "L", "g", "kg", "un"], "decimals": 3, "width": 1 },
      { "id": "f_lbomba", "label": "L. BOMBA", "caption": "quanto vai na bomba", "type": "quantity", "units": ["ml", "L", "g", "kg", "un"], "decimals": 3, "width": 1,
        "computed": { "fn": "multiply", "source": "f_lalq", "factor": "f_qb" }, "overridable": true } ] },
    { "id": "b_n1", "kind": "static_note", "text": "Exemplo: Off Road 6 L/alq × 10 alq por bomba = 60 L na bomba.", "style": "small_italic" },
    { "id": "b_obs", "kind": "text_box", "field": { "id": "f_obs", "label": "OBS:", "max_chars": 1000 }, "lines": 6 },
    { "id": "b_sig", "kind": "signatures", "lines": [
      { "label": "ASSINATURA DO TRATORISTA", "caption": "quem aplicou" },
      { "label": "ASSINATURA DE QUEM FEZ A FOLHA", "caption": "quem preencheu produtos e doses" },
      { "label": "RECEBIDO NA ENTREGA", "caption": "assinatura e data" } ] }
  ]
}
```

(The D.i/D.f rows and the section "PRODUTOS" are left out of the example for length; the full AC-45 definition is the golden fixture of slice 2.)

- **Block kinds** (`header`, `field_row`, `section_title`, `static_note`, `table`, `text_box`, `signatures`) and **field types** (`text`, `number`, `quantity` = number with unit, `date`, `time`, `time_range`, `choice` = fixed list, `system_list`) are closed enums: a new kind or type is a code change (a new `format` only when an existing shape changes).
- **The header's logo (Q-PO-9, changed):** `logo` is one of
  - `{ "source": "company" }`: the company's default logo (D14), resolved **when the page is rendered** (preview, blank print, issue). A new template starts with this. A company without a logo prints the header without one (the title keeps its place, as "Sem logotipo").
  - `{ "source": "template", "logo_id": "<uuid>" }`: the template's own logo (`printable_forms.logos`, D5), overriding the company's; immutable, so the version pins it.
  - `{ "source": "none" }`: "Sem logotipo" (AC-8), offered also when the company has a logo (Q-PO-17 (a), decided), for forms that should not carry the company's mark.

  The version pins the **choice**, not the company's image: a later change of the company logo reaches the previews, the blank print and every form issued afterwards from any version that uses `company`, **without a new version**, and never an issued form (its PDF is stored, D5) (confirmed by the user, 2026-11-26). The logo is always drawn inside the fixed logo box with its proportions kept (AC-39), so no logo can change a template's height or its one-page check.
- **Settings per type** are exactly the spec's (AC-8 to AC-20): `text.max_chars`; `number.decimals/min_exclusive|min/max/suffix`; `quantity.units/decimals/bounds`; `choice.options[{ id, label }]`; `system_list.list ∈ { fields, current_employees, inputs }` + `free_text`; every field `label`, `caption?`, `required` ("Obrigatório para emitir", default `false`, Q-PO-14 (a)), `clear_on_duplicate` (default true for `date`/`time`, false otherwise, AC-29). A table column is a field with `width` (in parts) and, for `number`/`quantity`, an optional `computed` + `overridable`. **`required` on a table column (Q-PO-19 (a), decided)** means every filled row must have it; the table itself may be empty (D11). A computed column is required when its cell has a value, computed or typed: a computed cell left empty because its source or factor is empty (AC-35 rule 1) fails the column's `required` like any empty cell.
- **Ids.** Every block and field has an `id` (`b_`/`f_` + 8 lowercase base32 chars), created by the builder, unique within the template **across all its versions**: a field keeps its id when edited in a new version, and an id is never reused for a field of another type (D4). Values are keyed by field id, so duplicate (AC-29) and a stale-version reload (AC-28) carry values by id and type.
- **Limits (Q-PO-10, approved as initial values):** one constant table in `printable_forms` (`TemplateLimits::CURRENT`), the only place they are written; the builder reads them from `GET /printable-forms/limits`, so screen and API can't drift, and neither the database (no `CHECK` holds a limit) nor the OpenAPI fragment repeats them. **Changing a value is a code change with its tests and the module doc and spec updated, not a new ADR**, under two rules: limits are checked only when a draft is saved and when it is published (D4), never when a published version is read, rendered or issued, so a lowered limit never blocks a published template (an existing draft above it is refused at its next save, with the details); and any value raised must still let the limits' worst case fit one page or be refused by the one-page check (the slice-2 test runs against the current table). The structural values decided by the spec (field rows of 1–3 columns, 1–4 signature lines, at most 3 decimals) are part of the model, not of the table.
- **Choice printing (Q-PO-11 (a)):** every option is printed with a box, the chosen one marked with an X in blue ink (the filled-value color); blank and filled prints have the same layout. **The options print on one line**: after the label in a field-row cell, inside the column in a table. **A list whose options don't fit that line is refused at publish on its block** (Q-PO-18 (a) for field rows, Q-A4 (a) for table columns, decided; D4), so a field row keeps the grid's 26 pt pitch and a table row its 23 pt. Rejected: options wrapping onto more lines with the row growing (Q-PO-18 (b)); a table column printing only the chosen option (Q-A4 (b)).
- **The computed column** names a function (`multiply`), a `source` column of the same table and a `factor` field of type `number` in a `field_row`: column × header field only (D-13); the rules are AC-20, enforced at publish (D4).
- **Stored JSON rule** (`backend/docs/production-data.md`): a published definition never changes; the renderer and the validator read every `format` ever published. `format` 1 is the only one now.
- **Standard templates (Q-A1 (a), a design rule for later):** a future standard template (e.g. the Ficha ready-made) is a **system definition copied into the company** as a new company template (its own name, versions and numbering), never a live shared template. **This delivery has none:** no seed, no table, no column for them. When one is built, its copy reuses the copy path of D12 with a source that is a system definition (an additive provenance column then).

## D3. One generic renderer: how a definition becomes a page

- **One Typst program**, `printable_forms/src/infra/render/form.typ` (embedded), with one function per block kind and one per field type. It reads three inputs as JSON data (`sys.inputs`): `definition`, `values` (already validated and **formatted pt-BR by Rust**: numbers, units, dates; the program never does arithmetic), and `meta` (`number_text` = `Nº 0001` or `Nº ____`, `blank: bool`, `has_logo: bool`). No per-template `.typ` exists.
- **The logo** is resolved by Rust before compiling, from the header's `logo` (D2): `company` → the company's current logo through the `CompanyLogoSource` port (D6), or none; `template` → the bytes of that `printable_forms.logos` row; `none` → none. The `World` serves the bytes as the virtual file `/logo` only when `has_logo`.
- **Flow:** blocks are laid out top to bottom in one column inside the A4 margins; each block has a **fixed height computed from its definition**, never from its values nor from the logo (field row = 1 pitch, or 2 for a row holding a `time_range`; a `choice` never adds a line, its options fit one line or the template is refused, D2; table = header + `rows` × row pitch; text box = `lines` × line pitch + padding; signatures = fixed; header = the fixed logo box height). Values are drawn in fixed boxes (clipped), so **the page height of a template is known from the definition alone**: the blank and every filled form of a version have the same block positions, whatever logo is current.
- **Metrics, layout revision 1** (from the reference; tuned in slice 2 until the AC-45 fixture is within ±2 pt, Q-PO-15 (a)):

| Item | Value |
|---|---|
| page, margins | A4 portrait; left/right 36 pt; content width 523.28 pt; top/bottom set so the reference's first baseline (title 779.9) and signature captions (55.9) land in place |
| header | logo box at left (the reference logo's box, proportions kept, AC-39; empty when no logo); title 18 pt bold green, right-aligned; subtitle 8 pt caption color, right-aligned; `Nº` 11 pt right-aligned below them (value in ink when issued) |
| field row | pitch 26 pt; label bold 10.5 pt; caption 6.5 pt 9 pt below the label baseline; value 11 pt ink, starting after the label, on a write-on rule to the cell's end; columns equal, gutter 20 pt |
| time range | label line + a "das __:__ às __:__" line 20 pt below; empty side prints the bold ":" guide |
| choice | each option: a box (side = cap height of 10.5 pt text, grid color) + label 10 pt; 8 pt between options; the chosen box carries an X in ink; all on one line (field-row cell after the label; table column inside its padding) |
| section title | bold 10.5 pt green; side note 7 pt oblique at x = center; 30 pt from the previous row baseline |
| table | header band fill, labels bold 9.5 pt, captions 6.5 pt; row pitch 23 pt; values 10.5 pt ink; widths by parts |
| static note | 7 pt oblique (small) or 9.5 pt regular |
| text box | grid-color border; label bold 9.5 pt inside top-left; line pitch 13 pt |
| signatures | 1–4 equal slots; rule; label bold 8.5 pt and caption 7 pt centered under it |

- **Layout revision is pinned per version (Q-A2 (a), decided).** The renderer keeps every revision's metric table; a published version records the `layout_revision` it was validated with (D5) and is always rendered with it. A later fix to the metrics is a new revision, used only by versions published after it, so a renderer change can never push an already published template past one page. Bugs that don't move anything (a wrong color) are fixed in place, with the golden test re-approved.
- **The one-page measure:** the backend compiles once with an unbounded page height (`height: auto`) and reads each block's top and bottom from metadata the program places (`metadata((block: id, top, bottom))<block>`); the content height against the A4 usable height gives `fits`, the excess in mm and **the first block that doesn't fit** (AC-22). Then the A4 compile produces the SVG/PDF; a page count above 1 is an error by construction (both compiles use the same metrics).
- **Per-field overflow (AC-27):** each value is measured in its box (`measure`); a value wider (one line) or taller (text box) than its box places `metadata((field: path))<overflow>`; the backend queries them. Paths: `values.<field_id>` and `values.<table_id>.<row>.<column_id>`. No shrinking (D-6). A `choice` whose options don't fit their one line places `metadata((options: path))<overflow>` with the path of the cell (`blocks.<row_id>.cells.<field_id>`) or of the column (`blocks.<table_id>.columns.<field_id>`); it depends on the definition only, so it is measured in the blank compile, used by the builder preview (warning) and by publish (refusal) (D4).

## D4. Validating a template

Two levels, both in the `printable_forms` domain (one code path for the API and the previews):

1. **On every draft save (shape):** the JSON is a `format` the server knows; kinds and types known; every limit of `TemplateLimits::CURRENT` (counts, lengths, rows, columns, options, line counts) respected; ids well-formed and unique; texts with no control characters; a `header` first and only once, with a `logo` of a known `source`; at most one `signatures`. A failure is 422 `invalid` with `error.details: [{ path, message }]` (paths like `blocks.b_t1.columns.f_lbomba.width`). An incomplete draft (a list without options yet, a computed column without source) **is saved**: drafts are work in progress.
2. **On publish (complete):** level 1, plus: every `choice` has its options (2..max, unique); **every `choice`'s options fit one line** (measured, D3): in a field-row cell, else a detail on the cell, "As opções não cabem na largura do campo. Use menos opções, textos mais curtos ou menos colunas nesta linha." (Q-PO-18 (a)); in a table column, else a detail on the column, "As opções não cabem na largura da coluna. Use menos opções, textos mais curtos ou uma coluna mais larga." (Q-A4 (a)); every `computed` names an existing `number`/`quantity` column of the same table (not computed itself) and a `number` field in a `field_row`, and the result's type matches the source (AC-20); `system_list: fields` only on a `Farm` company (Q-PO-12 (a)); a `template` logo's `logo_id` is the company's; **ids stable across versions**: a field id of an earlier version used with another type is refused; the blank page fits one A4 page (D3) else 422 `template_overflow` with `error.block` (the first block that doesn't fit) and `error.excess_mm`. All errors are answered together (`details`), each on its block (AC-2). A `company` logo is valid with or without a company logo (the builder's preview tells when the company has none, D8).
- **Options that don't fit, while drafting:** the fit is a measurement, not shape, so a draft save (level 1, no compile) accepts it, like a draft over one page; the builder preview, which compiles the draft, returns the same message in `details` on that block, so the builder shows it before publish. Publish refuses it (422 `invalid`, the detail on the cell or column, together with every other error).
- **Removal guard (AC-20):** removing a column or field that a computed column uses is refused at save (level 1 checks references that exist), with "Esta coluna é usada no cálculo de {coluna}."

## D5. Storage, versions and numbering

New module **`printable_forms`**, schema `printable_forms` (D6). Tables (the DBA writes the migration from this; every one is new):

**`templates`**

| Column | Type | Rules |
|---|---|---|
| id | UUID v7 | PK |
| company_id | UUID | |
| name | TEXT | unique per company among rows with `archived_at IS NULL` (partial unique index on a normalized key: lowercase, accents removed); its length limit is in `TemplateLimits`, not in the table |
| archived_at | TIMESTAMPTZ NULL | |
| copied_from_id | UUID NULL | the company template it was copied from ("Copiar modelo", Q-PO-13 (a)); same module FK |
| created_by, created_at | UUID, TIMESTAMPTZ | |

**`template_versions`**: one row per version, the draft included.

| Column | Type | Rules |
|---|---|---|
| template_id | UUID | PK part, FK |
| number | INT | PK part; ≥ 1 |
| status | TEXT | `draft` / `published` (`CHECK`) |
| definition | JSONB | D2 |
| layout_revision | INT NULL | set at publish (D3); `CHECK` set iff `published` |
| published_at, published_by | TIMESTAMPTZ NULL, UUID NULL | set iff `published` |
| row_version | BIGINT | optimistic concurrency of draft saves (AC-1, 409 `conflict`) |
| updated_at, updated_by | TIMESTAMPTZ, UUID | |

- At most one draft per template (partial unique index on `template_id WHERE status = 'draft'`); a new template starts with draft 1 holding one header (title = name, `logo: { source: company }`, AC-1); "Editar" creates draft `n + 1` copied from the newest published; "Publicar" flips the draft to `published` in place (same number); "Descartar" deletes the draft row (AC-3). The version offered to fill is the highest `published` number.
- **A published row never changes:** a trigger refuses `UPDATE` and `DELETE` of a `published` row (and any change of `template_id`/`number`), with the company-purge bypass of `payroll`'s guard (`production-data.md`: a transaction-local `printable_forms.purging_company` bound to the txid). Drafts are updated and deleted freely.
- A template with a published version is never deleted (AC-4): `DELETE` of a template is allowed only when it has no published version and no issued form (checked in the usecase, FK from `issued_forms` as the backstop).

**`logos`** (a template's own logo, the per-template override of Q-PO-9): `id`, `company_id`, `file_key` (`printable_forms/<company_id>/<id>`), `media_type` (png/jpeg), `width_px`, `height_px`, `size_bytes`, `sha256`, `uploaded_by`, `uploaded_at`; immutable (same trigger). Referenced by id from a header's `logo: { source: template }`; since it never changes, the version pins it. The company's default logo is not here: it is company data, in `party` (D14).

**`form_counters`**: `(company_id, template_id)` PK, `last_number BIGINT`. Per template, across versions (AC-26); a copied template starts its own (AC-5).

**`issued_forms`** (append-only, same trigger):

| Column | Type | Rules |
|---|---|---|
| id | UUID v7 | PK |
| company_id | UUID | |
| template_id, template_version | UUID, INT | FK to `template_versions` (published) |
| number | BIGINT | `UNIQUE (company_id, template_id, number)` |
| values | JSONB | D11 shape, keyed by field id, system-list labels as printed |
| search_text | TEXT | lowercase, accent-free concatenation of every filled text and label, for the list's text filter (AC-34); trigram index |
| file_key, file_sha256, file_size | TEXT, BYTEA, INT | the stored PDF |
| logo_sha256 | BYTEA NULL | the logo printed on it (company's or template's), `NULL` when none: a trace of which logo the stored PDF carries |
| request_id | UUID | `UNIQUE (company_id, request_id)` (double click, AC-26) |
| duplicated_from_id | UUID NULL | same module FK |
| issued_by, issued_at | UUID, TIMESTAMPTZ | |

- Index `(company_id, issued_at DESC)` and `(company_id, template_id, issued_at DESC)` for the list.
- **Gap-free number:** taken inside the issue transaction (D12); a refused issue (invalid, overflow, storage failure, stale version) rolls back and takes none.
- **Reprint = stored PDF**, never re-rendered (AC-31): neither a new version, an engine upgrade, nor a change or removal of the company's or the template's logo alters an issued form.
- **Corrected form (Q-PO-5 (a), decided):** nothing more than duplicate: the new form records `duplicated_from_id`, and the screens show "Duplicado da Nº {n}" (`duplicated_from_number_text`); the wrong form stays as it is. No "substitui/substituído" state, no column for it.
- **Link point (AC-44):** no column; a future consumer (e.g. `farming`) keeps the issued form's id on its side and reads the form through a public query `printable_forms::find_issued_form(company, id)` (definition + typed values).

## D6. Module boundary

- **New module `printable_forms`** (crate `backend/crates/printable_forms`), `COMPANY_KINDS = [Farm, GrainMerchant]` (Q-PO-12 (a), decided; the system list "Talhões" only on a `Farm`, D4). Rejected: inside `farming` (templates serve both kinds and are not about land).
- **Reads through ports implemented in `app`:**

| Port | For | `app` adapter over |
|---|---|---|
| `FieldDirectory` | system list `fields`: `search(company, q, limit)`, `find(company, ids)` → `{ id, label }` (label with the propriedade when two talhões share a name) | `farming` public query (a `GrainMerchant` gets none: the list is refused at publish) |
| `EmployeeDirectory` | `current_employees`: current (not terminated) employees, label = the person's name | `staff::find_employee_people` + `party` names |
| `InputCatalog` | `inputs`: products not removed outside `Grain` | `inventory` product catalog |
| `CompanyDirectory` | the company's kind (publish check of `fields`) and name (PDF author) | `party::find_companies` |
| `CompanyLogoSource` | the company's default logo: `current(company)` → `Option<{ media_type, sha256, bytes }>` | `party::find_company_logo` (D14) + the shared `FileStorage::get` of its key |

- The option list answers only `{ id, label }` (AC-19): a filler sees employees' names without `employee:read`.
- `printable_forms` never writes the company logo and never reads `party`'s tables or storage folder itself: only the `app` adapter does, through `party`'s public query.
- `shared_kernel` gains the `typeset` feature (D1) and, in `storage`, one shared logo check (`LOGO_POLICY`: `kinds: [Photo]`, PNG/JPEG only, `max_bytes: 1 MB`, and the header-read dimensions ≤ 4096 × 4096, D10) used by `party` and `printable_forms`, so both logos follow one rule.
- **No events published.** `CompanyPurged` is consumed (D13).

## D7. One page, always

- **Template:** a draft that passes one page is saved and previewed with the warning and the first block that doesn't fit (AC-22); publish answers 422 `template_overflow` (D4).
- **Form:** since block heights depend on neither values nor logo (D3), a published version always fits; what can overflow is a value in its box: 422 `form_overflow` with `error.fields` (paths), nothing stored, no number taken (AC-27). The page-count check stays as a last guard (`fields: [null]`).

## D8. Previews and CPU

- **Builder preview** `POST /printable-forms/templates/preview` takes a definition (the unsaved state of the builder, not an id) and answers `{ svg, fits, excess_mm, first_block_not_fitting, blocks: [{ id, top_mm, bottom_mm }], details, company_logo }` (shape errors as warnings, so an incomplete draft still previews; `company_logo: false` tells the builder that a `company` header will print without a logo, and the builder shows AC-39's hint "A companhia não tem logotipo. Cadastre-o nas configurações da companhia." without blocking anything). Blank, `Nº ____` (AC-21), with the logo resolved as at issue.
- **Fill preview** `POST /printable-forms/templates/{id}/fill-preview` takes `template_version` and the values and answers `{ svg, overflow, computed, invalid }` (computed cells formatted, AC-35; field errors as warnings).
- **Same compile, two outputs:** SVG for the screen (glyphs as outlines), PDF for the file. The screen shows the SVG as an `<img>` from a `blob:` URL (no script runs).
- **CPU:** compiles run in `spawn_blocking` behind a process-wide semaphore (`TYPESET_CONCURRENCY`, default 2 of 12 vCPUs); a preview waiting more than 2 s answers 503 `render_busy` (the screen keeps the last preview); an issue waits for its slot. The screen debounces ~400 ms and cancels a preview in flight. Fonts, the renderer program and decoded logos (by `sha256`, small LRU) are cached.
- **The blank print** of a published version is cached in memory by `(template_id, version, logo sha256 or none)`, so a new company logo is never served from a stale cache.

## D9. Determinism and the golden test

- PDF options `ident = issued_form_id`, `timestamp = issued_at` (Brasília offset); same definition + layout revision + values + number + id/time + logo bytes → same bytes.
- **Golden test (slice 2):** the AC-45 definition as a fixture (header `logo: { source: template }` with `logo-scvc.png`, so the fixture is self-contained), rendered blank and with the reference values: PDF SHA-256 pinned, page PNGs (`typst-render`, test-only) under `tests/golden/`; each text run compared with `0035-printable-forms-reference-layout.txt` within **±2 pt**, and the PNGs **approved once by the user side by side** with the references (Q-PO-15 (a), decided). A second fixture with `source: company` checks the same positions with the company logo and with none.
- The **acceptance test proper** (D-12) is a frontend e2e: a user builds the same definition in the builder, publishes, fills, issues; the API's stored definition equals the fixture (ids aside) and the PDF passes the same check.

## D10. Security: a template is untrusted data

- **No Typst source is ever generated** from a definition or a value: the program `form.typ` is fixed code; definitions and values reach it only as JSON through `sys.inputs` and are placed as **text content** (`[#value]` of a string), never through `eval`, `read`, `include`, `image(path-from-input)` or `link`. A test feeds labels and values like `#eval("…")`, `]`, `$x$`, `<label>`, `@ref`, `#import "@preview/x:1.0.0"` and asserts they print literally.
- The `World` serves only the embedded program, the kernel fonts and `/logo`: **no file system, no network, no packages**.
- **Bounded work:** every limit is checked before compiling (D4 level 1), so a definition can't make a huge document; the semaphore bounds concurrency; a compile over 3 s is abandoned (the blocking task finishes but its result is dropped and the slot logged).
- **Logos (company's and template's, one rule, D6):** sniffed by bytes (PNG/JPEG only), ≤ 1 MB, dimensions read from the header and refused above 4096 × 4096 before anything decodes them; sent as is by the frontend (no re-encoding to JPEG, so a PNG keeps its transparency); served `inline` with their type and `nosniff`.
- Stored PDFs are served as the storage rule says (`attachment`, `application/pdf`, `nosniff`); the screen prints from a `blob:` URL on the web origin.

## D11. Values, formatting and the computed column

- **Values shape** (stored, keyed by field id): `text` → string; `number` → canonical decimal string (`"10"`, dot); `quantity` → `{ amount, unit }`; `date` → `YYYY-MM-DD`; `time` → `HH:MM`; `time_range` → `{ from, to }`; `choice` → `{ id, label }` (label snapshotted); `system_list` → `{ id | null, label }` (`null` = free text, only where `free_text`); `text_box` → string; a table → `{ "<table_id>": [ { "<column_id>": value, … }, … ] }` with only filled rows, in order (AC-24); a computed cell → `{ amount, unit, overridden }`.
- **Validation at issue:** types, decimals, bounds, lengths, required ("Obrigatório para emitir", Q-PO-14 (a); a required field empty: "Preencha {rótulo}." on `values.<field_id>`; **a required table column empty in a filled row: "Preencha {coluna} na linha {n}." on `values.<table_id>.<row>.<column_id>`**, `<row>` 0-based among the filled rows and `{n}` = row + 1, the line it prints on (the client sends only filled rows, in order, AC-24; the filling screen maps the path to its own row and shows the message with that row's number, AC-49); a table with no filled row passes, Q-PO-19 (a)), control characters, system-list ids resolved through the ports in the company (refused with AC-25's messages; labels snapshotted), the same registered item twice in a column (AC-24).
- **`multiply(source, factor)`** implements AC-35 exactly, in `rust_decimal`, on **Q-PO-1 (a), decided**: base units ml/g/un; **ml and g rounded half up to 0,1**; ≥ 1.000 ml/g shown in **L/kg rounded to 3 decimals**; **un and plain numbers to 3 decimals**; un never converted; a result rounding to 0 refused. **The normative vectors are AC-37**; both suites encode that table, not a copy here.
- **Override (AC-36):** allowed when `overridable`; same family as the source (any unit of the column when the source is empty); printed as typed (formatted, never normalized); stored with `overridden: true`; the server recomputes every non-overridden cell at issue and ignores computed values sent by the client.
- **Formatting for the page:** pt-BR decimal comma, thousands dot, no trailing zeros; `number.suffix` appended ("10 alq"); dates `dd/mm/aaaa`.

## D12. Routes and permissions

Permissions (`printable_forms::PERMISSIONS`, the spec's names, AC-7): `printable_form_template:manage`, `printable_form:issue`, `printable_form:read`. Owners have all. Integration keys: 403 on every route (D-13). The company logo's routes are `party`'s (D14).

| Route | Permission | Answer |
|---|---|---|
| `GET /printable-forms/limits` | any of the three | `TemplateLimits::CURRENT` (D2) |
| `GET /printable-forms/templates?status=&q=&page=` | read (published, not archived) / manage (all, with `status` = `draft`, `published`, `archived`) | name, status, newest published number, has draft, archived |
| `POST /printable-forms/templates` | manage | 201; body `{ name }`; draft 1 with one header (`logo: { source: company }`, AC-1); 409 `template_name_in_use` |
| `GET /printable-forms/templates/{id}` | read: the newest published definition; manage: also the draft (`definition`, `row_version`) | |
| `PUT /printable-forms/templates/{id}/draft` | manage | body `{ definition, row_version }`; D4 level 1; 409 `conflict` on a stale `row_version` |
| `POST /printable-forms/templates/{id}/draft` | manage | "Editar": draft `n + 1` copied from the newest published; 409 `conflict` if a draft exists |
| `DELETE /printable-forms/templates/{id}/draft` | manage | "Descartar rascunho" |
| `POST /printable-forms/templates/{id}/publish` | manage | body `{ row_version }`; D4 level 2; 422 `invalid` (`details`) or `template_overflow` (`block`, `excess_mm`) |
| `POST /printable-forms/templates/{id}/archive`, `/reactivate` | manage | AC-4; reactivate answers 409 `template_name_in_use` if the name was taken meanwhile |
| `POST /printable-forms/templates/{id}/copy` | manage | "Copiar modelo" (Q-PO-13 (a), decided): new template "{nome} (cópia)" with draft 1 copied from the newest published (or from the draft when never published), the header's `logo` as it was (a `template` logo is the same immutable row of the same company), own numbering from `Nº 0001`; new ids are **not** generated (ids are per template); 409 `template_name_in_use` |
| `DELETE /printable-forms/templates/{id}` | manage | only never published and without issued forms (AC-4); else 422 `invalid` |
| `GET /printable-forms/templates/{id}/versions/{number}` | read | a published version's definition (to show an issued form's values with its own labels) |
| `POST /printable-forms/templates/preview` | manage | builder preview (D8) |
| `POST /printable-forms/logos` | manage | a template's own logo: multipart, one file; 201 `{ id, width_px, height_px }` |
| `GET /printable-forms/logos/{id}` | manage | the image (`inline`, its type, `nosniff`), for the builder's thumbnail |
| `GET /printable-forms/templates/{id}/blank` | read | `application/pdf`, newest published version, `Nº ____`, logo resolved now; not stored, not audited (AC-33); 422 `invalid` if never published |
| `GET /printable-forms/templates/{id}/options/{field_id}?q=&limit=` | issue | `[{ id, label }]` for a `system_list` field or column of the newest published version; `limit` up to the search limit of `TemplateLimits` (AC-19) |
| `POST /printable-forms/templates/{id}/fill-preview` | issue | D8 |
| `POST /printable-forms/issued` | issue | body `{ request_id, template_id, template_version, values, duplicated_from_id? }`; 201 (200 for a repeated `request_id`) |
| `GET /printable-forms/issued?template_id=&number=&from=&to=&q=&page=` | read | 20 per page, newest first (AC-34) |
| `GET /printable-forms/issued/{id}` | read | the form, its values, its version number, `duplicated_from_number_text` |
| `GET /printable-forms/issued/{id}/pdf` | read | the stored PDF, `attachment; filename="<slug>-0001.pdf"` (AC-31), `Cache-Control: private, max-age=86400` |
| `GET /printable-forms/issued/{id}/duplicate` | issue | a draft of values for the newest published version (AC-29): `values`, `cleared` (fields with `clear_on_duplicate`), `became_free_text`, `dropped`; 422 `template_archived` (AC-30); stores nothing |

**The issue transaction** (`IssueFormUseCase`):
1. Same `(company, request_id)` already issued → 200 with it.
2. Template not archived (`template_archived`), `template_version` = newest published (409 `template_version_changed`).
3. Validate and resolve values (D11), compute every non-overridden computed cell; resolve the logo (D3).
4. Begin; increment the counter (`INSERT … ON CONFLICT (company_id, template_id) DO UPDATE SET last_number = last_number + 1 RETURNING last_number`; the row stays locked to commit).
5. Render with the number (semaphore); overflow → rollback, 422 `form_overflow`.
6. `FileStorage::put`; failure → rollback.
7. Insert the issued form (with `logo_sha256`) and its `ActionPerformed`; commit. A commit failing after step 6 leaves an orphan object in the company's folder (removed by the purge); accepted.

**Errors:** the spec's table (`invalid`, `template_overflow`, `form_overflow`, `template_version_changed`, `template_archived`, `template_name_in_use`, `conflict`, `render_busy`, `not_found`), plus the envelope fields this ADR adds: `error.details: [{ path, message }]` (several block or value errors at once), `error.fields` (`form_overflow`), `error.block` and `error.excess_mm` (`template_overflow`). No new code: options that don't fit (publish) and a required column empty in a filled row (issue) are `invalid`, with a detail on the cell, column or value path. At issue, `invalid` carries every refused value in `details` and the first one's path in `field`.

## D13. Integration

- **Audit (AC-41):** `printable_forms.template.create`, `.publish` (with the version), `.archive`, `.reactivate`, `.copy`, `.delete`, `.draft.discard`, `printable_forms.form.issue` (template, version, number); ids, the template name, numbers only, never block texts nor values. Draft saves, previews, blank prints, template logo uploads and reprints are not audited. The company logo's audit is `party`'s (D14).
- **Data export (AC-42, Q-PO-4 (a), decided):** through `CompanyDataSource`: `formularios/modelos/<template>-v<n>.json` per published version (and the draft), the templates' own logos as files, `formularios/emitidos.csv`, and **each stored PDF in `formularios/emitidos/`** (`<slug>-<number>.pdf`, read from the storage while building the zip). The company logo is exported by `party` (D14).
- **Company purge (AC-43):** on `CompanyPurged`, `delete_prefix("printable_forms/<company>/")` (template logos and PDFs), then the rows (issued forms, counters, versions, templates, logos) under the trigger bypass; one `ActionPerformed` with counts.
- **Personal data (AC-40, Q-PO-7 (a), decided):** names and free texts live only in `values`, `search_text` and the stored PDF, and are **kept as long as the form, deleted only with the company's purge**; an employee's or partner's own purge changes nothing on issued forms (as `staff` keeps punches). No `PartnerPurged` subscriber, no trigger exception.

## D14. The company's default logo (in `party`)

The company logo is company data, so `party` owns it (`party` owns the company; `printable_forms` and later #67 read it through a port). It only **adds** data: one new table and one new storage folder; `party.companies` and the `Company` aggregate don't change (the logo is not loaded with the company, so the company's `version` and its concurrency are untouched).

**`party.company_logos`** (new table):

| Column | Type | Rules |
|---|---|---|
| company_id | UUID | PK, FK `party.companies` |
| file_id | UUID v7 | the object `party/<company_id>/<file_id>` |
| media_type | TEXT | `image/png` / `image/jpeg` (`CHECK`) |
| width_px, height_px, size_bytes | INT | from the upload (D10) |
| sha256 | BYTEA | |
| updated_by, updated_at | UUID, TIMESTAMPTZ | |

- One row per company with a logo; none = no logo. **Replace:** the new object is stored first, the row is updated in one transaction, and the old object is deleted after the commit (it is referenced by nothing: issued forms carry their own PDF, template versions say `company`, not a file); a failure leaves an orphan in the company's folder, removed by the purge. **Remove:** the row is deleted, then the object.
- **Usecases** (`party`): `GetCompanyLogo` (any member), `SetCompanyLogo` and `RemoveCompanyLogo`: **owner or `company:update`** (Q-A3 (a), decided); `company:update`'s rule widens from "only the name" to "the name and the logo". `party`'s docs (`companies-and-members.md`, today "only the name can change") are updated by the slice 3a developer in the same change. Uploads use the shared `LOGO_POLICY` (D6, D10); `party` gains the kernel's `storage` feature.
- **Routes** (`party`, the active company): `GET /company/logo` (any member: the image, `inline`, its type, `nosniff`, `ETag` = sha256; 404 `not_found` when none); `PUT /company/logo` (multipart, one file; 200 `CompanyLogo`); `DELETE /company/logo` (204). `GET /company` and `GET /companies` gain `logo: { media_type, width_px, height_px, updated_at } | null`. Integration keys: 403 on the writes.
- **Public query:** `party::find_company_logo(company_id) -> Option<CompanyLogo { file_key, media_type, width_px, height_px, sha256 }>` (a removed company answers `None`), read by `app`'s `CompanyLogoSource` adapter (D6).
- **Audit:** `party.company.update_logo` and `party.company.remove_logo` (entity `company`; before and after `{ sha256, media_type, width_px, height_px }`, no file content).
- **Export:** `party`'s `export_company` adds `companhia/logotipo.png` or `.jpg` when the company has one.
- **Purge:** `PurgeCompanyUseCase` deletes the row with the company; `party` subscribes to its own `CompanyPurged` to `delete_prefix("party/<company>/")` (idempotent, as every other module).
- **Effect on forms:** a new, replaced or removed company logo reaches every page rendered afterwards from a version whose header says `company` (previews, blank prints, new issues); issued forms are never touched (D5).

## Slices

| # | Slice | Who | Content | Tests first |
|---|---|---|---|---|
| 1 | Schema | DBA (after approval) | `printable_forms`: the five tables, constraints, partial unique indexes, the immutability triggers with the purge bypass, trigram index; `party`: the new `company_logos` table (additive only) | migration test: published version, logo and issued form refuse `UPDATE`/`DELETE` outside the purge; one draft per template; duplicate number / request id refused; `company_logos` one row per company, deleted with the company in the purge |
| 2 | Engine + generic renderer | backend-dev: `shared_kernel::typeset` and `LOGO_POLICY` (Integration task), then `printable_forms` domain | `typeset`; the definition types, the three logo sources and both validation levels (D4); `TemplateLimits::CURRENT`; `form.typ` with layout revision 1 (incl. choice boxes on one line, Q-PO-11/18 (a), Q-A4 (a)); height measure, per-field overflow and the options-fit measure; `multiply` and formatting (Q-PO-1 (a)); measure binary/build growth | **computed: the AC-37 vectors**; definition validation (each AC-8..AC-20 rule, limits read from the table, ids stable across versions); **one page**: a definition one row over the page reports that block and the excess, the current limits' worst case fits or is refused, a value one character too long is reported by path, the same blocks land at the same place with a tall logo, a wide logo and none; choice boxes and the X; options one box too wide refused on the cell and on the column with their messages, and the row height unchanged by any choice; determinism; **golden: the AC-45 fixture blank and filled within ±2 pt**, PNGs for the user's one side-by-side approval; injection strings print literally; no file/network/package access |
| 3a | Company logo | backend-dev (`party`), backend-qa | D14: usecases, routes, public query, audit, export, purge; `companies-and-members.md` updated (`company:update` = name and logo) | permission matrix (owner, `company:update`, a member without it, integration key); PNG/JPEG only, 1 MB, 4096 px; replace deletes the old object after commit; `GET /company` carries `logo`; tenant isolation; export holds the file; purge empties `party/<company>/` |
| 3b | Builder, issue and read API | backend-dev, backend-qa | ports (incl. `CompanyLogoSource`) and `app` adapters; every D12 route; audit, export (PDFs included), purge | **numbering** (per template, across versions, per company, gap-free on every refusal, concurrent issues consecutive, double click one form); draft concurrency 409; publish refusals (incl. a choice too wide in a field row and in a table column, `fields` on a `GrainMerchant`); **required table column**: a filled row without it refused with its row, an empty table issued, nothing stored and no number taken on the refusal; archive/reactivate/copy/delete rules; stale version 409; system-list ids of another company refused; **reprint byte-identical after a new version and after the company logo changes**; `logo_sha256` recorded; blank cache follows the company logo; tenant isolation 404; permissions matrix (manage / issue / read / integration key) |
| 4 | Screens | ux-ui-designer, then frontend-dev, frontend-qa | company settings: the logo (send, replace, remove); builder (block list, properties, header logo "Logotipo da companhia" / "Logotipo próprio" / "Sem logotipo", live preview with the one-page warning, limits from the API); fill screen with preview, computed cells and override; issue/print; issued list with reprint, duplicate and "Duplicado da Nº {n}"; blank print; "Copiar modelo" | pt-BR decimals; debounce/cancel; overflow and "Alterado à mão" states; company without logo; e2e **AC-45 built in the builder**, issued, reprinted, duplicated |
| 5 | Security | security-qa | the whole change, D10 first, D14's uploads | — |

Slices 1 and 2 run in parallel (2 needs no table); 3a needs 1 (`party` part) and runs in parallel with 3b (disjoint crates; `app` wiring by one owner per wave); 3b needs 1 and 2; the designer can start with slice 2; 4's screens can start on MSW from the fragment after approval.

## Consequences

- The office builds forms without a developer; the engine and the block model serve future forms and #67 (later standard templates are copied into a company, Q-A1 (a)); #67 can print the same company logo through the same `party` query.
- One company logo serves every form; a template can still carry its own. A logo change shows on the next print of every template that uses the company's, never on an issued form.
- One generic layout means forms look like the reference's family; a form needing free positioning or another paper size is out (D-13) and would be a new block kind or a new layout, never a per-template script.
- Layout revisions accumulate metric tables in the code (cheap; never removed while a published version uses one).
- Limits move with a code change and its tests, not an ADR.
- ~150 new crates and a larger binary; pinned versions; an engine upgrade re-approves the golden test.
- Gap-free numbering serializes concurrent issues of one template.
- `party` gains file storage (one folder per company, one object).

## Alignment with the spec

Aligned with spec #87 v4 @ d3810930 (49 AC; decisions D-1..D-26 of the morning and **D-27..D-32** of the afternoon; no open question): permissions (AC-7, with D-27's company logo rule), blocks and types (AC-8..AC-20; AC-18's options on one line, refused at publish in a field-row cell and in a table column, D-29, D-30, with its two messages), previews (AC-21, AC-22; AC-39's hint "A companhia não tem logotipo. Cadastre-o nas configurações da companhia." driven by `company_logo: false`, D8), issue and numbering (AC-25..AC-28), duplicate (AC-29, AC-30), reprint (AC-31), blank print (AC-33), computed values (AC-35..AC-38, vectors in AC-37 only), logo (AC-39 three choices, D-23, D-28; AC-46 company logo in `party`, D-27; AC-47 a logo change never touches what was issued, D-32), audit/export/purge (AC-41..AC-43), acceptance (AC-45, Q-PO-15 (a)), required field (AC-48) and **required table column (AC-49, D-31)**. The `party` doc note in the spec (D-27) is written by slice 3a (D14).

## Decided by the user (2026-11-26)

| Question | Answer | Where |
|---|---|---|
| Q-A1 Standard templates later | (a) a future standard template is a system definition **copied** into the company; **none in this delivery** (no seed, no table) | D2 |
| Q-A2 Renderer fix after publish | (a) layout revisions: a published version keeps the metrics it was validated with; metric changes apply only to versions published afterwards | D3, D5 |
| Q-PO-1 Precision | (a) ml, g to 0,1; L, kg 3 decimals; un and plain numbers 3 decimals | D11 |
| Q-PO-4 PDFs in the export | (a) yes, `formularios/emitidos/` | D13 |
| Q-PO-5 Corrected form | (a) "Duplicado da Nº {n}" only | D5, D12 |
| Q-PO-7 Names on issued forms | (a) kept until the company's purge | D13 |
| **Q-PO-9 Logo (changed)** | **company default logo, optionally overridden per template** | D2, D3, D5, D6, D14 |
| Q-PO-10 Limits | approved as initial values; constants changeable later without a new ADR | D2 |
| Q-PO-11 Fixed list printing | (a) all options with boxes, X in blue for the chosen | D2, D3 |
| Q-PO-12 Company kinds | (a) farms and grain merchants; "Talhões" only on farms | D4, D6 |
| Q-PO-13 Copy | (a) "Copiar modelo" | D12 |
| Q-PO-14 Required | (a) per field "Obrigatório para emitir", default off | D2, D11 |
| Q-PO-15 Fidelity | (a) ±2 pt, one side-by-side approval by the user | D9 |
| Q-A3 = Q-PO-16 Who sets the company logo (afternoon) | (a) owner or `company:update`; its rule becomes "the name and the logo". Rejected: a new permission `company_logo:update` (Q-A3 (b)); owner only (Q-A3 (c) / Q-PO-16 (b)); `printable_form_template:manage` (Q-PO-16 (c)) | D14, slice 3a |
| Q-PO-17 "Sem logotipo" with a company logo (afternoon) | (a) kept: `logo.source = none`. Rejected: only company or own logo (b) | D2 |
| Q-PO-18 Fixed list too wide for a field-row cell (afternoon) | (a) options on one line; refused at publish on the block ("As opções não cabem na largura do campo. Use menos opções, textos mais curtos ou menos colunas nesta linha."), the row keeps the grid's height. Rejected: wrap and grow the row (b) | D2, D3, D4 |
| Q-A4 Fixed list too wide for a table column (afternoon) | (a) refused at publish on the column ("As opções não cabem na largura da coluna. Use menos opções, textos mais curtos ou uma coluna mais larga."). Rejected: print only the chosen option in table columns (b) | D2, D3, D4 |
| Q-PO-19 Required table column (afternoon) | (a) every filled row must have it ("Preencha {coluna} na linha {n}."); the table may be empty. Rejected: also "Pelo menos uma linha" (b); no required on columns (c) | D2, D11 |
| Company logo reach (derived rule, confirmed afternoon) | a later company logo change reaches previews, later issues and the blank print of versions using `company`, without a new version; issued PDFs never change | D2, D5, D8, D14 |

## Questions for the user

None. The ADR is ready for the user's approval with the spec.

