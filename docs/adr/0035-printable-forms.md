# ADR 0035: Printable forms: Typst engine, user-built block templates, issued-form record

**Status:** **accepted (user approval 2026-11-26)**, revision 7 (at b24fe489), together with spec #87 v5; **Amendment 2 (2026-12-21), proposed, round 2**, for spec v6 (documents with variables): its open choices were decided by the Architect, and one by the Maestro (A2.12 item 9), under the user's delegation of 2026-12-21, for the user's review. Round 1 (at 4ae56d9c): Code Reviewer and Database Architect changes required, QA [Security] approve with changes; all folded in round 2 (A2.16). Database Architect, QA [Security] and Code Reviewer approved it (revision 6, plus revision 7's final DBA review). Not built. **Amendment 1 (2026-11-26, after acceptance, additive, no user decision changed):** answers to the designer's requests (#87 screens), see "Amendment 1" before Slices.
- **Amendment 3 (2026-12-24), designed document templates (proposed, not built):** header, footer, images, tables and style in a `format: 2` definition with a separate layout revision 2, the old one frozen; image upload; the editor on the page; the assistant on drafts only. See "Amendment 3" before Slices.
- **Amendment 2 (2026-12-21), documents with variables (spec v6, AC-51..AC-77, M-1..M-24):** template kind; the document definition (structured nodes, variables, free fields, data source, partner role, signatures); the multi-page document renderer with its footer and the AC-71 golden test; additive `issued_forms` columns and the frozen snapshot in a create migration; ports and public queries over `finance`, `party`, `fiscal`, `inventory`; the record permission inside the module; pt-BR formatting and money por extenso; the slices re-cut (documents first, the company logo to slice 2, fichas to slice 3); `document_too_long`, `record_unavailable`. See "Amendment 2" before Slices.
- **Revision 7 (2026-11-26, night), the user's answers and spec v5:** (amended for AC-50: `issued_forms.template_name` stores the name at issue; reprint file names, the issued list and the export read it, D5, D12, D13.) U-a (a) the only draft of a never-published template can't be discarded (D5, D12); U-b (a) `PATCH /printable-forms/templates/{id}` renames a template, also the way out of the reactivate conflict (D5, D12, D13); U-c (a) the 50 template logos per company kept, with a picker served by the new `GET /printable-forms/logos` (D5, D12); spec v5's cap message, `payload_too_large` (413), and an issue's lock-wait timeout answered with the spec's `render_busy` instead of a new `busy` text (D12).
- **Revision 6 (2026-11-26, evening), round 2 of the reviews folded:** the issued-forms CSV carries `id`, issuer id and `field_values` (CR-N1, D13); a foreign or unknown `logo_id` is a hard 422 everywhere, previews included (CR-N2, Sec-N5, D4); line feeds allowed in text-box values only (CR-N3, D4); `lock_timeout` aligned with the bounded hold and its expiry answered 503 `busy` (CR-N4, D12); export folder suffix from the UUID's random tail (Sec-N1, D13); PNG chunks kept by allow-list (Sec-N2, D10); print rendition built under a render slot with bounded memory, resize/encoder crates pinned (Sec-N3, DBA, D10); `LIKE` escaping (Sec-N4, D5); `definition ? 'format'`, `copied_from_id` frozen except to `NULL`, the permit-while-waiting note (DBA lows, D5, D8); font coverage of system-list labels noted for the PO (CR-N5). U-a and U-b stay pending.
- **Revision 5 (2026-11-26, evening), the three reviews folded** (Code Reviewer, QA [Security] "approve with changes", Database Architect "changes requested"): schema hardened with the company in every key and FK, the trigger semantics, `name_key`, `field_values`, `file_id`, no trigram (D5); issue transaction ordering, locks and timeouts (D12); every limit a hard 422 before any compile, body limits, preview budget, `comemo` eviction (D4, D8, D10); logos loaded by company, metadata stripped, decoded once, print rendition (D6, D10, D14); actor rules for assistants and integration keys (D12); kernel error-details change named (D12); export paths unique by construction (D13); public queries and their owners named (D6); `copy` takes a name; the duplicate answer splits `dropped`; engine upgrade re-checks published templates (D1); characters outside the fonts refused (D4). Two items are the user's: U-a (discard the only draft) and U-b (rename). Spec-side items are listed in "For the PO".
- **Revision 4 (2026-11-26, afternoon), the user's answers folded:** Q-A3 (a), owner or `company:update` sets the company logo (D14); Q-PO-17 (a), `logo.source = none` kept; **Q-PO-18 and Q-A4 (a): a fixed list whose options don't fit one line of its cell (field row) or column (table) is refused at publish on that block**, so every row keeps the grid's height (rev 3 wrapped field-row options; D2, D3, D4 changed); **Q-PO-19 (a): a required table column must be filled in every filled row**, the table may stay empty (D2, D11); the company-logo rule (a later logo change reaches previews, later issues and the blank print without a new version; issued PDFs never change) confirmed.
- **Revision 3 (2026-11-26, ~12:45 CET), the user's answers folded:** Q-A1 (a) and Q-A2 (a); **Q-PO-9 changed to a company default logo, optionally overridden per template** (the company logo in `party`, D14; the header's `logo` source, D2; the logo resolved at render, D3); Q-PO-10 limits approved as initial values and kept as constants changeable without a new ADR (D2); Q-PO-1, 4, 5, 7, 11..15 decided (a).
- **Revision 2 (2026-11-26), scope change by the user:** users build their own forms with a block-based builder; templates belong to a company and are stored in the database; no pre-built template in this delivery. A **template definition (blocks as JSON, per version)** read by **one generic renderer** replaced revision 1's one `.typ` per template. Kept from revision 1: D1 engine (Typst, the user's Q-4 (a)), the issued-form record with the stored PDF, gap-free numbering, one page with per-field overflow, determinism.
- **Revision 1 (2026-11-26):** folded spec v1's dose/L. BOMBA rules; superseded by v2's generic computed column (D11).
- **License constraint (decisions 2026-11-23):** no AGPL/GPL/SSPL code without the user's approval; MPL/LGPL need approval. The engine adds no license outside `backend/deny.toml`'s allow-list (measured, D1).

