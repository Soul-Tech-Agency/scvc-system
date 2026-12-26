# Printable forms (#87): index, routes, shared rules, and requests

Feature spec: `docs/product/features/printable-forms.md` v5 (50 AC, D-1 to D-35). ADR: `docs/adr/0035-printable-forms.md` rev 7 and `docs/adr/0035-printable-forms.openapi.yaml`. Status of these specs: **designed 2026-11-26, provisional until the user approves the texts in `texts.md` and answers the questions in the report**. No design-system file was edited: what the system needs is listed in "Requests" below.

**v6, slice 1 (2026-12-21): documents with variables.** Feature spec v6 (`printable-forms.md`: AC-51 to AC-72, M-1 to M-24; slice 1 is the documents). Designed 2026-12-21 under the user's delegation ("eu vou dormir, não dependa de mim"); every choice the spec left open is listed in "Decided by the designer" below, for the user's review. The block builder (v5, fichas) is slice 3: its screens below stay as written and are built later. ADR 0035 Amendment 2 settled every technical name (A2.14, A2.15): see "Alignment with ADR 0035 Amendment 2".

Language: this file is in English; every text the user reads is in pt-BR and is written exactly as shown.

## Screens

| Screen | Route | Spec | Layout | Phone |
|---|---|---|---|---|
| Modelos (list, with the dialogs New, Copy, Rename, Archive, Delete, Discard, and the reactivate conflict) | `/formularios/modelos` | `templates.md` | App, List | yes (360 px) |
| Construtor (the builder) | `/formularios/modelos/{id}/editar` | `builder.md`, `builder-properties.md`, `builder-header-logo.md` | App, full width workbench | **desktop-first**; usable from 360 px with tabs |
| Preencher (fill and issue; also the duplicate) | `/formularios/modelos/{id}/preencher` (`?duplicar={issued_id}`) | `fill.md` | App, two panes | yes, designed at 360 px |
| Formulários emitidos (list) | `/formularios/emitidos` | `issued-forms.md` | App, List | yes |
| Uma ficha emitida | `/formularios/emitidos/{id}` | `issued-form.md` | App, Detail | yes |
| **v6 slice 1** Modelos: the kind, the column and filter "Tipo" | `/formularios/modelos` | `templates.md` ("Documents (v6, slice 1)") | App, List | yes |
| **v6 slice 1** Editor de documento (text, toolbar, pages, publish) | `/formularios/modelos/{id}/editar` (a Documento) | `document-editor.md` | App, full width workbench | desktop-first; tabs from 360 px |
| **v6 slice 1** Variables, chips, "Dados do documento", "Campos livres", "Assinaturas" | the same screen | `document-editor-panel.md` | the panel of the editor | tabs from 360 px |
| **v6 slice 1** Emitir documento | `/formularios/modelos/{id}/emitir` (`?contrato=`, `?parceiro=`) | `document-issue.md` | App, two panes | yes, designed at 360 px |
| **v6 slice 1** Um documento emitido | `/formularios/emitidos/{id}` (a document) | `issued-document.md` | App, Detail | yes |
| **v6 slice 1** Formulários emitidos with "Tipo" and "Dados" | `/formularios/emitidos` | `issued-forms.md` ("Documents (v6, slice 1)") | App, List | yes |
| **v6 slice 1** Imprimir contrato and "Qual modelo?" | `/comercial/contratos/{id}` | `../finance/contract-print.md` (and a row in `../finance/contract.md`) | the contract's header | yes |
| **Designed documents** Editor on the A4 page: layout, header, footer, states | `/formularios/modelos/{id}/editar` (a Documento) | `designed-editor.md` | App, full width workbench | desktop-first; the page fits the width |
| **Designed documents** The style panel | the same screen | `designed-editor-style.md` | the panel "Estilo" | in a `Sheet` |
| **Designed documents** Tables and images | the same screen | `designed-editor-blocks.md` | blocks of the page | see the file |
| **Designed documents** Asking Claude, and the page that receives an image | see the file | `designed-editor-claude.md` | see the file | yes |
| Logotipo da companhia (a section of Dados da companhia) | `/companhia#logotipo` | `../party/company-logo.md` | App, Settings | yes |
| The Ficha de Aplicação recreated (acceptance walkthrough, AC-45) | none | `ficha-aplicacao-walkthrough.md` | | |
| Every new text, with its source | none | `texts.md` | | |

