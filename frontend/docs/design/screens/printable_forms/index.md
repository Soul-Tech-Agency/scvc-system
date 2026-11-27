# Printable forms (#87): index, routes, shared rules, and requests

Feature spec: `docs/product/features/printable-forms.md` v5 (50 AC, D-1 to D-35). ADR: `docs/adr/0035-printable-forms.md` rev 7 with its Amendment 1, and `docs/adr/0035-printable-forms.openapi.yaml`. Status of these specs: **reconciled 2026-11-27 with the final spec v5 and ADR 0035 rev 7 (Amendment 1 included); ready for `frontend-dev` once the user approves the new texts in `texts.md` and answers the questions Q-D1 to Q-D7 below** (each has a recommended default, so the build can start on the recommendations). The design system was updated on the same date with what these screens need (see "Applied to the design system"); nothing in it is provisional but the items of "Open design questions".

Users build their own templates: there is **no standard template** in this delivery (D-1, D-25); the "Modelos" list is empty on a new company and its first action is "Novo modelo". The Ficha de Aplicação is the acceptance test (AC-45, `ficha-aplicacao-walkthrough.md`), built by hand in the builder.

Language: this file is in English; every text the user reads is in pt-BR and is written exactly as shown.

## Screens

| Screen | Route | Spec | Layout | Phone |
|---|---|---|---|---|
| Modelos (list, with the dialogs New, Copy, Rename, Archive, Delete, Discard, and the reactivate conflict) | `/formularios/modelos` | `templates.md` | App, List | yes (360 px) |
| Construtor (the builder) | `/formularios/modelos/{id}/editar` | `builder.md`, `builder-properties.md`, `builder-header-logo.md` | App, full width workbench | **desktop-first**; usable from 360 px with tabs |
| Preencher (fill and issue; also the duplicate) | `/formularios/modelos/{id}/preencher` (`?duplicar={issued_id}`) | `fill.md` | App, two panes | yes, designed at 360 px |
| Formulários emitidos (list) | `/formularios/emitidos` | `issued-forms.md` | App, List | yes |
| Uma ficha emitida | `/formularios/emitidos/{id}` | `issued-form.md` | App, Detail | yes |
| Logotipo da companhia (a section of Dados da companhia) | `/companhia#logotipo` | `../party/company-logo.md` | App, Settings | yes |
| The Ficha de Aplicação recreated (acceptance walkthrough, AC-45) | none | `ficha-aplicacao-walkthrough.md` | | |
| Every new text, with its source | none | `texts.md` | | |

The words: **modelo** (the template the office builds), **ficha** or **formulário** (what is filled and printed; the spec says both, the screens say "ficha" for one sheet, "formulário" for the area and the list: "Formulários emitidos"), **bloco**, **campo**, **rascunho**, **publicar**, **emitir**, **reimprimir**, **duplicar**, **arquivar**. "Template", "versionar", "renderizar", "PDF gerado" never appear (the file is "PDF").

## Navigation (a request to `navigation.md`)