**Spec:** `docs/product/features/printable-forms.md` v6 for Amendment 2 (PR #40, 52093dcf, AC-51..AC-77, M-1..M-24); v5 (backlog #87, `agent/fa-po` @ 3f66f111, 49 AC, D-1..D-32, U-a..U-c), cited as AC-n.
**Source:** `inbox/specs/ficha-aplicacao/request.md`, the user's scope change and answers of 2026-11-26 (relayed by the Maestro); the reviews of revision 4 (Code Reviewer, QA [Security], Database Architect).
**Reference files:** `docs/product/features/printable-forms/` (`ficha-aplicacao-talhao-a.pdf` filled, `ficha-aplicacao-tratorista.pdf` blank, `logo-scvc.png`); measured layout `docs/adr/0035-printable-forms-reference-layout.txt`.
**Related:** kernel File storage (`backend/crates/shared_kernel/docs/file-storage.md`, #33); kernel errors (`backend/crates/shared_kernel/docs/errors-and-http.md`); `party` companies (`backend/crates/party/docs/companies-and-members.md`, `company-purge.md`, `integration.md`); `backend/docs/production-data.md`, `authorization.md`, `gateways-and-audit.md`; `backend/app/docs/middleware.md`; `fiscal`'s DANFE (`krilla` 0.8); backlog #67 (contract print, the next consumer of the engine and of the company logo); ADR 0033 A14 (license gate).
**Contract fragment:** `docs/adr/0035-printable-forms.openapi.yaml`.

## Context

- **The reference PDF** (ReportLab, A4 595.28 × 841.89 pt, one page) uses **DejaVu Sans** Regular, Bold and Oblique, embedded, one PNG logo (306 × 374 px), and the colors (RGB): green `31,107,58`, band fill `241,247,242`, body `17,17,17`, caption `85,85,85`, grid `122,122,122`, light rule `176,176,176`, **filled values `26,58,138`**. Labels bold 10.5 pt, captions 6.5 pt, values 11 pt (fields) and 10.5 pt (table).
- **Its geometry is a grid** (measured, reference-layout file): left margin 36 pt and content width 523.28 pt; field rows every **26 pt**; 2 columns start at x = 36 and 307.6, 3 columns at 36, 217.1, 398.2, i.e. equal columns with a **20 pt gutter**; table rows every **23 pt**; title right-aligned at the right margin. A generic block layout with these metrics reproduces it (D3, AC-45).
- **No template engine exists.** `fiscal`'s DANFE is ~1,000 lines of hand-placed `krilla` code.
- **No company has a logo today.** `party.companies` holds name, document, kind, `assistant_enabled`; `company:update` changes only the name.
- **File storage** keeps company files at `<module>/<company_id>/<file_id>`, served only through the API (PDF as `attachment`), deleted by `delete_prefix` on `CompanyPurged`.
- **The server is shared** (12 vCPU, EasyPanel; one API container, `debian:bookworm-slim`, no fonts). Production runs PostgreSQL 16.

## Decision drivers

1. The recreated Ficha matches the reference (AC-45, Q-PO-15 (a)).
2. Preview = paper, in the builder and when filling (AC-21, AC-23).
3. One page always, with the offending block or field named (AC-22, AC-27).
4. A template is **user data**: it can never become code, nor unbounded work (D10).
5. Issued forms never change; a template edit or a logo change never touches them (D-3, D-7, Q-PO-9).
6. Determinism, embedded fonts, no new container, licenses inside `deny.toml`.
7. Releases only add data: every table and column here is new; nothing existing is dropped or narrowed (`backend/docs/production-data.md`).
8. Company isolation by construction: every row, key and lookup carries the company (D5, D6).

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

- **Where it lives:** `shared_kernel::typeset`, behind a new opt-in feature `typeset` (a module can't depend on another module, and #67 will reuse it): the `World`, the font book (DejaVu Sans Regular/Bold/Oblique, Bitstream Vera license, embedded with `include_bytes!`), `compile`, `pdf`, `svg`, `page_count`, metadata query, the font-coverage check (D4), the render semaphore and the `comemo` eviction (D8). The generic form renderer (D3) lives in `printable_forms`.
- **No font from anywhere else:** `typst-assets`/`typst-kit` only without their bundled fonts, system font search off; the `World` knows the three embedded files only. The DejaVu license goes into a `NOTICE` file next to the fonts and in the release's third-party notices.
- **Supply chain (slice 2):** the full `cargo deny check` (licenses, **advisories and bans**), not only licenses; `cargo tree -i rustybuzz` and `cargo tree -i ttf-parser`: if Typst pulls them, the existing `deny.toml` ignore entries for them get their reasons rewritten, since text shaped by them is now user input (untrusted), not our own strings.
- **An engine upgrade** (Typst, or the pinned image resize/encoder crates of D10) is a deliberate change: the golden test is re-approved (D9), and **every published definition is re-checked** before the release: a read-only `app` subcommand (`check-printable-templates`) renders each published version blank with its `layout_revision` and reports any that fails or goes past one page; DevOps runs it against production (read-only) before switching the release, and the release waits while any fails. Issued forms are unaffected (their reprint is the stored file).

## D2. The template definition (block model)

A template version is one JSON document, `definition`, validated by the backend (D4) and stored per version (D5). It is **data**: the renderer reads it; nothing in it is ever evaluated (D10). Shape, `format: 1`:

```json
{
  "format": 1,
  "blocks": [
    { "id": "b_header22", "kind": "header", "logo": { "source": "company" }, "title": "FICHA DE APLICAÇÃO",
      "subtitle": "Preencher no campo · entregar no escritório ao terminar o talhão" },
    { "id": "b_rowtalha", "kind": "field_row", "columns": 1, "cells": [
      { "id": "f_talhaoxx", "label": "TALHÃO:", "caption": "nome do talhão",
        "type": "system_list", "list": "fields", "free_text": false, "required": false, "clear_on_duplicate": true } ] },
    { "id": "b_rowtrato", "kind": "field_row", "columns": 2, "cells": [
      { "id": "f_tratorix", "label": "TRATORISTA:", "caption": "nome de quem aplicou", "type": "system_list", "list": "current_employees", "free_text": true },
      { "id": "f_qbombaxx", "label": "Q/BOMBA:", "caption": "alqueires por bomba", "type": "number", "decimals": 2, "min_exclusive": "0", "max": "999.99", "suffix": "alq" } ] },
    { "id": "b_sechorar", "kind": "section_title", "text": "HORÁRIOS BONS PARA APLICAR",
      "side_note": "Ideal: temp. abaixo de 30 °C · umidade acima de 55% · vento de 3 a 10 km/h" },
    { "id": "b_rowhorar", "kind": "field_row", "columns": 3, "cells": [
      { "id": "f_manhaxxx", "label": "MANHÃ:", "type": "time_range" }, { "id": "f_tardexxx", "label": "TARDE:", "type": "time_range" },
      { "id": "f_noitexxx", "label": "NOITE:", "type": "time_range" } ] },
    { "id": "b_tabprodx", "kind": "table", "rows": 13, "columns": [
      { "id": "f_produtox", "label": "PRODUTO", "type": "system_list", "list": "inputs", "free_text": true, "width": 4 },
      { "id": "f_lalqxxxx", "label": "L. ALQ", "caption": "dose por alqueire", "type": "quantity", "units": ["ml", "L", "g", "kg", "un"], "decimals": 3, "width": 1 },
      { "id": "f_lbombaxx", "label": "L. BOMBA", "caption": "quanto vai na bomba", "type": "quantity", "units": ["ml", "L", "g", "kg", "un"], "decimals": 3, "width": 1,
        "computed": { "fn": "multiply", "source": "f_lalqxxxx", "factor": "f_qbombaxx" }, "overridable": true } ] },
    { "id": "b_noteexem", "kind": "static_note", "text": "Exemplo: Off Road 6 L/alq × 10 alq por bomba = 60 L na bomba.", "style": "small_italic" },
    { "id": "b_boxobsxx", "kind": "text_box", "field": { "id": "f_obsxxxxx", "label": "OBS:", "max_chars": 1000 }, "lines": 6 },
    { "id": "b_signatur", "kind": "signatures", "lines": [
      { "label": "ASSINATURA DO TRATORISTA", "caption": "quem aplicou" },
      { "label": "ASSINATURA DE QUEM FEZ A FOLHA", "caption": "quem preencheu produtos e doses" },
      { "label": "RECEBIDO NA ENTREGA", "caption": "assinatura e data" } ] }
  ]
}
```

(The D.i/D.f rows and the section "PRODUTOS" are left out of the example for length; the full AC-45 definition is the golden fixture of slice 2.)

- **Block kinds** (`header`, `field_row`, `section_title`, `static_note`, `table`, `text_box`, `signatures`) and **field types** (`text`, `number`, `quantity` = number with unit, `date`, `time`, `time_range`, `choice` = fixed list, `system_list`) are closed enums: a new kind or type is a code change (a new `format` only when an existing shape changes).
- **The header's logo (Q-PO-9, changed):** `logo` is one of
  - `{ "source": "company" }`: the company's default logo (D14), resolved **when the page is rendered** (preview, blank print, issue). A new template starts with this. A company without a logo prints the header without one, as "Sem logotipo" (on a ficha the title keeps its place; on a document it starts at the left margin, A3.3).
  - `{ "source": "template", "logo_id": "<uuid>" }`: the template's own logo (`printable_forms.logos`, D5), overriding the company's; immutable, so the version pins it. It is always loaded by `(company_id, logo_id)` (D4, D10).
  - `{ "source": "none" }`: "Sem logotipo" (AC-8), offered also when the company has a logo (Q-PO-17 (a), decided).

  The version pins the **choice**, not the company's image: a later change of the company logo reaches the previews, the blank print and every form issued afterwards from any version that uses `company`, **without a new version**, and never an issued form (its PDF is stored, D5) (confirmed by the user, D-32). The logo always keeps its proportions (AC-39). On a ficha it is drawn inside the fixed logo box, so no logo can change a ficha's height or its one-page check. On a document it takes only its own width, up to 45 × 18 mm (changed 2026-12-26, A3.3), so its height can move the text: a document that a taller logo takes over 10 pages is refused at issue with `document_too_long` and takes no number.
- **Settings per type** are exactly the spec's (AC-8 to AC-20): `text.max_chars`; `number.decimals/min_exclusive|min/max/suffix`; `quantity.units/decimals/bounds`; `choice.options[{ id, label }]`; `system_list.list ∈ { fields, current_employees, inputs }` + `free_text`; every field `label`, `caption?`, `required` ("Obrigatório para emitir", default `false`, Q-PO-14 (a)), `clear_on_duplicate` (default true for `date`/`time`, false otherwise, AC-29). A table column is a field with `width` (in parts) and, for `number`/`quantity`, an optional `computed` + `overridable`. **`required` on a table column (Q-PO-19 (a), D-31)** means every filled row must have it; the table itself may be empty (D11). A computed cell left empty because its source or factor is empty (AC-35 rule 1) fails the column's `required` like any empty cell.
- **Ids.** Every block and field has an `id` (`b_`/`f_` + 8 lowercase base32 chars), created by the builder, unique within the template **across all its versions**: a field keeps its id when edited in a new version, and an id is never reused for a field of another type (D4). Values are keyed by field id, so duplicate (AC-29) and a stale-version reload (AC-28) carry values by id and type.
- **Limits (Q-PO-10, approved as initial values):** one constant table in `printable_forms` (`TemplateLimits::CURRENT`), the only place they are written; the builder reads them from `GET /printable-forms/limits`, so screen and API can't drift, and neither the database (no `CHECK` holds a limit) nor the OpenAPI fragment repeats them. **Changing a value is a code change with its tests and the module doc and spec updated, not a new ADR**, under two rules: limits on a **definition** are checked when a draft is saved, previewed and published (D4), never when a published version is read, rendered or issued, so a lowered limit never blocks a published template (an existing draft above it is refused at its next save, with the details); and any value raised must still let the limits' worst case fit one page or be refused by the one-page check (the slice-2 test runs against the current table). Limits on **values** (lengths, table rows) come from the version's own definition, so they hold for every published version. Rev 5 adds one entry: `template_logos` (the most template logos a company keeps, initial value 50; D5). The structural values decided by the spec (field rows of 1–3 columns, 1–4 signature lines, at most 3 decimals) are part of the model, not of the table.
- **Choice printing (Q-PO-11 (a)):** every option is printed with a box, the chosen one marked with an X in blue ink (the filled-value color); blank and filled prints have the same layout. **The options print on one line**: after the label in a field-row cell, inside the column in a table. **A list whose options don't fit that line is refused at publish on its block** (D-29, D-30; D4), so a field row keeps the grid's 26 pt pitch and a table row its 23 pt. Rejected: options wrapping onto more lines with the row growing (Q-PO-18 (b)); a table column printing only the chosen option (Q-A4 (b)).
- **The computed column** names a function (`multiply`), a `source` column of the same table and a `factor` field of type `number` in a `field_row`: column × header field only (D-13); the rules are AC-20, enforced at publish (D4).
- **Stored JSON rule** (`backend/docs/production-data.md`): a published definition never changes; the renderer and the validator read every `format` ever published. `format` 1 is the only one now.
- **Standard templates (Q-A1 (a), a design rule for later):** a future standard template is a **system definition copied into the company** as a new company template (its own name, versions and numbering), never a live shared template. **This delivery has none:** no seed, no table, no column for them.

## D3. One generic renderer: how a definition becomes a page

- **One Typst program**, `printable_forms/src/infra/render/form.typ` (embedded), with one function per block kind and one per field type. It reads three inputs as JSON data (`sys.inputs`): `definition`, `values` (already validated and **formatted pt-BR by Rust**: numbers, units, dates; the program never does arithmetic), and `meta` (`number_text` = `Nº 0001` or `Nº ____`, `blank: bool`, `has_logo: bool`). No per-template `.typ` exists.
- **The logo** is resolved by Rust before compiling, from the header's `logo` (D2): `company` → the company's current logo through the `CompanyLogoSource` port (D6), or none; `template` → that `printable_forms.logos` row **of the same company** (`(company_id, id)`; not found = 422 before any compile, D4); `none` → none. The `World` serves the **print rendition** (D10) as the virtual file `/logo` only when `has_logo`.
- **Flow:** blocks are laid out top to bottom in one column inside the A4 margins; each block has a **fixed height computed from its definition**, never from its values nor from the logo (field row = 1 pitch, or 2 for a row holding a `time_range`; a `choice` never adds a line, D2; table = header + `rows` × row pitch; text box = `lines` × line pitch + padding; signatures = fixed; header = the fixed logo box height). Values are drawn in fixed boxes (clipped), so **the page height of a template is known from the definition alone**: the blank and every filled form of a version have the same block positions, whatever logo is current.
- **Metrics, layout revision 1** (from the reference; tuned in slice 2 until the AC-45 fixture is within ±2 pt, Q-PO-15 (a)):

| Item | Value |
|---|---|
| page, margins | A4 portrait; left/right 36 pt; content width 523.28 pt; top/bottom set so the reference's first baseline (title 779.9) and signature captions (55.9) land in place |
| header | logo at left, at most 45 × 18 mm, proportions kept (changed 2026-12-26: a document's logo takes only its own width, A3.3; a ficha keeps the header's height fixed, so its page height still comes from the definition alone); title 18 pt bold green, right-aligned; subtitle 8 pt caption color, right-aligned; `Nº` 11 pt right-aligned below them (value in ink when issued) |
| field row | pitch 26 pt; label bold 10.5 pt; caption 6.5 pt 9 pt below the label baseline; value 11 pt ink, starting after the label, on a write-on rule to the cell's end; columns equal, gutter 20 pt |
| time range | label line + a "das __:__ às __:__" line 20 pt below; empty side prints the bold ":" guide |
| choice | each option: a box (side = cap height of 10.5 pt text, grid color) + label 10 pt; 8 pt between options; the chosen box carries an X in ink; all on one line (field-row cell after the label; table column inside its padding) |
| section title | bold 10.5 pt green; side note 7 pt oblique at x = center; 30 pt from the previous row baseline |
| table | header band fill, labels bold 9.5 pt, captions 6.5 pt; row pitch 23 pt; values 10.5 pt ink; widths by parts; **alignment as the reference: header labels and captions centered in their column; `number`, `quantity`, `date`, `time`, `time_range` and `choice` values centered; `text` and `system_list` values left-aligned with the cell padding** |
| static note | 7 pt oblique (small) or 9.5 pt regular |
| text box | grid-color border; label bold 9.5 pt inside top-left; line pitch 13 pt |
| signatures | 1–4 equal slots; rule; label bold 8.5 pt and caption 7 pt centered under it |

- **Layout revision is pinned per version (Q-A2 (a), decided).** The renderer keeps every revision's metric table; a published version records the `layout_revision` it was validated with (D5) and is always rendered with it. A later fix to the metrics is a new revision, used only by versions published after it. Bugs that don't move anything (a wrong color) are fixed in place, with the golden test re-approved.
- **The one-page measure:** the backend compiles once with an unbounded page height (`height: auto`) and reads each block's top and bottom from metadata the program places (`metadata((block: id, top, bottom))<block>`); the content height against the A4 usable height gives `fits`, the excess in mm and **the first block that doesn't fit** (AC-22). Then the A4 compile produces the SVG/PDF; a page count above 1 is an error by construction (both compiles use the same metrics).
- **Per-field overflow (AC-27):** each value is measured in its box (`measure`); a value wider (one line) or taller (text box) than its box places `metadata((field: path))<overflow>`; the backend queries them. Paths: `values.<field_id>` and `values.<table_id>.<row>.<column_id>`. No shrinking (D-6). A `choice` whose options don't fit their one line places `metadata((options: path))<overflow>` with the path of the cell (`blocks.<row_id>.cells.<field_id>`) or of the column (`blocks.<table_id>.columns.<field_id>`); it depends on the definition only, so it is measured in the blank compile, used by the builder preview (warning) and by publish (refusal) (D4).

## D4. Validating a template

Two levels, both in the `printable_forms` domain (one code path for the API and the previews). **Hard vs warning (QA [Security] M1):** every *limit* (counts, lengths, rows, columns, options, line counts, `max_chars`) and every *safety* rule (characters, ids, a logo of another company) is a **hard 422 before any compile**, on draft save, on the builder preview and on publish; only *incompleteness* (a list without its options yet, a computed column without its source, a page over one A4 page, options that don't fit) is a warning in the builder preview and a saved draft.

1. **Level 1, shape and safety (draft save, builder preview, publish):** the JSON is a `format` the server knows; kinds and types known; every limit of `TemplateLimits::CURRENT` respected; ids well-formed and unique; texts with **no control characters and no format or separator characters** (Unicode `Cc`, `Cf` (bidi controls, zero-width), `Zl`, `Zp`), the rule `OriginalName` already applies; **the only exception is a line feed in a `text_box` value** (CRLF and a lone CR are normalized to LF before validation and storage; every other control character, tab included, is refused); **every character printable with the embedded fonts** (the kernel's font-coverage check over DejaVu Sans): a character outside it is refused with "O texto tem caracteres que não podem ser impressos." (AC-23's message; accepting and printing a missing glyph was rejected: the paper would show a box the user never saw); a `header` first and only once, with a `logo` of a known `source`; a `template` logo's `logo_id` is a logo **of the same company** (loaded by `(company_id, id)`; unknown or another company's = a hard 422 `invalid` with a detail on `blocks.<header_id>.logo`, "Logotipo não encontrado. Envie o logotipo de novo.", on draft save, both previews, publish, blank print, issue and copy alike); at most one `signatures`; **removal guard (AC-20):** removing a column or field that a computed column uses is refused with "Esta coluna é usada no cálculo de {coluna}.". A failure is 422 `invalid` with `error.details: [{ path, message }]`. An incomplete draft **is saved**: drafts are work in progress.
2. **Level 2, complete (publish):** level 1, plus: every `choice` has its options (2..max, unique); **every `choice`'s options fit one line** (measured, D3): in a field-row cell, else a detail on the cell, "As opções não cabem na largura do campo. Use menos opções, textos mais curtos ou menos colunas nesta linha." (D-29); in a table column, else a detail on the column, "As opções não cabem na largura da coluna. Use menos opções, textos mais curtos ou uma coluna mais larga." (D-30); every `computed` names an existing `number`/`quantity` column of the same table (not computed itself) and a `number` field in a `field_row`, and the result's type matches the source (AC-20); `system_list: fields` only on a `Farm` company (Q-PO-12 (a); the company kind is read in the usecase through `CompanyDirectory`, an explicit exception to "the kind is checked by the route's module guard", recorded in `authorization.md` by slice 3b); **ids stable across versions**: a field id of an earlier version used with another type is refused; the blank page fits one A4 page (D3) else 422 `template_overflow` with `error.block` and `error.excess_mm`. All errors are answered together (`details`), each on its block (AC-2). A `company` logo is valid with or without a company logo (the builder's preview tells when the company has none, D8).
- **Incomplete while drafting (Amendment 1):** an empty `label`, option label, `title`, column label, signature label, section-title `text` or static-note `text`; a `choice` with fewer than 2 options (or none); repeated option labels in one list; a `system_list` with no `list` chosen; a `quantity` with no unit (`units: []`); a header with `source: template` and no logo chosen (`logo_id` absent or `null`) are incompleteness: saved in the draft, reported in the builder preview's `details` on their path, refused at publish (level 2). A text over its length is a limit, and a `logo_id` that is unknown or another company's is safety: both a hard 422 on save.
- **Options that don't fit, while drafting:** the fit is a measurement, so a draft save (no compile) accepts it, like a draft over one page; the builder preview returns the same message in `details` on that block; publish refuses it.
- **Values (fill preview and issue):** the value limits of the version's definition (lengths, `max_chars`, decimals, the table's `rows` as the most filled rows, ids of known fields only) and the character rules above are **hard 422 before any compile** in both; only "required but empty" and system-list resolution are warnings in the fill preview (D8, D11).

## D5. Storage, versions and numbering

New module **`printable_forms`**, schema `printable_forms` (D6). Every table is new; the DBA writes the migration from this (slice 1). **Every table has `company_id UUID NOT NULL`, and every FK inside the module includes the company**, so a row can never point at another company's row; no FK crosses schemas. PostgreSQL 15+ features are used (production is 16).

**`templates`**

| Column | Type | Rules |
|---|---|---|
| id | UUID v7 | PK; `UNIQUE (company_id, id)` |
| company_id | UUID NOT NULL | |
| name | TEXT NOT NULL | `CHECK (btrim(name) <> '')`; its length limit is in `TemplateLimits` |
| name_key | TEXT NOT NULL | written by Rust (`shared_kernel::text::normalize_for_search` of the name: lowercase, accents removed, spaces collapsed); `UNIQUE (company_id, name_key) WHERE archived_at IS NULL` |
| archived_at | TIMESTAMPTZ NULL | |
| copied_from_id | UUID NULL | FK `(company_id, copied_from_id)` → `templates (company_id, id)` `ON DELETE SET NULL (copied_from_id)`; partial index `WHERE copied_from_id IS NOT NULL` |
| created_by, created_at | UUID NOT NULL, TIMESTAMPTZ NOT NULL | |

**`template_versions`**: one row per version, the draft included.

| Column | Type | Rules |
|---|---|---|
| company_id, template_id, number | UUID, UUID, INT | PK `(company_id, template_id, number)`; FK `(company_id, template_id)` → `templates`; `CHECK (number >= 1)`; `UNIQUE (company_id, template_id, number, status)` (target of the issued forms' FK) |
| status | TEXT NOT NULL | `CHECK (status IN ('draft', 'published'))`; `UNIQUE (company_id, template_id) WHERE status = 'draft'` |
| definition | JSONB NOT NULL | D2; `CHECK (jsonb_typeof(definition) = 'object' AND definition ? 'format')` |
| layout_revision | INT NULL | set at publish (D3) |
| published_at, published_by | TIMESTAMPTZ NULL, UUID NULL | one `CHECK`: `layout_revision`, `published_at`, `published_by` all set iff `status = 'published'` |
| row_version | BIGINT NOT NULL | optimistic concurrency of draft saves (AC-1, 409 `conflict`) |
| updated_at, updated_by | TIMESTAMPTZ NOT NULL, UUID NOT NULL | |

- A new template starts with draft 1 holding one header (title = name, `logo: { source: company }`, AC-1); "Editar" creates draft `n + 1` copied from the newest published; "Publicar" flips the draft to `published` in place (same number); "Descartar" deletes the draft row (AC-3), **except the only draft of a never-published template**, which is refused with 422 `invalid` "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo." (U-a (a)); that template leaves only through "Excluir modelo" (AC-4).
- **Rename (U-b (a)):** `name` and `name_key` change together through the rename usecase; the name is not part of a version, so issued forms and their PDFs keep the name they were printed with: **each issued form stores its template's name at issue (`issued_forms.template_name`, AC-50)**, and nothing about an issued form reads the current template name. Renaming an active template is checked against the active names (409 `template_name_in_use`); renaming an archived one is checked when it is reactivated. The version offered to fill is the highest `published` number.
- A template with a published version is never deleted (AC-4): `DELETE` of a template is allowed only when it has no published version and no issued form (checked in the usecase; the FKs are the backstop).

**`logos`** (a template's own logo, Q-PO-9): `id` UUID v7 (PK, `UNIQUE (company_id, id)`), `company_id`, `file_id` UUID (the object key is derived, never stored: `printable_forms/<company_id>/<file_id>`), `media_type` (`CHECK IN ('image/png', 'image/jpeg')`), `width_px`, `height_px`, `size_bytes` (`CHECK > 0`), `sha256` (`CHECK (octet_length(sha256) = 32)`), `uploaded_by`, `uploaded_at`, all `NOT NULL`; immutable. At most `TemplateLimits.template_logos` (50) per company, counting every upload ever made (U-c (a), decided): logos are never deleted while the company lives, since a published version may print them. **The cap can't be raced:** the upload transaction takes `pg_advisory_xact_lock(hashtextextended('printable_forms.logos:' || company_id::text, 0))` before counting the company's logos and inserting, so two concurrent uploads of one company count one after the other (a slice-3b test uploads two at once at 49). The next upload is refused with 422 `invalid` "A companhia já enviou o máximo de {n} logotipos de modelos. Use um dos logotipos já enviados." (AC-39); the builder offers the logos already sent through `GET /printable-forms/logos` (the picker, AC-39). Index `(company_id, uploaded_at DESC, id DESC)` for that list. The company's default logo is not here: it is company data, in `party` (D14).

**`form_counters`**: `company_id`, `template_id`, `last_number BIGINT NOT NULL CHECK (last_number >= 1)`; PK `(company_id, template_id)`, FK `(company_id, template_id)` → `templates`. Created lazily by the first issue (D12). Per template, across versions (AC-26); a copied template starts its own (AC-5).

**`issued_forms`** (append-only):

| Column | Type | Rules |
|---|---|---|
| id | UUID v7 | PK; `UNIQUE (company_id, id)` |
| company_id | UUID NOT NULL | |
| template_id, template_version | UUID, INT NOT NULL | FK `(company_id, template_id)` → `templates`; FK `(company_id, template_id, template_version, template_version_status)` → `template_versions (company_id, template_id, number, status)` |
| template_version_status | TEXT NOT NULL DEFAULT 'published' | `CHECK (template_version_status = 'published')`: the FK can only reach a published version |
| number | BIGINT NOT NULL | `CHECK (number >= 1)`; `UNIQUE (company_id, template_id, number)` |
| template_name | TEXT NOT NULL | the template's name **at issue** (AC-50), set by the issue usecase from the row read `FOR SHARE` in the transaction, never updated (the table refuses `UPDATE`); `CHECK (btrim(template_name) <> '')`. The reprint file name, the issued list and the export use it, never `templates.name`, so a rename changes none of them |
| field_values | JSONB NOT NULL | D11 shape (the API calls it `values`), keyed by field id, system-list labels as printed; `CHECK (jsonb_typeof(field_values) = 'object')` |
| search_text | TEXT NOT NULL | `normalize_for_search` of every filled text and label, for the list's text filter (AC-34) |
| file_id, file_sha256, file_size | UUID, BYTEA, INT, NOT NULL | the stored PDF at `printable_forms/<company_id>/<file_id>`; `octet_length(file_sha256) = 32`, `file_size > 0` |
| logo_sha256 | BYTEA NULL | the logo printed on it, `NULL` when none (`octet_length = 32` when set) |
| request_id | UUID NOT NULL | `UNIQUE (company_id, request_id)` (double click, AC-26) |
| duplicated_from_id | UUID NULL | FK `(company_id, duplicated_from_id)` → `issued_forms (company_id, id)`; partial index `WHERE duplicated_from_id IS NOT NULL` |
| issued_by, issued_at | UUID NOT NULL, TIMESTAMPTZ NOT NULL | |

- **Indexes:** `(company_id, issued_at DESC, id DESC)` and `(company_id, template_id, issued_at DESC, id DESC)` for the list (stable pagination); `(company_id, number)` for the number filter. **No trigram index:** the text filter is `search_text LIKE $n ESCAPE '\'` inside the company over the first index, `$n` a bound parameter built in Rust as `'%' || escaped || '%'` where `escaped` is `normalize_for_search(search)` with `\`, `%` and `_` prefixed by `\` (a test searches for `50%`, `a_b` and `\`); a trigram index is added later (`CREATE INDEX CONCURRENTLY`) only if measured slow.
- **Gap-free number:** taken inside the issue transaction (D12); a refused issue rolls back and takes none.
- **Reprint = stored PDF**, never re-rendered (AC-31).
- **Corrected form (Q-PO-5 (a), decided):** nothing more than duplicate: `duplicated_from_id`, and the screens show "Duplicado da Nº {n}"; the wrong form stays as it is.
- **Link point (AC-44):** no column; a future consumer keeps the issued form's id on its side and reads the form through a public query `printable_forms::find_issued_form(company, id)`.
- **PDF size (DBA M4):** the logo is embedded as its print rendition (D10), not the original; slice 2 measures the reference PDF (blank and filled) and records its size in the module doc; the export streams PDFs from storage (D13).

**Guards (one trigger function, `printable_forms.forbid_change()`)**, with the company-purge bypass of `production-data.md`: the transaction-local `printable_forms.purging_company = '<company_id>:<txid_current()>'`, set only by the module's purge repository:

| Table | `UPDATE` | `DELETE` |
|---|---|---|
| `template_versions` | refused when `OLD.status = 'published'` (never bypassed); a draft may change anything except `company_id`, `template_id`, `number` | a draft: allowed; a published row: only under the bypass |
| `logos`, `issued_forms` | refused (never bypassed) | only under the bypass |
| `form_counters` | only `last_number = OLD.last_number + 1` with the same key | only under the bypass |
| `templates` | `id`, `company_id` never change; `copied_from_id` never changes except to `NULL` (the FK's `ON DELETE SET NULL`); other columns change | the usecase rules above; under the bypass always |

Plus a statement-level `BEFORE TRUNCATE` trigger on each of the five tables that refuses. The purge deletes in this order: `issued_forms` → `form_counters` → `template_versions` → `templates` → `logos`.

## D6. Module boundary

- **New module `printable_forms`** (crate `backend/crates/printable_forms`), `COMPANY_KINDS = [Farm, GrainMerchant]` (Q-PO-12 (a), decided). Rejected: inside `farming` (templates serve both kinds and are not about land).
- **Reads through ports implemented in `app`**, over public queries; each new query is written by the developer of the slice that owns that crate in the wave (one writer per crate):

| Port | For | Public query (crate, owner) |
|---|---|---|
| `FieldDirectory` | system list `fields`: `search(company, search, limit)`, `find(company, ids)` → `{ id, label }` (label with the propriedade when two talhões share a name) | **new** `farming::search_fields`, `farming::find_fields` (`farming`, slice 3b); a `GrainMerchant` gets none (the list is refused at publish) |
| `EmployeeDirectory` | `current_employees`: current (not terminated) employees; **option id = the person's `party` partner id**, label = the partner's name | **new** `staff::find_current_employee_partner_ids(company)` (`staff`, slice 3b), then **new** `party::search_partner_names(company, partner_ids, search, limit)` and the existing `party::find_partners` for `find` by ids (`party`, slice 3a, since 3a owns `party`) |
| `InputCatalog` | `inputs`: products not removed, outside `Grain` | **new** `inventory::search_input_products(company, search, limit)`; `find` by ids over the existing `inventory::find_products` (`inventory`, slice 3b) |
| `CompanyDirectory` | the company's kind (publish check of `fields`) and name (PDF author) | existing `party::find_companies` |
| `CompanyLogoSource` | the company's default logo: `current(company)` → `Option<{ media_type, sha256, bytes }>` | **new** `party::find_company_logo` (D14, slice 3a) + the shared `FileStorage::get` of its key |

- The option list answers only `{ id, label }` (AC-19): a filler sees employees' names without `employee:read`. Every query takes the company and searches with `normalize_for_search`.
- `printable_forms` never writes the company logo and never reads `party`'s tables or storage folder itself: only the `app` adapter does, through `party`'s public query.
- `shared_kernel` gains the `typeset` feature (D1) and, in `storage`, one shared logo policy (`LOGO_POLICY`) used by `party` and `printable_forms`: **media types `image/png` and `image/jpeg` named explicitly** (not the `Photo` kind, which includes WebP), `max_bytes` 1 MB, header dimensions ≤ 4096 × 4096, metadata stripped, decoded once (D10). Messages as AC-46: "Envie uma imagem PNG ou JPEG.", "A imagem deve ter no máximo 1 MB.", and for the other refusals "Não foi possível ler esta imagem." and the dimension message (wording for the PO).
- **No events published.** `CompanyPurged` is consumed (D13).

## D7. One page, always

- **Template:** a draft over one page is saved and previewed with the warning and the first block that doesn't fit (AC-22); publish answers 422 `template_overflow` (D4).
- **Form:** since block heights depend on neither values nor logo (D3), a published version always fits; what can overflow is a value in its box: 422 `form_overflow` with `error.fields` (paths), nothing stored, no number taken (AC-27). The page-count check stays as a last guard (`fields: [null]`).

## D8. Previews and CPU

- **Builder preview** `POST /printable-forms/templates/preview` takes a definition (the unsaved builder state) and answers `{ svg, fits, excess_mm, first_block_not_fitting, blocks: [{ id, top_mm, bottom_mm }], details, company_logo }`. Level-1 failures are a hard 422 (D4); incompleteness comes back as warnings in `details`; `company_logo: false` tells the builder that a `company` header prints without a logo, and the builder shows AC-39's hint "A companhia não tem logotipo. Cadastre-o nas configurações da companhia." without blocking anything. Blank, `Nº ____` (AC-21), with the logo resolved as at issue.
- **Fill preview** `POST /printable-forms/templates/{id}/fill-preview` takes `template_version` and the values and answers `{ svg, overflow, computed, invalid }` (computed cells formatted, AC-35; required and resolution problems as warnings; value limits a hard 422, D4); 422 `template_archived` and 404 as the issue.
- **Same compile, two outputs:** SVG for the screen (glyphs as outlines), PDF for the file. The screen shows the SVG only as an `<img>` from a `blob:` URL (no script runs; a slice-4 checklist item).
- **CPU and memory:**
  - compiles run in `spawn_blocking` behind a process-wide semaphore (`TYPESET_CONCURRENCY`, default 2 of 12 vCPUs); **the permit moves into the blocking closure** and is released when the compile ends, even when its caller has gone (an abandoned compile still holds its slot until it finishes, D10);
  - an issue holds its render permit from before `BEGIN` while it waits on the counter lock (D12), so during a burst of issues of one template the previews may see more 503 `render_busy`; the module doc states it;
  - a preview waiting more than 2 s answers 503 `render_busy` (the screen keeps the last preview); **one preview at a time per user** (a second one while the first runs answers `render_busy` at once), and a **per-user preview budget** in the rate limiter (120 per 10 minutes across both previews; 429 `too_many_requests` beyond);
  - **`comemo::evict(k)`** after each compile (small `k`, set in slice 2), so Typst's memoization cache can't grow with user-controlled inputs; a slice-2 test renders many distinct definitions and asserts resident memory stays flat;
  - **body limits** on the module's routes: 256 KB on preview, fill preview, draft save, publish and issue (the two logo uploads keep 1 MB plus the multipart's bytes); recorded in `app/docs/middleware.md` by slice 3b;
  - fonts, the renderer program and print renditions of logos (by `sha256`, in an LRU **bounded by bytes**, 32 MB) are cached.
- **The blank print** of a published version is cached in memory by `(company_id, template_id, version, logo sha256 or none)`, read only after the template was loaded with the company filter, so a new company logo is never served from a stale cache and no company reads another's entry.

## D9. Determinism and the golden test

- PDF options `ident = issued_form_id`, `timestamp = issued_at` (Brasília offset); same definition + layout revision + values + number + id/time + logo bytes → same bytes.
- **Golden test (slice 2):** the AC-45 definition as a fixture (header `logo: { source: template }` with `logo-scvc.png`, so the fixture is self-contained), rendered blank and with the reference values: PDF SHA-256 pinned, page PNGs (`typst-render`, test-only) under `tests/golden/`; each text run compared with `0035-printable-forms-reference-layout.txt` within **±2 pt**, **except the `Nº` run** (the reference prints no number our way); the PNGs **approved once by the user side by side** with the references (Q-PO-15 (a)). A second fixture with `source: company` checks the same positions with the company logo and with none.
- The **acceptance test proper** (D-12) is a frontend e2e: a user builds the same definition in the builder, publishes, fills, issues; the API's stored definition equals the fixture (ids aside) and the PDF passes the same check.

## D10. Security: a template is untrusted data

- **No Typst source is ever generated** from a definition or a value: `form.typ` is fixed code; definitions and values reach it only as JSON through `sys.inputs` and are placed as **text content**, never through `eval`, `read`, `include`, `image(path-from-input)` or `link`. A test feeds labels and values like `#eval("…")`, `]`, `$x$`, `<label>`, `@ref`, `#import "@preview/x:1.0.0"`, bidi overrides and zero-width characters (refused, D4) and asserts the first ones print literally.
- The `World` serves only the embedded program, the kernel fonts and `/logo`: **no file system, no network, no packages**.
- **Bounded work:** every limit is a hard 422 before compiling (D4), the request body is bounded (D8), the semaphore bounds concurrency, previews are budgeted per user (D8), `comemo` is evicted (D8); a compile over 3 s is abandoned (the blocking task finishes, its result is dropped and the slot logged).
- **Logos (company's and template's, one policy, D6):**
  - sniffed by bytes (PNG/JPEG only), ≤ 1 MB, dimensions read from the header and refused above 4096 × 4096 before anything decodes them;
  - **metadata stripped before hashing, without re-encoding (LGPD):** JPEG drops `APP1` (EXIF/XMP), `APP3`–`APP13`, `APP15` and `COM`, and keeps `APP0`, `APP2` (ICC) and `APP14` (Adobe color); PNG keeps **only an allow-list** of chunks, `IHDR`, `PLTE`, `IDAT`, `IEND`, `tRNS`, `gAMA`, `cHRM`, `sRGB`, `iCCP`, `sBIT`, `pHYs`, `bKGD`, and drops every other (`eXIf`, text chunks, `tIME`, `caBX`, private chunks). The stored original is the stripped file; `sha256` is of it; tests with a GPS EXIF JPEG and a PNG with `caBX` and a private chunk;
  - **decoded once at upload**, in `spawn_blocking`, with `image::Limits { max_alloc: 96 MiB }`: an image that doesn't decode is refused ("Não foi possível ler esta imagem.");
  - **print rendition:** at render the logo is used as stored when its long side is ≤ 600 px, else downscaled to 600 px (same format: PNG stays PNG, transparency kept; JPEG re-encoded at a fixed quality) by a deterministic resize, cached by `sha256` (D8). It is **built under the render slot** (inside the same `spawn_blocking` and permit as the compile that needs it, D8), decoding with `image::Limits { max_alloc: 96 MiB }`. **The resize and encoder crates are pinned exactly** in `[workspace.dependencies]`; upgrading either re-approves the golden test, like an engine upgrade (D1, D9). The original stays stored, is what the thumbnail and the export serve, and is never altered;
  - served `inline` with their type and `nosniff`;
  - both logo routes are under the upload limiter (`app/docs/middleware.md` item 11, held-body counts) and a per-user budget of 20 per hour; template logos are capped per company (D5).
- **Ids from the client are always loaded with the company:** `logo_id` (D4), `duplicated_from_id` (`(company_id, id)` and the same `template_id`, else 422 `invalid`), `copied_from_id` (set by the server from the template loaded by `(company_id, id)`).
- **File names:** the slug of a PDF name keeps `[a-z0-9-]` after lowercasing and removing accents, collapses repeated hyphens, trims them, cuts at 60 characters and falls back to `formulario` when empty; a test with `../x"y` and an all-symbol name.
- Stored PDFs are served as the storage rule says (`attachment`, `application/pdf`, `nosniff`); the screen prints from a `blob:` URL on the web origin.

## D11. Values, formatting and the computed column

- **Values shape** (stored in `field_values`, keyed by field id): `text` → string; `number` → canonical decimal string (`"10"`, dot); `quantity` → `{ amount, unit }`; `date` → `YYYY-MM-DD`; `time` → `HH:MM`; `time_range` → `{ from, to }`; `choice` → `{ id, label }` (label snapshotted); `system_list` → `{ id | null, label }` (`null` = free text, only where `free_text`); `text_box` → string; a table → `{ "<table_id>": [ { "<column_id>": value, … }, … ] }` with only filled rows, in order (AC-24), at most the table's `rows`; a computed cell → `{ amount, unit, overridden }`. Unknown keys are refused.
- **Validation at issue:** types, decimals, bounds, lengths, characters (D4), required ("Obrigatório para emitir", Q-PO-14 (a); a required field empty: "Preencha {rótulo}." on `values.<field_id>`; **a required table column empty in a filled row: "Preencha {coluna} na linha {n}." on `values.<table_id>.<row>.<column_id>`**, `<row>` 0-based among the filled rows sent; a table with no filled row passes, D-31), system-list ids resolved through the ports in the company (refused with AC-25's messages; labels snapshotted), the same registered item twice in a column (AC-24). **Row number (AC-49):** the request carries only filled rows, so the server's `{n}` is the row's place among them (= the printed line); the filling screen, which may hold empty rows between filled ones, shows the message from the path on its own row with its own number (the client owns that text). Whether AC-49's "{n} = the row's number on the filling screen" stays as written is for the PO (below).
- **`multiply(source, factor)`** implements AC-35 exactly, in `rust_decimal`, on **Q-PO-1 (a), decided**: base units ml/g/un; **ml and g rounded half up to 0,1**; ≥ 1.000 ml/g shown in **L/kg rounded to 3 decimals**; **un and plain numbers to 3 decimals**; un never converted; a result rounding to 0 refused. **The normative vectors are AC-37**; both suites encode that table, not a copy here.
- **Override (AC-36):** allowed when `overridable`; same family as the source (any unit of the column when the source is empty); printed as typed (formatted, never normalized); stored with `overridden: true`; the server recomputes every non-overridden cell at issue and ignores computed values sent by the client.
- **Formatting for the page:** pt-BR decimal comma, thousands dot, no trailing zeros; `number.suffix` appended ("10 alq"); dates `dd/mm/aaaa`.

## D12. Routes and permissions

Permissions (`printable_forms::PERMISSIONS`, the spec's names, AC-7): `printable_form_template:manage`, `printable_form:issue`, `printable_form:read`. Owners have all. Their actions (`manage`, `issue`) are outside the standard `create/read/update/delete` set: an **explicit exception recorded in `authorization.md`** by slice 3b. The company logo's routes are `party`'s (D14).

**Who may call (Code Reviewer 4, QA [Security] L2):** every `printable_forms` usecase and the three `party` logo usecases call `caller.require_user()` (integration keys and the system refused) **and refuse an assistant** (`caller.assistant_connection_id().is_some()`, 403). Integration-key registration and update **refuse every `printable_form*` permission**, as `partner_payment_account:*` writes are refused today (`auth`'s `integration_key.rs`, slice 3b). Every new `operationId` is classified **closed** in `backend/assistant-operations.txt`; `party_company_logo_set` and `party_company_logo_remove` go into `backend/app/src/fixtures/assistant-requirements.txt`. Tests: an assistant and a key get 403 on each route; a key can't be granted the permissions.

| Route | Permission | Answer |
|---|---|---|
| `GET /printable-forms/limits` | any of the three | `TemplateLimits::CURRENT` (D2) |
| `GET /printable-forms/templates?status=&search=&page=` | read (published, not archived) / manage (all, with `status` = `draft`, `published`, `archived`) | name, status, newest published number, has draft, archived |
| `POST /printable-forms/templates` | manage | 201; body `{ name }`; draft 1 with one header (`logo: { source: company }`, AC-1); 409 `template_name_in_use` |
| `GET /printable-forms/templates/{id}` | read: the newest published definition; manage: also the draft (`definition`, `row_version`) | |
| `PUT /printable-forms/templates/{id}/draft` | manage | body `{ definition, row_version }`; D4 level 1; 409 `conflict` on a stale `row_version` |
| `POST /printable-forms/templates/{id}/draft` | manage | "Editar": draft `n + 1` copied from the newest published; 409 `conflict` if a draft exists |
| `PATCH /printable-forms/templates/{id}` | manage | "Renomear modelo" (U-b (a)): body `{ name }`, AC-1's name rules; `name` and `name_key` updated, not part of a version; 409 `template_name_in_use`, 422 `invalid` (`field: name`); audited |
| `DELETE /printable-forms/templates/{id}/draft` | manage | "Descartar rascunho"; the only draft of a never-published template: 422 `invalid` "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo." (U-a (a)) |
| `POST /printable-forms/templates/{id}/publish` | manage | body `{ row_version }`; D4 level 2; 422 `invalid` (`details`) or `template_overflow` (`block`, `excess_mm`); takes the template `FOR UPDATE` |
| `POST /printable-forms/templates/{id}/archive`, `/reactivate` | manage | AC-4; take the template `FOR UPDATE`; reactivate answers 409 `template_name_in_use` if the name was taken meanwhile; the screen then offers "Renomear modelo" (U-b (a)): rename this template or the active one, then reactivate |
| `POST /printable-forms/templates/{id}/copy` | manage | "Copiar modelo" (AC-5): optional body `{ name? }`, default "{nome} (cópia)"; new template with draft 1 copied from the newest published (or from the draft when never published), the header's `logo` as it was (a `template` logo is the same immutable row of the same company), own numbering from `Nº 0001`; ids kept (they are per template); 409 `template_name_in_use`, 422 `invalid` on the name (`field: name`) |
| `DELETE /printable-forms/templates/{id}` | manage | only never published and without issued forms (AC-4); else 422 `invalid` |
| `GET /printable-forms/templates/{id}/versions/{number}` | read | a published version's definition |
| `POST /printable-forms/templates/preview` | manage | builder preview (D8) |
| `GET /printable-forms/logos?page=` | manage | the company's template logos for the picker (AC-39, U-c (a)): `{ items: [{ id, media_type, width_px, height_px, uploaded_at }], total, page, per_page }`, newest first, 50 per page, only the active company's |
| `POST /printable-forms/logos` | manage | a template's own logo: multipart, one file; 201 `{ id, width_px, height_px }`; 422 at the per-company cap (message in D5) |
| `GET /printable-forms/logos/{id}` | manage | the stored image (`inline`, its type, `nosniff`), for the builder's thumbnail |
| `GET /printable-forms/templates/{id}/blank` | read | `application/pdf`, newest published version, `Nº ____`, logo resolved now; not stored, not audited (AC-33); 422 `invalid` if never published; **an archived template answers 422 `template_archived`** (as fill and issue) |
| `GET /printable-forms/templates/{id}/options/{field_id}?search=&limit=` | issue | `[{ id, label }]` for a `system_list` field or column of the newest published version; `limit` up to the search limit of `TemplateLimits` (AC-19) |
| `POST /printable-forms/templates/{id}/fill-preview` | issue | D8; 404, 409 `template_version_changed`, 422 `template_archived` |
| `POST /printable-forms/issued` | issue | body `{ request_id, template_id, template_version, values, duplicated_from_id? }`; 201 (200 for a repeated `request_id`); 404 for an unknown template |
| `GET /printable-forms/issued?template_id=&number=&from=&to=&search=&page=` | read (all), or issue (own only: `issued_by` = the caller; a colleague's document is 404, like another company's; user decision 2026-12-22); with issue alone the list holds only the caller's rows and `meta.total` counts only them | 20 per page, newest first (AC-34); each row's `template_name` is the stored name at issue (AC-50); `from`/`to` are **dates in Brasília time** (`America/Sao_Paulo`), `to` inclusive (A2.10) |
| `GET /printable-forms/issued/{id}` | read (all), or issue (own only: `issued_by` = the caller; a colleague's document is 404, like another company's; user decision 2026-12-22) | the form, its values, its version number, `duplicated_from_number_text` |
| `GET /printable-forms/issued/{id}/pdf` | read (all), or issue (own only: `issued_by` = the caller; a colleague's document is 404, like another company's; user decision 2026-12-22) | the stored PDF, `attachment; filename="<slug>-0001.pdf"` (AC-31, slug D10, from the stored `template_name`, AC-50), `Cache-Control: no-store` (user decision 2026-12-23: the PDF holds personal data and prices, and a shared browser must not keep it) |
| `GET /printable-forms/issued/{id}/duplicate` | issue | a draft of values for the newest published version (AC-29): `values`, `cleared` (fields with `clear_on_duplicate`), `became_free_text`, **`field_gone`** (the field is no longer in the version, or changed type) and **`not_registered`** (the registered item is gone and the field doesn't allow free text); 422 `template_archived` (AC-30); stores nothing |

The text filter parameter is **`search`** (not `q`) on the three list routes, since `RequestHandled` already anonymizes `search` (QA [Security] M5).

**Rename (U-b (a), decided):** `PATCH /printable-forms/templates/{id}` `{ name }` (manage; takes the template `FOR UPDATE`; not part of a version; audited `printable_forms.template.rename`), also the way out of the reactivate conflict.

**The issue transaction** (`IssueFormUseCase`):
1. Same `(company, request_id)` already issued → 200 with it.
2. Load the template by `(company_id, id)` (404); not archived (422 `template_archived`); `template_version` = newest published (409 `template_version_changed`); `duplicated_from_id`, when sent, loaded by `(company_id, id)` with the same `template_id`.
3. Validate and resolve values (D11; value limits a hard 422 first), compute every non-overridden computed cell; resolve the logo (D3).
4. **Acquire the render permit before `BEGIN`**, waiting at most 10 s (else 503 `render_busy`), so no transaction holds a counter lock while waiting for CPU.
5. `BEGIN`; `SET LOCAL lock_timeout = '15s'`, `SET LOCAL statement_timeout = '20s'` (the lock timeout is **aligned with the bounded hold** of a concurrent issue: compile ≤ 3 s + PDF put ≤ 10 s ≈ 13 s, so a wait behind a healthy issue never times out; if it still expires, the issue rolls back and answers **503 `render_busy`**, the spec's code for "an issue that waited too long" (nothing stored, no number taken), never 500); `SELECT … FROM templates WHERE company_id = $1 AND id = $2 FOR SHARE` and **recheck** not archived and `template_version` = the highest published (publish and archive take `FOR UPDATE`, so the check can't race them); **lock order: template, then counter**.
6. Counter: `INSERT INTO printable_forms.form_counters (company_id, template_id, last_number) VALUES ($1, $2, 1) ON CONFLICT (company_id, template_id) DO UPDATE SET last_number = printable_forms.form_counters.last_number + 1 RETURNING last_number` (created lazily; the row stays locked to commit). **`issued_at` is taken after this lock**, so numbers and times rise together.
7. Render with the number (the permit from step 4; dropped after the compile); overflow → rollback, 422 `form_overflow`.
8. `FileStorage::put` with a **short total timeout** (10 s); failure or timeout → rollback (503).
9. Insert the issued form (with `logo_sha256` and `template_name` = the name read in step 5) and its `ActionPerformed`; commit. A **unique violation on `(company_id, request_id)`** (a concurrent double click) → rollback, re-read the first form and answer 200 with it. A commit failing after step 8 leaves an orphan object in the company's folder (removed by the purge); accepted.

**Errors:** the spec's table (`invalid`, `template_overflow`, `form_overflow`, `template_version_changed`, `template_archived`, `template_name_in_use`, `conflict`, `render_busy`, `not_found`, `too_many_requests` (429), `payload_too_large` (413, "O pedido é grande demais."), and the middleware's `busy` on the logo uploads), and the envelope fields this ADR adds: `error.details: [{ path, message }]`, `error.fields` (`form_overflow`), `error.block` and `error.excess_mm` (`template_overflow`). At issue, `invalid` carries every refused value in `details` and the first one's path in `field`.
- **Kernel change (additive, named):** today `UseCaseError` and `ErrorDetail` can't carry dynamic paths, a list of details, `block` or `excess_mm` (`field` is `&'static str`). Slice 2's integration task (the owner of `shared_kernel` in that wave) adds a variant `UseCaseError::Detailed { status: 409 | 422, code: &'static str, message: String, field: Option<String>, details: Vec<PathMessage>, fields: Vec<Option<String>>, block: Option<String>, excess_mm: Option<String>, conflicting_template_id: Option<Uuid> }` and the matching optional `details`, `fields`, `block`, `excess_mm`, `conflicting_template_id` on `ErrorDetail` (skipped when empty, so no existing answer changes), with its mapping test, and updates `shared_kernel/docs/errors-and-http.md`.

## D13. Integration

- **Audit (AC-41):** `printable_forms.template.create`, `.rename` (before and after name), `.publish` (with the version), `.archive`, `.reactivate`, `.copy`, `.delete`, `.draft.discard`, `printable_forms.form.issue` (template, version, number); ids, the template name, numbers only, never block texts nor values. **The template name is a free text, so it is listed in the event's `personal_fields`** (`gateways-and-audit.md`, "every free text"). Draft saves, previews, blank prints, template logo uploads and reprints are not audited. The company logo's audit is `party`'s (D14).
- **Data export (AC-42, Q-PO-4 (a), decided):** through `CompanyDataSource`. **Paths are unique by construction, compared case-insensitively** (`data_export` fails the whole export on a duplicate path, and a scheduled company purge runs only after its export succeeded, so a collision would block a purge): each template gets the folder `<slug>-<tail>`, `<tail>` = the **last 12 hex digits of the template's UUID v7** (its random part; the first digits are the creation time and repeat within a second):
  - `formularios/modelos/<slug>-<tail>/v<n>.json` per published version and `rascunho.json` for the draft; `formularios/modelos/<slug>-<tail>/logotipos/<logo_id>.png|jpg` for the template logos it references (each logo once per template);
  - `formularios/emitidos.csv` (one line per issued form): `id`, template id and the stored `template_name` (AC-50), version, number, issued at, issuer id (`issued_by`) and name, duplicated from (id and number), file name, and **`field_values` as JSON** (the stored values, AC-42 / D-16), so the export holds every value and not only the PDF;
  - `formularios/emitidos/<slug>-<tail>/<name-slug>-<number 4+ digits>.pdf`, the folder from the template (current name and id tail), the file name from the form's stored `template_name` (AC-50; unique inside the folder since the number is), each with `ExportEntry::stored_checked(path, key, size, sha256)` from `file_size` and `file_sha256`, streamed from storage while the zip is built.
  The company logo is exported by `party` (D14).
- **Company purge (AC-43):** on `CompanyPurged`, `delete_prefix("printable_forms/<company>/")` (template logos and PDFs) first, then the rows in the order of D5 under the bypass; one `ActionPerformed` with counts. Idempotent.
- **Personal data (AC-40, Q-PO-7 (a), decided):** names and free texts live only in `field_values`, `search_text` and the stored PDF, and are **kept as long as the form, deleted only with the company's purge**; an employee's or partner's own purge changes nothing on issued forms. No `PartnerPurged` subscriber, no trigger exception. Logos carry no metadata (D10).

## D14. The company's default logo (in `party`)

The company logo is company data, so `party` owns it (`printable_forms` and later #67 read it through a port). It only **adds** data: one new table and one new storage folder; `party.companies` and the `Company` aggregate don't change.

**`party.company_logos`** (new table):

| Column | Type | Rules |
|---|---|---|
| company_id | UUID | PK, FK `party.companies (id)` |
| file_id | UUID v7 NOT NULL | the object `party/<company_id>/<file_id>` (derived, not stored) |
| media_type | TEXT NOT NULL | `CHECK IN ('image/png', 'image/jpeg')` |
| width_px, height_px, size_bytes | INT NOT NULL | `CHECK > 0`; from the upload (D10) |
| sha256 | BYTEA NOT NULL | `CHECK (octet_length(sha256) = 32)` |
| updated_by, updated_at | UUID NOT NULL, TIMESTAMPTZ NOT NULL | |

- One row per company with a logo. **Replace:** the new object is stored first, the row is updated in one transaction, the old object deleted after the commit; a failure leaves an orphan in the company's folder, removed by the purge. **Remove:** the row is deleted, then the object.
- **Usecases** (`party`): `GetCompanyLogo` (any member), `SetCompanyLogo` and `RemoveCompanyLogo`: **owner or `company:update`** (Q-A3 (a), D-27); `company:update`'s rule widens from "only the name" to "the name and the logo"; `party`'s `companies-and-members.md` is updated by the slice 3a developer in the same change. All three call `require_user()` and refuse an assistant (D12). Uploads use `LOGO_POLICY` (D6, D10); `party` gains the kernel's `storage` feature.
- **Routes** (`party`, the active company): `GET /company/logo` (any member: the image, `inline`, its type, `nosniff`, `ETag` = sha256; 404 `not_found` when none); `PUT /company/logo` (multipart, one file; 200 `CompanyLogo`); `DELETE /company/logo` (204). `GET /company` and `GET /companies` gain `logo: { media_type, width_px, height_px, updated_at } | null`. Upload limiter and per-user budget as D10.
- **Public queries** (slice 3a): `party::find_company_logo(company_id) -> Option<CompanyLogo { file_key, media_type, width_px, height_px, sha256 }>` (a removed company answers `None`), read by `app`'s `CompanyLogoSource` adapter; and `party::search_partner_names` (D6).
- **Audit:** `party.company.update_logo` and `party.company.remove_logo` (entity `company`; before and after `{ sha256, media_type, width_px, height_px }`, no file content).
- **Export:** `party`'s `export_company` adds `companhia/logotipo.png` or `.jpg` (`stored_checked`) when the company has one.
- **Purge:** `PurgeCompanyUseCase` deletes the folder **before the rows**: `delete_prefix("party/<company>/")`, then, in `company_repository.rs`, `DELETE FROM party.company_logos` before `party.companies` in the same transaction. A failure after the files leaves a row pointing at a missing object only for a company being purged, which the purge retries; no self-subscription to `CompanyPurged` is needed.
- **Effect on forms:** a new, replaced or removed company logo reaches every page rendered afterwards from a version whose header says `company` (previews, blank prints, new issues); issued forms are never touched (D5).

## Amendment 1 (2026-11-26, after acceptance): the designer's requests

Additive precisions for the #87 screens (`frontend/docs/design/screens/printable_forms/`); no user decision changes, no table changes.

1. **Name conflict names the other template.** The 409 `template_name_in_use` of `reactivate` and of `PATCH` (rename) carries `error.conflicting_template_id`: the active template that holds the name (loaded in the company, so it is never another company's id), so the screen offers renaming either one (AC-4, AC-50). Create and copy answer the same field when the holder is known. Kernel field in D12.
2. **`FillPreview.computed` keys** are value paths, the same grammar as `overflow` and `invalid`: `values.<table_id>.<row>.<column_id>`, `<row>` 0-based among the filled rows sent; the value is `{ amount, unit, text }` (`text` formatted as printed, e.g. "1,125 L"; when the cell is empty by AC-35 rule 1, `amount` and `unit` are `null` and `text` is `""`, and the screen shows "—"). Overridden cells are not in `computed` (they print as typed).
3. **Templates list order:** by name ascending, case and accents ignored (`name_key`), then `id`; the same for every `status` filter. Index `(company_id, name_key, id)` (additive, for the list's pagination).
4. **Path grammar** (`details[].path`, `PathMessage.path`, `overflow`, `fields`, `computed` keys), by ids, never by position, except table rows and signature lines:
   - definition: `name` (the template's name); `blocks` (block counts, a header missing or not first); `blocks.<b>` (the block as a whole, e.g. `template_overflow`'s block); `blocks.<b>.<prop>` for `title`, `subtitle`, `text`, `side_note`, `style`, `rows`, `lines`, `logo`; `blocks.<b>.cells.<f>.<prop>` and `blocks.<b>.columns.<f>.<prop>` for a field property (`label`, `caption`, `type`, `max_chars`, `decimals`, `min`, `min_exclusive`, `max`, `suffix`, `units`, `options`, `list`, `free_text`, `width`, `computed`, `required`); `blocks.<b>.cells.<f>` / `.columns.<f>` for the field as a whole (e.g. an id reused with another type); `blocks.<b>.field.<prop>` for a text box; `blocks.<b>.lines.<i>.label|caption` for a signature line (`<i>` 0-based); an empty field-row slot (`null`) has no path;
   - values: `values.<f>` for a field-row field or a text box; `values.<t>.<row>.<f>` for a table cell (`<row>` 0-based among the filled rows sent); `values.<t>` for the table as a whole (more rows than `rows`);
   - this matches the designer's table in `builder-properties.md` ("Paths"); an unknown path falls back to the block, as the designer wrote.
5. **Drafts keep half-built blocks.** Confirmed and made explicit in D4: an empty `label`, option label, `title`, column label, signature label, section-title `text` or static-note `text`; a `choice` with fewer than 2 options (or none); repeated option labels in one list; a `system_list` with no `list` chosen; a `quantity` with no unit (`units: []`); a header with `source: template` and no logo chosen (`logo_id` absent or `null`) are **incompleteness**: the draft is saved, the builder preview answers them in `details` on their path, and publish (level 2) refuses them. Only what D4 calls limits and safety (a text **over** its length, a count over its limit, characters, ids, a `logo_id` unknown or of another company) is a hard 422 on save.
6. **Computed column's unit: decided by the spec, no question.** AC-20: "Its unit family follows the source column's"; AC-35 normalizes the result's unit inside that family (ml/L, g/kg, un); D4 already requires the result's type to match the source's (`number` → `number`, `quantity` → `quantity`). So the builder does not choose the unit: a computed `quantity` column's `units` are the source column's `units`, copied by the builder and shown read-only; they are what an override may type (AC-36). Publish refuses a computed column whose `units` differ from its source's, on `blocks.<t>.columns.<f>.units` ("As unidades da coluna calculada são as de {coluna}.", wording for the PO).
7. **`render_busy` text** is the spec's: "O sistema está ocupado. Tente de novo em instantes." (fragment example updated).
8. **Block positions for the overlays:** confirmed: `BuilderPreview.blocks[]` holds every block of the definition, in order, each with `id`, `top_mm` and `bottom_mm` (decimal strings, mm from the top edge of the A4 page, one decimal), from the same measure as the one-page check (D3); a block past the page has `bottom_mm` above 297, so the overlay can mark it. All three fields are required in the fragment.

## Amendment 2 (2026-12-21): documents with variables (spec v6)

**Input:** spec #87 v6 (`docs/product/features/printable-forms.md`, PR #40 at 52093dcf): AC-51 to AC-77, M-1 to M-24, the slice plan and "Notes for the Architect". The user is asleep and delegated the decisions (2026-12-21). Items marked **[Arch-21]** are *decided by the Architect under the user's delegation of 2026-12-21, for review*; each takes the option most consistent with the spec and this ADR. Where A2 differs from the text above, A2 wins. D1 to D14 and Amendment 1 stay for fichas. The fragment is updated to `0035.8` (additive for fichas, new for documents). Software Architect (arch-forms). Track **Full** (personal data, record permissions, a new module, a migration). Round 2 folds the reviews of round 1 (A2.16); the reviewers check only those deltas.

### A2.1 Checked in the repository (2026-12-21, origin/main 52093dcf)

- `backend/crates/printable_forms` does not exist; no migration of this ADR ever ran. Slice 1's migration is a **create** (A2.4).
- `shared_kernel` has no `typeset` and no Typst dependency; `UseCaseError::Detailed` does not exist. Both are slice 1 shared work (A2.13).
- `krilla` 0.8 and `image` 0.25 are in the workspace (fiscal's DANFE). D1's engine choice stands: **Typst 0.15.1 embedded**, through `shared_kernel::typeset`. A document is flowing text with page breaks, a footer and kept-together blocks; Typst's flow layout does this natively (`block(sticky: true)`, `block(breakable: false)`, `pagebreak()`, a `page` footer with `counter(page)`). Hand-placed `krilla` would need a layout engine of our own (rejected in D1).
- pt-BR formatters exist only privately (`finance::brl`, `finance` `format_date`, fiscal's DANFE data, party's export masks). No money "por extenso" exists anywhere.
- Public queries already there and reused: `party::find_companies` (name, `Document`, kind), `party::search_partner_ids`, `party::find_partners`, `inventory::find_products`, `inventory::find_harvests`. Missing: a contract for print (`finance`), a partner with phone and removed flag (`party`), the fiscal profile's print data (`fiscal`). Added in A2.6.

### A2.2 Template kind (M-1, AC-51)

- `templates.kind`: `document` or `form`, set at creation, never changed (trigger, A2.4). "Copiar modelo" keeps it.
- Every definition carries the same `kind` at its top level, so a stored definition says what it is. **D2's form definition gains `"kind": "form"`** (nothing is stored yet, so this is free).
- The usecases refuse a definition whose `kind` differs from the template's: 422 `invalid` on `kind`.
- **Slice 1 creates documents only.** `POST /printable-forms/templates` takes `{ name, kind }`; `kind: form` answers 422 `invalid` (`field: kind`) "Este tipo de modelo ainda não está disponível." until slice 3 lifts it. The screen never offers it (AC-51), so the text is API-only. **[Arch-21]**
- A new document's draft 1 is the empty document of A2.3 (`data_source: none`, no text, no free field, no signatures).
- `GET /printable-forms/templates` gains filters `kind`, `data_source` and `usable`, and each item gains `kind`, `data_source` and `required_permissions` (A2.6, A2.10).

### A2.3 The document definition (`kind: document`, `format: 1`)

Data only. Structured nodes, **never HTML**; nothing in it is evaluated (D10). Exact JSON Schema: `DocumentDefinition` in the fragment. Example (AC-71, shortened):

```json
{
  "format": 1,
  "kind": "document",
  "data_source": "purchase_contract",
  "partner_role": "seller",
  "free_fields": [
    { "id": "f_localent", "label": "Local de entrega", "type": "short_text", "max_chars": 60, "required": false }
  ],
  "body": [
    { "type": "heading", "level": 1, "align": "center", "content": [
      { "type": "text", "text": "CONTRATO DE COMPRA E VENDA DE GRÃOS Nº " },
      { "type": "variable", "key": "contract.number" } ] },
    { "type": "paragraph", "align": "justify", "content": [
      { "type": "text", "text": "VENDEDOR: ", "marks": ["bold"] },
      { "type": "variable", "key": "partner.name", "marks": ["bold"] },
      { "type": "text", "text": ", CPF/CNPJ " },
      { "type": "variable", "key": "partner.document" },
      { "type": "line_break" },
      { "type": "text", "text": "Entrega em " },
      { "type": "free_field", "id": "f_localent" } ] },
    { "type": "list", "style": "numbered", "align": "justify", "items": [
      { "content": [ { "type": "text", "text": "Primeira condição." } ] } ] },
    { "type": "page_break" }
  ],
  "signatures": { "lines": [
    { "label": [ { "type": "text", "text": "VENDEDOR" } ],
      "caption": [ { "type": "variable", "key": "partner.name" } ] } ] }
}
```

- **Body blocks** (closed enum): `heading` (`level` 1 = Título, 2 = Subtítulo), `paragraph`, `list` (`style` `numbered` or `bulleted`, one level, `items[].content`), `page_break`. `heading`, `paragraph` and `list` carry `align`: `left`, `center`, `right`, `justify`. The editor writes `align` explicitly (a new paragraph `justify`, a new Título `center`; a style change keeps the block's alignment, as the designer's `document-editor.md`); the server never fills a default.
- **Inline nodes** (closed enum): `text` (`text`, non-empty), `variable` (`key` from the catalog, A2.5), `free_field` (`id` of a free field), `line_break` (Shift+Enter). `text`, `variable` and `free_field` take optional `marks`: a set of `bold`, `italic`, `underline`. A heading prints bold whatever its marks.
- **Line feeds never appear inside `text`**: a line break is a `line_break` node. Tab and every `Cc`, `Cf`, `Zl`, `Zp` character are refused (D4); the editor turns a pasted tab into a space and drops soft hyphens and zero-width characters before saving (M-19, the frontend's job). **A table pasted from Word:** each cell becomes a paragraph, in reading order (ruling of 2026-12-21, the frontend's job; the schema has no table).
- **Unprintable character (designer A-4):** the detail on the `text` node carries `offset`, the 0-based index (Unicode scalar values) of the first character the fonts can't draw in that node's text, so the editor highlights it. `PathMessage.offset` is optional and set only there.
- **`data_source`** (closed enum): `none`, `partner`, `purchase_contract`, `sale_contract`; `purchase` is reserved for slice 2 and refused (422 `invalid` on `data_source`) until then.
- **`partner_role`**: `null` with `none`; with `partner`, one of `seller`, `buyer`, `producer`, `partner` (default `partner`, written by the editor); with `purchase_contract`, always `seller`; with `sale_contract`, always `buyer`. Any other combination is 422 `invalid` on `partner_role`. The role is a **label only**: variable keys are role-free (`partner.name`), so a role change renames every chip on screen with no change to the stored body (AC-53).
- **`free_fields[]`**: one shape per type (`oneOf` in the fragment): `short_text` and `long_text` carry `max_chars`, `number` carries `decimals`, `money` and `date` neither; every field carries `id`, `label`, `type`, `required`. **The server fills no default**: the editor proposes the values below and stores them.
  - `id`: `f_` + 8 lowercase base32 chars, unique in the template **across all its versions**, never reused with another type (D2's rule).
  - `type`: `short_text` (`max_chars` 1–200, the editor proposes 60), `long_text` (`max_chars` 1–1.000, the editor proposes 1.000; line feeds allowed in its value, at most 50), `number` (`decimals` 0–3, the editor proposes 2), `money`, `date`.
  - `label`: up to 40 characters, unique in the template compared with `normalize_for_search` ("Já existe um campo livre com este rótulo."). A repeated label is **incompleteness**, not a hard 422 (Maestro's ruling, round 3): the draft saves, the builder preview warns, publish refuses.
  - `required`: "Obrigatório para emitir" (the editor proposes `false`).
- **`signatures`**: `null` or `{ lines: [1..4] }`; each line `{ label: Inline[], caption: Inline[] }`. Inline here means `text` and `variable`/`free_field` chips only, no marks, no `line_break`. Always printed after the body; at most one block.
- **Limits** (`TemplateLimits::CURRENT`, D2's rules apply: initial values, changeable without a new ADR, checked on save, preview and publish, never on a published version): body 50.000 characters (each `text` character, each chip and each `line_break` counts 1); 300 chips (variables and free fields together, body and signatures); 1.000 body blocks (each heading, paragraph, list item and page break counts 1) **[Arch-21]**, so empty paragraphs can't make unbounded work; 30 free fields; 10 pages; signature label 40 and caption 60 characters, chips not counted; at most 50 line feeds in a `long_text` value. **Every count is in Unicode scalar values** (Rust `chars().count()`); JavaScript's `.length` counts UTF-16 units, so the screen counts with `Array.from(text).length`. The worst-case test (A2.7) may add limits (`page_breaks`, characters per paragraph) to `TemplateLimits.document`.
- **Validation.** Same two levels as D4.
  - **Level 1, hard 422 before any compile** (draft save, builder preview, publish): known `format` and `kind`; closed enums; ids well-formed and unique; every limit; characters (no `Cc`/`Cf`/`Zl`/`Zp`, font coverage over the four faces, A2.7); an unknown variable `key` (not in the catalog at all, slice-2 keys included); `data_source: purchase_contract` on a `Farm` company: **404 `not_found`** (AC-53), the kind read through `CompanyDirectory::kind` (A2.6), an exception recorded in `authorization.md` (A2.9); `partner_role` rules above; **removal guard (AC-55), on draft save only:** a free field present in the stored draft, absent from the saved one, while a chip still uses its id: "Este campo está no texto. Remova-o do texto antes." on `free_fields.<id>`. The builder preview and publish have no stored draft to compare: there such a chip is incompleteness ("Este campo livre foi removido.").
  - **Incompleteness** (saved in a draft, warned in the builder preview's `details`, refused at publish): an empty body, "Escreva o texto do documento." on `body`; a variable the `data_source` doesn't offer, "Esta variável não existe para os dados escolhidos." on its chip; a chip of a free field id not in `free_fields` (and not caught by the removal guard, e.g. pasted from another template), "Este campo livre foi removido." on its chip; an empty free-field label, "Escreva o rótulo do campo livre." **[Arch-21]**; a repeated free-field label, "Já existe um campo livre com este rótulo." (round 3); a signature line without label, "Escreva o rótulo da assinatura." **[Arch-21]**; more than 10 pages (A2.7).
  - **Ids stable across versions** checked at publish, as D4 level 2.
  - **Font coverage in the domain:** `printable_forms` checks characters through its own port `FontCoverage` (`covers(&str) -> Option<usize>`, the first offending index). 1-M1a fakes it in its tests; 1-M2b wires it to `shared_kernel::typeset` (K2).
- **Slice 2 adds an optional `header`** to format 1 (AC-73: logo choice, title, subtitle, first page only). Absent means no header, so every stored definition stays valid and no new `format` is needed.
- **Paths** (`details[].path`). Body nodes have no ids (a rich-text editor can't keep them cheaply), so the body is addressed **by position**, 0-based, in the definition sent: `body` (the text as a whole: empty, character, chip and block counts, too long); `body.<i>` (a block); `body.<i>.content.<j>` (a node of a heading or paragraph); `body.<i>.items.<k>.content.<j>` (a node of a list item); `data_source`; `partner_role`; `kind`; `name`; `free_fields` (count); `free_fields.<id>` (the field as a whole); `free_fields.<id>.<prop>` (`label`, `type`, `max_chars`, `decimals`); `signatures`; `signatures.lines` (count); `signatures.lines.<i>.label|caption` and `.label.<j>`/`.caption.<j>` for a chip. Values at issue: `record_id`, `free_values.<id>`, `variables.<key>` (a registered value the fonts can't print).

### A2.4 Storage and the migration (amends D5)

**One migration, a create** (`backend/crates/printable_forms/migrations/<timestamp>_create_printable_forms.sql`, timestamp taken when written, after every existing migration): schema `printable_forms`, D5's five tables, guards and indexes exactly as D5 and Amendment 1 item 3, plus the columns below. Nothing existing is touched, so it is additive by construction (`production-data.md`). `SET LOCAL lock_timeout = '5s'`; a down file. All five tables are created now (also `logos`, unused until slice 2), so slices 2 and 3 add no table to `printable_forms`. `party.company_logos` (D14) still comes with its own `party` migration in slice 2.

- **`printable_forms.inbox`** (Maestro's ruling, round 3): the module's inbox table for its `CompanyPurged` subscriber, the kernel's inbox shape and SQL (`shared_kernel/docs/outbox-and-inbox.md`, `backend/docs/events-and-queries.md` idempotency), created in this same migration. Its rows follow the kernel's inbox rules; the company purge does not need them.

- **`templates`** adds `kind TEXT NOT NULL CHECK (kind IN ('document', 'form'))` and `UNIQUE (company_id, id, kind)` (the target of `issued_forms`' kind FK). `forbid_change()` refuses an `UPDATE` of `kind`, as of `id` and `company_id`.
- **`template_versions`** adds:
  - `kind TEXT NOT NULL CHECK (kind IN ('document', 'form'))`, FK `(company_id, template_id, kind)` → `templates (company_id, id, kind)`, so a version's kind is its template's;
  - `data_source TEXT GENERATED ALWAYS AS (definition ->> 'data_source') STORED` (`NULL` on a ficha), read by the list's `data_source` filter and AC-65 without parsing JSON in Rust;
  - the definition check becomes `CHECK (jsonb_typeof(definition) = 'object' AND definition ? 'format' AND definition ? 'kind' AND definition ->> 'kind' = kind)`.
  The usecase still refuses a mismatched `kind` with 422 before the database does (A2.2).
- **`issued_forms`** adds:

| Column | Type | Rules |
|---|---|---|
| kind | TEXT NOT NULL | `CHECK (kind IN ('document', 'form'))`; FK `(company_id, template_id, kind)` → `templates (company_id, id, kind)`, so a form's kind always equals its template's |
| data_source | TEXT NULL | `CHECK (data_source IN ('none', 'partner', 'purchase_contract', 'sale_contract', 'purchase'))` (`purchase` accepted now so slice 2 widens nothing); `CHECK ((kind = 'document') = (data_source IS NOT NULL))` |
| record_id | UUID NULL | the contract's or partner's id (another module's id, no FK); `CHECK ((record_id IS NOT NULL) = (data_source IS NOT NULL AND data_source <> 'none'))` |
| page_count | SMALLINT NOT NULL | the stored PDF's pages, counted by the issue's compile; `CHECK (page_count >= 1)` (no limit in the database, D2); a ficha stores 1. Answered as `IssuedForm.page_count`; the detail's "Arquivo" reads "PDF, {n} páginas, 84 KB" (type, pages, size; "1 página" singular), "PDF, 84 KB" when there is no page count. Round 3 |

- **`field_values` for a document** is the frozen snapshot (M-8), D5's `CHECK (jsonb_typeof = 'object')` unchanged. Shape (`DocumentValues` in the fragment):

```json
{
  "record": { "source": "purchase_contract", "id": "0193…", "label": "Contrato 004/2026 · João da Silva" },
  "today": "2026-12-21",
  "variables": {
    "partner.name": { "group": "Vendedor", "label": "Nome", "text": "João da Silva" },
    "partner.state_registration": { "group": "Vendedor", "label": "Inscrição estadual", "text": null },
    "contract.premium_per_sack": { "group": "Contrato", "label": "Adicional por saca", "text": "" }
  },
  "free_fields": {
    "f_localent": { "label": "Local de entrega", "type": "short_text", "value": "Armazém 2", "text": "Armazém 2" }
  }
}
```

  - Only the variables the version uses are resolved and kept (data minimization). `text: null` = empty in the register (printed as a line, AC-61); **a registered value that is empty or only blanks after trimming is `null`**, never `""`; `""` = doesn't apply (printed as nothing); otherwise the text exactly as printed.
  - `date.today`, `date.today_words` and `document.number` go in `variables` like every other key the version uses, frozen at issue ("Nº 0001"). `group` and `label` are as the picker showed them at issue (the role's label for the partner group), for the issued document's "Valores impressos" (designer A-7).
  - `record` is `null` with `none`; `record.label` is AC-66's "Dados" ("Contrato 004/2026 · João da Silva", "Contrato sem número · João da Silva", "João da Silva").
  - Free fields: every free field of the version, filled or not (`value` `null`); `value` in the API's shape (A2.8), `text` as printed.
- **`search_text` for a document (minimal):** `normalize_for_search` of the partner's name and the partner's document digits (never the address, IE, phone or any other printed value), `contract.number`, and every free-field text, joined by spaces. That is what AC-66 searches; nothing else personal goes in.
- **"Emitir de novo" (slice 2, AC-75)** reuses `duplicated_from_id`: on a document it means "Emitido de novo a partir da Nº {n}". No new column. **[Arch-21]**
- **Indexes:** D5's and Amendment 1's only. No index on `(data_source, record_id)`: nothing in slice 1 lists by record.

### A2.5 The variable catalog (AC-60, M-12)

One constant in `printable_forms` (`DocumentCatalog::CURRENT`), served by `GET /printable-forms/document-catalog` (any of M, I, R) so the picker and the API can't drift. Each variable carries its picker label, AC-60's printed example as `sample` (designer A-5) and the sources offering it. Keys are stable stored data (`production-data.md`, stored JSON): a key is only ever added.

| Group (label) | Keys (picker label) | Offered with |
|---|---|---|
| `company` (Empresa) | `company.name` (Nome), `company.document` (CPF/CNPJ), `company.legal_name` (Razão social), `company.trade_name` (Nome fantasia), `company.state_registration` (Inscrição estadual), `company.address` (Endereço completo), `company.city` (Cidade), `company.state` (UF), `company.zip` (CEP) | every source |
| `partner` (the role's label: Vendedor, Comprador, Produtor, Parceiro) | `partner.name` (Nome), `partner.document` (CPF/CNPJ), `partner.state_registration` (Inscrição estadual), `partner.address` (Endereço completo), `partner.city` (Cidade), `partner.state` (UF), `partner.zip` (CEP), `partner.phone` (Telefone) | `partner`, `purchase_contract`, `sale_contract` |
| `contract` (Contrato) | `contract.number` (Número), `contract.date` (Data do contrato), `contract.product` (Produto), `contract.harvest` (Safra), `contract.quantity_sacks` (Quantidade (sacas)), `contract.quantity_kg` (Quantidade (kg)), `contract.pricing` (Forma de preço), `contract.price_per_sack` (Preço por saca), `contract.price_per_sack_words` (Preço por saca por extenso), `contract.total` (Valor total), `contract.total_words` (Valor total por extenso), `contract.payment_modality` (Modalidade de pagamento), `contract.payment_condition` (Condição de pagamento), `contract.payment_term_days` (Prazo (dias)), `contract.payment_due_on` (Data de vencimento), `contract.delivery_from` (Início da entrega), `contract.delivery_until` (Fim da entrega), `contract.delivery_period` (Período de entrega), `contract.notes` (Observações), `contract.broker` (Corretor), `contract.broker_commission` (Comissão do corretor) | `purchase_contract`, `sale_contract` |
| `contract` | `contract.premium_per_sack` (Adicional por saca) | `purchase_contract` only: a sale contract never has a premium (`finance` `contracts.md`) **[Arch-21]** |
| `date` (Data) | `date.today` (Hoje), `date.today_words` (Hoje por extenso) | every source |
| `document` (Documento) | `document.number` (Número do documento) | every source |

- Slice 2 adds `contract.additional_buyers`, `contract.quality_standard` and the `purchase.*` group (AC-76, AC-77). Never offered: margin, links, average linked price, fixations, CADPRO, the other side's contracts.
- The screen shows a chip as "{group label} › {key label}", the partner group under the role's label ("Vendedor › CPF/CNPJ"); the accessible name is "Variável: {group label}, {key label}".

### A2.6 Ports, public queries, and the record permission (amends D6)

Ports in `printable_forms` (traits in `application`), adapters in `app` over public queries. Every query takes the company. The **contract decides `not_found` vs `record_unavailable`**: a record of another company or that never existed is `None` (404); a removed one comes back with `removed: true` (422 `record_unavailable`).

| Port | Answers | Public queries (crate, new or existing) |
|---|---|---|
| `CompanyPrintSource::find(company)` | `CompanyPrint { name, document: Document, kind: CompanyKind, fiscal: Option<{ legal_name, trade_name: Option, state_registration, address: Address }> }` | existing `party::find_companies`; **new** `fiscal::find_profile_for_print(pool, company_id) -> Option<ProfilePrint { legal_name, trade_name, state_registration, address }>`: the profile's four fields only, never the certificate, series or counters |
| `PartnerPrintSource::find(company, id)` | `Option<PartnerPrint { id, name, document: Option<Document>, state_registration: Option, address: Option<Address>, phone: Option<Phone>, removed }>` | **new** `party::find_partners_for_print(pool, company_id, ids)`: removed partners included with `removed`; the principal phone, `None` for a phoneless partner (`phone = ''`); a stored document that is not valid is `None` (as `find_partner_documents`), never an error; **a partner with more than one active fiscal document (#139) answers `document`, `state_registration` and `address` as `None`** (printed blank and listed), since the unit to print would be ambiguous |
| `ContractPrintSource::find(company, id)` | `Option<ContractPrint>`: `id`, `kind`, `number`, `partner_id`, `product_name: Option`, `harvest_name: Option`, `quantity_grams`, `pricing` (`fixed` with `price_per_sack` or `to_be_fixed`), `premium_per_sack: Option`, `total_value: Option` (cents; `None` a fixar), `payment_modality`, `payment_term_days: Option`, `payment_due_on: Option`, `delivery_from`, `delivery_until`, `notes: Option`, `brokerage: Option<{ broker_name: Option, rate }>`, `created_at`, `closed`, `removed` | **new** `finance::find_contract_for_print(pool, company_id, id)` (purchase and sale contracts only, removed ones included with `removed`; the current brokerage, `ended_at IS NULL`; `total_value` computed by `finance`'s own value rule, so the rule keeps one owner); existing `inventory::find_products`, `inventory::find_harvests` for the names (a removed harvest gives `None`); `party::find_partners_for_print` for the broker's name |
| `ContractPicker::search(company, kind, search, page)` | `Page<ContractPick { id, number, partner_name, product_name, harvest_name, quantity_grams, closed, created_at }>`, 20 per page | **new** `finance::search_contracts_for_print(pool, company_id, kind, number_term, partner_ids, page, per_page)`: not removed, newest first (`created_at DESC, id DESC`); matches `number ILIKE '%term%'` (escaped as D5) **or** `partner_id = ANY(partner_ids)`; no term = all. The adapter fills `partner_ids` from existing `party::search_partner_ids(company, term, 200)`: **at most 200 matching partners** (by normalized name), so a broader term may miss contracts of later partners and the person narrows the term. Names from existing `party::find_partners` (not removed; a removed partner's name is `null`) and `inventory` |
| `CompanyDirectory::kind(company)` | the company's kind | existing `party::find_companies` (D6's port), for the level-1 kind check of `purchase_contract`; the builder preview, draft save and publish use **only** this, never `CompanyPrintSource` |

- **Record pickers (AC-59).** Contracts: a **new route** `GET /printable-forms/templates/{id}/contracts?search=&page=` (I **and** `contract:read`): the template's newest published version must have a contract source, which fixes the kind; it answers `ContractPick` rows plus `quantity_text` ("1.000,00 sc") formatted by the module, so the screen never re-implements it. `GET /contracts` was rejected: it can't search by partner name, carries margins, and doesn't know the template. Partners: **reuse `GET /partners?search=&page=`** (`partner:read`; name or document search as AC-59 asks; it lists partners not removed). Rejected: a new partner route (it would duplicate `party`'s search).
- **The record permission (M-9, AC-67)** is checked **inside the `printable_forms` usecases**, before any record is read, on the contract picker, the issue preview and the issue:
  - `partner` source: `actor.has("partner:read")`;
  - a contract source: `actor.has("contract:read")` **and**, when the version uses any `partner.*` key other than `partner.name` (body or signatures), also `actor.has("partner:read")` (A2.12 item 9; slice 2's additional buyers follow the same rule);
  - else 403 `forbidden` with "Você não tem permissão para ver contratos." or "Você não tem permissão para ver parceiros." (the partner text whenever `partner:read` is what lacks).
  - `Actor::has` already passes an owner. The codes are another module's permissions, held as string constants in `printable_forms` (a module can't import `finance` or `party`); an `app` test asserts both codes exist in `finance::PERMISSIONS` and `party::PERMISSIONS`. An explicit exception in `authorization.md` (A2.9).
  - **`required_permissions`** on each template (list and get): the record permissions the newest published version needs (`[]`, `["partner:read"]`, `["contract:read"]` or `["contract:read", "partner:read"]`), so the screen shows the no-permission state before calling.
- **Company data needs nothing more (AC-67):** `CompanyPrintSource` reads the fiscal profile's four print fields without `fiscal_profile:read` or owner. Exception recorded in `authorization.md`; the profile stays owner-only on its own screens.
- **Builder preview reads no record** (M-18): it calls no port except `CompanyDirectory::kind`.
- **Templates for a contract and the issue screen (AC-65; ruling Q2 (a) of 2026-12-21):** the templates list and `GET /printable-forms/templates/{id}` (published definition) answer **R or I** (D12 said R). Filters `kind`, `data_source` and `usable=true` (published and not archived): "Imprimir contrato" calls `?kind=document&data_source=purchase_contract&usable=true`. R or I without M always get only usable templates in the list; `GET` of an archived template still answers 200 to R or I with `archived: true`, so the issue screen shows the archived state.

### A2.7 The document renderer (amends D3, D7, D8, D9 for documents)

- **One fixed Typst program**, `printable_forms/src/infra/render/document.typ`, embedded; no Typst source is ever generated (D10). It reads `sys.inputs` JSON only, decoded as `json(bytes(sys.inputs.tree))` and `json(bytes(sys.inputs.meta))`: a **render tree** built by Rust from the definition and the resolved values, and `meta` (`number_text`, `preview: bool`).
- **The `World` (K2), tested:** `World::file` refuses every id except the embedded program and the four fonts; `World::today` returns `None` (dates come from Rust); no packages. `cargo deny` bans `typst-kit` and every HTTP client (`reqwest`, `ureq`, `hyper` client) in `typeset`'s tree; `typst-assets` without `fonts`; `cargo tree` shows no download or embed-fonts feature. Typst diagnostics and the abandoned-compile log carry ids only (template, version, company), never text. A panic while shaping answers 500 and releases the permit (a test).
- **Language:** the program sets `text(lang: "pt", region: "BR", hyphenate: false)`: no hyphenation, so a justified line never splits a name or a number.
- **The render tree** has no variable logic: Rust turns every chip into runs. A run is `{ text, bold, italic, underline, highlight }`, a `blank` (a register value that is empty: a 0,5 pt rule on the baseline, the width of 12 "0" glyphs of the run's font), or a `break`. Text is placed as content only (`text(run.text)`), never through `eval`. D10's injection test runs on documents too.
- **Builder preview (AC-57):** each chip prints as "[{group label} › {key label}]" (the role's label for the partner group; free fields as "[Campos livres › {rótulo}]"), `highlight: true`; `number_text` "Nº ____".
- **Issue preview:** real values; `null` texts as `blank`; `""` as nothing; "Nº ____" in the footer and for `document.number`.
- **Layout revision 1 for documents** (`template_versions.layout_revision` is read per kind; the document table is separate from the form table; pinned per version as D3, Q-A2 (a)). Tuned until the AC-71 golden test is approved:

| Item | Value |
|---|---|
| page | A4 portrait; margins 25 mm on every side for the text **[Arch-21]** (AC-64 asks at least 20 mm; the designer may ask a change before the golden approval) |
| footer | in the bottom margin, baseline 12 mm above the bottom edge; 8 pt, caption color RGB 85,85,85; "Nº 0001" left, "Página {x} de {y}" right; on every page |
| fonts | DejaVu Sans Regular, Bold, Oblique **and Bold Oblique** (a 4th embedded face, same license, so bold italic is never synthesized); body color RGB 17,17,17 |
| Parágrafo | 10,5 pt; leading 0,65 em; 6 pt after; `justify` = `par(justify: true)` |
| Título | 14 pt bold; 12 pt before, 8 pt after; `block(sticky: true)` |
| Subtítulo | 11,5 pt bold; 10 pt before, 4 pt after; `block(sticky: true)` |
| lists | one level; numbered "1." or bulleted "•"; indent 6 mm; items as Parágrafo |
| builder highlight | fill RGB 241,247,242 behind the bracketed name |
| signatures | 24 pt after the text; 1–4 equal slots, 20 pt gutter; a 0,5 pt rule 28 pt below the block's top; label bold 8,5 pt and caption 7 pt centered under it, wrapping freely; the whole block `block(breakable: false)` |

- **No heading alone at a page's foot (AC-64):** headings are `sticky` blocks, so Typst moves a heading to the next page with the first line that follows it.
- **Signatures kept together (AC-58):** one unbreakable block; when it doesn't fit, it starts the next page.
- **Page break:** `pagebreak()`. Two page breaks in a row give an empty page (as typed).
- **Bounded before any compile (Security H-1, CR M5(b)).** After the render tree is built (builder preview, publish, issue preview, issue step 6), Rust measures it: **weighted characters** = each character 1, each `break` 40, each block 80, each list item 80, each signature line 200 (initial weights, `TemplateLimits.document.render_budget` = 60.000, about 12 pages). Over the budget, nothing is compiled: the builder preview answers `too_long: true` with the pages of a compile of the tree cut at the budget; publish adds the 10-page detail; the issue preview answers `too_long: true`; the issue answers `document_too_long`. **More than 9 `page_break` blocks** is more than 10 pages by construction: the builder preview compiles only up to the 10th break and answers `too_long: true`; publish refuses without a full compile. In these cases `page_count` is `null` (unknown).
- **Pages.** Otherwise one compile in A4 gives the page count. Over 10: the builder preview answers the first 10 pages with `too_long: true` and `page_count`; the screen draws the warning over an 11th placeholder (AC-57); publish refuses with the detail (A2.10); the issue answers 422 `document_too_long` (AC-62). D7 (one page) and D3's fixed heights stay for fichas only.
- **Previews (D8 applies):** same semaphore, 2 s wait, one preview at a time per user (builder preview, issue preview and the fichas' previews together), the per-user budget of 120 per 10 minutes, `comemo` eviction, 3 s compile cap. **At most one render at a time per company** (1 of the 2 slots), enforced in `typeset` by a per-company permit next to the global semaphore (Security M-2); a second render of the same company waits within the same 2 s (previews) or 10 s (issue) bounds, else 503 `render_busy`. Recorded in `app/docs/middleware.md` by 1-I, which tests it. Answers `pages: [svg]` (at most 10), each shown as an `<img>` from a `blob:` URL.
- **Body limits:** 512 KB on draft save, publish and the document builder preview (50.000 characters with marks and chips can pass D8's 256 KB) **[Arch-21]**; 256 KB on the issue preview and the issue.
- **Determinism (D9):** `ident = issued_form_id`, `timestamp = issued_at`; same tree + layout revision + number + id/time = same bytes.
- **Golden test (AC-71), slice 1:** a fixture company, fiscal profile, partner and contract with AC-71's data; the AC-71 definition as a JSON fixture; `Nº 0001` rendered with `issued_at` 2026-12-21 and a fixed id. Pinned: PDF SHA-256, page PNGs under `tests/golden/documents/` (`typst-render`, test-only), the page count, and the extracted text of each page holding AC-71's sentences and the footer "Nº 0001" / "Página x de y" on every page. The PNGs are **approved once by the user** (AC-71). Plus unit fixtures: a heading at a page's foot moves down; a signature block that doesn't fit moves whole; a page break; exactly 10 pages pass and 11 refuse; a bold italic run uses the 4th face.
- **Worst-case test (K2 for the engine, 1-M2a for the program):** every limit at once (50.000 characters in one justified paragraph; 1.000 blocks; the most page breaks the budget allows; 300 chips; 30 long texts with 50 line feeds) compiles in under 3 s with flat memory. If a case fails, the limits and weights are lowered from it (`page_breaks`, characters per paragraph, the budget) as a code change (D2's rule).
- **The golden PNGs and the merge (CR L13):** 1-M2a may merge before the user approves the PNGs; the approval happens before slice 1 ships.

### A2.8 Values and pt-BR formatting (amends D11 for documents)

- **Where:** pure functions in `printable_forms::enterprise::format` (no I/O), the module's own. Rejected for now: `shared_kernel` (it would put the kernel's single writer on slice 1's critical path; no other module needs "por extenso" yet). When a second module needs one, it moves to `shared_kernel::text` in that module's change. **[Arch-21]**
- **Free values at issue** (`free_values`, keyed by free-field id; unknown ids refused): `short_text`, `long_text` → string (CRLF and CR → LF, LF only in `long_text`, at most 50 of them, "O texto pode ter no máximo 50 quebras de linha." **[Arch-21]**; D4's character rules); `number` → canonical decimal string (dot, as D11), at most the field's decimals, non-negative and up to the system cap, 100.000.000.000 (ruling of 2026-12-21); `money` → integer cents, 0 to `MONEY_CAP_CENTS` ("Informe um valor entre R$ 0,00 e R$ 100.000.000.000,00."); `date` → `YYYY-MM-DD`. Absent or `null` = empty. The screen parses the pt-BR typing ("1.250,5", D11's rule).
- **Printed formats** (normative; both suites encode these):

| Value | Printed |
|---|---|
| CPF / CNPJ | "529.982.247-25"; "12.345.678/0001-90", alphanumeric CNPJ the same way ("12.ABC.345/01DE-35") |
| phone | a Brazilian E.164 number as "(64) 99999-1234" or "(64) 3333-2222"; any other as stored |
| CEP | "75901-000" |
| address | "{rua}, {número}[, {complemento}], {bairro}, {cidade}/{UF}, CEP {cep}" |
| money | "R$ 1.234,56" (always 2 decimals) |
| number | thousands ".", decimal ",", up to its decimals, no trailing zeros ("350,5") |
| sacas | grams ÷ 60.000, half up to 2 decimals, always 2: "1.000,00 sc" |
| kg | grams ÷ 1.000, up to 3 decimals, no trailing zeros: "60.000 kg" |
| date | "dd/mm/aaaa" |
| date por extenso | "21 de dezembro de 2026"; day 1 as "1º de janeiro de 2027"; months in lowercase |
| contract date | `created_at` in `America/Sao_Paulo`, "dd/mm/aaaa" |
| pricing | "Preço fixo" / "A fixar"; on a contract a fixar, `price_per_sack`, `price_per_sack_words`, `total`, `total_words` print "a fixar" |
| premium | "R$ 2,00 por saca" (purchase a fixar, 0 included); `""` otherwise |
| payment modality | "A prazo", "Por fixação", "Sobre rodas" |
| payment condition | `Term` + days: "A prazo, 30 dias após cada entrega" ("após cada fixação" on a sale contract a fixar; "1 dia"; 0 days: "A prazo, no dia de cada entrega" **[Arch-21]**); `Term` + due date: "A prazo, com vencimento em 15/03/2027"; `OnFixation`: "Por fixação, 5 dias após cada fixação" (0: "Por fixação, no dia de cada fixação" **[Arch-21]**); `OnDelivery`: "Sobre rodas" |
| term days, due date | "30" / "15/03/2027"; `""` where they don't apply |
| delivery period | "de 01/02/2027 a 31/03/2027" |
| commission | `PerSack`: "R$ 0,10 por saca"; `Percentage`: "0,5% do valor de cada entrega" (hundredths, no trailing zeros); `Fixed`: "R$ 500,00 pelo contrato"; `""` without a broker |
| notes, long text | as stored, each LF a `break` |
| free date | "dd/mm/aaaa" |

- **Empty vs not applicable (M-7, AC-61).** `text: null` (a line, listed in `missing`): a partner without document, IE, address (then also city, UF, CEP) or phone; a contract without number or notes; a removed harvest's name; a broker whose name can't be read; a company without fiscal profile for trade name, IE, address, city, UF, CEP; a profile without trade name. `""` (nothing, not listed): premium, due date, term days, broker and commission where they don't apply. Without a fiscal profile `company.legal_name` prints the company's name (M-6).
- **Money por extenso** (`money_words(cents)`, 0 to R$ 100 bilhões). Rules:
  - groups of three digits: units, mil, milhão/milhões, bilhão/bilhões; "mil", never "um mil";
  - inside a group: "cem" for exactly 100, else "cento"; hundreds, tens and units joined by " e "; 11 to 19 as "onze, doze, treze, quatorze, quinze, dezesseis, dezessete, dezoito, dezenove" ("quatorze" **[Arch-21]**);
  - between groups: " e " before the last non-zero group when that group is below 100 or a round hundred; else a space ("mil duzentos e trinta e quatro", "mil e quinhentos", "dois milhões e quinhentos mil");
  - "real"/"reais"; "de reais" when the integer ends in a whole milhão or bilhão ("um milhão de reais"); "centavo"/"centavos"; integer and cents joined by " e "; only cents: "cinquenta centavos"; zero: "zero reais".
  - **Vectors (AC-60, normative):** 100 → "um real"; 200 → "dois reais"; 50 → "cinquenta centavos"; 150 → "um real e cinquenta centavos"; 123456 → "mil duzentos e trinta e quatro reais e cinquenta e seis centavos"; 12000000 → "cento e vinte mil reais"; 100000000 → "um milhão de reais"; 250000000 → "dois milhões e quinhentos mil reais"; 0 → "zero reais"; 12000 → "cento e vinte reais".
  - **Extra vectors [Arch-21]:** 1 → "um centavo"; 10000 → "cem reais"; 10100 → "cento e um reais"; 150000 → "mil e quinhentos reais"; 1400 → "quatorze reais"; 100100000 → "um milhão e mil reais"; 100000050 → "um milhão de reais e cinquenta centavos"; 100000000000 → "um bilhão de reais"; 10000000000000 → "cem bilhões de reais".
- **Registered text and the fonts (AC-62).** A registered value's line feeds become `break`s, a tab a space; other `Cc`/`Cf`/`Zl`/`Zp` characters are dropped (invisible) **[Arch-21]**; a character the fonts can't draw refuses the preview and the issue with 422 `invalid`, detail on `variables.<key>`: "O nome cadastrado tem caracteres que não podem ser impressos. Corrija o cadastro." (the spec's text, for every registered value).
- **Today (M-21):** the preview's date is today in Brasília when the preview runs; the issue's is `issued_at` in Brasília, taken after the counter lock (D12 step 6), so they may differ across midnight.

### A2.9 Permissions, callers, audit, personal data (amends D12, D13)

- D12's caller rules stand: every route `require_user()`, refuses an assistant; every new `operationId` is `closed` in `assistant-operations.txt`. **Integration keys:** K1 adds `printable_form:` and `printable_form_template:` to `KEY_FORBIDDEN_PERMISSION_PREFIXES`, both with "Chaves de integração não acessam modelos nem documentos para impressão." (the kernel's text, Maestro ruling 2026-12-21; it replaces this ADR's earlier "Chaves de integração não usam fichas e documentos.") **[Arch-21]**; 1-I updates rule B11 in `crates/auth/docs/integration-keys.md` and its test.
- **Matrix (AC-67).** M: create, draft save, publish, rename, archive, reactivate, copy, delete, builder preview, versions. I: issue preview and issue with `none`; plus `partner:read` with `partner`; plus `contract:read` with a contract source (also the contract picker), and `partner:read` too when the version uses a `partner.*` key other than `partner.name` (A2.6). R: issued list, issued document, PDF, for every issued document. I without R: the same three, only for the documents the member issued (`issued_by` = the caller; a colleague's is 404 on get and PDF, like another company's; user decision 2026-12-22); there is no issue→read implication in `IMPLIED_PERMISSIONS`. R or I: templates list and template get (A2.6). M, I or R: limits and the catalog (a member with none of the three gets 403; `templates.md`, as built).
- **`printable_form:read` alone reads every printed value** of an issued document: the partner's document, IE, address and phone, prices and free fields (M-9: the print is the company's record). The permissions screen's description of "Ver fichas e documentos" says so; this is on the user's review list (A2.15).
- **`authorization.md` exceptions** (written by the slice-1 integration task, A2.13; five items, in this order): (1) `printable_forms`' actions `manage` and `issue` besides `read` (D12); (2) own-only reads: a member with `printable_form:issue` but without `printable_form:read` reads only the issued documents they issued (the list scoped to `issued_by`, another member's document 404 on get and PDF), while `printable_form:read` reads all of them (user decision 2026-12-22); (3) `printable_forms` checks `partner:read` and `contract:read` in its usecases, a permission of another module, so a print never shows a record its reader can't read (M-9), including `partner:read` on a contract source whose version prints the partner beyond his name (A2.12 item 9); (4) the usecase reads the company kind (`purchase_contract` on a `Farm` is 404 on draft save, builder preview, publish and copy) instead of the route guard; (5) the company's fiscal print data is read without `fiscal_profile:read` (AC-67).
- **Audit (AC-68):** `printable_forms.template.create` adds `kind`; `printable_forms.form.issue` adds `data_source` and `record_id` (ids, not personal), and its `subject_ids` are the printed partner (the contract's partner or the chosen one) and the broker, so a person's audit trail finds the documents that printed him. Never the text, the values or the free fields. The template name stays in `personal_fields` (D13).
- **Personal data (AC-69, M-10):** the partner's data, the broker's name and the free fields live only in `field_values`, `search_text` and the stored PDF; no `PartnerPurged` subscriber; deleted with the company's purge (D13). Logs and `RequestHandled` never carry them: the pickers' and lists' text filter is `search`.
- **Export (AC-70):** `formularios/emitidos.csv` appends three columns at the end: `tipo` (`documento`, `ficha`), `dados` (`nenhum`, `parceiro`, `contrato_compra`, `contrato_venda`; empty on a ficha) and the record id (empty when none). `field_values` as JSON holds the snapshot (A2.4). Versions as JSON and PDFs as D13.
- **Purge:** D13 unchanged.
- **Legal basis (Security I-3):** the module's personal-data doc (written in 1-M2c) states it: LGPD art. 7 V (performance of a contract: the contract and the ficha de compra printed for it) and VI (regular exercise of rights: the signed copy kept as proof), and art. 16 I (kept to meet a legal or regulatory obligation) for keeping issued documents after a partner's purge.
- **Notices (Security I-4):** the DejaVu font license and any data bundled by the Typst crates go through the ADR 0033 A14 license gate (third-party notices) in K2.

### A2.10 Routes (slice 1) and the issue transaction

Routes built in slice 1 (the fichas' own routes, `options`, `fill-preview`, `blank`, `duplicate`, the logos, and `POST /templates/preview` for forms, come with their slices):

| Route | Who | Answer |
|---|---|---|
| `GET /printable-forms/limits` | M, I or R | `TemplateLimits` with its `document` part |
| `GET /printable-forms/document-catalog` | M, I or R | groups, keys, labels, sources; roles; free-field types (A2.5) |
| `GET /printable-forms/templates?status=&kind=&data_source=&usable=&search=&page=` | R or I (usable only) / M (all) | items with `kind`, `data_source` (the newest published version's, else the draft's) |
| `POST /printable-forms/templates` | M | `{ name, kind }` (A2.2) |
| `GET`, `PATCH`, `DELETE /printable-forms/templates/{id}` | R or I / M / M | D12; with `required_permissions`; an archived template answers 200 to R or I with `archived: true` |
| `PUT`, `POST`, `DELETE /printable-forms/templates/{id}/draft` | M | D12; the body's definition is `DocumentDefinition` for a document |
| `POST /printable-forms/templates/{id}/publish` | M | A2.3 level 2 and the page count (below) |
| `POST .../archive`, `.../reactivate`, `.../copy`; `GET .../versions/{n}` | M / M / M / R or I | D12 |
| `POST /printable-forms/templates/document-preview` | M | `{ definition }` → `DocumentBuilderPreview { pages, page_count, too_long, details }` |
| `POST /printable-forms/templates/{id}/issue-preview` | I + record permission | `{ template_version, record_id?, free_values }` → `DocumentIssuePreview { template_version, pages, page_count, too_long, record_label, missing, invalid }` |
| `GET /printable-forms/templates/{id}/contracts?search=&page=` | I + `contract:read` (+ `partner:read` per A2.6) | contract picker (A2.6); an archived template: 422 `template_archived` |
| `POST /printable-forms/issued` | I (+ record permission for a document) | D12 body plus `record_id`, `free_values`; `values` only for a form |
| `GET /printable-forms/issued?…&kind=` | R (all), or I (own only) | rows with `kind`, `data_source`, `record_id`, `record_label`, `issued_by` and `issued_by_name` (the issuer's name through `MemberNames`, current members of the company only, else `null`; read at each answer, never stored). `from`/`to`: `yyyy-MM-dd`, inclusive, on `issued_at` in Brasília time; either may come alone; each must be from 2000-01-01 to 2100-12-31, else 422 `invalid` on its field, "Informe uma data entre 01/01/2000 e 31/12/2100."; `to` before `from`: 422 `invalid` on `to`, "A data final não pode ser antes da inicial."; a period over 366 days: 422 `invalid` on `to`, "Escolha um período de até um ano."; a malformed date 400 `bad_request` |
| `GET /printable-forms/issued/{id}`, `/pdf` | R (all), or I (own only; a colleague's is 404) | `document_values` for a document (A2.4), `issued_by_name` and `file_size` (the stored PDF's bytes; also in the issue's answer); a 404 on a document shows "Este documento não existe mais." (ruling of 2026-12-21, screen text) |

- **Publish a document (CR L5).** Level 1 (a hard 422 before anything else), then level 2 and the page count, **always together**: the render-budget and page-break checks (A2.7), then, when they pass, one compile of the bracketed preview, even when level 2 already failed. No problem: 200. Any problem: 422 `invalid` "O modelo tem itens incompletos." with every detail at once, the page count among them as a detail on `body` with the publish text (AC-56). Publish never answers `document_too_long`: that code is the issue's. **[Arch-21]**
- **`missing`** in the issue preview: the labels of the variables printed as a line, in body order, without repeats ("Vendedor › Inscrição estadual"); the screen writes AC-61's sentence. Free fields empty and required come in `invalid` ("Preencha {rótulo}."), as warnings that don't stop the preview (AC-48's rule).
- **The record.** With a record source, `record_id` is required: missing, 422 `invalid` on `record_id`, "Escolha o contrato." / "Escolha o {papel em minúsculas}." **[Arch-21]**; with `none`, a `record_id` is 422 `invalid`. A contract of the other kind is 404. A removed contract or partner: 422 `record_unavailable` (AC-62's two texts). With a contract source, the contract's partner prints even when that partner was removed later (the contract is the record; a removed partner keeps its data) **[Arch-21]**.
- **Archived template:** the issue preview and the issue answer 422 `template_archived` with "Este modelo está arquivado. Reative-o para emitir." for a document (AC-30's text names fichas' actions) **[Arch-21]**.
- **Issue transaction (`IssueDocumentUseCase`, D12's order):** (1) same `request_id` → 200; (2) template by `(company_id, id)` (404), kind `document`, not archived, newest published version (409 `template_version_changed`); (3) record permission, `partner:read` included when the version needs it (403); (4) record through its port (404, `record_unavailable`); (5) free values and required fields (422 `invalid`, "Corrija os campos marcados."); (6) resolve the used variables, then the character check (422), then the render budget (A2.7; over it 422 `document_too_long` without compiling); (7) render permit before `BEGIN` (10 s, else 503); (8) `BEGIN`, D12's timeouts, template `FOR SHARE` and recheck; (9) counter; `issued_at`; today and `document.number` resolved; (10) render: over 10 pages → rollback, 422 `document_too_long` (issue text); (11) `FileStorage::put` (10 s); (12) insert (`kind`, `data_source`, `record_id`, `field_values`, `search_text`, `template_name`), `ActionPerformed`, commit. The record read in (4) is outside the transaction: the document prints what was read (the snapshot is what printed).

### A2.11 Errors (slice 1)

The kernel envelope of D12 (`UseCaseError::Detailed`, built in slice 1, A2.13) gains one optional field, `page_count` (integer, `document_too_long`, absent when unknown), and `PathMessage` gains the optional `offset` (A2.3).

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` | 422 | publish: "O modelo tem itens incompletos."; issue and issue preview: "Corrija os campos marcados."; other routes: the field's message; every item in `details` | A2.3, A2.8, A2.10 |
| `document_too_long` | 422 | "O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo." | the issue only (AC-62); `page_count` set when a compile counted the pages, absent when the render budget refused first. Publish puts the publish text ("O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos.") as a detail of `invalid` (A2.10) |
| `record_unavailable` | 422 | "Este contrato não está mais disponível. Escolha outro." / "Este parceiro não está mais disponível. Escolha outro." | a removed contract or partner at issue preview or issue (AC-62) |
| `template_archived` | 422 | documents: "Este modelo está arquivado. Reative-o para emitir." **[Arch-21]** | issue preview, issue |
| `template_version_changed` | 409 | O modelo foi atualizado. Confira a prévia e emita de novo. | AC-28 |
| `template_name_in_use` | 409 | Já existe um modelo com este nome. | create, copy, rename, reactivate |
| `conflict` | 409 | Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual. | draft save, publish, "Editar" with a draft |
| `forbidden` | 403 | "Você não tem permissão para ver contratos." / "Você não tem permissão para ver parceiros." for a document's record (A2.6); the kernel's text otherwise | no record permission (AC-67, A2.12 item 9), wrong permission, an assistant, an integration key |
| `not_found` | 404 | the kernel's text | another company's template, form, contract or partner; a contract of the other kind; `purchase_contract` on a `Farm` |
| `render_busy` | 503 | O sistema está ocupado. Tente de novo em instantes. | D8, D12 |
| `too_many_requests` | 429 | Muitas tentativas. Tente novamente mais tarde. | the preview budget |
| `payload_too_large` | 413 | O pedido é grande demais. | over the route's body limit (A2.7) |

`details` messages, slice 1 (spec texts unless marked):

| Path | Message |
|---|---|
| `name` | AC-1's ("O nome pode ter no máximo 60 caracteres.", required) |
| `kind` | "Este tipo de modelo ainda não está disponível." **[Arch-21]** |
| `body` | "Escreva o texto do documento."; "O texto pode ter no máximo 50.000 caracteres."; "O texto pode ter no máximo 300 variáveis."; "O texto pode ter no máximo 1.000 parágrafos." **[Arch-21]**; the 10-page publish text |
| a `text` node | "O texto tem caracteres que não podem ser impressos." |
| a chip | "Esta variável não existe para os dados escolhidos."; "Este campo livre foi removido." |
| `free_fields` | "O modelo pode ter no máximo 30 campos livres." |
| `free_fields.<id>` | "Este campo está no texto. Remova-o do texto antes." |
| `free_fields.<id>.label` | "Já existe um campo livre com este rótulo."; "Escreva o rótulo do campo livre." **[Arch-21]**; "O rótulo pode ter no máximo 40 caracteres." **[Arch-21]** |
| `signatures.lines` | "As assinaturas têm de 1 a 4 linhas." **[Arch-21]** |
| `signatures.lines.<i>.label` / `.caption` | "Escreva o rótulo da assinatura." **[Arch-21]**; "O rótulo pode ter no máximo 40 caracteres." / "A legenda pode ter no máximo 60 caracteres." **[Arch-21]** |
| `record_id` | "Escolha o contrato." / "Escolha o {papel}." **[Arch-21]** |
| `free_values.<id>` | "O texto pode ter no máximo 50 quebras de linha." **[Arch-21]**; "Preencha {rótulo}."; "O texto passa do limite de {n} caracteres."; "Use no máximo {n} casas decimais."; "Informe um valor entre 0 e 100.000.000.000." (ruling of 2026-12-21); "Informe um valor entre R$ 0,00 e R$ 100.000.000.000,00."; "Data inválida. Use dd/mm/aaaa." (the designer's text, DD-16); "O texto tem caracteres que não podem ser impressos." |
| `variables.<key>` | "O nome cadastrado tem caracteres que não podem ser impressos. Corrija o cadastro." |

### A2.12 The PO's contradictions, settled

1. **A contract has no date field.** `contract.date` ("Data do contrato") is `created_at` in Brasília, "dd/mm/aaaa" (as spec v6 already says). No field is added to `finance`.
2. **Purchase contracts exist only on a `GrainMerchant`.** The source `purchase_contract` is refused on a `Farm` with 404 on draft save, builder preview, publish and copy (a level-1 rule, the kind through `CompanyDirectory::kind`); since a company never changes kind, a published template never meets the other case. `sale_contract` serves both kinds.
3. **The company's address and IE live only in `fiscal`.** Read through `fiscal::find_profile_for_print` (four fields, no certificate data), without the profile's owner-only rule (an `authorization.md` exception). No field is added to `party` (M-6). The trade name is optional in the profile: empty prints a line.
4. **AC-56 vs the `document_too_long` code.** Publish always answers `invalid` with every item, the 10-page one among them; `document_too_long` is the issue's code (A2.10, round 2).
5. **AC-30's archived text names fichas' actions.** Documents get their own text (A2.11).
6. **AC-60's premium.** Offered only with `purchase_contract` (A2.5).
7. **AC-64's margins** "set by the designer with the Architect": 25 mm (A2.7), changeable before the golden approval.
8. **v5's fill permission vs AC-65.** The templates list and get answer R or I (A2.6, ruling Q2 (a)).
9. **Personal data through a contract source** (CR H1, Security M-1). *Decided by the Maestro under the user's delegation of 2026-12-21:* with a contract source, the contract picker, the issue preview and the issue also need `partner:read` whenever the version uses any `partner.*` key other than `partner.name`; without it, 403 "Você não tem permissão para ver parceiros.", checked before any record is read. Slice 2's additional buyers follow the same rule. Rejected: `contract:read` alone printing the partner's CPF/CNPJ, IE, address and phone. The PO updates AC-67.

### A2.13 Slices (replaces the Slices table below)

| # | Slice | Delivers | Needs |
|---|---|---|---|
| **1** | **Documents** | A2 whole: kernel `typeset` and the error envelope, the module with the migration, the document renderer and its golden test, the four public queries, the slice-1 routes, audit, export, purge; the screens; "Imprimir contrato" | this amendment |
| **2** | Documents, complete | D14 (`party.company_logos`, `party`'s logo routes and queries, former 3a); the header with logo on documents (AC-73, printed on page 1 only, no top-right number); blank print of a document (AC-74); "Emitir de novo" (AC-75, `duplicated_from_id`); the source `purchase` (AC-76, a new `finance` query); contract extras (AC-77, `find_contract_for_print` gains `additional_buyer_ids` and `quality_items`); `LOGO_POLICY`; the template logos and their routes; the `check-printable-templates` subcommand (D1) | slice 1 |
| **3** | Fichas | `form.typ` (D3 layout revision 1), D7, the form validation (D4), the computed column (D11), the fichas' routes (fill preview, options, blank, duplicate), the new `farming`, `staff`, `inventory` queries (D6), the AC-45 golden test (D9), the builder screens; `kind: form` accepted on create | slice 1; slice 2 for the logo in the header |
| 4 | Security | per slice; slice 1: D10 on documents, A2.6's record permissions, A2.9's personal data | each slice |

**Slice 1 build plan.** Each branch is at most one day. At most four code writers at once. One owner runs one module's branches in sequence (Q; M1a → M1b → M2a → M2b → M2c; F1a → F1b → F1c), each branch merged before the next starts on it.

| Build | Owner (`Owns:`) | Content | Starts | Tests first |
|---|---|---|---|---|
| **1-K1** Kernel skeleton (~1 h, first push) | backend-dev, **Integration** (owns `shared_kernel`, `Cargo.toml`, `Cargo.lock`, `deny.toml`, `auth`'s prefix list) | `printable_forms` in the workspace members; the crate skeleton (`Cargo.toml` declaring **every dependency the module will need** in slice 1, so `Cargo.lock` changes stay in K: `shared_kernel` with `typeset`, `postgres`, `http`, `storage`, `export`; `sqlx`, `axum`, `utoipa`, `serde`, `serde_json`, `chrono`, `chrono-tz`, `rust_decimal`, `uuid`, `async-trait`, `tokio`, `tracing`; `lib.rs` with `PERMISSIONS` and `COMPANY_KINDS = [Farm, GrainMerchant]`); `UseCaseError::Detailed` and `ErrorDetail`'s optional fields (`details` with `PathMessage { path, message, offset? }`, `fields`, `block`, `excess_mm`, `conflicting_template_id`, `page_count`), its mapping test, `errors-and-http.md`; `printable_form:` and `printable_form_template:` in `KEY_FORBIDDEN_PERMISSION_PREFIXES` (A2.9) | now | the envelope's mapping; the prefixes refuse both codes |
| **1-K2** `typeset` | the same Integration dev | Typst 0.15.1 crates pinned; `shared_kernel::typeset` (A2.7's `World`; four faces and `NOTICE`; compile → page count, per-page SVG, PDF with `ident`/`timestamp`; metadata query; `covers(text)`; the global semaphore and the per-company permit, both moved into `spawn_blocking`; 3 s abandon; `comemo` eviction); full `cargo deny check` with the bans of A2.7; `cargo tree` checks; **every new or rewritten `deny.toml` or audit ignore listed in K2's report for the user's acceptance** (recorded by the Maestro in `docs/delivery/decisions.md`; the dev does not accept them); the A14 notices; binary size | after K1 | permit released after an abandoned compile and after a panic (500); `World::file` refuses everything but the program and the fonts; `today` is `None`; coverage refuses an emoji; same inputs, same bytes; memory flat over many compiles; the engine worst case under 3 s |
| **1-Q** Public queries | backend-dev (owns `finance`, `party`, `fiscal`, read-only query additions only; the Maestro confirms no other instance owns them tonight) | `finance::find_contract_for_print`, `finance::search_contracts_for_print`; `party::find_partners_for_print` (with the several-documents rule); `fiscal::find_profile_for_print` (A2.6); each with its line in the module's `integration.md` | now | tenant isolation; removed contract and partner with `removed`; phoneless → `None`; invalid stored document → `None`; several active fiscal documents → `None` for document, IE, address; current brokerage only; `total_value` equals `finance`'s rule; `%`, `_`, `\` in the number search; newest first; no certificate field |
| **1-M1a** Schema and definition | backend-dev (owns `backend/crates/printable_forms/`) | the migration (A2.4; Database Architect reviews); the definition types; both validation levels; `TemplateLimits` with its `document` part; the catalog; the `FontCoverage` port, faked | after K1 | each A2.4 guard and CHECK (kinds immutable and matched by FK, generated `data_source`, data source/record pairs, D5's guards); every A2.3 rule with its path and `offset`; every limit hard; removal guard on draft save only |
| **1-M1b** Values and tree | the same dev | `format` (A2.8), money and dates por extenso, the render tree, the render budget (A2.7), the snapshot, `search_text` | after M1a | AC-60 money vectors and the extra ones; "1º"; every row of A2.8's table; null vs "" per key, blanks → null; several-documents partner; budget and page-break counting; minimal `search_text` |
| **1-M2a** Program and golden | the same dev | `document.typ` (A2.7) and the golden test | after M1b and K2 | **AC-71 golden** (may merge before the user approves the PNGs; approved before slice 1 ships); sticky heading; unbreakable signatures; 10 vs 11 pages; bold italic face; injection strings literal; the program's worst case under 3 s |
| **1-M2b** Templates | the same dev | usecases, repositories and handlers for templates, drafts, rename, archive, reactivate, copy, delete, publish, builder preview, limits, catalog, versions; `FontCoverage` wired to `typeset` | after M2a | draft concurrency 409; publish answers every item at once (page count as a detail, compile even when level 2 fails); `purchase_contract` on a `Farm` 404; R or I see only usable templates; `required_permissions` |
| **1-M2c** Issue and reads | the same dev | issue preview, contract picker, issue (A2.10), issued list and get, PDF, audit (with `subject_ids`), export source, `CompanyPurged` purge; the module's `CLAUDE.md` and topic files (incl. the legal basis) | after M2b | AC-72; numbering gap-free on every refusal (`document_too_long`, `record_unavailable`, 403); the permission matrix incl. `partner:read` on a contract source with partner keys beyond the name; reprint byte-identical after the contract and the partner change (AC-63); tenant isolation on `record_id` |
| **1-I** Integration (app) | backend-dev, **Integration** (owns `app/`, `openapi.json`, `backend/docs/`, `auth`'s docs) | `printable_forms::migrate`; router behind the `COMPANY_KINDS` guard; adapters `CompanyDirectory`, `CompanyPrintSource`, `PartnerPrintSource`, `ContractPrintSource`, `ContractPicker`; the export source and the `CompanyPurged` subscriber; body limits, the preview budget and one-at-a-time rule, the per-company render rule in `middleware.md`; `TYPESET_CONCURRENCY` in `startup.md`; `authorization.md` (A2.9's four exceptions); B11 doc; every `operationId` `closed`; `openapi.json` regenerated; whole-backend validation | after Q and M2c | adapters against the real queries (company isolation); the copied codes exist in `finance::PERMISSIONS` and `party::PERMISSIONS`; a key can't be granted `printable_form*`; assistant 403 on every route; 413 over each limit; 429 over the budget; one render per company |
| **1-F0** Editor dependency | frontend-dev, **Integration** | the editor library in `package.json` and `pnpm-lock.yaml`: an MIT or permissive license, an exact pin, no Pro extensions, `pnpm audit --prod` clean; **QA [Security] approves the package** before 1-F1a uses it | now | license gate; audit clean |
| **1-F1a** Editor | frontend-dev (owns `frontend/src/features/printable_forms/` and its routes) | the document editor, the side panel, the builder preview, on MSW from the fragment; the editor JSON converted to `DocumentDefinition` | after F0, with the designer's specs | AC-54's keyboard and names; paste cleaning (M-19; tables to paragraphs); the editor rules below; counts with `Array.from`; 11th-page warning; positional paths and `offset` |
| **1-F1b** Issue screen | the same frontend dev | `/formularios/modelos/{id}/emitir`: record pickers, free fields, issue preview, "Em branco no cadastro", "Emitir", the no-permission states from `required_permissions` | after F1a | AC-59 to AC-64, AC-67 |
| **1-F1c** Lists and details | the same frontend dev | templates list (kind, filter), issued list (Tipo, Dados), issued document ("Valores impressos", no inline PDF) | after F1b | AC-51, AC-66 |
| **1-F2** Shared frontend | frontend-dev, **Integration** | the menu entry; `schema.ts` from the regenerated `openapi.json`; "Imprimir contrato" and "Qual modelo?" on the contract screen (`finance` feature folder, its owner's slot) | after 1-I | AC-65 |

- **Editor rules (Security L-2), for 1-F1a:** pasted HTML is parsed only in an inert document (`DOMParser`, never attached to the page); the schema has no link, image or HTML node and the Link extension is not loaded; the chip clipboard format is checked against the catalog and the template's `free_fields` on paste (unknown keys and ids dropped); labels are rendered as React text, never as HTML; nothing goes in `localStorage`.
- **Shared changes, planned first:** kernel, workspace manifest, lockfile and the key prefixes (K1, K2); `app`, backend docs and `auth`'s docs (1-I); the editor dependency (F0); frontend shared files (F2). No module build edits them; anything else a module needs goes in its report under **Shared changes needed**.
- **Run in parallel now:** 1-K1 (then K2), 1-Q, 1-F0 (then F1a on MSW), and the designer. 1-M1a starts on K1's push. QA per build as usual (backend-qa on Q and each M branch; frontend-qa on each F branch); the full checks and `pnpm e2e` once after 1-I and 1-F2.

### A2.14 Alignment with the designer's slice-1 specs (`agent/ux-forms` at 026a06d6, `index.md` A-1 to A-9) and the rulings of 2026-12-21

| # | Point | Settled |
|---|---|---|
| A-1 | Route names | `POST /printable-forms/templates` `{ name, kind }`; `GET /printable-forms/templates?kind=&data_source=&usable=`; builder preview `POST /printable-forms/templates/document-preview`; **issue preview `POST /printable-forms/templates/{id}/issue-preview`** (not `{id}/document-preview`); issue `POST /printable-forms/issued` with `record_id` and **`free_values`** (not `free_fields`, which names the definition's list). The screens rename theirs |
| A-2 | Definition names | as the screens assumed: `data_source` (`none`, `partner`, `purchase_contract`, `sale_contract`), `partner_role` (`seller`, `buyer`, `producer`, `partner`), free-field `type` (`short_text`, `long_text`, `number`, `money`, `date`); body and signatures as A2.3 |
| A-3 | Preview answer | `pages[]` of SVG, **at most 10**, `page_count` (may pass 10), `too_long`; the screen draws the 11th page as its own A4 placeholder with the warning. The issue preview adds `missing[]` (labels "Vendedor › Inscrição estadual") and `invalid[]` |
| A-4 | Error paths | positional (A2.3): `body.<i>.content.<j>`, `body.<i>.items.<k>.content.<j>`, chips by the same path, `free_fields.<id>.<prop>`, `signatures.lines.<i>.label`; an unprintable character adds `offset` in its text node |
| A-5 | Variable catalog | an endpoint, `GET /printable-forms/document-catalog`, with labels, AC-60's samples (`sample`) and sources (A2.5); not a frontend constant |
| A-6 | Usable templates for `printable_form:issue` only | ruling Q2 (a): the templates list and get answer R or I; `usable=true`; R or I without M see only usable templates |
| A-7 | Issued values | `document_values` (A2.4): `record { source, id, label }`, `variables { key: { group, label, text } }` (`text: null` = printed blank), `free_fields { id: { label, type, value, text } }`; the list's "Dados" is `record_label` (the screens' `data_summary`) |
| A-8 | Limits | every document limit is in `GET /printable-forms/limits` under `document` (characters, chips, blocks, pages, free fields, lengths, number and money bounds) |
| A-9 | Partner search by CPF/CNPJ | yes: `GET /partners?search=` finds the start of a document, with or without punctuation (`party` `partners.md`) |

Rulings of 2026-12-21 (the Maestro, under the user's delegation) folded here: Q2 (a) (A-6); the issue screen is `/formularios/modelos/{id}/emitir` (a screen route, no API change); "Número" free field non-negative up to the system cap, 100.000.000.000 (A2.8, A2.11); a pasted Word table becomes one paragraph per cell in reading order (A2.3, frontend); no inline PDF in slice 1 (the issued document shows "Valores impressos", "Imprimir" and "Baixar PDF"; the API serves only the attachment); the 404 text on a document "Este documento não existe mais." (screen text).

Round 2 points for the screens: `required_permissions` on each template drives the no-permission state, and a contract template that prints the partner beyond his name also needs `partner:read` ("Você não tem permissão para ver parceiros."); the builder preview's and the issue preview's `page_count` may be `null` when the render budget stopped the compile; the issue preview carries `record_label`; a `long_text` value holds at most 50 line feeds; counts use `Array.from(text).length`; the editor rules of A2.13.

Other points for the screens: "Adicional por saca" only with "Contrato de compra" (A2.5); page metrics of A2.7 (25 mm margins, footer 8 pt at 12 mm, the 12-"0" blank line, highlight RGB 241,247,242), changes through the Architect before the golden approval; the contract picker is `GET /printable-forms/templates/{id}/contracts` with `quantity_text` (A2.6); "Hoje" may differ between the last preview and the issue across midnight (A2.8); new texts for review in A2.11 marked [Arch-21], in particular "Este modelo está arquivado. Reative-o para emitir.".

### A2.15 Decided by the Architect under the user's delegation of 2026-12-21, for review

Every **[Arch-21]** above, in one list: `kind: form` refused on create until slice 3 (A2.2); the 1.000-block limit (A2.3); the two new incompleteness texts (A2.3); "Emitir de novo" in `duplicated_from_id` (A2.4); the premium only on purchase contracts (A2.5); the 25 mm margins (A2.7); 512 KB body limits (A2.7); formatting in the module, not the kernel (A2.8); 0-day payment conditions (A2.8); "quatorze" and the extra por extenso vectors (A2.8); invisible characters dropped from registered values (A2.8); publish always answering `invalid` (A2.10); `record_id` messages (A2.10); a removed contract partner still printed (A2.10); the documents' archived text (A2.11); the other new detail texts (A2.11); the 50 line feeds per long text and its text (A2.3, A2.8); the integration-key refusal text (A2.9). Decided by the Maestro: `partner:read` on a contract source that prints the partner beyond his name (A2.12 item 9). **For the user's review, no decision needed tonight:** `printable_form:read` alone reads every printed personal value and price of an issued document (A2.9, Security I-1). No user question is pending.

### A2.16 Round 2 (2026-12-21): the reviews of round 1 folded

**Input:** the Code Reviewer with the Database Architect (changes required) and QA [Security] (approve with changes) on 4ae56d9c, relayed by the Maestro. Every item is a text change, folded in place above:

- **CR H1 = Security M-1:** `partner:read` on a contract source whose version uses a `partner.*` key beyond `partner.name` (A2.6, A2.9, A2.10, A2.11, A2.12 item 9; fragment).
- **CR H2, L13:** the slice-1 plan re-cut to one-day branches: K1/K2, M1a/M1b, M2a/M2b/M2c, F0, F1a/F1b/F1c; M2a may merge before the golden approval (A2.13).
- **CR M1, L14:** `template_versions.kind` with its FK and CHECK, `definition ? 'kind'`, the generated `data_source` (A2.4).
- **CR M2, M3, M4 = Security L-6:** K1 declares the module's dependencies; the `FontCoverage` port; both key prefixes in K1 (A2.3, A2.9, A2.13).
- **CR M5 = Security H-1, L-1, L-3:** `cargo deny` bans, the `World`'s file and date rules, `json(bytes(...))`, pt-BR without hyphenation, the render budget and the page-break rule before any compile, the worst-case test, ignores listed for the user, the panic test, ids-only diagnostics (A2.7, A2.13).
- **CR M6:** the optional `header` of slice 2; `party.company_logos` still comes in slice 2 (A2.3, A2.4).
- **CR M7:** the removal guard on draft save only (A2.3).
- **CR L1 to L12:** blanks → `null`, today and number in `variables` (A2.4); minimal `search_text`, also Security L-4 (A2.4); free fields by type with no default (A2.3, fragment); counts in Unicode scalar values (A2.3); publish always `invalid`, compiling even when level 2 fails (A2.10, A2.11); fragment gaps (PUT draft 404 and 413, the archived contract picker, GET of an archived template); `has` for both checks; the picker's names from `party::find_partners` and the 200-id cap; the builder preview through `CompanyDirectory` only; `record_label` in the issue preview; the status line; several fiscal documents → `null` (A2.6, A2.10).
- **Security M-2:** one render per company (A2.7). **L-2:** the editor rules and the package approval (A2.13). **L-5:** `subject_ids` on the issue audit. **L-7:** the copied permission codes tested. **I-1:** on the user's review list. **I-3:** the legal basis. **I-4:** notices through A14 (A2.9).

Round 3 (the envelope and the build fixes) is A2.17.

### A2.17 Round 3 (2026-12-21): fixes found during the build

- **Response envelope.** `backend/docs/http.md` wins; no rule of this ADR says otherwise (D12's `{ items, total, page, per_page }` for the logo picker and the fragment's bare objects were oversights). Every JSON success body is `{ "data": ... }`; every list is `{ "data": [...], "meta": { "page", "per_page", "total" } }` (`PageMeta`). Request bodies, PDFs and images stay bare; errors stay `{ "error": ... }`. Fragment 0035.10 applies it to every route, the fichas' and the logos' included. 1-M2b builds it.
- **`issued_forms.page_count`** (A2.4), in the same create migration (1-M1a has not shipped); `IssuedForm.page_count` in the fragment.
- **`printable_forms.inbox`** in the same create migration (A2.4), for the `CompanyPurged` subscriber. Maestro's ruling.
- **A repeated free-field label is incompleteness** (A2.3), not a hard 422. Maestro's ruling.

## Amendment 3 (2026-12-24): designed document templates

**Status:** proposed, round 5: the reviews of round 2 to 4 by the Code Reviewer, the Database Architect and QA [Security] are folded, and the user's four answers of 2026-12-24 too (A3.16). Nothing is built. **Spec:** [designed-document-templates](../product/features/designed-document-templates.md) (AC-78 to AC-101). **Supersedes, for documents:** M-3's closed formatting, D-13's "assistant out" (D12), the header rule of A2.3's slice 2 note (it moves to `format: 2`), D-35 (cap and no deletion), D5's rules that a logo is never deleted, that the cap counts every upload and that a `logos` row leaves only by the purge, the rule that the module publishes no events (`PrintImageDeleted`, A3.5), and, for the company logo and the templates' logos, the file rules of D6, D10 and D14 that keep the user's file without re-encoding it (A3.5 replaces them). Everything else of D1 to D14 and Amendment 2 stays.

Facts below marked *(measured)* come from a throwaway program run on `main` at e8d151a7 against the real `shared_kernel::typeset`, in a debug build. The program is not in the repository.

### A3.1 The old layout is frozen, the new one is another program

- **Today** the renderer has one program, `document.typ`, and `LAYOUT_REVISION = 1` is stored at publish but never read when rendering. A change to that file would change every published version. So:
- **Revision 1** is `document.typ`, its render tree JSON (`tree_json.rs`) and its four DejaVu faces. **None of the three is edited again.** It also keeps its own page limit, page-break limit, render budget and weights (10; 9; 60.000; 1, 40, 80, 80, 200, 12) and the limits checked on typed values at issue (line feeds, number range, money cap): they are never lowered, so a published version never stops issuing because of revision 2. **It also depends on shared code:** the kernel's prelude and PDF and SVG options, the value formatting, the snapshot and the tree builder. A change to any of them must leave every revision 1 reference file as it is (A3.11). Its known defects stay in it: a word longer than the line runs past the margin, and a line may break between "R$" and the amount.
- **Revision 2** is a new embedded program, `document_v2.typ`, with its own tree serializer and its own font set.
- **The definition's `format` chooses the revision:** `format: 1` renders with revision 1, `format: 2` with revision 2, in the builder preview, publish, issue preview and issue. Publish takes the revision from the very definition it is publishing, never from a constant; a test proves it, because a published row can't be corrected. For a published version, the stored `layout_revision` is used and must match the format; a mismatch is an internal error (500), never a fallback. An unknown revision is the same error.
- **Fonts belong to the program.** `typeset`'s `Program` declares its faces, and the `World` gives each program only those. Revision 1 keeps the same four faces in the same order, so new fonts can't change its fallback. *(Measured: an extra input the program doesn't read leaves revision 1's PDF bytes unchanged.)*
- **Later fixes** to revision 2, once a version is published with it, are a revision 3 (D-26).

Rejected: editing `document.typ` with "if there is a header" branches (each later change would put old versions at risk); converting published versions to the new format (D-3, D-7); choosing by date.

### A3.2 The definition, `format: 2`

`format: 1` definitions are never rewritten: their parser, their strict key list and their stored JSON stay. `format: 2` has all of A2.3 plus:

```json
{
  "format": 2,
  "kind": "document",
  "style": { "preset": "campo", "accent": "#1F6B3A", "font": "dejavu_sans",
             "section": "boxed", "spacing": "normal" },
  "header": { "logo": { "source": "company" }, "title": "Contrato de compra", "subtitle": null },
  "footer": { "company": ["name", "document"], "text": null },
  "body": [
    { "type": "image", "image_id": "…", "width_mm": 60, "align": "center" },
    { "type": "table", "look": "bands", "header_row": true,
      "columns": [ { "width": 1, "align": "left" }, { "width": 2, "align": "left" } ],
      "rows": [ [ { "content": [] }, { "content": [] } ] ] }
  ]
}
```

- `style` is required; `header` and `footer` are optional, and absent means none. `preset` is a label for the screen: the renderer reads only the other fields, so changing a ready-made style later changes no template (AC-86).
- `accent` is `#RRGGBB`, upper case. `font` is one of `dejavu_sans`, `liberation_sans`, `liberation_serif`. `section` is `plain`, `ruled`, `boxed`. `spacing` is `compact`, `normal`, `wide`. `look` is `lines`, `grid`, `bands`.
- `header.logo` keeps D2's shape (`company`, `template` with `logo_id`, `none`). `footer.company` is a set of `name`, `document`, `state_registration`, `address`, printed in this order.
- A cell's `content` holds A2.3's inline nodes. Column `width` is a whole number from 1 to 12, a share of the text's width. Every row has as many cells as there are columns.
- **Paths** extend A2.3: `body.<i>.rows.<r>.<c>.content.<j>`, `body.<i>.image_id`, `header.title`, `footer.text`, `style.accent`.
- **Every walk over the content includes the cells:** `chips()`, the required permissions (AC-67), the removal guard (AC-55), the character check, the limits and the render budget. A test puts `partner.document` only inside a cell and expects `partner:read` to be required. The footer's company data needs no permission, as `company.*` today.
- **Level 1 (hard 422):** closed enums, unknown keys, limits, the shape of the table, an image or logo that isn't the company's ("Imagem não encontrada. Envie a imagem de novo."), an accent with contrast below 4,5:1 on white. **Incompleteness:** a header with no title ("Escreva o título do cabeçalho.").
- **From 1 to 2:** one function in the API converts a definition to `format: 2` with preset `classico`, keeping text, variables and free fields. The screen (AC-99) uses it through `POST /printable-forms/templates/convert-definition`, which stores nothing; the assistant only inside the `PATCH` and its preview (`convert_to_designed`, A3.9). The route needs `printable_form_template:manage`, refuses assistants (class `closed`) and integration keys, takes up to 512 KB, and runs level 1 on what it receives and on what it answers. Draft save accepts either format on a draft; `format: 2` can go back to 1 only when the sent definition is a valid `format: 1`. New templates start in `format: 2`, preset `classico`, from the release that offers the design on the screen.

### A3.3 The renderer, revision 2

Same engine, same rules as A2.7: one fixed program, JSON inputs only, text placed as content, `hyphenate: false`, footer number and page, sticky headings, unbreakable signatures, determinism.

- **"Clássico" keeps A2.7's metrics**, so an old contract moved to the new layout looks the same. It is not promised to be the same bytes.
- **Long words (AC-85).** *(Measured: in a table cell, a word with no space wider than the column prints over the next column and off the page.)* Revision 2 measures each word against the width it has. A wider one gets break opportunities between its grapheme clusters; other words are untouched. *(Measured: with zero-width spaces, a 66-letter word wraps inside its cell.)* The cost: text copied from the PDF carries those invisible characters in these words only. The build looks first for a way that leaves none. **Search and copy keep working for normal text:** a test extracts the PDF's text and expects a normal name, a CPF, a CNPJ, an address and a money value, each in a paragraph, in a narrow table cell and in the footer, to come out equal to the register's text, with no invisible character. The builder of the tree never treats a CPF, a CNPJ or a money value as a long word: publish measures, in the cell's real font and weight, the widest accepted value of each CPF, CNPJ, date, number and money field placed in a table (money goes up to "R$ 100.000.000.000,00", 21 characters), and a column too narrow for one is refused, "Coluna estreita demais para {campo}. Aumente a largura.". A CNPJ is refused by the width of one with digits only; the widest one with letters only warns, in the builder preview, because a CNPJ on two lines is still readable. A column is never under 11 mm, whatever its share.
- **Rows.** The header row repeats on each page *(measured)*. A row that fits on a page is kept whole; the program measures it, and a taller one may break. *(Measured: an unbreakable row taller than the page is cut at its foot, so "never break" is not an option.)*
- **Images.** Rust computes width and height in millimetres from the stored pixel size, scaled down to the text area's height, and sends both. The program never measures the file.
- **Section frames** are built by Rust: a frame opens at a Título and closes before the next Título, a `page_break`, or the signatures, because the engine refuses a page break inside a container. A frame may continue on the next page. The signature block stays outside. So does the **closing**: the right-aligned paragraphs right before the signatures (place and date), with the empty paragraphs between them. The definition has nothing else that tells them from the clause's own text, so the alignment decides. Empty paragraphs right before it belong to it too. In all four styles the closing stays on the page of the signatures, also in a converted document. Without signatures there is no closing. **The page of the signatures always holds the end of the text:** the last paragraph before the closing goes whole to it when it has up to 5 lines, and at least its last two lines when it is longer; of a list, the last lines of its last item. The same holds without a closing. Not covered: a text that ends in a table or an image, and signatures that take more than half of the page. Revision 1 doesn't have this rule. A template converted to the designed layout is an ordinary Clássico and follows it, so **a conversion may move the last paragraph to the signatures' page**; the editor opens the printed pages right after a conversion, before anything is published. Issued documents and templates still in the old layout print as before. A closing that starts with a text keeps 12 pt above it, in all four styles.
- **Header:** the logo at the left, scaled to fit 45 × 18 mm (127.56 × 51.02 pt) with its proportions kept, taking only its own width; title and subtitle at the right, wrapping, 12 pt after it and 7 pt apart. Without a logo the title starts at the left margin *(changed 2026-12-26, before any version with a header was published, so the layout revision stays 2)*. It is part of the first page's flow and prints on the first page only (AC-73).
- **Footer:** Rust sends the lines; the program measures the block and sets the bottom margin from it, up to 45 mm. The limits of AC-79 keep it below that; a test proves it with long items. A block that needs more takes it, so the footer never covers the text. The CPF/CNPJ and the inscrição estadual share one line, each with its label.
- **Punctuation stays inside the right margin** in revision 2, so the text and the tables end at the same edge. Revision 1 keeps its hanging punctuation. No line breaks at another word because of it.
- **"R$" and amounts, "CEP" and numbers** are joined with a no-break space, in revision 2's tree only.
- **Page starts.** Both previews answer `page_starts`: for each page, the path of the first block that begins on it, or `null` when a block that began before fills the whole page. The program marks each block's start as `document.typ` already does with its `markers` flag. A block that crosses the page has no finer position: the editor draws the mark beside it (AC-88).
- **Render budget (A2.7):** a cell weighs 60 plus its text, an image 500, the header 200. Initial values of revision 2 only; the worst-case test (every limit at once, 10 different images, many runs in a row, under 3 s in release, a stated memory ceiling) lowers them if needed. The definition's limits never apply to a published version; the page limit and the render budget apply at issue, with the values of the version's revision.

### A3.4 Fonts

The user chose the three (2026-12-24). Liberation Sans and Liberation Serif, four faces each, are embedded from a pinned release: source address, version, the archive's hash and each file's hash are recorded and tested, as DejaVu's. The files are used and served **unmodified** (the OFL reserves the name for unchanged files), with the license beside them. License OFL-1.1, already in `deny.toml`'s allow-list; `NOTICE` and the licenses page (ADR 0033 A14) gain them. Text falls back to DejaVu Sans, so the characters accepted stay exactly today's and no register value starts to be refused. The browser gets the same files from our own origin for AC-88. The binary's growth is measured and reported.

Rejected: Arial and Times New Roman (license); fonts sent by users (font parsing of untrusted files); a font service (network).

### A3.5 Images: storage, upload and deletion

**The rule:** the engine's advisories were accepted on 2026-12-24 on the ground that it handles only fonts and templates the system controls. **The engine only ever reads image files that our own code wrote**, never the bytes a user sent. QA [Security] traced the accepted advisories: none is reached by a PNG or JPEG image, so the ground holds (A3.13). V-6 rewrites the reason in `deny.toml` and `.cargo/audit.toml` to say it.

- **One function for every image**, in the kernel: it decodes and re-encodes, and returns a `PrintImage`. `typeset` accepts only that type, so raw bytes can't be passed by mistake. `printable_forms` and `party` (the company logo) both use it. This replaces D10's "strip without re-encoding", "keep the original" and "rendition at render time".
- **One library.** Template logos and images share `printable_forms.logos`, which no code writes to today; the module's doc says it holds both. Columns added: `name` and `purpose` (`logo`, `image`), A3.10. The four file columns (`width_px`, `height_px`, `size_bytes`, `sha256`) describe the print file. The preview file has the key `<file_id>.preview`, as `file-storage.md` already fixes, and the same media type.
- **`purpose`** decides the size kept. A logo is offered only in the header, an image only in the text; another use is refused as an unknown image.
- **Routes:** `POST /printable-forms/images` (multipart: file, `name`, `purpose`), `GET /printable-forms/images?purpose=`, `GET /printable-forms/images/{id}/thumbnail`, `DELETE /printable-forms/images/{id}`. They replace D12's three logo routes, never built. All need `printable_form_template:manage`. Upload, thumbnail and deletion are refused to assistants and integration keys.
- **Order of the checks:** permission, before the body is read; the upload limiter (held bodies 8 in all, 2 per user, 4 per company; 5 minutes); hourly limit (20 per user, D10), after the limiter as `middleware.md` says, so a busy answer spends nothing; the company's cap, a first look that only saves work; size while reading (5 MB, 1 MB for a logo, plus the multipart's own bytes); type by content; dimensions from the header; decode; re-encode; store; insert. `PUT /company/logo` gets the same. `middleware.md` records them.
- **Decoding** calls the PNG or the JPEG decoder directly, never a guessed format, with `image` pinned exactly. It has its **own** gate, one at a time, never a render slot, so an upload never delays a contract; its limit is 10 s and the gate is held until the work really ends. A test holds the peak under 250 MB for a progressive 4:4:4 JPEG, a 16-bit PNG and a flat PNG of that size.
- **What is written:** 8-bit gray, RGB or RGBA; orientation applied; every metadata block dropped, and anything after the image's end. The color profile is dropped too, so a photo with special colors may look slightly different. Print file: longest side up to 1.600 px, 600 px for a logo; JPEG for photos, PNG when there is transparency; at most 4 reductions to get under 1 MB, then the upload is refused. Preview file: longest side up to 400 px and 200 KB. The original isn't kept.
- **The cap of 200** counts the images that exist. The check that counts runs in the insert's transaction, under `pg_advisory_xact_lock` on `printable_forms.logos:<company_id>` (D5): count, then insert. At the cap, or on any failure, both files are removed.
- **Unsupported on purpose:** SVG, WebP, GIF, TIFF, PDF, and any address of an image on the web. The server never fetches an image.
- **Reading:** always by `(company_id, id)`; another company's id answers as an unknown one. Every id in a definition is looked up by company on save **and again at each render** (preview, publish, issue), since no foreign key protects an id inside JSON. A thumbnail is served with `no-store`, `nosniff`, the type from the checked column and a fixed file name.
- **Deletion (the user's decision, 2026-12-24, changes D-35):** whoever edits templates deletes for good, after a confirmation, an image or logo that **no version of any template of the company uses**, published or draft, archived templates included.
  - **One transaction**, in this order: the company's `logos` lock (the same as the cap's), the search, the row's deletion, the audit event and an event `PrintImageDeleted` in the outbox with the company's and the file's ids; then commit. The module's own subscriber removes both files. The dispatcher retries it, and one that fails for good stays in the queue for `requeue-failed`, so a file is never forgotten. A missing file counts as removed.
  - **Every transaction of this protocol is READ COMMITTED, and the lock is a statement of its own, before the statement that searches or checks the ids**: a snapshot taken before the wait doesn't see what was committed during it *(the Database Architect reproduced the loss with both variants)*. Tests with two connections cover both orders.
  - **Draft save, `draft_edit` and copy**, the operations that can store a new reference, take the same lock in shared mode as the first lock of their transaction, then check the ids in `logos`, write and commit. Nothing is rendered and no file is read or stored while it is held. Publish and draft start don't take it: the row they start from already holds the ids, so the deletion is refused. Each of these transactions sets `SET LOCAL lock_timeout = '5s'`, the deletion `'2s'`; a timeout answers 503 `render_busy`, mapped as the issue does, and changes nothing. So a deletion is either refused, or the save that arrived later answers "Imagem não encontrada. Envie a imagem de novo.".
  - **One search**, `printable_forms.image_in_use(company_id, id)` (A3.10), used by the use case and by the database's guard. Definitions store ids as lower-case UUIDs with hyphens, whatever was sent; a test sends one in upper case.
  - In use: 409 `image_in_use`. Unknown, already deleted or another company's: 404, with no audit event.
  - Backups keep the file until they expire; the confirmation says so.
- **Audit:** upload and deletion write ids, size and purpose, never the name. `name` is listed as personal data and follows the template name's character rules.
- **Purge and export:** the company's purge already deletes the whole folder and the rows. The export's first page takes the image ids together with the issued documents' and counts them in `has_more`, so a company with images and no issued document still exports them. Files go through the checked read (recorded size and hash). The CSV has id, `arquivo`, name (as guarded text), purpose, type, size, date and who sent it.

### A3.6 Images inside the engine

- `typeset`'s safety test forbids `image` in every program. It gains one named permission, held only by `document_v2.typ`: the word appears **exactly once**, in one pinned line, over bytes from the job's inputs. The program chooses `format` between two literals, `"png"` and `"jpg"`, never automatic and never free text, because without it the engine would also accept SVG and PDF. Tests: SVG, PDF and GIF bytes and a path each fail, and every other program still refuses the word. A path stays impossible: `World::file` still refuses every id. *(Measured: `image` over input bytes works with `World::file` closed, gives the same bytes on each run, and a path fails to compile.)*
- **Separate allowance for files.** The kernel's 1 MiB cap on inputs stays for the JSON. Files get their own: 11 files and 6 MiB per job. *(Measured: a 1.000 × 1.000 image of noise goes over the present cap and is refused.)* A definition whose images go over 6 MiB together is a level 1 refusal, "As imagens do documento passam do limite de 6 MB no total. Remova uma imagem ou use uma menor.", so an issue never meets it; the company logo has its 1 MiB share reserved.
- *(Measured: a damaged PNG fails the whole document.)* The re-encoding of A3.5 prevents it. If a stored file can't be read, the preview and the issue answer an error and log ids only; a document is never issued with a hole.
- **Previews use the preview file, issue uses the print file.** Sizes in millimetres are the same, so lines and pages are the same; only the sharpness differs. A test compares `page_starts` and the text of each page for both. This keeps an answer small: *(measured)* an image embeds in the page's SVG at almost twice its PDF size. The answer is capped at 8 MB, which the preview files' 200 KB limit keeps out of reach of a valid document; above it the preview answers 422 on `body`. The pages stay in `<img>` from a `blob:` address, and the present content policy isn't loosened; one browser test covers a page with an image.
- **Issue budget:** 60 documents per company in 10 minutes, answered as the other limits.
- An issued document records the company logo's hash in `issued_forms.logo_sha256` (D5). The other images are fixed by the version.

### A3.7 The company logo

D14 is a prerequisite of `header.logo.source = company` and isn't on `main` yet. Build V-7 delivers it, with A3.5's function, checks, order and limits in place of D6's and D10's, which don't apply any more to either logo. Until then the header offers the template's own logo and "Sem logotipo".

### A3.8 The editor

- **The page is an A4 surface in the present ProseMirror editor**, with the template's fonts, sizes and colors in CSS, plus node types for image, table and frame. It is not HTML storage: the document converts to the definition, as today, and the definition is the only thing sent.
- **The engine is the judge.** The browser doesn't break lines exactly as the engine does. So page ends are drawn from `page_starts` of the last builder preview, and "Ver como imprime" shows the engine's own pages (SVG in `<img>`, never inline, A2.7). The present preview budget and one-at-a-time rule stay.
- **A draft in `format: 1`** opens on the same page surface, with revision 1's metrics (they are also "Clássico"'s). Its toolbar holds what `format: 1` allows; the design actions ask AC-99's question and only then convert it. The builder preview renders it with revision 1, and "Ver como imprime" shows those pages. Page ends are drawn as in the new layout: revision 1's program already reports where each block begins when its `markers` flag is on, and a test proves that the flag leaves the PDF and the pages byte-identical *(the Code Reviewer checked three documents)*. Issue and publish keep the flag as today. Nothing converts by opening, saving or publishing.
- **Paste (A2.13's rules stay):** still parsed in an inert document. A pasted table is rebuilt by our own code from its text, before the table package sees it: `colspan` and `rowspan` are dropped and AC-83's limits applied (a test pastes `colspan="100000000"`). Images, links, styles and any HTML node are dropped.
- **Tables** use `prosemirror-tables` 1.8.5 (MIT), the exact version QA [Security] approved; merged cells turned off. The lockfile keeps one single `prosemirror-view`, at 1.42.3 or later.

Rejected: editing over the server's SVG pages (every letter would need a render); an editor that stores HTML; a separate visual tool.

### A3.9 The assistant

**Enforced in the API.** Today one guard refuses assistants in every use case (D12). It becomes two: `guard` stays on everything, and `guard_draft` is used only by the operations below. For an assistant, `guard_draft` asks for `printable_form_template:manage` on **reads too** (a person with `printable_form:read` alone keeps reading on the screen), and for a template of kind `document` (a ficha answers 404). Integration keys stay refused. A test lists every route of the module and expects 403 for an assistant on each one not in this table, so a new route is closed by default.

| Operation | Class | Note |
|---|---|---|
| `limits`, `document_catalog`, `template_list` | full_read | `issued_count` is `null` for an assistant; the MCP server's list has no total |
| `template_get`, `template_version_get` | full_read | they show drafts and typed text |
| `image_list` | full_read | id, name, purpose, date, size in pixels; never the picture |
| `template_create` | write | kind `document` only; an empty `format: 2` draft |
| `template_draft_start` | write | refused at the preview when a draft is already open |
| `template_draft_edit` (new) | write_s | the only way it changes content |
| `template_draft_edit_preview` (new) | full_read | never offered by a tool |
| `template_image_link` (new) | internal | answers ids only |
| `assistant_template_texts` (new, V-10a) | internal | every text of up to 100 templates, by id, for the MCP server's check of employees' names |

A "Somente consultar" connection sees nothing of this module: its permissions never include `printable_form_template:manage`. The texts' answer never leaves the MCP server; the API mounts the route only when the assistant is on, answers 404 to anyone else, counts it in the assistant's limits, and marks as unread a template that doesn't fit in the 900 KB of one answer. A template that is missing there, unread, or can't be read whole stays hidden, and nothing says so.

Everything else stays `closed`: publish, issue, both previews, the contract picker, archive, reactivate, rename, copy, delete, discard, whole-draft save, image upload, thumbnail and deletion, `convert-definition`, and every issued-document read.

- **`PATCH /printable-forms/templates/{id}/draft`** takes the draft's identity and up to 30 changes, all or nothing: `insert_block`, `replace_block`, `remove_block`, `set_data_source` (with `partner_role`), `set_style`, `set_header`, `set_footer`, `set_signatures`, `set_free_field`, `remove_free_field`, `convert_to_designed` (A3.2; alone or first). A design change on a `format: 1` draft without it is refused. The result goes through the same validation as a save. The body limit is 512 KB, as the save's. It never publishes and has no option to.
  Rejected: opening the whole-draft save. The model would have to send back the whole contract for each change, and a clause lost on the way is easy to miss.
- **Positions always refer to the version read**, never to the result of another change. `insert_block` goes before the position; the body's length means the end; inserts at one position keep the request's order. A block is replaced or removed at most once, and a block inserted in the request can't be named in it. Anything else is refused.
- **Which draft (AC-93).** The identity is the template, the draft's number, `row_version` and the SHA-256 of the stored definition, computed by the database in both places as `sha256(convert_to(definition::text, 'UTF8'))`. It is compared right after loading, before anything is applied, and again in the `UPDATE`; a difference answers 409. Publish compares the same hash in its `UPDATE`, taken when it loaded the draft; a test replaces the draft during the render. Definition, mark, author and audit event are written in one transaction. The MCP server fills the identity in from its own reading, never from the model.
- **One program computes the change.** `POST …/draft/edit-preview` runs the same function as the `PATCH`, with the same 512 KB limit, and saves nothing. It answers the identity, who last changed the draft and when, and for each change the whole block before and after. The MCP server only writes the lines.
- **The preview is complete or refused (AC-92).** What enters and what leaves are shown whole: variables as `[Vendedor › Nome]`; bold, alignment, columns, style and image names in their own lines; template text in quotes, so it can't pass for a line of the system. Long text is split into lines of up to 1.000 characters, never cut with "…". Over 40 lines or 8 KiB it is refused: "São mudanças demais para conferir de uma vez. Peça em partes.", or, when one block alone is too long, "Este texto é grande demais para conferir aqui. Mude na tela do modelo.". The generic summary that shortens isn't used here.
- **Another person's draft:** allowed, showing "Rascunho alterado por {nome} em {data}." before the confirmation (the user, 2026-12-24).
- **Mark:** `template_versions.edited_by_assistant`, set by the `PATCH`, returned as a field and kept through later human saves; the screen shows it only on a draft. A new draft starts with `false`, but **copying a marked draft copies the mark**. The audit records ids, version and the number of changes, "via assistente", never text. This adds to AC-41, which doesn't audit a person's draft saves.
- **Image link:** `attachment_upload_link` gains the target `template_image`. The API builds the address, as in ADR 0023, because the MCP server doesn't know it: `GET /printable-forms/templates/{id}/image-link` checks company, `manage`, kind and that the template isn't archived, and answers `{APP_URL}/formularios/modelos/{id}/imagens/enviar?empresa={company_id}`. Another company's template is "not found". The link holds ids only and is worth nothing without login and permission; it is never logged. Opening it changes nothing. The page shows the company and the template before the file is chosen, sends that company in each request, and never changes the person's active company.
- **Injection (P-7):** template text, cell text and image names are data, and the tool descriptions say so. The limits hold even if the model is fooled: the worst outcome is a changed draft, marked, that only a person can publish.
- **Employees' names (AC-8c), decided by QA [Security]: the whole template is refused, never part of it hidden,** since the model could replace a text it never saw. The MCP server looks for an employee's name as whole words, or an employee's CPF with any punctuation, in **every text of the template**: name, body, cells, header, footer, free-field labels, signature labels and captions, each joined across its runs, and the names of the images and the logo it uses, before and after the change. It looks on the reads, the list, the image list, the image link, the edit (stored draft and changes) and its preview, and, for `template_create`, `template_draft_start` and the edit, before the preview and again before applying. To an assistant these three writes answer only ids, the draft's number and `row_version`, never the definition. A test puts a name in each of these places. Found: "Este registro não está disponível para o assistente."; in a list, the item is left out. If the employees can't be read, it refuses. A partner with the same full name as an employee also blocks the template; the screen still works. Only the name in "Rascunho alterado por" doesn't refuse the template: when it is an employee's, the line says "outra pessoa", as for a member who left, and the edit goes on; when the member changed the draft themself, there is no name and no line.
- The editor and the upload page say that Claude can read a template's text and the images' names.

### A3.10 Data

One migration in `printable_forms`, additive. No table or column is dropped, narrowed or rewritten, and no stored definition is touched.

- `logos.name TEXT NULL` with `CHECK (name IS NULL OR btrim(name) <> '')`, and `logos.purpose TEXT NULL` with `CHECK (purpose IN ('logo', 'image'))`. The new route always fills both. `logos_list_idx` serves the list and the count.
- `template_versions.edited_by_assistant BOOLEAN NOT NULL DEFAULT false`. The Database Architect ran it on PostgreSQL 16 with invented rows: no table is rewritten, published rows get `false` without firing the guard, and the guards keep refusing what they refuse today.
- `printable_forms.image_in_use(company_id, id)`: true when the id's text is anywhere in the `definition::text` of any version of the company, draft or published, archived templates included. So it covers `header.logo.logo_id`, every `image_id` and any later field.
- `forbid_change()` replaced with the same text plus one path for a `DELETE` on `logos`. It passes only when all three hold: the transaction is READ COMMITTED; `printable_forms.deleting_logo`, set for the transaction only, equals `<company_id>:<logo id>:<txid_current()>`; and `image_in_use` is false. `UPDATE` and `TRUNCATE` stay refused. Tests: each refusal, both kinds of reference, in a draft, a published version and an archived template.
- It starts with `SET LOCAL lock_timeout = '5s'`. An issue under way can hold the lock longer; then the migration fails, nothing changes and the API starts again. So the deploy is outside working hours. The down file is for development only.
- **Not added:** a CHECK that ties `layout_revision` to the format. It would apply to rows that exist, which needs the user's explicit approval (`production-data.md`), and A3.1's rule with its test covers it.

**Going back a release.** A binary refuses to start on a database holding a migration it doesn't know, from any module: the whole API would stay down, not only the templates. So the order of the releases is part of the design:

| Release | Holds | Going back to the one before |
|---|---|---|
| R-1 | A3.11's command, the issue reading only the published version and this migration | not possible once it has started; a fix goes forward. Nothing on the screen changes |
| R-2 | revision 2, no screen. **No migration of any module** compared with R-1 | possible; nothing is lost, because no designed template exists: **in R-2 the API refuses to save, publish, preview for issue or issue `format: 2`** (below). Until R-3 revision 2 may still change |
| R-3 and later | images, editor, assistant. No migration, or, if one is unavoidable, it goes alone in a release before | possible when there is no migration, with the limit below |

- **The switch for `format: 2`:** one value, passed to the module when `app` builds it: `false` in production until V-11, `true` in tests and with `APP_ENV=development`. A test covers both. The builder preview, which stores nothing, works with either. While it is `false`, `limits` says so, the screen keeps today's editor, new templates start in `format: 1`, and the assistant's `template_create` and `template_draft_edit` are refused.
- The empty list of `git diff --name-only <previous> <release> -- '**/migrations/**'` is recorded in each deploy note. If it isn't empty for R-2, those migrations go out first in a release of their own, with no change to the renderer, the kernel or the engine's dependencies, and R-2 is compared with that one. For a later release, the note says that there is no going back.
- **The limit, for the user:** a template **published** with something the earlier release doesn't know can't issue there, nor be opened or edited, until the newer one returns. A template published in the old layout keeps issuing even with a designed draft, because R-1 makes the issue read only the published version; it can't be opened for editing meanwhile. Every issued document keeps its reprint. The deploy note says, in pt-BR: "Se for preciso voltar para a versão anterior, os modelos publicados com o novo visual ficam sem emitir até a versão nova voltar. Os modelos publicados no visual antigo e os documentos já emitidos continuam funcionando."
- **Tests:** the real binary of the earlier release starts on the migrated database, with an old template that has a designed draft (it issues), a designed published template (it answers an error, never a wrong document) and both lists (they open).

### A3.11 Proof that nothing old changes

Reprints are safe by construction: the PDF is served from storage and nothing renders it again. What renders again is a **published version**, in the issue preview and in a new issue. Six proofs:

1. **More reference files, pinned first.** Today one document is pinned (AC-71, one page). Before any change to the renderer, a branch with tests only pins more, from `main`'s code. Each starts from a definition plus invented register data, never from a hand-made tree, so the formatting, the snapshot and the tree builder are under test too. Together they hold:
   - every catalog variable with a value and blank, and each kind of price, payment and commission; each type of free field, with line feeds in the long text;
   - both heading levels, line breaks, an empty paragraph and an empty item; both lists; bold, italic, underline and all of them together; the four alignments; 1 and 4 signatures; each data source;
   - a page break, a 10-page document, a list and a paragraph that cross a page, a heading and a signature block pushed to the next page, a word longer than the line, and a tree exactly at the render budget, which must still issue;
   - for each, the document, the issue preview ("Nº ____") and the builder preview (names in brackets, highlighted).

   Pinned for each: the definition, the values, the tree JSON, the PDF's SHA-256, each page's SVG SHA-256 and the page count. They pass in a debug and in a release build.
2. **Frozen sources.** Tests hold the SHA-256 of `document.typ`, the kernel's prelude text, the hash of the four DejaVu files, the list and order of revision 1's faces, and its limits and weights (A3.1).
3. **Same bytes after.** The expected files and values never change in a later branch; only a small test helper may follow a change of the kernel's API. No flag or command rewrites revision 1's files, AC-71's included: a missing one fails its test and is restored from git. Changing one needs the user's decision, and that includes an upgrade of the engine or of any crate under it. V-3a adds a test that renders revision 1, then 2, then 1 in one process.
4. **Definitions.** Each pinned `format: 1` definition is parsed and written back as the same JSON, and the API's answer for it gains no field inside `definition`.
5. **Real published versions**, on production data, by the user (below).
6. **Issued documents**, on production data, by the user (below).

**Proofs 5 and 6 are a step the user runs. No agent and no cloud machine gets the production database, a copy of it, or its address.** They need no copy: the command only reads. `check-printable-templates` (D1, extended) prints only ids, numbers, page counts and hashes:

```
version <template_id> <number> <filled|blank> <layout_revision> <pages> <sha256 of the PDF> <sha256 of the pages' SVG>
versions <count> <sha256 of the lines above>
issued <count> <sha256 of every id and recorded hash, in id order>
rerender <count> <equal> <different> <not_checked>
files <checked> <missing> <different>
end ok <versions> <issued>
```

- **What it renders:** each published version twice, filled and with every value blank, each as its own `version` line, ordered by template id (as UUID), number and case. The values, number, id and moment are a file of the command's own, with its hash pinned, equal in both releases; never the catalog's samples, some of which don't exist.
- **`rerender`:** each issued document in the old layout is rendered again in memory from its stored snapshot, number, id and moment, and compared with its recorded hash. This tests the real contracts. The new PDF is thrown away and the stored one is never touched. V-0b first proves that the snapshot is enough; where it isn't, the document counts in `not_checked`. `count` is the sum of the other three. One that should render and fails prints `issued <id> ERROR`, with the effect of a version's `ERROR`. When `count` is above 0 and `equal` is 0, the command fails. A `not_checked` above 0 is told to the user before the deploy.
- **`--until <moment>`** limits versions by publication and documents by issue. The moment is at least 5 minutes before the first run, so an issue under way isn't cut in half. A company purged between the runs explains missing lines.
- **How it reads:** a read-only session (`default_transaction_read_only`) and read-only transactions, one connection, short time limits; the ids in one short transaction and each definition in its own; none stays open while it renders or reads a file. It never migrates and reads only columns that R-1 knows. It takes only the database's address, and the storage's settings unless `--skip-files`. A test proves that a write in its session fails.
- **Long versions:** one that passes the page limit or the budget with these values is not an error. It is rendered as the preview does (cut at the budget, first 10 pages), with its real page count, or 0 when unknown. The command allows each render 30 s, not the API's 3 s.
- **How it fails:** its report goes to stdout and its log to stderr, the log with ids and kinds of error only. A version that can't be read or rendered prints `version <id> <number> ERROR`; the command goes on, doesn't print `end ok`, and ends with an error status. So does a missing or different file, or a `different` above 0.

It enters production in R-1, with today's renderer.

**The way used (the Maestro, 2026-12-24): nothing is compiled on the server.** The command runs in the API service's console in EasyPanel, before the deploy and right after it, with the **same** `--until`, outside working hours, and the last lines are compared (`versions`, `issued`, `rerender`, `files`, `end ok`). The steps are in `docs/deploy/easypanel.md`, "Conferir os modelos de documento". Proofs 1 to 4 must be green. The way out of a difference is the release before, so this way is allowed only when A3.10's list of migrations is empty; the documents issued in between are listed by id for a check. The difference is seen only after the deploy, and the deploy note says so. **If it can't be run, the new renderer isn't deployed**, unless the user, told what was not checked, decides otherwise in writing.

- **Between the two runs** nobody issues a document, and nobody purges a company or a record: either would change the lines.
- **The result** holds no name, text or value. The user sends it only to the Maestro, in private. It never goes into the repository, a pull request or an issue, because the counts show the size of the business, and it is deleted afterwards.
- **The console's commands** need `date -d` and `grep` in the API's final image, as its own user. Both are proven there when that image is built with the real Debian mirror; if one fails, the moment is typed by hand and the output is read whole.
- **If a line differs**, the Maestro takes the release back to the one before, at once; the user never does it alone. The whole output (without the filter) names the template and the version, and the build goes back to the developer.
- **Going back is rehearsed first (the Maestro, 2026-12-24).** R-2 doesn't go out before it, on containers of our own with invented data, never on the user's service: R-1's image starts on the database that R-2 used, with a template and a document made by R-2; the API is healthy and the check's lines are equal. EasyPanel's own button for an earlier commit is **not proven**: the guide says so, and the user gets the exact steps with R-2.

**The exception, not delivered: a script that compares the two releases on the server before the deploy.** It would build the new release there. V-0b wrote and rehearsed one, and the server's review refused it: two runs at the same time could print a false `IGUAL`. It isn't in any release, and nobody runs the copy left in V-0b's history. It comes back only if the user's server has room to build and the difference must be seen before the deploy. Before any use, these points are fixed, rehearsed and reviewed:

1. An image name per run, `--pull never` on every `docker run`, one run at a time (`flock -n`), and the cleanup set only after the arguments pass.
2. An interrupted run leaves nothing behind: `--init` and a container name per run, and that container is removed before the image.
3. The build's memory grows with the cores (3 GB was measured on 4): the script refuses a server with more cores unless the free memory grows with them.
4. The memory of the run inside the live API's container is measured and stated.
5. The header lists everything it creates, up to 7 GB of build cache included.
6. No temporary file is left with the names of other containers.
7. After the deploy, its message is "avise o Maestro na hora; não volte a versão sozinho", and it says that a purge between the runs changes the lines.
8. Errors inside functions are reported too (`set -E`).
9. It runs inside `tmux` or `screen`, so a lost connection doesn't stop it.

A negative test shows that the net works: one changed value in a copy of `document.typ` must make proof 1 fail.

**New layout:** its own reference files, among them AC-85's long name and address and AC-101's contract. A geometric check reads the position of every piece of text and fails if any is outside its cell or the margins. The user approves the four styles' pages once (as AC-71's).

### A3.12 Build order

Each branch is at most one day, one owner per module at a time (A2.13's rules). "S" waits for A3.13.

| # | Build | Content | Needs |
|---|---|---|---|
| V-0 | reference files (Integration: tests only, `shared_kernel` and `printable_forms`) | A3.11's proofs 1 to 4 | A3.1 and A3.11 approved |
| V-0b | command | `check-printable-templates` with today's renderer, rehearsed on an invented database; the issue reads only the published version | V-0 |
| V-0c | migration | A3.10, with the deletion's guard | the Database Architect; ships in R-1 with V-0b |
| V-1 | `typeset` (Integration) | fonts per program; the new faces and notices | V-0; **R-1 in production** |
| V-2 | definition | `format: 2`, both validation levels, limits, budget, the conversion | V-0; **R-1 in production** |
| V-3a | program | `document_v2.typ`, its tree, the revision chosen by format, style, section frames | V-1, V-2 |
| V-3b | tables | tables, long words, the column check | V-3a |
| V-3c | page | header, footer, `page_starts` | V-3a |
| V-4 | routes | builder preview, publish and issue with revision 2; the conversion route (A3.2); the command for it; `format: 2` still off in production (A3.10). A3.11's steps are handed to the user, and the lines must be equal before and after R-2's deploy | V-3b, V-3c, V-0b, V-0c |
| V-5a **S** | images, sending | the kernel's function, upload, limits | V-0c; **R-1 in production** (it pins a crate the engine also uses) |
| V-5b **S** | images, library | list, thumbnail, purge, export; deletion with its subscriber, and the shared lock and the id check on draft save and copy. Integration first: `PrintImageDeleted` in `shared_kernel` and its catalog, not `sensitive`, and the subscriber's registration in `app` | V-5a |
| V-6 **S** | images in the engine | A3.6 | V-3a, V-5a |
| V-7 **S** | company logo | D14 in `party`, as A3.7; its migration alone in a release before R-3 | V-5a |
| V-8a | editor, page | page surface, style, header, footer | the designer's specs; V-4 |
| V-8b | editor, tables | tables, quadro resumo, paste | V-8a |
| V-8c | editor, images | images and the library's screen; the company logo's choice when V-7 is ready | V-8a, V-5b, V-6 |
| V-9 **S** | assistant, API | `guard_draft`, `draft_edit` and its preview, the mark, the link's route, `image_list`, A3.5's lock on `draft_edit`; every operation stays `closed` in `assistant-operations.txt` until V-10a, which opens the classes together with the employees' check | V-4, V-5b |
| V-10a **S** | assistant, MCP | classes, the preview's lines, the employees' check, the link tool | V-9 |
| V-10b | screens for the assistant | the link's page; the mark in the editor and in the publish dialog; the notice in the editor | V-9, V-8a |
| V-11 | acceptance | `format: 2` turned on; AC-101 end to end; goes out as R-3 | all |

**From the first merge of V-1 or V-5a until R-3 is out, R-3 included, every release from `main` that changes the backend runs A3.11's check**, because it carries a changed kernel or a changed dependency of the engine. Such a release holds no new migration of any module: those go out first, on their own, as A3.10 says for R-2. This is not a freeze: a migration that any lot needs meanwhile goes out alone first, and the rest follows.

**Hold (the Maestro, 2026-12-24):** V-1 and V-5a stay out of `main` until the cards' M2 and the tasks' branches with migrations are in production.

The fragment `0035-printable-forms.openapi.yaml` is updated in V-4, V-5a, V-5b and V-9, each with its routes; today it still says that every route refuses assistants.

### A3.13 Security review, before the code of the "S" builds

QA [Security] reviewed the design at b189c5a6 (round 2) and again at 11805e81 (round 3): approve with changes, all folded above. Round 4's lines were checked at 7f3f2e93: V-0c, V-5a, V-5b, V-6, V-7, V-9 and V-10a may start in A3.12's order.

| # | Point | Answer in round 2 |
|---|---|---|
| 1 | The engine's accepted advisories with images from users | approve, no new decision of the user: PNG and JPEG reach none of them. Condition: both logos follow A3.5 (A3.7) |
| 2 | Decoding | change: own gate, memory proven by test, exact pin (A3.5) |
| 3 | Metadata gone | approve; the test covers place, camera, XMP, IPTC, comments, color profile, PNG text blocks and bytes after the end, in both files and the logos |
| 4 | The single `image` call | change: the exact test (A3.6) |
| 5 | Company isolation | approve, looking ids up at each render too; tests with another company's id in the text, the logo, `draft_edit`, the thumbnail and the deletion |
| 6 | Cost | change: order of the checks, limits, issue budget (A3.5, A3.6) |
| 7 | The assistant | change: one program computes the change, narrower reads, the mark on copies (A3.9) |
| 8 | The upload link | approve, with the API building it (A3.9) |
| 9 | Injection | change: complete preview, quoted text (A3.9) |
| 10 | Personal data | the user approved the deletion on 2026-12-24; employees' names decided in A3.9. V-5b records in `personal-data.md` why images of published versions stay |
| 11 | The table package | approve `prosemirror-tables` 1.8.5 (A3.8) |

Before merging, V-5a runs `cargo deny check` and V-8b `pnpm audit --prod`.

### A3.14 Decided by the Architect, for review **[Arch-24]**

`format` chooses the revision (A3.1); new templates in `format: 2` (A3.2); three fonts (A3.4); one library in the existing table, cap 200 (A3.5); 60 issues per company in 10 minutes (A3.6); the original file not kept (A3.5); the preview uses smaller files (A3.6); `draft_edit` instead of the whole save (A3.9); the preview refused when it doesn't fit (A3.9); the numeric limits and weights. the full reads refused to a "Somente consultar" connection (A3.9). The user answered the spec's four questions on 2026-12-24.

### A3.15 Consequences

- Two programs to keep. The old one is only tested, never edited.
- The render takes more memory and time with images; the worst-case test gives the numbers before V-8.
- A document gets larger: up to 6 MiB with images, against tens of KiB today. Storage and its daily copy grow with each issue: at the limit, 100 documents a day are about 600 MB a day. V-11 measures AC-101's contract and records the expected growth; V-6 proves that a 6 MiB file is stored within the issue's 10 s.
- Claude can prepare a contract's template but a person always publishes it.

### A3.16 Round 3 (2026-12-24)

- **The user's answers:** the three fonts (A3.4); no phone in the register, the typed footer line is enough (A3.2); permanent deletion of an image no version uses, which changes D-35 (A3.5, A3.10); Claude may change another person's draft after showing who and when (A3.9). Not approved yet: the screen texts and the four ready-made styles.
- **Code Reviewer:** revision 1's own limits and shared code (A3.1); wider reference files (A3.11); the script that could say "IGUAL" with nothing compared (A3.11, also the other two reviewers); the issue blocked by a designed draft after going back (A3.10); `set_data_source` and `convert_to_designed` (A3.9); page ends in the old layout (A3.8); the narrow column (A3.3); positions (A3.9); the link's route (A3.9); the build order (A3.12).
- **Database Architect:** the earlier binary doesn't start after a migration, so the releases have an order (A3.10); what the command hashes, orders and cuts off (A3.11); the draft's identity (A3.9); `purpose`, `name` and the preview's key, the cap under a lock, the export without issued documents (A3.5). The CHECK on `layout_revision` was not added (A3.10).
- **QA [Security]:** A3.13.

**Round 4 (2026-12-24)**, on round 3's text: the deletion's isolation level, lock order, search and guard, and its files removed through the outbox (A3.5, A3.10); `format: 2` refused by the API until R-3, and R-1 in production before the kernel changes (A3.10, A3.12); `rerender` counts what it can't check, and the script refuses a used folder, a commit outside `main` and the running version (A3.11); the employees' check covers every text and the writes' answers, and the edit's preview is `full_read` (A3.9). QA [Security] had proposed a table for the files left to delete; the outbox already does that work, with no new table.

**Round 5 (2026-12-24)**, from the last check, at 7f3f2e93, where the three reviewers approved with these changes: the switch for `format: 2` (A3.10); the script until R-3, and V-5a after R-1 (A3.12); who builds the lock and the event (A3.12); publish compares the draft's hash, and the images' names enter the employees' check (A3.9).

## Slices

**Replaced by Amendment 2, A2.13 (2026-12-21).** Kept as the record of revision 7; its tests still apply to the slice that now builds each part (schema and renderer to slice 1 for documents and slice 3 for fichas, 3a to slice 2, 3b to slices 1 and 3).

| # | Slice | Who | Content | Tests first |
|---|---|---|---|---|
| 1 | Schema | DBA (after approval), owns **both** migrations | `printable_forms`: crate `sqlx.toml` (`create-schemas = ["printable_forms"]`, `table-name = "printable_forms._sqlx_migrations"`), `app` calls its `migrate`; the five tables as D5 (company in every key and FK, `CHECK`s, partial unique indexes, list indexes), `forbid_change()` with the purge bypass, `BEFORE TRUNCATE` triggers; `SET LOCAL lock_timeout = '5s'` in each migration; down files. `party`: `company_logos` (additive), timestamp after `20261112100000` | each guard row of D5 (published version, logo, issued form, counter, template identity; outside and inside the bypass, another company's bypass refused, `TRUNCATE` refused); one draft per template; an issued form can't reference a draft or another company's template; duplicate number / request id refused; `name_key` unique among active; `company_logos` one row per company |
| 2 | Engine + generic renderer | backend-dev: integration task first (`shared_kernel::typeset`, `LOGO_POLICY`, `UseCaseError::Detailed` + `ErrorDetail` fields + `errors-and-http.md`), then `printable_forms` domain | `typeset` (fonts only embedded, font coverage, `comemo` eviction, permit in the closure); the definition types, the logo sources and both validation levels (D4, limits hard); `TemplateLimits::CURRENT`; `form.typ` layout revision 1 (choice on one line, table alignment); height measure, per-field overflow, options-fit; `multiply` and formatting; logo strip/decode/rendition; full `cargo deny check`, `cargo tree -i rustybuzz/ttf-parser`; NOTICE; measure binary, build and reference PDF size | **computed: the AC-37 vectors**; definition validation (each AC-8..AC-20 rule, every limit a hard error, `Cf`/`Zl`/`Zp` and uncovered characters refused); **one page** (one row over reports block and excess; worst case of the limits; a value one char too long by path; same positions with tall, wide and no logo); choice boxes, X, options too wide refused on cell and column; determinism; **golden AC-45 blank and filled within ±2 pt** (Nº excluded), PNGs for the user's approval; injection strings literal; no file/network/package/system-font access; memory flat over many compiles; logo: GPS EXIF stripped and hash of the stripped file, PNG chunk allow-list (`caBX`, private chunk dropped), undecodable refused, >600 px rendition built under the slot within `max_alloc` |
| 3a | Company logo | backend-dev (`party`), backend-qa | D14: usecases, routes, public queries (`find_company_logo`, `search_partner_names`), audit, export, purge (files before rows); `companies-and-members.md` updated | permission matrix (owner, `company:update`, a member without it, assistant, integration key); PNG/JPEG only, 1 MB, 4096 px, **a JPEG with GPS EXIF stored without it**; replace deletes the old object after commit; `GET /company` carries `logo`; tenant isolation; export holds the file; purge empties `party/<company>/` and the row |
| 3b | Builder, issue and read API | backend-dev, backend-qa | ports and `app` adapters; new public queries in `farming`, `staff`, `inventory` (D6); every D12 route; issue transaction (D12); audit (name in `personal_fields`), export (paths D13), purge; `auth`: key permissions refused; `assistant-operations.txt` and the fixture; `authorization.md` exceptions; `middleware.md` body limits, budgets and limiter entries | **numbering** (per template, across versions, per company, gap-free on every refusal, concurrent issues consecutive, concurrent double click one form and 200, issue racing archive/publish refused cleanly, a lock wait past `lock_timeout` answers 503 `render_busy` with no number taken); `LIKE` escaping; CSV with `id`, issuer id and `field_values`; text-box CRLF stored as LF and other controls refused; draft concurrency 409; publish refusals (choice too wide in a row and in a column, `fields` on a `GrainMerchant`, a logo of another company); required table column; archive/reactivate/copy (with name)/delete; rename (409 on an active name, archived renamed then reactivated, audited; **after a rename, earlier forms keep their name in the list, the PDF file name and the export, AC-50**); discarding the only draft of a never-published template refused; the 51st template logo refused and the picker list scoped to the company; stale version 409; system-list ids, `logo_id`, `duplicated_from_id` of another company refused (**tenant isolation on every id**); reprint byte-identical after a new version and after the company logo changes; `logo_sha256`; blank cache per company and logo; export paths unique with two templates of the same slug created within the same second; permissions matrix (manage / issue / read / assistant / integration key); body limit 413; preview budget 429 |
| 4 | Screens | ux-ui-designer, then frontend-dev, frontend-qa | company settings: the logo; builder; fill screen with preview, computed cells and override; issue/print; issued list with reprint, duplicate and "Duplicado da Nº {n}"; blank print; "Copiar modelo" with its name | pt-BR decimals; debounce/cancel; overflow, required and "Alterado à mão" states; company without logo; **SVG only as `<img>` from `blob:`**; e2e **AC-45 built in the builder**, issued, reprinted, duplicated |
| 5 | Security | security-qa | the whole change, D10 first, D14's uploads | — |

Slices 1 and 2 run in parallel (2 needs no table); 3a needs 1 (`party` part) and runs in parallel with 3b (disjoint crates; `app` wiring by one owner per wave; `party`'s new query is 3a's); 3b needs 1 and 2; the designer can start with slice 2; 4's screens can start on MSW from the fragment after approval.

## Consequences

- The office builds forms without a developer; the engine and the block model serve future forms and #67; #67 can print the same company logo through the same `party` query.
- One company logo serves every form; a template can still carry its own. A logo change shows on the next print of every template that uses the company's, never on an issued form.
- One generic layout means forms look like the reference's family; a form needing free positioning or another paper size is out (D-13).
- Layout revisions accumulate metric tables in the code (cheap; never removed while a published version uses one).
- Limits move with a code change and its tests, not an ADR.
- ~150 new crates and a larger binary; pinned versions; an engine upgrade re-approves the golden test and re-checks every published template.
- Gap-free numbering serializes concurrent issues of one template; the render permit is taken before the transaction so the serialization never waits for CPU while holding the counter.
- `party` gains file storage (one folder per company, one object).
- The kernel's error envelope gains optional fields (additive).

## Alignment with the spec

Aligned with spec #87 v5 @ 3f66f111 (49 AC; D-1..D-32; U-a..U-c, answered (a) by the user after v5): permissions (AC-7, D-27), blocks and types (AC-8..AC-20; AC-18, D-29, D-30), previews (AC-21, AC-22, AC-23's budget; AC-39's hint driven by `company_logo: false`, D8), issue and numbering (AC-25..AC-28), duplicate (AC-29's four cases `cleared`, `became_free_text`, `not_registered`, `field_gone`, as the fragment), reprint (AC-31), blank print (AC-33), computed values (AC-35..AC-38, vectors in AC-37 only), logo (AC-39 with the picker and the cap message, D-23, D-28; AC-46, D-27; AC-47, D-32), audit/export/purge (AC-41..AC-43), acceptance (AC-45), required (AC-48, AC-49), and the error table (`too_many_requests` 429, `payload_too_large` 413, `render_busy` 503 incl. an issue that waited too long, `template_archived` on fill preview, issue, duplicate and blank print). Spec v5 folded the "For the PO" items of revision 5; the remaining items are below.

### For the PO (spec-side items; this ADR does not edit the spec)

1. **U-a, U-b, U-c answered (a):** AC-3/AC-4 (discard refused with "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo."), AC-1/AC-4 ("Renomear modelo", offered on the reactivate conflict), AC-41 (rename audited), AC-39 (cap and picker kept); the header status.
2. **AC-39, unknown or foreign logo:** v5 says "the builder's preview still shows the page, without that logo"; since revision 6 (CR-N2, Sec-N5) it is a hard 422 everywhere, previews included: the preview answers the error on the header and shows no page until it is fixed.
3. **AC-42 PDF names:** v5 puts a PDF under the template's folder only "when two templates' names make the same file name"; the ADR puts **every** template's files under `<slug>-<last 12 hex of its id>/` (unique by construction, D13), and the CSV carries `id`, issuer id and the values as JSON (v5 already says so) plus template name, issuer name and the file name.
4. **Font coverage of system-list labels at issue (CR-N5):** a registered talhão, employee or product name with a character the fonts can't print is refused on that field; the message for this case (the filler can't fix a registered name: free text where allowed, or fix the register).
5. **Text boxes accept line breaks** (CRLF stored as LF); no other control character, tab included.
6. **`render_busy`'s text** ("A prévia está ocupada…") is a preview text; it is also answered by an issue that waited too long for the engine or behind another issue's number (D12). A neutral text may read better on "Emitir".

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
| U-a Discard the only draft of a never-published template (night) | (a) refused, 422 "Este modelo ainda não foi publicado. Para descartá-lo, use Excluir modelo."; "Excluir modelo" removes it. Rejected: discarding it deletes the template (b) | D5, D12 |
| U-b Renaming a template (night) | (a) `PATCH` rename, manage permission, not part of a version, audited with the name in `personal_fields`, 409 `template_name_in_use`, offered on the reactivate conflict. Rejected: reactivate asks a new name only on conflict (b); names fixed (c) | D5, D12, D13 |
| U-c Template logos cap (night) | (a) keep 50 per company for the company's life, with a picker of the logos already sent (`GET /printable-forms/logos`). Rejected alternatives in the spec's U-c | D5, D12 |
| Company logo reach (derived rule, confirmed afternoon) | a later company logo change reaches previews, later issues and the blank print of versions using `company`, without a new version; issued PDFs never change | D2, D5, D8, D14 |

## Questions for the user

None.
