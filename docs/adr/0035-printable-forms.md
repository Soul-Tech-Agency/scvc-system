# ADR 0035: Printable forms: rendering engine, declarative templates, issued-form record

**Status:** **proposed** (2026-11-26). Not built. Waits for the user's approval together with the PO spec; no DBA, no code before it.
- **User decisions this ADR is built on (2026-11-26, request + adjustments, "Approved to proceed with PO → Architect"):** (1) the issued PDF is **stored** and a reprint serves the stored file; pinning the template version alone is not enough; (2) the form number is printed top-right, below the title "FICHA DE APLICAÇÃO", as `Nº 0001`, sequential per company + template; (3) Tratorista and Produto accept free text when there is no matching record, so missing master data never blocks the slice. Issued forms are immutable (a correction is a new form); duplicate as a starting point; blank version printable; filled values in dark blue ink; always one A4 page (overflow flagged in the UI); templates declarative (no new tables per template). Out of scope: drag-and-drop editor, posting into stock/cost (but keep a link point), digital signatures.
- **License constraint (decisions 2026-11-23):** no AGPL/GPL/SSPL code without the user's approval; MPL/LGPL need approval. The recommended engine adds **no license outside `backend/deny.toml`'s current allow-list** (measured, D1).

**Spec:** `docs/product/features/printable-forms.md` (backlog #87, PO, `agent/fa-po` @ f8618677, 42 AC, Q-PO-1..8), cited as AC-n.
- **Revision 1 (2026-11-26):** folded AC-14 (dose range and units by product), AC-15/AC-16 (the calculation and its vectors, replacing this ADR's first table), AC-18 (override: same family, printed as typed, never normalized), Q-PO-1 (precision: both options written, the answer picks one column) and Q-PO-2 (`un`: both options written). Pending the user: Q-PO-1, Q-PO-2.
**Source:** `inbox/specs/ficha-aplicacao/request.md` (the user's request verbatim and the three adjustments).
**Reference files:** `docs/product/features/printable-forms/` — `ficha-aplicacao-talhao-a.pdf` (filled), `ficha-aplicacao-tratorista.pdf` (blank), `logo-scvc.png`; the measured layout of the reference is `docs/adr/0035-printable-forms-reference-layout.txt`.
**Related:** kernel File storage (`backend/crates/shared_kernel/docs/file-storage.md`, #33); `farming` applications (`backend/crates/farming/docs/applications.md`: Q/bomba, dose per alqueire, dose per bomba); `fiscal`'s DANFE (the only PDF the backend makes today, `krilla` 0.8 with hand-drawn stroke glyphs); backlog #67 (contract print, D5 "fixed templates, PDF": the next consumer of this engine); ADR 0033 A14 (license gate).
**Contract fragment:** `docs/adr/0035-printable-forms.openapi.yaml`.

## Context

- **The reference PDF** (ReportLab, A4 595.28 × 841.89 pt, one page, PDF 1.4) uses **DejaVu Sans** Regular, Bold and Oblique, embedded as subsets, one PNG (the logo, 306 × 374 px) and these colors (RGB 0–255): green `31,107,58` (title, rules), light green fill `241,247,242` (header bands), body `17,17,17`, captions `85,85,85`, grid `122,122,122`, light rule `176,176,176`, and the **filled values `26,58,138` (dark blue ink)**. Labels are bold 10.5 pt, captions 6.5 pt, filled values 11 pt (header) and 10.5 pt (products). The blank reference (`Tratorista`) prints the ":" guides of the time slots in bold 10 pt; the filled one (`Talhão A`) prints the times instead. The full text map with coordinates is in the reference-layout file.
- **No PDF engine exists for templates.** `fiscal`'s DANFE draws text as hand-coded strokes (`danfe/font.rs`, 386 lines) and lays out each box by coordinates (`danfe/layout.rs`, 556 lines) with `krilla`. That is the cost of a low-level crate per document.
- **The file storage** (`FileStorage`: `put`, `get`, `delete`, `delete_prefix`) keeps company files at `<module>/<company_id>/<file_id>`, serves them only through the API, behind the session, with `Content-Disposition: attachment` for a PDF, and deletes a company's folder on `CompanyPurged`.
- **The Q/bomba arithmetic exists** in `farming` (`dose_per_pump = round(dose_per_area × area_per_pump_m2 / unit_m2)`), in the product's smallest unit. The form is a paper instruction, not an application: it does not move stock, and a dose may be for a product not registered at all (adjustment 3).
- **The server is shared** (12 vCPU, EasyPanel; the API is one container built from `backend/Dockerfile`, `debian:bookworm-slim` runtime with no fonts and no fontconfig).

## Decision drivers

1. Fidelity to the reference PDF (positions, fonts, colors, the blue ink).
2. Determinism (same inputs → same bytes) and fonts embedded.
3. One-page guarantee with **overflow detection per field**, not only "page 2 appeared".
4. Cost of a new template (POPs, cadastro de produtor, checklists, #67 contracts): a file in the repo, no Rust layout code, no new table.
5. Live preview that shows what will be printed (same renderer).
6. Deployment: image size and CPU on the shared server; no new container if avoidable.
7. Licenses inside `deny.toml` (decisions 2026-11-23).

## D1. Rendering engine: Typst embedded in the backend

**Decision: Typst 0.15 as a library** (`typst`, `typst-pdf`, `typst-svg`, `typst-layout`, all Apache-2.0), compiled in-process by the API through a small `World` of our own. Templates are `.typ` files kept in the repo and embedded in the binary.

| Criterion | Typst embedded (chosen) | HTML/CSS + Chromium (Gotenberg) | Low-level crate (`krilla` / `printpdf` / `pdf-writer`) |
|---|---|---|---|
| Fidelity | Absolute placement in pt (`place(dx, dy)`), the same DejaVu fonts, exact RGB: the reference can be reproduced to the point | Good, but CSS print pixels/pt rounding, Chromium's font hinting and its own PDF writer (Skia); fonts come from the container's fontconfig | Exact, but every box hand-coded |
| Determinism | Same source + inputs + fonts + `PdfOptions { ident, timestamp }` give the same bytes (test D7) | Chromium writes its own creation date, producer and object order; version-bound; not guaranteed across image updates | Deterministic |
| Fonts embedded | Always, subset; we load only the fonts we ship (no system fonts) | Depends on fontconfig in the container | Yes (`krilla` subsets) |
| One page and overflow | Page count read from the compiled document; **each field can be measured inside the template** (`measure`) and reported back as metadata the backend queries (D5) | Page count after rendering; per-field overflow needs JS in the page | Manual measuring per box |
| Cost of a new template | One `.typ` file + one `form.json` (D2); reviewable text, hot to iterate | One HTML + CSS file; familiar | Hundreds of lines of Rust per template (DANFE: ~1,000) |
| Live preview | **Same compiler** answers SVG for the screen and PDF for the file (D6) | The browser renders the HTML, but Firefox/Safari ≠ Chromium print: preview and PDF can differ, or every keystroke round-trips to Chromium | No rasterizer: a second renderer for the preview |
| Deployment | No new container; fonts in the binary; **~150 new crates** in `Cargo.lock` (424 today; `krilla` 0.8 and `image` 0.25 are already in the tree); binary and cold build grow (estimate +20–30 MB, a few minutes; measured in slice 1) | **Extra container** (Gotenberg 8 bundles Chromium and LibreOffice, image ~1.5 GB+), hundreds of MB of RAM per conversion burst, a network hop, SSRF surface if a template ever loads a URL | Nothing new |
| CPU | A one-page form compiles in tens of ms warm; bounded by a semaphore (D6) | Chromium start/print is heavier per document | Lowest |
| Licenses (`deny.toml`) | **`cargo deny check licenses` passes** with the current allow-list for `typst`, `typst-pdf`, `typst-svg`, `typst-layout`, `typst-render` 0.15.1 (run on 2026-11-26) | Gotenberg MIT, Chromium BSD, but the image carries **LibreOffice (MPL-2.0)**: needs the user's approval under the 2026-11-23 rule | MIT/Apache |

- **Rejected: Gotenberg.** It fails drivers 2, 5 and 6 (a 1.5 GB container next to the API on a shared host, preview ≠ print) and brings an MPL component into the image.
- **Rejected: a low-level crate as the template engine.** It fails driver 4: a declarative template would mean inventing our own layout language, i.e. rebuilding Typst. `krilla` stays where it is (DANFE); Typst itself writes PDF through `krilla` 0.8, the same version, so the tree does not duplicate it.
- **Rejected for now: Typst compiled to WASM in the browser** (typst.ts) for the preview. Two copies of the compiler (crate and npm) drift by version, the bundle is several MB plus fonts, and the frontend dependency allow-list (G2) would need a new entry. The server preview (D6) gives the same output with no frontend dependency.
- **`typst-as-lib` is not used:** our `World` is ~150 lines, has no package manager, no network and no file system access (D8); `typst-as-lib` would only wrap the same calls.
- **Where the engine lives:** `shared_kernel`, behind a new opt-in feature `typeset` (`shared_kernel::typeset`), because a module never depends on another module and #67 (contract print in `finance`) will need the same engine. Only the crates that enable `typeset` compile Typst. It holds: the `World`, the font book (D3), `compile(source_files, inputs) -> Compiled`, `Compiled::pdf(ident, timestamp)`, `Compiled::svg_page()`, `Compiled::page_count()`, `Compiled::overflows()` (D5), and the render semaphore (D6). Templates and their forms stay in the module that owns them.
- **Versions pinned exactly** (`typst = "=0.15.1"` and siblings) in `[workspace.dependencies]`; an upgrade is its own change with the golden test (D7) re-approved. Issued forms are unaffected by an upgrade: their reprint is the stored file (D4).

## D2. The declarative template model

A **template** is a package in the repo, one folder per version, embedded in the binary:

```
backend/crates/printable_forms/templates/ficha_aplicacao/v1/
├── form.json      # the field schema (below)
├── layout.typ     # the page: fixed layout, reads the values from inputs
└── logo-scvc.png  # assets the layout uses
```

- **Key and version.** `template_key` is `snake_case` (`ficha_aplicacao`); `version` is an integer from 1. A published version never changes: a change of layout or fields is a new folder `v2`. The newest version is the one offered for new forms.
- **No table per template.** Values are stored as JSON on the issued form (D4), validated against the version's `form.json`.
- **`form.json`** (the schema the backend validates and the frontend builds the form from):

```json
{
  "key": "ficha_aplicacao",
  "version": 1,
  "title": "Ficha de Aplicação",
  "company_kinds": ["farm"],
  "number_format": "Nº {:04}",
  "fields": [
    { "key": "field",       "label": "Talhão",       "type": "ref",  "ref": "field",    "free_text": false, "max_chars": 40 },
    { "key": "operator",    "label": "Tratorista",   "type": "ref",  "ref": "employee", "free_text": true,  "max_chars": 40 },
    { "key": "pump_area",   "label": "Q/Bomba",      "type": "decimal", "unit": "alq", "scale": 2, "min_exclusive": "0", "max": "999.99" },
    { "key": "start_date",  "label": "D.i",          "type": "date" },
    { "key": "start_time",  "label": "Hora início",  "type": "time" },
    { "key": "end_date",    "label": "D.f",          "type": "date" },
    { "key": "end_time",    "label": "Hora término", "type": "time" },
    { "key": "morning",     "label": "Manhã",        "type": "time_range" },
    { "key": "afternoon",   "label": "Tarde",        "type": "time_range" },
    { "key": "night",       "label": "Noite",        "type": "time_range" },
    { "key": "items", "label": "Produtos", "type": "table", "max_rows": 13, "columns": [
      { "key": "product",     "label": "Produto",  "type": "ref", "ref": "product", "free_text": true, "max_chars": 45 },
      { "key": "dose",        "label": "L. ALQ",   "type": "quantity", "units": ["ml", "L", "g", "kg"], "scale": 3, "min_exclusive": "0", "max": "9999" },
      { "key": "pump_amount", "label": "L. BOMBA", "type": "quantity", "units": ["ml", "L", "g", "kg"],
        "computed": { "fn": "per_pump", "args": ["dose", "pump_area"] }, "overridable": true }
    ]},
    { "key": "notes", "label": "OBS", "type": "text", "multiline": true, "max_chars": 600 }
  ]
}
```

- **Field types (closed set, grown only with a new template that needs one):** `text` (`multiline`, `max_chars`), `decimal` (`scale`, bounds, `unit` label), `quantity` (`{ amount, unit }`, `units` allowed), `date`, `time` (`HH:MM`), `time_range` (`{ from, to }`, each optional), `ref` (`ref` kind, `free_text`), `table` (`max_rows`, `columns`). Every field is optional unless `"required": true`; the Ficha has no required field (the blank form is a valid form, and the request lists every field as optional or "normally left blank"). **[align with AC]**
- **Computed fields are named functions, not expressions.** `computed.fn` names a Rust function in the module (`per_pump`, D9); the schema only wires its arguments. No expression language, no user code.
- **The `max_chars` above are the architect's starting values**, sized from the reference cells at the printed font size; the golden test (D7) proves them, and the PO may change them. **[align with AC]**
- **Fixed texts** (title, captions, "Ideal: temp. abaixo de 30 °C · umidade acima de 55% · vento de 3 a 10 km/h", "Exemplo: Off Road 6 L/alq × 10 alq por bomba = 60 L na bomba.", signature captions) live in `layout.typ`, not in `form.json`: they are layout, they change with a new version.
- **The layout reads only one input**, a JSON document passed as `sys.inputs.values` (strings already formatted pt-BR by the backend, D9), plus `number` and `blank`. Values are inserted as **text content**, never evaluated as markup (D8).
- **Ink:** every filled value uses `#let ink = rgb(26, 58, 138)`; printed labels never do. The layout defines the reference palette once.
- **Fonts:** DejaVu Sans Regular, Bold, Oblique (the reference's fonts, Bitstream Vera / public-domain license, permissive) shipped in `shared_kernel/typeset/fonts/` and embedded with `include_bytes!`; the `World` exposes only these. A template cannot reach a system font, so the Docker image needs no font package.
- **Company kinds:** the module serves `Farm` and `GrainMerchant`; each template says which kinds see it (`company_kinds`). The Ficha is `farm` only: a grain merchant does not see it in the list and gets 404 on its routes (the template "doesn't exist" for that kind, the same answer `app` gives for a module).
- **Registration at startup.** `printable_forms::register_templates(db)` (called by `app` after `migrate`) upserts each embedded version into `printable_forms.template_versions` with the SHA-256 of its package (`form.json` + `layout.typ` + assets, in path order). The same `(key, version)` with a **different hash stops the startup** with an error naming it: a published version is never edited in place. A version missing from the binary but present in the table stays in the table (its forms keep their schema and stored PDF).

## D3. Module boundary: a new module `printable_forms`

- **New module `printable_forms`** (crate `backend/crates/printable_forms`, schema `printable_forms`), `COMPANY_KINDS = [Farm, GrainMerchant]`. Rejected: inside `farming` — the request asks for a generic capability for future templates (POPs, cadastro de produtor, checklists), several of which are not farm-only; putting it in `farming` would make every future template a `farming` feature or force a move later.
- **Reads from other modules, through ports implemented in `app`** (never their tables):

| Port | Used for | Implemented by `app` over |
|---|---|---|
| `FieldDirectory` | `search(company, text, limit)` and `find(company, ids)`: talhões not removed, `{ id, label }` where label is the talhão name (with the propriedade when names repeat) | `farming`'s public query on fields |
| `EmployeeDirectory` | `search` / `find`: current employees, `{ id, label }` = the person's name | `staff::find_employee_people` + `party` partner names |
| `ProductCatalog` | `search` / `find`: products not removed, outside `Grain`, `{ id, label }` = product name | `inventory`'s product catalog |

- **Why the module answers the options itself** (`GET .../options/{field}`, D10) instead of the frontend calling `/fields`, `/employees`, `/products`: the person filling a Ficha needs `printable_form:issue`, not `employee:read` (staff personal data) or `field:read`. The option list answers only `{ id, label }`, the least data the form needs (LGPD minimization). On a grain merchant, a `ref: field` option list is empty (`farming` doesn't exist for it); no template of a grain merchant uses it today.
- **A `ref` value is validated at issue:** an `id` that the port doesn't find in the company answers 422 `invalid` on that field (never trusted from the request); the label printed is **the port's label at issue time**, kept on the form (snapshot). With `free_text: true` the value may be `{ id: null, label: "Jeferson" }`; with `free_text: false` (Talhão) an `id` is required when the field is filled. **[Q-2]**

## D4. The issued-form record

Tables (the DBA writes the migration from this; names are the proposal):

**`printable_forms.template_versions`** — immutable, written only by startup registration.

| Column | Type | Rules |
|---|---|---|
| template_key | TEXT | PK part; `snake_case` |
| version | INT | PK part; ≥ 1 |
| schema | JSONB | the version's `form.json` |
| package_sha256 | BYTEA | 32 bytes |
| registered_at | TIMESTAMPTZ | |

**`printable_forms.form_counters`** — the number sequence.

| Column | Type | Rules |
|---|---|---|
| company_id | UUID | PK part |
| template_key | TEXT | PK part |
| last_number | BIGINT | ≥ 1 |

**`printable_forms.issued_forms`** — append-only.

| Column | Type | Rules |
|---|---|---|
| id | UUID v7 | PK |
| company_id | UUID | |
| template_key, template_version | TEXT, INT | FK to `template_versions` (same module) |
| number | BIGINT | ≥ 1; `UNIQUE (company_id, template_key, number)` |
| values | JSONB | the validated values, in the version's shape (D9), with ref labels as printed |
| file_key | TEXT | `printable_forms/<company_id>/<id>` |
| file_sha256 | BYTEA | of the stored PDF |
| file_size | INT | bytes |
| request_id | UUID | `UNIQUE (company_id, request_id)` (idempotent issue, D10) |
| duplicated_from_id | UUID NULL | the form it was duplicated from, same company (FK, same module); `NULL` = started blank |
| issued_by | UUID | the user |
| issued_at | TIMESTAMPTZ | |

- Index `(company_id, template_key, issued_at DESC)` for the list; `(company_id, template_key, number)` comes from the unique.
- **Immutable in the database, too:** a trigger refuses `UPDATE`, `DELETE` and `TRUNCATE` on `issued_forms` and `template_versions`, with the company-purge bypass of `payroll`'s guard (`production-data.md`, Payroll history guard: a transaction-local `printable_forms.purging_company` bound to the txid). The repository has no update or delete method.
- **The number:** per `(company_id, template_key)`, across versions (a `v2` continues the numbering). Gap-free: allocated in the issue transaction (D10), so a failed issue never consumes one. Printed with the template's `number_format` (`Nº 0001`; from 10,000 on it simply has more digits, `Nº 10000`).
- **The stored PDF is the reprint.** `GET .../issued/{id}/pdf` streams the stored file; it never re-renders. The pinned `template_version` and `values` serve the screen (show the values), duplicate (D10) and a future link, not the reprint (adjustment 1).
- **Link point for the future application posting:** no column now. When "lançar a aplicação a partir da ficha" is built, `farming` keeps the link on its side (`origin = printable_form`, `origin_id = issued_form_id` on the application; `database.md`: a link is stored on one side only, and across modules it is a bare UUID), and reads the form through a new public query `printable_forms::find_issued_form(company, id)` that answers the template key/version and the typed values. What makes that possible is already in this ADR: values are typed (the talhão's `field_id`, each product's `product_id`, the dose as `{ amount, unit }` that converts to the product's smallest unit), and the record never changes.
- **Personal data:** `issued_by` (a user id) and the Tratorista's name inside `values` (an employee's name, or a typed name). Kept as long as the form; in the company's data export (D11) and deleted with the company purge. Not written into the audit's `after` (only the number, template and id).

## D5. One page, always: how overflow is detected

Three layers, the last one absolute:

1. **Schema limits** (`max_chars`, `max_rows`, bounds) reject what can never fit: 422 `invalid` on the field, before rendering.
2. **Measured in the layout.** Each filled cell is a fixed box. The layout measures the value at its font size (`measure`) and, when it is wider (single-line) or taller (multiline, OBS) than its box, places `metadata((field: "items.3.product"))<overflow>` and clips the box (`clip: true`) so the page stays a page. `Compiled::overflows()` queries the `<overflow>` labels from the compiled document and answers the list of field paths. No auto-shrink: the font size stays the reference's. **[Q-3]**
3. **The page count.** `Compiled::page_count() == 1`, otherwise the whole form is an overflow (`field: null`).

- **Issue refuses** when (2) or (3) found anything: 422 `form_overflow` with `error.fields` (the paths), nothing stored, no number taken.
- **Preview reports** the same list (`overflow`), so the screen flags the field while typing (the UI shows which cell is too long). The PDF never spills to page 2 and never silently truncates.

## D6. Live preview and CPU

- **`POST /printable-forms/templates/{key}/preview`** takes the draft values and answers JSON: `{ template_version, svg, overflow: [...], computed: { "items.0.pump_amount": { amount, unit, text } }, page_count }`. The SVG is the same compiled document the PDF would be (`typst-svg`), glyphs as outlines, so screen and paper match. The number prints as `Nº ____` in a preview (no number is taken).
- **The computed values come from the server:** the screen shows each L. BOMBA from the last preview's `computed` (as the field's placeholder; a typed value overrides it, D9). No duplicate of the arithmetic in TypeScript, so screen and PDF can't disagree. The screen debounces (~400 ms after the last keystroke) and cancels a preview in flight when a newer one starts. **[UX may refine]**
- **The screen shows the SVG as an image** (`<img src="blob:...">` or an `<object>` without scripts), never injected into the DOM: an SVG in an `<img>` runs no script.
- **CPU bound:** compiling runs in `spawn_blocking` behind a process-wide semaphore (`TYPESET_CONCURRENCY`, default 2), so at most 2 of the 12 vCPUs render at once; a preview that waits more than 2 s answers 503 `render_busy` (the screen retries on the next keystroke); an issue waits for its slot (it is rare and must not fail on load). The font book and the parsed templates are loaded once at startup.
- **The blank PDF** (`GET .../blank`) is rendered once per template version and kept in memory.

## D7. Determinism and the golden test

- PDF options: `ident = Custom(issued_form_id)`, `timestamp = issued_at` (Brasília offset), no PDF/A in this slice. Document title `"<template title> Nº 0001"`, author the company name. Same template package + same values + same number + same id/time → **byte-identical PDF**.
- **Golden test** (backend, slice 2): the two reference cases (the filled "Talhão A" values and the blank form) render to PDFs whose SHA-256 is pinned in the test, plus a PNG of each page (`typst-render`, test-only dependency) committed under `tests/golden/`, approved once by the user against the reference. A Typst or font upgrade that changes a byte fails the test until the new golden is reviewed.
- **Fidelity check:** a test extracts the text runs and positions of our PDF (Typst's own document tree, no external tool) and compares them with `0035-printable-forms-reference-layout.txt` within ±1 pt per run.

## D8. Template and value security

- Templates are repo code (reviewed like Rust). The `World` serves only the template's own embedded files and the kernel fonts: **no file system, no network, no `@preview` packages** (`import "@..."` fails to compile); a test asserts both.
- Values are passed as data (`sys.inputs`) and placed as text. A value like `#eval("...")`, `]`, `$x$` or `<label>` prints literally (test).
- Inputs are capped before rendering (D5.1), so compile time is bounded.
- The stored PDF is ours; it is still served as the storage rule says (`Content-Disposition: attachment`, `application/pdf`, `nosniff`). The screen fetches it as a blob and opens it in a new tab or a hidden iframe on the web origin to print (`blob:` URL), never navigating to the API's origin.

## D9. Values, formatting and the L. BOMBA calculation

**Stored shape** (`values` of `ficha_aplicacao` v1):

```json
{
  "field":     { "id": "019...", "label": "A" },
  "operator":  { "id": null, "label": "Jeferson" },
  "pump_area": "10",
  "start_date": null, "start_time": null, "end_date": null, "end_time": null,
  "morning":   { "from": "06:00", "to": "10:00" },
  "afternoon": { "from": "15:00", "to": "19:00" },
  "night":     { "from": null, "to": null },
  "items": [
    { "product": { "id": "019...", "label": "Disperse" }, "dose": { "amount": "100", "unit": "ml" },
      "pump_amount": { "amount": "1", "unit": "L", "overridden": false } }
  ],
  "notes": null
}
```

- Decimals are canonical strings (`"1.7"`, dot, no exponent, no trailing zeros), parsed with `rust_decimal` (already in the workspace). The API takes them as strings in that form; the screen converts pt-BR input ("1,7") before sending. Dates `YYYY-MM-DD`, times `HH:MM` (00:00–23:59).
- **Stored JSON rule** (`production-data.md`): a version's shape never changes; a new shape is a new template version, and every version's reader stays in the code.
- **The dose (L. ALQ, AC-14):** amount greater than 0, at most 3 decimals, at most 9.999 ("Informe a dose entre 0,001 e 9.999."); unit among `ml`, `L`, `g`, `kg`. For a registered product the units follow its `MeasurementUnit` (`Liter` → `ml`/`L`, `Kilogram` → `g`/`kg`), checked at issue against the `ProductCatalog` port's unit ("Este produto é medido em {litros|quilos}: use {ml ou L|g ou kg}."); a free-text product takes the four. A `Unit` product takes the four until Q-PO-2 is decided (below).
- **`per_pump(dose, pump_area)`** (the only computed function now; AC-15). Steps 1–3 and 5–6 are fixed; **step 4 is the user's Q-PO-1 answer**, and the code has exactly one of the two:
  1. If `dose` or `pump_area` is empty, the result is empty (the cell prints blank; AC-17).
  2. Convert the dose to its base unit, staying in the dose's family: `ml` ×1, `L` ×1.000 (volume, ml); `g` ×1, `kg` ×1.000 (mass, g).
  3. `base = dose_base × pump_area`, exact (`rust_decimal`).
  4. **Round half up** — **Q-PO-1 (a), PO's recommendation:** to **0,1 ml or g** (`base`, 1 decimal); **Q-PO-1 (b):** to **2 decimals in the unit shown** (decide the unit by step 5 on the exact `base`, round there; a result that reaches 1.000 ml/g after rounding moves to L/kg).
  5. **Normalize by magnitude, whatever the input unit:** a rounded result of 1.000 ml/g or more is shown in `L`/`kg` (÷ 1.000); below, in `ml`/`g`. With (a), a result at or above 1.000 that still has a tenth (1.234,5 ml) is rounded half up once more to the whole ml/g, so L/kg show **at most 3 decimals** ("1,235 L"), as AC-15 step 4 says ("up to 3 decimals, exact to the ml or g"); the tenth of ml/g is kept only below 1.000. **[to confirm with the PO: AC-15 steps 3 and 4 leave this case open]**
  6. Drop trailing zeros, decimal comma, thousands with a dot.
  - **A result that rounds to 0 is refused** at preview (flag on the row) and at issue, 422 `invalid` on `items.<i>.dose`: "A quantidade na bomba fica menor que 0,1. Confira a dose e o Q/Bomba." (with (b), "menor que 0,01").
  - `amount` in `computed` and in the stored `pump_amount` is the shown value as a canonical decimal string in the shown unit (`{ "amount": "1.125", "unit": "L" }`).
- **Vectors (AC-16; normative, both suites encode the column of the chosen option):**

| L. ALQ | Q/Bomba | Q-PO-1 (a): exact to 0,1 ml/g | Q-PO-1 (b): 2 decimals in the unit shown | Case |
|---|---|---|---|---|
| 100 ml | 10 | 1 L | 1 L | the reference |
| 600 g | 10 | 6 kg | 6 kg | the reference |
| 1,7 L | 10 | 17 L | 17 L | the reference |
| 1 L | 10 | 10 L | 10 L | the reference (Galil) |
| 500 ml | 10 | 5 L | 5 L | the reference |
| 200 ml | 10 | 2 L | 2 L | the reference |
| 400 ml | 10 | 4 L | 4 L | the reference |
| 6 L | 10 | 60 L | 60 L | the sheet's own example (Off Road) |
| 50 ml | 10 | 500 ml | 500 ml | stays in ml |
| 1 L | 0,5 | 500 ml | 500 ml | normalized down |
| 0,25 kg | 3 | 750 g | 750 g | normalized down |
| 150 ml | 7,5 | **1,125 L** | **1,13 L** | the option's difference |
| 33,3 ml | 3 | 99,9 ml | 99,9 ml | one decimal of ml |
| 12,345 ml | 2 | **24,7 ml** | **24,69 ml** | rounding step |
| 99,996 ml | 10 | **1 L** (999,96 → 1.000,0 ml) | **999,96 ml** | the edge after rounding |
| 999 ml | 1 | 999 ml | 999 ml | the edge below L |
| 1.000 ml | 1 | 1 L | 1 L | the edge |
| 2,5 kg | 999,99 | **2.499,975 kg** | **2.499,98 kg** | thousands with a dot |
| 0,001 ml | 0,01 | (refused) | (refused) | rounds to 0 |
| 100 ml | (empty) | (empty) | (empty) | no Q/Bomba |
| (empty) | 10 | (empty) | (empty) | no dose |

- **Unit `un` (Q-PO-2, pending the user):** with **(a)** (PO's recommendation) `un` is a fifth unit, offered **only** for a registered product whose `MeasurementUnit` is `Unit`; it is its own family, never converted nor normalized ("2 un × 10 alq = 20 un"), rounded by step 4's option as if `un` were the base unit (0,1 un, or 0,01 un); `units` in `form.json` gains `"un"` and the `ProductCatalog` check above refuses it for any other product ("Use un só para produtos medidos em unidades."). With **(b)** the four units stay, a `Unit` product takes any of them (as AC-14 says today) and the user writes the real dose in OBS. Adding `un` later is additive (the stored shape of `quantity` already carries the unit as text), so it does not need a new template version if decided before slice 2; after v1 ships, it is a `v2`.
- **Override (AC-18):** the user may type L. BOMBA: amount as the dose (> 0, ≤ 9.999, ≤ 3 decimals), **unit in the same family as the row's dose** (any of the four when the dose is empty; with Q-PO-2 (a), `un` only with an `un` dose); another family is 422 `invalid` on `items.<i>.pump_amount`, "Use a mesma medida da dose ({ml ou L|g ou kg})." It is stored with `"overridden": true` and **printed as typed**: formatted by step 6 but **never normalized** ("1.500 ml" typed stays "1.500 ml"). A typed value equal to the computed one stays typed (`overridden: true`). Clearing it ("Voltar ao cálculo") sends `pump_amount: null`, and the row goes back to the computed value. The paper shows no mark (same blue ink). An override still prints when Q/Bomba is empty (AC-17). At issue the backend **recomputes** every non-overridden L. BOMBA and ignores a computed value sent by the client.
- **Formatting for the page** (backend, pt-BR): decimal comma, no trailing zeros, `"10 alq"` for Q/bomba, units as typed (`ml`, `L`, `g`, `kg`, and `un` with Q-PO-2 (a)), dates `dd/mm/aaaa`, times `HH:MM`. An empty time slot prints the blank line with the bold ":" guide, exactly as the blank reference.

## D10. Routes and permissions

Permissions (`printable_forms::PERMISSIONS`): `printable_form:read` (templates, blank, issued list, get, PDF) and `printable_form:issue` (options, preview, issue, duplicate draft). Owners have both, as everywhere. Integration keys: refused on every route (403) in this slice; the assistant (MCP) is not given these operations now. **[Q-5]**

| Route | Permission | Answer |
|---|---|---|
| `GET /printable-forms/templates` | read | the templates the company's kind sees: `key`, `title`, newest `version` |
| `GET /printable-forms/templates/{key}` | read | the newest version's `form.json` |
| `GET /printable-forms/templates/{key}/blank` | read | `application/pdf`, the blank form (not stored, no number, `Nº ____`) |
| `GET /printable-forms/templates/{key}/options/{field}?q=&limit=` | issue | `[{ id, label }]` for a `ref` field (table columns as `items.product`); `q` matches the label ignoring case and accents; limit 20 (max 50) |
| `POST /printable-forms/templates/{key}/preview` | issue | D6; never stores, never takes a number |
| `POST /printable-forms/issued` | issue | 201, the issued form (D4); body `{ request_id, template_key, template_version, values, duplicated_from_id? }` |
| `GET /printable-forms/issued?template_key=&number=&from=&to=&q=&page=` | read | paginated, newest first; `q` matches the talhão / tratorista labels; each row: `id`, `number`, `number_text` (`Nº 0001`), template, `issued_at`, `issued_by_name`, a short summary (`field_label`, `operator_label`, item count) |
| `GET /printable-forms/issued/{id}` | read | the form with its `values` |
| `GET /printable-forms/issued/{id}/pdf` | read | the stored PDF, `attachment; filename="ficha-aplicacao-0001.pdf"`, `Cache-Control: private, max-age=86400` |
| `GET /printable-forms/issued/{id}/duplicate` | issue | a draft for the **newest** version: the source's values that still exist in it, with `field` (Talhão), dates, start/end times **cleared** **[align with AC: the request says "same products, different talhão"]**, and `dropped` (paths that didn't carry over); stores nothing |

**The issue transaction** (`IssueFormUseCase`):
1. Same `(company, request_id)` already issued → 200 with that form (a double click never makes two forms or burns a number).
2. `template_version` must be the newest → otherwise 409 `template_version_changed` (the screen reloads the schema and previews again).
3. Validate values against the schema (422 `invalid` with `field`), resolve every `ref` id through its port (snapshot labels), recompute `per_pump`.
4. Begin; lock and increment the counter (`INSERT ... ON CONFLICT (company_id, template_key) DO UPDATE SET last_number = form_counters.last_number + 1 RETURNING last_number`).
5. Render with that number (semaphore), check D5 → `form_overflow` rolls back (no number taken).
6. `FileStorage::put(file_key, pdf)`; a failure rolls back (no number taken).
7. Insert `issued_forms` with the `ActionPerformed` (`printable_forms.form.issue`, entity `issued_form`, `after`: template, version, number); commit.
- A commit that fails after step 6 leaves an orphan object under the company's folder, never referenced and deleted by the company purge; accepted (no sweeper in this slice).
- The counter row stays locked from step 4 to commit (render tens of ms + upload); issues of the same company and template serialize, which is the point of a gap-free number.

**Errors (pt-BR messages are the PO's to confirm):**

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` | 422 | the field's message (e.g. "O texto passa do espaço da ficha.", "Escolha um talhão cadastrado.") | schema or ref validation, with `field` |
| `form_overflow` | 422 | "A ficha não cabe em uma página. Encurte os campos marcados." | D5, with `error.fields` |
| `template_version_changed` | 409 | "O modelo da ficha foi atualizado. Confira a prévia e emita de novo." | stale version at issue |
| `render_busy` | 503 | "A prévia está ocupada. Tente de novo em instantes." | preview waited > 2 s |
| `not_found` | 404 | | unknown template, a template the company's kind doesn't see, another company's form |

## D11. Integration

- **Audit:** `printable_forms.form.issue` per issued form. Reads (PDF downloads, reprints) are not audited, as for other files. **[align with AC if the PO asks to log reprints]**
- **Data export:** `formularios/fichas_emitidas.csv` (id, template, version, number, issued at, issued by id, duplicated from, values as JSON) through the `CompanyDataSource` port. The PDFs are not in the export in this slice (they are reproducible from nothing else, so the PO may ask to add them; the export's own format decides how).
- **Company purge:** on `CompanyPurged`, `delete_prefix("printable_forms/<company>/")`, then the rows (counters, issued forms) under the trigger bypass; one `ActionPerformed` with counts.
- **No events published** in this slice. The future application posting reads by the public query (D4), not by an event.

## Slices

| # | Slice | Who | Content | Tests first |
|---|---|---|---|---|
| 1 | Schema | DBA (after approval) | migration of `printable_forms`: the three tables, constraints, the immutability triggers with the purge bypass, indexes | migration test: apply, constraints refuse a duplicate number / request id, triggers refuse `UPDATE`/`DELETE` outside the purge |
| 2 | Engine + template | backend-dev (`shared_kernel` typeset as an Integration task; then `printable_forms`) | `shared_kernel::typeset` (World, fonts, compile, pdf/svg, overflow query, semaphore); `ficha_aplicacao` v1 package; startup registration; measure binary/build growth and report | **`per_pump` vectors (D9)**; formatting; **one-page guarantee**: 13 rows of the longest allowed values fit, one char more on a cell is reported for that path, a forced 2-page source is `form_overflow`; determinism (same bytes twice); golden PDFs/PNGs for the two references; text positions ±1 pt; value-as-text injection; no package/file access; registration refuses a changed hash |
| 3 | Issue and read | backend-dev, backend-qa | ports and `app` adapters; options, preview, issue, list, get, PDF, duplicate draft, blank; audit, export, purge | **numbering**: sequential per company + template, independent across companies and templates, continues across versions, gap-free on overflow/storage failure/rollback, concurrent issues get distinct consecutive numbers; idempotent `request_id`; stale version 409; ref ids from another company refused; free text accepted only where `free_text`; stored PDF served byte-identical on reprint; tenant isolation (404) |
| 4 | Screens | ux-ui-designer, frontend-dev, frontend-qa | form with live preview (SVG), L. BOMBA from `computed` with override, overflow flags per cell, issue → print/download; blank print; issued list with reprint and duplicate | pt-BR decimal input → canonical string; debounce/cancel; overflow flag; print opens a `blob:` URL; e2e: fill → issue → reprint → duplicate |
| 5 | Security | security-qa | the whole change | — |

Slices 1 and 2 can run in parallel (2 has no table); 3 needs both; 4 needs 3's contract (MSW from the fragment can start after approval).

## Consequences

- One engine for every future printable document (POPs, checklists, #67 contracts), with templates as reviewable text and no Docker change.
- ~150 new crates and a larger binary/build; pinned versions; an upgrade is a deliberate change with the golden test.
- Templates are developer work (a `.typ` file), not an end-user editor (out of scope by decision).
- Gap-free numbering serializes concurrent issues of one company and template (acceptable for paper forms).

## Alignment with the spec

Revision 1 is aligned with spec #87 (`agent/fa-po` @ f8618677) on the doses and L. BOMBA (AC-14 to AC-18, Q-PO-1, Q-PO-2). Where the spec and an earlier line of this ADR differ, the spec wins; the other items still marked **[align with AC]** (text limits AC-13 match D2's starting values; duplicate AC-35 matches D10; export AC-41 / Q-PO-4) are folded in the next revision. The spec's Q-PO-3..Q-PO-8 are the PO's questions; Q-PO-4 (a) would add the stored PDFs to the export (D11), and Q-PO-8 (b) a one-time starting number (a `form_counters` row written before the first issue).

## Questions for the user

- **Q-1. Blank version number.** The blank PDF is not recorded, so it prints `Nº ____` (a line to write on). Recommended: (a) as said; (b) blank without the number line at all.
- **Q-2. Talhão as free text.** The request has Tratorista and Produto accept free text; Talhão is "select from the company's registered talhões". Recommended: (a) Talhão stays select-only (a talhão is quick to register, and its id is what the future application posting needs); (b) free text for Talhão too.
- **Q-3. A value too long for its cell.** Recommended: (a) the form is not issued until the marked field is shortened (nothing printed cut off); (b) print it cut with "…" and a warning; (c) shrink the font to fit, down to a minimum.
- **Q-4. Engine.** Recommended: (a) Typst embedded in the backend (no new container, preview = PDF, licenses already allowed); (b) Gotenberg (extra ~1.5 GB container, LibreOffice under MPL needs your approval).
- **Q-PO-1 (spec). L. BOMBA precision.** Recommended (PO): (a) exact to 0,1 ml/g, L/kg up to 3 decimals ("1,125 L"); (b) 2 decimals in the unit shown ("1,13 L"). D9 has both columns; the answer picks one.
- **Q-PO-2 (spec). Products measured in units.** Recommended (PO): (a) a fifth unit `un`, only for `Unit` products, never converted; (b) the four units only, real dose in OBS. D9 has both.
- **Q-5. Assistant (MCP).** Recommended: (a) not now; a later item can let the assistant list and reprint issued forms; (b) include reading issued forms in this slice.