A new group **Fichas e formulários** (both company kinds), icon `Printer`, placed **after Tarefas and before Equipe** (the office's daily paper work sits with the daily work; the registries stay last).

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Fichas e formulários | Modelos | `/formularios/modelos` | `LayoutTemplate` | any of `printable_form:read`, `printable_form_template:manage` (owners: both) |
| Fichas e formulários | Formulários emitidos | `/formularios/emitidos` | `FileCheck2` | `printable_form:read` |

`/formularios/modelos/{id}/editar` and `.../preencher` are not menu entries; "Modelos" stays the active item (`alsoActiveFor`). `/formularios/emitidos/{id}` keeps "Formulários emitidos" active. The breadcrumb of the builder and of the fill page is "Fichas e formulários / Modelos / {nome}" (3.5; the group is not a page, so the first crumb is plain text and not a link; below 640 px the single ghost link goes to "Modelos").

## Permissions in the interface (section 8)

| Permission | What the screens show |
|---|---|
| `printable_form_template:manage` | the builder; "Novo modelo", "Editar", "Copiar modelo", "Renomear modelo", "Arquivar", "Reativar", "Descartar rascunho", "Excluir modelo"; the whole list of templates (all statuses); the logo picker. Includes reading templates and drafts |
| `printable_form:issue` | "Preencher", "Duplicar"; the fill preview, the options of system lists, "Emitir" |
| `printable_form:read` | the list of published templates, "Imprimir em branco", "Formulários emitidos", an issued form, "Reimprimir", "Baixar PDF" |
| none of the three | the menu group is not drawn; a direct link shows `ForbiddenState` |
| owner or `company:update` | sets the company logo (`../party/company-logo.md`); `printable_form_template:manage` alone does not |

A member with `printable_form:issue` and neither `read` nor `manage` cannot list the templates (the API answers 403): the page shows `ForbiddenState`. The permissions matrix should therefore tick "Ver" when "Preencher e emitir" is ticked (Q-D4). An integration key never holds these permissions, and the assistant never reaches them: nothing in these screens is offered to a key or to the assistant.

## Where the work happens: the flows

```mermaid
flowchart LR
  L[Modelos] -->|Novo modelo| N[Dialog: nome]
  N --> B[Construtor: rascunho]
  B -->|Publicar| P[Modelo publicado v1]
  P -->|Preencher| F[Preencher]
  F -->|Emitir| D[Ficha emitida: Imprimir]
  D -->|Duplicar| F
  D -->|Reimprimir| D
  P -->|Editar| B2[Construtor: rascunho v2]
  B2 -->|Publicar| P2[Modelo publicado v2]
  I[Formulários emitidos] --> D
  L -->|Imprimir em branco| PDF[(PDF em branco)]
```

Every shared rule below is used by two or more of these specs.

## Rules shared by the specs

### 1. The page preview (A4)

The page the engine draws is shown as an image: the API answers `{ svg }`; the screen turns it into a `Blob` (`image/svg+xml`), makes a `blob:` URL, and shows it **only as an `<img>`** (ADR D8; no `innerHTML`, no `<object>`, no `<iframe>`, never inline `<svg>`). The previous URL is revoked when the next one is shown. CSP: `img-src blob:` (already needed by the photos, 6.18).

- **`PagePreview`** (shared, new): props `svg`, `alt`, `status` (`loading`, `updating`, `stale`, `error`), `zoom` (`fit`, `100`, `150`), `overlays` (`[{ id, topMm, bottomMm, kind: 'selected' | 'warning' }]`), `onSelectBlock`, `notice` (a line over the page). The page is white (`bg-white`) with a `border` and no radius, **white in the dark theme too** (it is paper, as 6.23 says of the print), centered on `bg-muted`. The aspect ratio is fixed at 210 × 297, so no layout shift when the image arrives. A skeleton with the same ratio shows on the first load.
- **Zoom** is a `ToggleGroup` (single) "Ajustar à largura", "100%", "150%" (labels "Ajustar", "100%", "150%"; names "Zoom da página: ajustar à largura" and so on). "Ajustar" scales the page to the pane; at 360 px the 6.5 pt captions are about 3 px, so on a phone the page opens at 100% in a container that scrolls on both axes with a visible scrollbar (the exception 6.1 allows to a wide table) and a "Ampliar" tap target that opens the page full screen in a `Dialog`. The zoom is kept in `localStorage`, not in the URL.
- **Overlays** (builder only): transparent boxes positioned by `top_mm` and `bottom_mm` of `blocks[]` (percent of 297 mm). They select a block on click (mouse and touch convenience: they have `tabindex="-1"` and `aria-hidden`; the block list is the keyboard and screen reader path). The selected block gets a 2 px `ring` outline; the first block that does not fit gets a `warning` band with the word "Não cabe" inside it, and the part of the page past the A4 height is not drawn (the engine never spills a second page). Overlays are drawn only while the preview matches the last edit (`status` not `updating` or `stale`), since the positions come from that image.
- **`alt`** is short and says what it is: "Prévia da página do modelo {nome}, em branco" (builder), "Prévia da ficha com o que você preencheu" (fill). The same information is available as text in the block list and the form, so no information lives only in the image.
- **States:** `loading` (first), `updating` (the old image at `opacity-60`, `aria-busy="true"` on the pane; a small "Atualizando a prévia…" line with `Spinner`), `stale` (an edit is waiting for the debounce), `error`. An update that fails keeps the last image at `opacity-60` and a `notice` explains why (section 3 below).
- **Debounce:** the builder updates the preview about **400 ms** after the last change (AC-21); the fill screen **600 ms** (the 120 previews per 10 minutes are shared by the two screens, so typing in 30 fields must not spend them: the fill screen also skips a call when the values did not change, and sends none while a request of the same screen is running; it sends the latest values when that one ends). One request at a time per screen (the API allows one per user).

### 2. Printing and downloading a PDF (the exception to 6.23)

6.23 says the app generates no PDF and prints the page with `window.print()`. These forms are a deliberate exception: the PDF is made by the server, stored, and **served unchanged** (D-3). So "Imprimir" never calls `window.print()` on the page:

- **`usePdfFile`** (shared, new) fetches the PDF through the API client (the routes need the session and `X-Company-Id`, 6.18 first case), makes a `blob:` URL, and either **prints** it or **saves** it, and revokes the URL afterwards.
  - **Imprimir** (desktop, `pointer: fine`): the blob is loaded into a hidden `iframe` (same origin, `blob:`) and `contentWindow.print()` is called. If the browser blocks it, the screen falls back to opening the blob in a new tab and says so.
  - **Imprimir** (phones and tablets, `pointer: coarse`): the blob opens in a new tab, where the phone's own viewer has Print and Share. Printing from a hidden iframe is not reliable on iOS.
  - **Baixar PDF**: saves the blob with the name of `Content-Disposition` (`ficha-de-aplicacao-0001.pdf`; the blank one `ficha-de-aplicacao-em-branco.pdf`). The button shows `Spinner` + "Baixando…" and a polite status "Arquivo baixado." says the end (6.18).
  - **Reimprimir** is "Imprimir" on an issued form; the PDF is the stored one, so the paper is the same as the first print.
- Pending text of the print button: "Preparando…". A failure is a toast with the API's message, or "Não foi possível abrir o PDF. Baixe o arquivo e imprima por ele." when the browser blocked the print and the new tab.
- The line of help beside "Imprimir" on desktop is 6.23's: "Na janela de impressão, escolha papel A4 e tamanho real (100%)." (A fixed-size PDF printed "ajustar à página" shifts the forms.) Request: the line is added to 6.23 for stored PDFs.
- CSP needs `frame-src blob:` for the hidden iframe (new line in `next.config`).

### 3. Messages of the previews, the same on the two screens

| Answer | What the screen does |
|---|---|
| 200 | shows the page |
| 422 `invalid` (a limit or a safety rule, hard) | keeps the last page at `opacity-60`, `notice` "Corrija os campos marcados para atualizar a prévia." and puts each message on its field (`details[].path`) |
| 422 `template_archived` | fill: the screen becomes read-only with the `Alert` of the API's message (see `fill.md`) |
| 429 `too_many_requests` | keeps the last page, `notice` "Muitas tentativas. Tente novamente mais tarde." (the API's message); the form stays editable; the next change tries again after 30 seconds |
| 503 `render_busy` | keeps the last page, `notice` "O sistema está ocupado. Tente de novo em instantes."; retries once after 3 seconds, then waits for the next change; a ghost button "Atualizar a prévia" is always there |
| network error | keeps the last page, `notice` "Sem conexão com o servidor. Confira a internet e tente de novo." with "Atualizar a prévia" |
| 413 | the API's "O pedido é grande demais." in the `notice` |

The `notice` is a line **above** the page (not over it), `role="status"` for 429 and 503 and `role="alert"` for 422 and the network, with an icon. It is never color alone.

### 4. Required in a template's fields: the inverse of 6.3

6.3 marks the optional field "(opcional)". On a ficha **most fields are optional** and "Obrigatório para emitir" is the exception (D-22), so marking the optional ones would put "(opcional)" on 30 labels. The fill screen therefore marks the **required** ones, with " (obrigatório)" in `text-muted-foreground` at the end of the label, and nothing on the others. Request to 6.3: a "form generated from a definition" exception. Required messages ("Preencha {rótulo}.") show on a field only after it was touched or after "Emitir" was tried, so a new form is not a page of red.

### 5. Autosave of a draft (a new pattern)

The builder saves as the member edits. **`SaveStatus`** (shared, new) is a text in the toolbar: "Salvando…" (with `Spinner`), "Salvo às 14:32" (with `Check`), "Não salvo" (with `TriangleAlert`; a retry runs in 5, 15, and 45 seconds, and the button "Tentar de novo" does it now), "Salvo no navegador" is **not** a state (nothing is kept in the browser: the values are personal data). The status is plain text (not a live region) except the failure, which is `role="alert"` once. See `builder.md` for the sequence and the conflict.

### 6. The company logo is previewed, never shown from the template

The company logo is read at render (D-32). The screens show the **image the engine drew** and, for the company's own settings, `GET /company/logo`. They never composite the logo themselves.

### 7. Numbers and units on the screen

- Fill screen inputs and the read-only detail follow 7.2 and 7.14: decimal comma, `tabular-nums`, the unit always after the number, right-aligned in a table. The value held in the form is the **decimal string with a dot** the API takes, built with string math (never a float), as `DecimalInput` and the decimal mode of `QuantityInput` already do. `QuantityInput base="decimal"` with the `units` of the field (`ml`, `L`, `g`, `kg`, `un`) is the control of "Número com medida"; `DecimalInput` with a suffix is the "Número"; no new numeric component is needed.
- A computed value is the API's text (`computed[...].text`, "1,125 L"): the screen never converts units itself (AC-35 is the server's; the client duplicates nothing).

### 8. Dark theme

The forms' pages (the preview, the stored PDFs) are paper and stay white. Everything around them follows the theme. The badges and notices use the semantic tokens of 2.1; no color is invented for this module.

## Applied to the design system (2026-11-27)

The requests below were written into the design system in the same change as this reconciliation; the section keeps the list so the specs can be traced to it.

| File | What was added |
|---|---|
| `system/navigation.md` | the group "Fichas e formulários" (after Tarefas, before Equipe), its two entries, the icon `Printer` |
| `system/screen-index.md` | the seven screens, the URL parameters |
| `system/components.md` | 5.2 rows for the shared components below; the `features/printable_forms` line |
| `system/patterns-badges.md` | 6.9 "Form templates" |
| `system/patterns-print.md` | 6.23 "The exception: a PDF the server made and stored" |
| `system/patterns-forms.md` | 6.3 two bullets: the required marker of a generated form, and the draft saved as it is edited |
| `system/patterns-states.md` | 6.8 the `notice` line above a preview |
| `system/patterns-permissions-matrix.md` | 6.10 the two resources and their own action names |
| `system/voice-tone.md` | the glossary row |
| `system/accessibility.md` | the accessible names of the new controls |
| `screens/party/company-settings.md` | the section "Logotipo da companhia" and `company:update` covering the logo |
| `design-system.md` | the badges row |

Still for `frontend-dev`: the CSP lines (`frame-src blob:`, and `img-src blob:` which exists) in `next.config`.

## Requests to the design system and to the team (the detail, already applied above)

### Shared components (new, `components/shared`)

| Name | Does | Used by |
|---|---|---|
| `PagePreview` | the A4 image from a `blob:` URL, zoom, block overlays, states, the `notice` line (rule 1) | `builder.md`, `fill.md` |
| `usePdfFile` + `PdfActions` | fetch a PDF, print it, save it (rule 2) and the three buttons "Imprimir", "Baixar PDF", with pending texts | `fill.md`, `issued-form.md`, `issued-forms.md`, `templates.md` ("Imprimir em branco") |
| `SaveStatus` | the autosave line (rule 5) | `builder.md` |
| `ImageFileField` | the single `FileInput` of 6.17 plus the local check of type, size, and dimensions and a thumbnail of the chosen image before sending; messages are AC-46's | `../party/company-logo.md`, `builder-header-logo.md` |
| `TimeInput`, `TimeRangeInput` | `TimeInput` is the masked `00:00` input that 7.5 describes inside `DateInput`, on its own ("Hora inválida. Use hh:mm."); `TimeRangeInput` is "das [__:__] às [__:__]" with two of them (each side optional) | `fill.md` |
| `OptionsCombobox` | a combobox of a list the server searches (`Popover` + `Command`, 20 results, debounce 300 ms), with an optional last row "Usar “{texto}” sem cadastro" when free text is allowed; value `{ id \| null, label }` | `fill.md` (system lists) |
| `SymbolMenu` (optional, Q-D6) | a small "Inserir símbolo" button beside a text field that lists `·`, `×`, `°`, `–`, `±`, `≤`, `≥`, `%` and inserts at the cursor; the reference form needs `·`, `×`, and `°`, which a Brazilian keyboard does not type | `builder-properties.md` (subtitle, side note, static note) |
| `ReorderableRows` | the rows that move with "Subir" and "Descer" and remove (6.21's accessible names and polite statuses, written once): the options of a list, the signature lines, the columns of a table | `builder-properties.md` |

### Local to `features/printable_forms`

`TemplatesTable`, `TemplateStatusBadge`, `NewTemplateDialog`, `CopyTemplateDialog`, `RenameTemplateDialog`, `ReactivateConflictDialog`, `BuilderShell`, `BlockList`, `BlockListItem`, `AddBlockMenu`, `PropertiesPanel` and one editor per block kind (`HeaderProps`, `FieldRowProps`, `SectionTitleProps`, `StaticNoteProps`, `TableProps`, `TextBoxProps`, `SignaturesProps`) and per field type (`FieldTypeSettings`), `ComputedColumnEditor`, `LogoChoice`, `LogoPickerDialog`, `PublishDialog`, `PublishProblems`, `FillForm` and one renderer per block kind, `FillField` (one per field type), `FillTable`, `ComputedCell`, `DuplicateNotices`, `IssuedFilters`, `IssuedValues` (the read-only rendering of values by the version's definition), `IssuedResultAlert`.

### Design system, new rows and sections

- **navigation.md:** the group and two entries above; the order after Tarefas.
- **screen-index.md:** the seven screens above.
- **components.md 5.2:** the shared components above; 5.1 row "A4 page image from the server" -> `PagePreview`.
- **patterns-badges.md 6.9, "Form templates":** `Rascunho` (`outline`, `Pencil`), `Publicado` (`success`, `CheckCircle2`), `Rascunho da v{n}` (`info`, `Pencil`; a published template with a new draft), `Arquivado` (`secondary`, `Archive`). "Duplicado da Nº {n}" is a plain `outline` text link, not a status.
- **patterns-print.md 6.23:** the exception of rule 2 (a stored PDF, not `window.print()`), and the line of help.
- **patterns-forms.md 6.3:** rule 4 (mark the required, for a form generated from a definition) and the dirty-form guard applies to the fill screen.
- **patterns-states.md:** the `notice` line of rule 3 (a message above a preview that kept the last image).
- **patterns-permissions-matrix.md 6.10:** resource labels "Modelos de formulário" (action "Montar e publicar" = `printable_form_template:manage`) and "Formulários" (actions "Preencher e emitir" = `printable_form:issue`, "Ver" = `printable_form:read`); "Preencher e emitir" ticks "Ver"; **hidden from the integration keys' matrix** (the API refuses them).
- **voice-tone.md glossary:** modelo, ficha, formulário, bloco, campo, rascunho, publicar, emitir, reimprimir, duplicar, "Imprimir em branco", logotipo, "Obrigatório para emitir". "Template" and "layout" are not used.
- **accessibility.md, accessible names:** the table in each spec's "Accessibility" (builder and fill), to be merged.
- **screens/party/company-settings.md:** the new section "Logotipo da companhia" (`../party/company-logo.md`) between "Dados" and "Fazendas vinculadas"; its Actions table gets a pointer, and `company:update` now covers the logo.
- **next.config CSP:** `img-src blob:` (exists), **`frame-src blob:`** (new).
- **Tokens:** none new. The paper stays white in the dark theme through a `PagePreview` wrapper (`bg-white`, `text-black`, rule 8), not a token.

### Backend requests: answered (ADR 0035 Amendment 1)

All five requests of the first version of these specs were answered and are folded into the screens: the 409 `template_name_in_use` carries `error.conflicting_template_id` (`templates.md`); `FillPreview.computed` is keyed by value path with `{ amount, unit, text }` (`fill.md`); the templates list is ordered by name; half-built drafts are saved and only "Publicar" refuses them (`builder-properties.md`); the path grammar is the amendment's (`builder-properties.md`, "Paths"). A computed column's units are read-only, copied from the source (`builder-properties.md`). The `render_busy` text is the spec's.

## Acceptance criteria covered by the whole feature

AC-1 to AC-14 (`templates.md`, `builder.md`, `builder-properties.md`), AC-15 to AC-22 (`builder-properties.md`, `builder.md`), AC-23 to AC-30 (`fill.md`), AC-31 to AC-34 (`issued-form.md`, `issued-forms.md`), AC-35 to AC-38 (`fill.md`), AC-39 (`builder-header-logo.md`), AC-46 and AC-47 (`../party/company-logo.md`), AC-48, AC-49 (`fill.md`), AC-50 (`templates.md`), AC-45 (`ficha-aplicacao-walkthrough.md`). AC-40 to AC-44 are backend and export rules with no screen; the screens only never show a personal value in a toast, a URL, or a title.

## Open design questions

The spec has no open question (v5). These are the designer's, where the docs are silent. Each is specified in the screens **with the recommended option**, so `frontend-dev` can build on it and a different answer is a small change.

| # | Question | Options | Recommendation | Where |
|---|---|---|---|---|
| Q-D1 | The builder on a phone | (a) editable, with a dismissible notice that it is more comfortable on a computer; (b) read-only on a phone | (a): the farm manager may need a quick fix in the field | `builder.md` Responsive |
| Q-D2 | An archived template in the builder | (a) read-only, "Este modelo está arquivado. Reative-o para editar."; (b) editable | (a): AC-30 blocks filling an archived template, so editing it has no use until it is reactivated | `builder.md` States, `builder-properties.md` |
| Q-D3 | The print button's word | (a) "Imprimir" right after issuing and "Reimprimir" on every later visit and in the list (the spec's two words); (b) "Imprimir" everywhere | (a): the spec uses both words for the same file | `issued-form.md` |
| Q-D4 | A member who fills (`issue`) without `read` | (a) the matrix ticks "Ver" when "Preencher e emitir" is ticked; (b) the API lets `issue` list the published templates | (a): no backend change; (b) is a decision for the PO and the architect | `index.md` Permissions |
| Q-D5 | The issued form's page | (a) values only, the PDF opens with "Imprimir" and "Baixar PDF"; (b) the PDF's page inline | (a): the page for the screen is the `blob:` SVG of a preview, and an issued form has none; the stored PDF is the proof | `issued-form.md` |
| Q-D6 | `SymbolMenu`, "Inserir símbolo" | (a) build it (`·`, `×`, `°`, `–`, `±`, `≤`, `≥`, `%`); (b) no menu, the user pastes | (a): the reference form needs `·`, `×` and `°`, and the Brazilian keyboard has none of the three | `index.md` Shared, `ficha-aplicacao-walkthrough.md` |
| Q-D7 | The characters of a template's name | (a) the new, copy and rename dialogs show whatever 422 the API sends on `name`, with no rule of their own; (b) the API applies AC-23's character rule to the name too | (b), as a PO or architect confirmation: the title starts equal to the name (AC-1) and an emoji there would be refused at the header; the dialogs work either way | `templates.md` |