The words of the documents (v6): **documento** (a template of kind Documento, and what is issued from it), **variável** (a piece of data the system fills, shown as a chip), **campo livre** (a field typed at issue), **dados do documento** (the data source: a partner or a contract), **Emitir documento** (not "Preencher", which stays for fichas), **em branco no cadastro**. "Template", "placeholder", "merge field", "tag" and "token" never appear.

The words: **modelo** (the template the office builds), **ficha** or **formulário** (what is filled and printed; the spec says both, the screens say "ficha" for one sheet, "formulário" for the area and the list: "Formulários emitidos"), **bloco**, **campo**, **rascunho**, **publicar**, **emitir**, **reimprimir**, **duplicar**, **arquivar**. "Template", "versionar", "renderizar", "PDF gerado" never appear (the file is "PDF").

## Navigation (a request to `navigation.md`)

A new group **Fichas e formulários** (both company kinds), icon `Printer`, placed **after Tarefas and before Equipe** (the office's daily paper work sits with the daily work; the registries stay last).

| Group | Label | Route | Icon | Visible when |
|---|---|---|---|---|
| Fichas e formulários | Modelos | `/formularios/modelos` | `LayoutTemplate` | any of `printable_form:read`, `printable_form:issue`, `printable_form_template:manage` (owners: both) |
| Fichas e formulários | Formulários emitidos | `/formularios/emitidos` | `FileCheck2` | `printable_form:read` or `printable_form:issue` (owners: both) |

`/formularios/modelos/{id}/editar` and `.../preencher` are not menu entries; "Modelos" stays the active item (`alsoActiveFor`). `/formularios/emitidos/{id}` keeps "Formulários emitidos" active. The breadcrumb of the builder and of the fill page is "Fichas e formulários / Modelos / {nome}" (3.5; the group is not a page, so the first crumb is plain text and not a link; below 640 px the single ghost link goes to "Modelos").

## Permissions in the interface (section 8)

| Permission | What the screens show |
|---|---|
| `printable_form_template:manage` | the builder; "Novo modelo", "Editar", "Copiar modelo", "Renomear modelo", "Arquivar", "Reativar", "Descartar rascunho", "Excluir modelo"; the whole list of templates (all statuses); the logo picker. Includes reading templates and drafts |
| `printable_form:issue` | "Preencher", "Duplicar"; the fill preview, the options of system lists, "Emitir"; **and, only for what the member issued himself** (decision of 2026-12-22), "Formulários emitidos", the issued form or document, "Reimprimir" and "Baixar PDF" (see "Issue without read" below) |
| `printable_form:read` | the list of published templates, "Imprimir em branco", "Formulários emitidos" (all of them, whoever issued), an issued form, "Reimprimir", "Baixar PDF" |
| none of the three | the menu group is not drawn; a direct link shows `ForbiddenState` |
| **v6** `printable_form:issue` + `partner:read` | "Emitir documento" of a document with "Um parceiro": the partner picker, the pages, "Emitir" |
| **v6** `printable_form:issue` + `contract:read` | the same with a contract source; **"Imprimir contrato"** on the contract's page |
| **v6** `printable_form:issue` without the record permission | the template is listed; "Emitir documento" opens and shows "Você não tem permissão para ver {contratos\|parceiros}." with no form and no "Emitir" (`document-issue.md`) |
| **v6** `printable_form:read` | the issued list and an issued document with its values and its PDF; nothing more is needed to read what was printed (AC-67) |
| **v6** `printable_form_template:manage` | the document editor and its preview, which shows names in brackets and reads **no** partner or contract |
| owner or `company:update` | sets the company logo (`../party/company-logo.md`); `printable_form_template:manage` alone does not |

A member with `printable_form:issue` and neither `read` nor `manage` **can** list the templates (`GET /printable-forms/templates` allows manage for all, issue or read for the usable ones; versions, limits and catalog allow manage, issue or read): "Modelos" lists the usable (published) templates with no manage actions. There is **no "issue implies read"**: the permissions matrix does not tick "Ver" by itself when "Preencher e emitir" is ticked (decision of 2026-12-22, which replaces Question 6 of the report). An integration key never holds these permissions, and the assistant never reaches them: nothing in these screens is offered to a key or to the assistant.

### Issue without read (decision of 2026-12-22)

A member with `printable_form:issue` and without `printable_form:read` ("Ver") sees "Formulários emitidos", the issued form or document and "Reimprimir"/"Baixar PDF" **only for what he issued himself**. Members with "Ver" see all. The API does the filtering; the screens only adapt:

- **Menu:** "Formulários emitidos" and "Modelos" are both drawn ("Modelos" lists the usable templates, no manage actions).
- **List:** the same screen. Under the count a one-line hint, `text-sm text-muted-foreground`, **only for this member**: "Somente os que você emitiu." (without it a short list looks like lost data; members with "Ver" never see it). The filter "Modelo" is drawn as for everyone (it lists the usable templates); search, Nº and Período stay. "Emitido por" stays (always his own name). Empty, nothing yet: the screen's own state is kept, with "Ver modelos".
- **A colleague's document** (a direct link, a bookmark): the API answers 404 and the screen shows the existing not-found state, "Este documento não existe mais." (a ficha: "Esta ficha não existe mais."), with "Voltar para Formulários emitidos". It never says it exists or that it belongs to someone else.
- **Right after issuing** (`?emitida=1`): works as for everyone, as the member issued it.
- **Permissions screen:** the description of "Preencher e emitir" is **"Emitir fichas e documentos e ver só os que você emitiu"** (final; it replaces the interim "Emitir documentos e ver os que você emitiu", which left the fichas out); the description of "Ver" is "Ver todos os formulários emitidos". The permissions screen is not specified in `frontend/docs/design/`, so these texts live only here.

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

The flow of a **document** (v6, slice 1):

```mermaid
flowchart LR
  L[Modelos] -->|Novo modelo: Documento| N[Dialog: nome]
  N --> E[Editor de documento: rascunho]
  E -->|Publicar| P[Modelo publicado v1]
  P -->|Emitir documento| I[Emitir documento: registro, campos, páginas]
  C[Contrato] -->|Imprimir contrato| Q{Quantos modelos?}
  Q -->|um| I
  Q -->|vários| W[Qual modelo?] --> I
  I -->|Emitir| D[Documento emitido: Imprimir]
  D -->|Reimprimir| D
  X[Formulários emitidos] --> D
  P -->|Editar| E2[Editor: rascunho v2]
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
| 503 `render_busy` | keeps the last page, `notice` "O sistema está ocupado. Tente de novo em instantes." with the ghost button "Atualizar a prévia"; retries once after 3 seconds, then waits for the next change or the click |
| network error | keeps the last page, `notice` "Sem conexão com o servidor. Confira a internet e tente de novo." with "Atualizar a prévia" |
| 413 | the API's "O pedido é grande demais." in the `notice` |

**"Atualizar a prévia" is not a permanent button** (decision of 2026-12-23, less noise): it is drawn **inside the `notice` line, only while a `notice` is shown** (422, 429, 503, network, 413), and leaves with it. With no notice the preview updates by itself and there is nothing to retry. The one in "Em branco no cadastro" (`document-issue.md`) is that alert's own.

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

## Requests to the design system and to the team

Nothing below was edited; `frontend-dev` and the design-system owner decide where each lands.

### Shared components (new, `components/shared`)

| Name | Does | Used by |
|---|---|---|
| `PagePreview` | the A4 image from a `blob:` URL, zoom, block overlays, states, the `notice` line (rule 1) | `builder.md`, `fill.md` |
| `usePdfFile` + `PdfActions` | fetch a PDF, print it, save it (rule 2) and the three buttons "Imprimir", "Baixar PDF", with pending texts | `fill.md`, `issued-form.md`, `issued-forms.md`, `templates.md` ("Imprimir em branco") |
| `SaveStatus` | the autosave line (rule 5) | `builder.md` |
| `ImageFileField` | the single `FileInput` of 6.17 plus the local check of type, size, and dimensions and a thumbnail of the chosen image before sending; messages are AC-46's | `../party/company-logo.md`, `builder-header-logo.md` |
| `TimeInput`, `TimeRangeInput` | `TimeInput` is the masked `00:00` input that 7.5 describes inside `DateInput`, on its own ("Hora inválida. Use hh:mm."); `TimeRangeInput` is "das [__:__] às [__:__]" with two of them (each side optional) | `fill.md` |
| `OptionsCombobox` | a combobox of a list the server searches (`Popover` + `Command`, 20 results, debounce 300 ms), with an optional last row "Usar “{texto}” sem cadastro" when free text is allowed; value `{ id \| null, label }` | `fill.md` (system lists) |
| `SymbolMenu` (optional, question 9 of the report) | a small "Inserir símbolo" button beside a text field that lists `·`, `×`, `°`, `–`, `±`, `≤`, `≥`, `%` and inserts at the cursor; the reference form needs `·`, `×`, and `°`, which a Brazilian keyboard does not type | `builder-properties.md` (subtitle, side note, static note) |
| `ReorderableRows` | the rows that move with "Subir" and "Descer" and remove (6.21's accessible names and polite statuses, written once): the options of a list, the signature lines, the columns of a table | `builder-properties.md` |

### New for documents (v6, slice 1)

| Name | Where | Does | Used by |
|---|---|---|---|
| `PagesPreview` | `components/shared`, over `PagePreview` | the pages one under the other, each a `figure` with the caption "Página {n} de {total}", the page count line, the 10-page stop (an A4-shaped box and no drawing after it), the same states and `notice` of rules 1 and 3, lazy loading after the first page | `document-editor.md`, `document-issue.md` |
| `EditorToolbar` | `features/printable_forms` (Radix `Toolbar`: roving tabindex) | the closed formatting set | `document-editor.md` |
| `DocumentEditor` | `features/printable_forms` | the rich-text editor on a **closed schema** with the variable chip as an inline atom, paste cleaning, and the counters | `document-editor.md` |
| `VariablePicker`, `VariableChip`, `InlineVariableField` | `features/printable_forms` | the picker (`Popover` + `Command`; bottom `Sheet` on phones), the chip, the one-line field with chips for signature labels | `document-editor-panel.md` |
| `DataSourcePanel`, `FreeFieldsPanel`, `FreeFieldDialog`, `SignaturesPanel` | `features/printable_forms` | the panel "Dados e campos" | `document-editor-panel.md` |
| `DocumentContractCombobox` | `features/printable_forms` (or `ContractSelect`, 6.12, if it can show the row) | the contract picker, 20 per page, searched by number or partner | `document-issue.md` |
| `MissingDataAlert` | `features/printable_forms` | "Em branco no cadastro" with the list and the actions | `document-issue.md` |
| `PrintContractButton`, `ChooseTemplateDialog` ("Qual modelo?") | `features/finance` (the contract's page imports a hook from `printable_forms` through its public entry, never its internals) | the button, the dialog | `../finance/contract-print.md` |

Shared and existing components reused as they are: `PagePreview`, `usePdfFile` and `PdfActions`, `SaveStatus`, `PublishProblems` (now for both kinds), `ReorderableRows`, `PartnerCombobox`, `DecimalInput`, `MoneyInput`, `DateInput`, `TemplateStatusBadge`.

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
- **patterns-permissions-matrix.md 6.10:** resource labels "Modelos de formulário" (action "Montar e publicar" = `printable_form_template:manage`) and "Formulários" (actions "Preencher e emitir" = `printable_form:issue`, "Ver" = `printable_form:read`); "Preencher e emitir" does not tick "Ver" (decision of 2026-12-22); the hint line under "Formulários" (M-26): "Ver modelos e formulários emitidos, inclusive os dados de parceiros e os valores de contratos impressos neles. Ver: todos os formulários emitidos. Preencher e emitir: só os que você emitiu."; **hidden from the integration keys' matrix** (the API refuses them).
- **voice-tone.md glossary:** modelo, ficha, formulário, bloco, campo, rascunho, publicar, emitir, reimprimir, duplicar, "Imprimir em branco", logotipo, "Obrigatório para emitir". "Template" and "layout" are not used.
- **accessibility.md, accessible names:** the table in each spec's "Accessibility" (builder and fill), to be merged.
- **screens/party/company-settings.md:** the new section "Logotipo da companhia" (`../party/company-logo.md`) between "Dados" and "Fazendas vinculadas"; its Actions table gets a pointer, and `company:update` now covers the logo.
- **next.config CSP:** `img-src blob:` (exists), **`frame-src blob:`** (new).
- **Tokens:** none new. The paper stays white in the dark theme through a `PagePreview` wrapper (`bg-white`, `text-black`, rule 8), not a token.

- **patterns-badges.md 6.9, "Form templates":** add the kind badges `Documento` (`outline`, `FileText`) and `Ficha` (`outline`, `ClipboardList`).
- **patterns-pickers.md 6.12:** the contract picker for documents (row "{número} · {parceiro} · {produto} {safra} · {quantidade} sc", 20 per page).
- **patterns-states.md:** the inline "no permission for this record" state (`Empty` with `Lock`, in place of a form), distinct from `ForbiddenState` (a whole page).
- **components.md 5.2:** `PagesPreview`; a note that the rich-text editor is a closed-schema editor used only for documents.
- **screen-index.md:** the six v6 screens above. **navigation.md:** no change (the entries "Modelos" and "Formulários emitidos" serve both kinds; the issue is not a menu entry and keeps "Modelos" active).
- **voice-tone.md glossary:** documento, variável, campo livre, dados do documento, em branco no cadastro, Emitir documento.
- **accessibility.md, accessible names:** the editor's, in `document-editor.md` and `document-editor-panel.md`, "Accessibility".

### Shared changes needed (for one integration task; nothing here edits `src/lib`, `src/components` or `package.json`)

1. **A dependency for the document editor** (`package.json`, `pnpm-lock.yaml`): a rich-text editor library with a restrictable schema, atom inline nodes, and clipboard hooks (a ProseMirror-based one is the natural fit). **The library is not chosen here**: the library documentation could not be consulted while this was written, so `frontend-dev` verifies the library's current API against the requirements of `document-editor.md` ("The text") before adding it, and the license gate applies.
2. **`PagesPreview`** in `src/components/shared`, with `PagePreview` already there.
3. **A hook** exported by `features/printable_forms` for the contract's page (`useUsableDocumentTemplates(kind)`), so `features/finance` never imports its internals.
4. **`next.config`:** nothing new (`img-src blob:` and `frame-src blob:` already requested for the stored PDFs).

### Decided by the designer under the user's delegation of 2026-12-21, for review

Each one is the option most consistent with the design system where the spec left the choice open. The user may reverse any.

| # | Decision | Why |
|---|---|---|
| DD-1 | The column and filter "Tipo" are built in slice 1, and the option "Ficha" and the kind question in "Novo modelo" appear only when `FICHAS_ENABLED` (slice 3) | AC-51 asks for the column and filter; offering a kind that cannot be created is noise |
| DD-2 | Issue route `/formularios/modelos/{id}/emitir`; `/preencher` and `/emitir` redirect to each other by kind | the pt-BR paths of the area; the word "Emitir documento" |
| DD-3 | The toolbar: the style is a `Select` (not three buttons); "Desfazer", "Refazer" and "Atalhos do teclado" are added; Alt+F10 goes to the toolbar; on a phone two rows with the secondary controls in "Mais formatação" | one control for three exclusive styles saves width; undo and keyboard help are standard for an editor and cost nothing in the schema |
| DD-4 | Signature labels and captions may hold any variable, including "Documento › Número do documento" | the spec lists none forbidden |
| DD-5 | The editor's layout: three panes from 1440 px, two with a tabbed right pane from 1024 px, tabs below | `builder.md`'s approach; the text needs width |
| DD-6 | Typing `[` opens the picker on a keyboard device only; on a phone the button "Inserir variável" is the way | a sheet would close the touch keyboard mid-word |
| DD-7 | Changing "Dados do documento" or the role asks no confirmation; the chips that no longer apply are marked at once and counted in an `Alert` with "Ir à primeira" | the text is kept (AC-53), so the change is reversible |
| DD-8 | On the issued list, from 768 to 1279 px "Emitido por" and "Origem" go to a second line under "Modelo" | keeps six columns without sideways scroll |
| DD-9 | "Em branco no cadastro" is an `Alert` `warning` with a list (the spec's sentence kept, read as one string), a button "Atualizar a prévia", and links to the registers; empty free fields are **not** listed | the person can act on it; the free field is the person's own |
| DD-10 | "Imprimir contrato" is an `outline` button after "Editar", kept on closed contracts, hidden (not disabled) when no template exists; "Qual modelo?" is a `Dialog` of links, one tap, no remembered choice | M-13; the contract page is not where templates are taught |
| DD-11 | A free field in the text has "Remover" disabled with the visible reason; the API's message stays as the fallback | design-system rule on disabled controls |
| DD-12 | The issue's pages stay empty until a record is chosen ("Escolha o contrato para ver as páginas."); the pages with more than 10 pages disable "Emitir" with the reason, as the editor disables "Publicar" | no data to show without a record; AC-62 refuses it anyway |
| DD-13 | An issued document shows its values as a list ("Valores impressos") and the PDF through "Imprimir" and "Baixar PDF"; no inline pages | as v5's question 7; the stored PDF is the proof |
| DD-14 | A document's row has no "Imprimir em branco" in slice 1 | AC-74 is slice 2 |
| DD-15 | The issued list and its headers become neutral and masculine: "Emitido em", "Emitido por", "Nenhum formulário emitido" | the list holds documents and fichas |
| DD-16 | The text field of a free field is validated with the same messages as `fill.md` (one vocabulary for both kinds) | same problem, same pattern |

### Alignment with ADR 0035 Amendment 2 (A2.14, A2.15): all resolved

The Architect settled A-1 to A-9; the screens use these names (the `[align]` marks are gone from the specs).

| # | Point | Settled |
|---|---|---|
| A-1 | Routes | `POST /printable-forms/templates` `{ name, kind }` (`kind: form` refused until slice 3); `GET /printable-forms/templates?kind=&data_source=&usable=`; builder preview `POST /printable-forms/templates/document-preview`; **issue preview `POST /printable-forms/templates/{id}/issue-preview`**; issue `POST /printable-forms/issued` with `record_id` and **`free_values`**; contract picker `GET /printable-forms/templates/{id}/contracts` (rows with `quantity_text`) |
| A-2 | Definition names | `data_source`, `partner_role`, free-field `type` as the specs assumed |
| A-3 | Preview answer | `pages[]` of SVG (**at most 10**), `page_count`, `too_long`; the screen draws the 11th page as an A4 placeholder with the warning; the issue preview adds `missing[]` and `invalid[]` |
| A-4 | Error paths | `body.<i>.content.<j>`, `body.<i>.items.<k>.content.<j>`, `free_fields.<id>.<prop>`, `signatures.lines.<i>.label`, `free_values.<id>`; an unprintable character adds `offset` |
| A-5 | Catalog | `GET /printable-forms/document-catalog` (labels, `sample`, sources) |
| A-6 | Templates for an issue-only member | the templates list and get answer `read` or `issue`; `usable=true` |
| A-7 | Issued values | `document_values`: `record { source, id, label }`, `variables { key: { group, label, text } }` (`text: null` = blank), `free_fields { id: { label, type, value, text } }`; the list's "Dados" is `record_label` |
| A-8 | Limits | every document limit is in `GET /printable-forms/limits` under `document` |
| A-9 | Partner search by CPF/CNPJ | yes, `GET /partners?search=` with or without punctuation |

Also adopted: "Adicional por saca" only with "Contrato de compra"; the archived document's text "Este modelo está arquivado. Reative-o para emitir."; "Este documento não existe mais."; a Word table pasted becomes one paragraph per cell; no inline PDF; the free field "Número" from 0 to 100.000.000.000 ("Informe um valor entre 0 e 100.000.000.000."); the 1.000-paragraph limit; a 0-day payment condition prints "A prazo, no dia de cada entrega" / "Por fixação, no dia de cada fixação". The questions 1 to 5 of the first report are answered by these rulings.

### Backend requests: answered (ADR 0035 Amendment 1)

All five requests of the first version of these specs were answered and are folded into the screens: the 409 `template_name_in_use` carries `error.conflicting_template_id` (`templates.md`); `FillPreview.computed` is keyed by value path with `{ amount, unit, text }` (`fill.md`); the templates list is ordered by name; half-built drafts are saved and only "Publicar" refuses them (`builder-properties.md`); the path grammar is the amendment's (`builder-properties.md`, "Paths"). A computed column's units are read-only, copied from the source (`builder-properties.md`). The `render_busy` text is the spec's.

## Acceptance criteria covered by the whole feature

AC-1 to AC-14 (`templates.md`, `builder.md`, `builder-properties.md`), AC-15 to AC-22 (`builder-properties.md`, `builder.md`), AC-23 to AC-30 (`fill.md`), AC-31 to AC-34 (`issued-form.md`, `issued-forms.md`), AC-35 to AC-38 (`fill.md`), AC-39 (`builder-header-logo.md`), AC-46 and AC-47 (`../party/company-logo.md`), AC-48, AC-49 (`fill.md`), AC-50 (`templates.md`), AC-45 (`ficha-aplicacao-walkthrough.md`). **v6 slice 1:** AC-51 (`templates.md`), AC-52 to AC-58 (`document-editor.md`, `document-editor-panel.md`), AC-59 to AC-64 (`document-issue.md`), AC-65 (`../finance/contract-print.md`), AC-66 (`issued-forms.md`, `issued-document.md`), AC-67 (every v6 screen, the no-permission states), AC-71 and AC-72 (run through the editor and the issue), and from v5 as documents use them: AC-1, AC-3 to AC-6, AC-26, AC-28, AC-31, AC-32, AC-34, AC-50. AC-68 to AC-70 are backend, audit and export rules with no screen (the screens never put a variable value, a free field or a partner's name in a toast, a title or a URL). AC-73 to AC-77 (slice 2) are not specified yet. AC-40 to AC-44 are backend and export rules with no screen; the screens only never show a personal value in a toast, a URL, or a title.
