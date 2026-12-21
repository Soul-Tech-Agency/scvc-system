# Preencher (fill a form, see the page, and issue it; also the duplicate)

**Route:** `/formularios/modelos/{id}/preencher` · a duplicate: `/formularios/modelos/{id}/preencher?duplicar={issued_id}` · **Layout:** App, two panes (form and page) · **Users:** the office clerk, the farm manager, the scale operator (any member who fills) · **Permission to open:** `printable_form:issue` (and `printable_form:read` for the template) · **Company kinds:** both · **Designed to work at 360 px** (the form is filled outdoors with a thumb; the page is a second tab there)

Rules: `docs/product/features/printable-forms.md` AC-19, AC-23 to AC-30, AC-35 to AC-38, AC-48, AC-49; ADR 0035 D3, D8, D11, D12 (the issue transaction). Patterns: `index.md` (page preview, PDF, required marker), `design-system.md` 6.3, 6.5, 6.8, 7.2, 7.4, 7.5, 7.14, 10.

**v6:** this screen is for a **ficha**. A published **document** is issued at `/formularios/modelos/{id}/emitir` with `document-issue.md` (the word is "Emitir documento", not "Preencher"); the two routes redirect to each other by the template's kind.

## Purpose

Fill a published template, see the page as it will print, and issue it with a number. One primary action: **Emitir**. Everything else (the blank print, "Cancelar") is secondary.

## Layout

Desktop (≥ 1024 px): the form on the left (`max-w-xl`, scrolls), the page on the right (sticky, as tall as the viewport, with zoom).

```
+----------------------------------------------------------------------------------------+
| Fichas e formulários / Modelos / Ficha de Aplicação                                    |
| Ficha de Aplicação                                  [ Imprimir em branco ]             |
| Versão 2 · Nº ____ (o número sai ao emitir)                                            |
| [Duplicado da Nº 0003]                                                                 |
| [ aviso do duplicado / da versão nova ]                                                |
+-------------------------------------------+--------------------------------------------+
| TALHÃO (nome do talhão)                   |  Página              [Ajustar|100%|150%]   |
| [ A — Fazenda Boa Vista          v ]       |  +--------------------------------------+ |
|                                           |  | [logo]            FICHA DE APLICAÇÃO | |
| TRATORISTA (nome de quem aplicou)         |  |                   Preencher no ...   | |
| [ Jeferson                       v ]       |  |                           Nº ____    | |
| Q/BOMBA (alqueires por bomba) (obrigatório)|  | TALHÃO: A                            | |
| [ 10,00 ] alq                             |  | TRATORISTA: Jeferson   Q/BOMBA: 10 alq| |
|                                           |  | ...                                  | |
| HORÁRIOS BONS PARA APLICAR                |  +--------------------------------------+ |
| MANHÃ  das [06:00] às [10:00]             |                                            |
| ...                                       |                                            |
| PRODUTOS                                  |                                            |
| # Produto        L. ALQ      L. BOMBA      |                                            |
| 1 [Disperse v]   [100][ml v] 1 L  (Alterar)|                                            |
| ...                                       |                                            |
| [ + Adicionar linha ]  (5 de 13 linhas)   |                                            |
| OBS: [ textarea ]                    0/1000|                                            |
+-------------------------------------------+--------------------------------------------+
| [Cancelar]                                   O formulário cabe em uma página.  [ Emitir ]|
+----------------------------------------------------------------------------------------+
```

Phone (< 1024 px): a `Tabs` with "Preencher" and "Página" under the header. "Preencher" is the default. A **sticky bottom bar** (`FormActions`, 6.3) holds "Emitir" (`lg`, 44 px) full width, and above it, when there is something to say, one line of status ("2 campos precisam de atenção" / "Cabe em uma página."). Choosing "Página" keeps the same bar. After the first preview arrives, a small badge on the "Página" tab says "atualizada" only to screen readers (polite), never to distract.

```
+--------------------------------+
| < Modelos                      |
| Ficha de Aplicação             |
| Versão 2 · Nº ____             |
| [ Preencher ] [ Página ]       |
|                                |
| TALHÃO                         |
| nome do talhão                 |
| [ A — Fazenda Boa Vista    v ] |
| ...                            |
| PRODUTOS                       |
| Linha 1                        |
|  Produto  [ Disperse       v ] |
|  L. ALQ   [ 100 ] [ ml v ]     |
|  L. BOMBA 1 L        [Alterar] |
| [ + Adicionar linha ]          |
|                                |
| [          Emitir            ] |
+--------------------------------+
```

## What the form shows, block by block

The form follows the template's blocks in order; it is **generated from the published definition**, with no text of its own except the messages.

| Block | In the form |
|---|---|
| Cabeçalho | not a control: the page title shows the template's name, "Versão {n}" and the number "Nº ____ (o número sai ao emitir)". The header's title and subtitle appear only in the page |
| Linha de campos | a grid of the row's columns **from 768 px** (1, 2 or 3 equal columns), stacked below; each cell is one field; an empty cell draws nothing |
| Título de seção | an `h2` (the form's structure), with the side note as `text-sm text-muted-foreground` under it |
| Nota fixa | a paragraph in `text-sm text-muted-foreground` (it is printed text; the member reads it as help) |
| Tabela | `FillTable` (below) |
| Caixa de texto | a `Textarea` with a counter |
| Linhas de assinatura | **nothing** in the form (the page shows them). One line of help once, at the end of the form: "As assinaturas são feitas no papel, depois de imprimir." (new) |

Each field has a visible label ("TALHÃO"), the caption under the label as `FieldDescription` ("nome do talhão"), and " (obrigatório)" when required (`index.md`, rule 4). The label is **the template's text as typed**, including its colon: the form shows it without the trailing colon so the label is not "TALHÃO:" with a colon above a field (the page keeps it).

## The controls by type (AC-15 to AC-19, AC-23)

| Type | Control | Mask and input | Validation message | Value sent (`values.<id>`) |
|---|---|---|---|---|
| Texto | `Input`, counter from 80% | none | "O texto passa do limite de {n} caracteres." · "O texto tem caracteres que não podem ser impressos." | string |
| Número | `DecimalInput` (7.14) with the suffix as its addon ("alq") | decimal comma; thousands dot accepted; **"1.7" is refused** | "Informe um valor entre {mín} e {máx}." (with the default minimum: "Informe um valor maior que 0 e até {máx}." new) · "Use no máximo {n} casas decimais." · "Use vírgula para os decimais." | decimal string with a dot (`"10"`) |
| Número com medida | `QuantityInput base="decimal"` with `units` of the field and the first as default (7.2) | as Número | as Número, with the unit's range | `{ amount, unit }` |
| Data | `DateInput` (7.5) | `dd/mm/aaaa`, any date | "Informe uma data." (only when required) · "Data inválida. Use dd/mm/aaaa." | `YYYY-MM-DD` |
| Hora | `TimeInput` | `00:00` | "Hora inválida. Use hh:mm." | `HH:MM` |
| Horário com início e fim | `TimeRangeInput`: "das [__:__] às [__:__]" | each side `00:00`, either may be empty | "Hora inválida. Use hh:mm." | `{ from, to }` |
| Lista de opções | `RadioGroup` of the options, all visible, in the printed order, with "Limpar escolha" (`ghost` `sm`) | none | none | `{ id, label }` |
| Lista do sistema | `OptionsCombobox` (below) | search by name | "Escolha um item da lista." · "Este item não está mais cadastrado. Escolha outro ou digite o nome." | `{ id \| null, label }` |
| Caixa de texto | `Textarea` (rows = the block's lines up to 8), counter always | Enter breaks the line | as Texto | string with `\n` |

A text field accepts a pasted break as a space; only the text box keeps it (AC-12). Pasting a decimal "1.700,5" or "1,7" is read; "1.7" is not (AC-23). No field shows its limit in a placeholder (placeholders are examples).

**The unit select** of "Número com medida" has the accessible name "Unidade" (10) and shows the unit; with a single unit it is plain text (no select). The mixed units of one table are a choice per cell (AC-38): the unit is never narrowed by another column.

### Lista do sistema (`OptionsCombobox`, AC-19, AC-25)

- A `Popover` with `Command`: the trigger shows the chosen label or the placeholder "Buscar {lista}" (for example "Buscar talhão", "Buscar funcionário", "Buscar insumo"). On open, `GET .../options/{field_id}?search=&limit=20` with the search empty lists the first 20; typing searches ignoring case and accents (debounce 300 ms). On phones it opens as a bottom `Sheet` (6.12).
- **Free text on** and no match: the last row is "Usar “{texto}” sem cadastro" (`{ id: null, label: texto }`). A typed text equal to a registered name is **kept as typed** and is not matched silently: it shows as free text, and the registered row is still there to choose.
- **Free text off:** only a registered item is accepted; leaving the field with text that is not chosen shows "Escolha um item da lista."
- **Nothing found:** "Nada encontrado." (and, with free text on, the "Usar" row). **Error loading the options:** "Não foi possível carregar a lista." with "Tentar de novo" (new) and, with free text on, the member can still type.
- Talhões with the same name show "A — Fazenda Boa Vista" (the label the API sends). Employees' names show to who fills without `employee:read` (the API answers only `{ id, label }`; the screen shows nothing else of them).
- The label of a chosen item is kept as it was on the screen; a registered name that the form's fonts cannot print is refused at issue with AC-25's two messages (see "Emitir").

### The table (`FillTable`, AC-11, AC-24, AC-35, AC-36, AC-38, AC-49)

- **Desktop (≥ 768 px):** a real `table` inside the form, one row per line, columns with the template's widths (as parts), the header with each column's label and caption, "Remover linha" at the end of each row, numbers right-aligned `tabular-nums`. **Phones:** each row is a block "Linha {n}" with its fields stacked (the table's header repeats as labels), the remove button at the top right.
- **Rows:** starts with **5 rows** (all, if the table has fewer; the filled rows, if there are more, as when duplicating), "Adicionar linha" appends one (`outline`, with the line "{k} de {total} linhas" beside it), disabled at the table's row count with the visible line "A tabela tem {total} linhas. Não há mais espaço na ficha." (new). "Remover linha {n}" removes the row from the screen and renumbers (with one row left it clears it). Empty rows are dropped before issuing; filled rows print from the top in the order typed (AC-24).
- **Keyboard (speed for the clerk):** `Tab` moves along the row and then to the next row; `Enter` in a cell of the last row does **not** add a row (it would surprise a screen reader); "Adicionar linha" is the one way. The first control of a new row takes focus after "Adicionar linha".
- **The same registered item twice in one system-list column:** "Este item já está na tabela." on the second cell (free text may repeat).
- **Required column** (AC-49): a row with any value must have the column: "Preencha {coluna} na linha {n}." on that cell, with **{n} the row's number as on the screen** (the API counts the filled rows sent; the screen maps back, see "Emitir"). A table with no filled row passes.
- **Computed cell** (`ComputedCell`): in place of the inputs it shows the API's text right-aligned ("1 L") with the hidden label "Calculado: L. BOMBA, linha 1", muted background `bg-muted`. Empty source or factor: "—" with the hidden text "Preencha {coluna} e {campo} para calcular." (not an error: AC-35 rule 1). If the column is overridable, a ghost `sm` button **"Alterar"** (with `Pencil`) turns the cell into the amount and unit inputs, marks it with the `Badge` "Alterado à mão" (icon `Pencil`; the paper shows no mark) and shows "Voltar ao cálculo" (`ghost` `sm`, `Undo2`). A unit of another family: "Use a mesma medida de {coluna} ({unidades})." A result that rounds to 0: "O valor calculado fica menor que o mínimo. Confira {coluna} e {campo}." on the cell. Changing the header number recomputes every cell not overridden, announced politely once: "Colunas calculadas atualizadas."
- A computed cell that is required and empty is "Preencha {coluna} na linha {n}." like any empty cell.

## The page (the preview)

`PagePreview` (rule 1 of `index.md`): the page as it will print, blank-numbered `Nº ____`, filled values in blue ink, the computed cells formatted. It updates **600 ms** after the last change with the values as the API takes them (the empty fields omitted, the empty table rows dropped, the computed cells sent only when overridden): `POST /printable-forms/templates/{id}/fill-preview` `{ template_version, values }`. The answer carries `overflow`, `computed`, and `invalid`.

- **`computed`** fills the computed cells: its keys are value paths (`values.<table_id>.<row>.<column_id>`, `<row>` among the filled rows sent, mapped back to the screen's row like the other paths) and each value is `{ amount, unit, text }`; the cell shows `text` as it is ("1,125 L") and **"—" when `text` is empty** (AC-35 rule 1). An overridden cell is not in `computed`: it prints and shows as typed; **`overflow`** marks fields (below); **`invalid`** are warnings: required and resolution problems, shown as a field's message after the field is touched or after "Emitir" was tried, never as a block on the preview.
- **A hard 422** (a value over its limit, a character): the field gets its message at once, and the page keeps its last image (`index.md`, rule 3).
- The page is `alt` "Prévia da ficha com o que você preencheu"; zoom and states as `index.md`.

## Overflow (AC-27)

A value that does not fit its box on the page (a long name in a narrow column, too many lines in a text box) comes back in `overflow` as a path (`values.<field_id>` or `values.<table_id>.<row>.<column_id>`, the row among the filled rows sent). The screen marks **that field** with "Não cabe na ficha. Encurte o texto." (`TriangleAlert` + the text, never color alone), and:

- "Emitir" is `aria-disabled`, and the line beside it says "O formulário não cabe em uma página. Encurte os campos marcados." (a click only moves focus to the first marked field);
- a **registered name** too long for its column is marked the same way; with free text allowed the member types a shorter one, otherwise the office widens the column in a new version (the message is the same; the screen adds nothing).

## Emitir (AC-25, AC-26, AC-28, AC-48, AC-49)

```mermaid
flowchart TD
  A[Emitir] --> B{Falta algo obrigatório ou há erro de máscara?}
  B -->|sim| C[Marca os campos e leva o foco ao primeiro]
  B -->|não| D[POST /issued com request_id]
  D -->|201 ou 200| E[Vai para a ficha emitida: Nº 0007 emitida]
  D -->|422 invalid| F[Mensagem em cada campo; foco no primeiro; Corrija os campos marcados.]
  D -->|422 form_overflow| G[Campos marcados Não cabe na ficha]
  D -->|422 template_archived| H[Tela somente leitura com a mensagem]
  D -->|409 versão mudou| I[Recarrega o formulário mantendo o que ainda cabe]
  D -->|503 render_busy| J[Aviso: O sistema está ocupado; os valores ficam]
  D -->|429/rede| J
```

- **Client checks first** (the API stays the authority): required fields ("Preencha {rótulo}."), masks, decimals, lengths. A failure marks the fields (`FieldError`, `aria-invalid`), focus goes to the first (6.3), and a polite status says "Corrija {n} campos para emitir." Nothing is sent.
- **The request:** `POST /printable-forms/issued` `{ request_id, template_id, template_version, values, duplicated_from_id }` (`printable_forms_issued_create`). The `request_id` is a UUID created **once** when the form opens and kept while the member retries with the same values: a double click, a lost answer, or a retry answers 200 with the form already issued, so one form exists (AC-26). It is **renewed when the values change after a failed attempt**. The button is disabled while the call runs and shows `Spinner` + "Emitindo…".
- **201 or 200:** the screen goes to `/formularios/emitidos/{id}?emitida=1` (`issued-form.md`), where the success `Alert` says "Ficha Nº 0007 emitida." and "Imprimir" has the focus. No toast (the page is the result, 6.22 rule 11: a field user must see it in the page).
- **422 `invalid`** (the general "Corrija os campos marcados."): each `details[]` goes to its field by path: `values.<field_id>` is the field; `values.<table_id>.<row>.<column_id>` is a cell, and **the row number is mapped to the screen**: the screen keeps, at the moment of sending, the list of the rows it sent (filled rows only, in order) and finds the row with the 0-based index; the message "Preencha {coluna} na linha {n}." is **rewritten with the screen's own number** (AC-49's example: Bruno left row 2 empty and row 3 lacks PRODUTO: the API says "linha 2", the screen says "Preencha PRODUTO na linha 3."). Other messages are shown as they come. An `Alert` `destructive` (`role="alert"`) at the top of the form says "Corrija os campos marcados." with the count; focus goes to the first field.
  - Registered-name cases (AC-25) show on the field as the API sends: "Este item não está mais cadastrado. Escolha outro ou digite o nome." / "Escolha um item da lista." / "O nome cadastrado tem caracteres que não podem ser impressos. Digite o nome como texto livre ou corrija o cadastro." / "O nome cadastrado tem caracteres que não podem ser impressos. Corrija o cadastro ou escolha outro item."
- **422 `form_overflow`:** `error.fields` are the paths of the marked fields (the screen maps them like the above); `null` is "the page itself": the `Alert` "O formulário não cabe em uma página. Encurte os campos marcados." with no field marked.
- **409 `template_version_changed`:** the screen reloads the template (the new version's definition and its options), **keeps the values that still fit by field id and type** (a value of a field that is gone or changed type is dropped), shows an `Alert` `warning` "O modelo foi atualizado. Confira a prévia e emita de novo." and, when something was dropped, the second line "Mudaram no modelo e não foram mantidos: {campos}." (the same sentence as the duplicate's `field_gone`). The preview is requested at once; nothing was issued.
- **503 `render_busy`, 429, network:** an `Alert` `warning` "O sistema está ocupado. Tente de novo em instantes." (or the 429 and network texts of `index.md`), the form and the values stay, "Emitir" is enabled again. Nothing was stored and no number was taken.
- **403/404:** `ForbiddenState` / `Not found` for the template; a 404 on issue (another company's template) shows the same.
- **The number is never typed, never shown before the issue** ("Nº ____").

## Duplicate (`?duplicar={issued_id}`, AC-29, AC-30)

```mermaid
flowchart TD
  A[Duplicar na lista ou na ficha] --> B[Preencher com duplicar=id]
  B --> C[GET /issued/id/duplicate]
  C -->|200| D[Formulário preenchido com os valores da versão nova]
  C -->|422 arquivado| E[Mensagem: Este modelo está arquivado...]
  D --> F[Avisos: livre, em branco, mudaram]
  F --> G[Emitir: POST com duplicated_from_id]
```

- The page loads the **newest published version** of the ficha's template and fills it from `GET /printable-forms/issued/{id}/duplicate` (`printable_forms_issued_duplicate`): `values`, and the four lists. Nothing is saved until "Emitir".
- The header shows the badge **"Duplicado da Nº {n}"** (`outline`, the number of the source) and the line "Esta é uma ficha nova. A original continua como está."
- **What could not be carried** is told once, in an `Alert` `info` (`role="status"`) at the top of the form, **one sentence per case, each with the labels of the fields** (a table cell as "{coluna} (linha {n})", the row being the source's printed line), in this order, and only the cases that happened:
  1. "Não estão mais cadastrados e foram mantidos como texto livre: {campos}." (`became_free_text`)
  2. "Não estão mais cadastrados e ficaram em branco: {campos}." (`not_registered`)
  3. "Mudaram no modelo e não foram copiados: {campos}." (`field_gone`)
  The `cleared` fields ("Limpar ao duplicar", by default Date and Time) are left empty with **no message** (expected). The alert stays while the form is open; focus does not move to it (the member starts at the first field); a polite status reads it once.
- A path of the API is turned into a label with the version's definition; an unknown path is shown as "um campo" with the id's tail removed (it should not happen).
- **Archived template:** `422 template_archived` → the page shows the form's header, the `Alert` `destructive` "Este modelo está arquivado. Reative-o para preencher ou duplicar." and, for a member with `manage`, the button "Reativar modelo" (`POST .../reactivate`), else "Voltar para Modelos". No form (AC-30).
- A source form that belongs to another template or company: `Not found`.
- The issued form saved by "Emitir" carries `duplicated_from_id`.

## Components

`PageHeader` (breadcrumb, description "Versão {n} · Nº ____"), `Tabs` (phones), `FieldGroup`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Input`, `Textarea`, `RadioGroup`, `DecimalInput`, `QuantityInput` (decimal mode), `DateInput`, `TimeInput`, `TimeRangeInput`, `OptionsCombobox`, `Table`, `Badge`, `Alert`, `Button`, `FormActions` (sticky on phones), `PagePreview`, `PdfActions` ("Imprimir em branco"), `ConfirmDialog` (leaving), `Skeleton`, `Spinner`, `Empty`, `ForbiddenState`.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real title; `Skeleton` of the form (6 field blocks) and of the page |
| Loaded | as in the layout |
| Page loading, first | the A4 skeleton, "Montando a prévia…" |
| Page updating | the old page at `opacity-60`, `aria-busy` on the pane |
| Preview limited or busy | the `notice` line above the page (`index.md`, rule 3); the form is untouched |
| Required empty | "Preencha {rótulo}." on the field after it was touched or after "Emitir" |
| Overflow | the marked fields and the line beside "Emitir" |
| Computed cell empty | "—" and the hidden hint |
| Computed cell changed by hand | the badge "Alterado à mão" and "Voltar ao cálculo" |
| Duplicate | the badge and the notices |
| Stale version | the `Alert` `warning` after the reload |
| Issuing | "Emitindo…", form disabled |
| Archived template | the page of "Duplicate" above, with the first line replaced by the template's name |
| Template never published | `Empty`, icon `FilePen`, title "Este modelo ainda não foi publicado", text "Só dá para preencher depois que ele for publicado.", and, with `manage`, the button "Abrir o construtor" (new) |
| Error loading the template | destructive `Alert` + "Tentar de novo" |
| No permission | `ForbiddenState` |
| Leaving with typed values | `ConfirmDialog` simple, "Descartar o que você preencheu?", "O que você digitou será perdido.", "Continuar preenchendo" / "Descartar" (6.3) |

Nothing typed is written to the browser's storage: the values are personal data (AC-40) and the screen keeps no draft.

## Responsive

| Width | Layout |
|---|---|
| ≥ 1280 px | the form `max-w-xl`, the page fills the rest, both scroll apart |
| 1024–1279 px | the same, narrower page ("Ajustar") |
| < 1024 px | the tabs "Preencher" and "Página"; the bar sticky at the bottom |
| < 768 px | one column of fields, tables as blocks, targets 44 px, `inputMode` per type (`decimal`, `numeric` for hours, `text`), `enterkeyhint="next"` and the last control "done"; the lists open as bottom `Sheet`s |

## Accessibility

- `h1` the template's name; `<title>` "Preencher {nome} · {APP_NAME}"; each section title of the template is an `h2`.
- Every control has its visible label tied to it; the caption and the helper are `aria-describedby`; required adds the word "obrigatório" to the label (not an asterisk).
- Errors: `aria-invalid`, `FieldError`, the summary `Alert` `role="alert"` once; the first invalid control takes focus on "Emitir".
- The table is a real `table` with a hidden caption "{título da seção ou nome da tabela}", `th scope="col"`, and each cell's control has a hidden label "{coluna}, linha {n}" ("Produto, linha 1", "Dose, linha 1"). On phones each block is a `fieldset` with the legend "Linha {n}".
- The computed cell: the text is the cell's value, with the hidden label above; "Alterar" is "Alterar L. BOMBA da linha 1" (the visible word starts the name); polite status "L. BOMBA da linha 1 alterado à mão." / "L. BOMBA da linha 1 voltou ao cálculo."
- Lista de opções as a `RadioGroup` with the options in order; "Limpar escolha" has the field's name: "Limpar a escolha de {rótulo}".
- The page is not the only way to read the result: the values are in the form; the overflow and the one-page state are text.
- A polite status after each preview update is **not** given (it would announce at every pause); only the changes that matter: "Cabe em uma página." → "Não cabe em uma página." (once per change).
- Targets 44 px on phones. Reduced motion: nothing animates.

## Acceptance criteria covered

AC-19 (the lists, free text, the search), AC-23 (validation messages, the preview, its limits), AC-24 (rows), AC-25 (issue, registered names, the number), AC-26 (one form per request; no number on refusal), AC-27 (overflow), AC-28 (stale version), AC-29 and AC-30 (duplicate, archived), AC-35 and AC-36 (computed cell, "Alterado à mão"), AC-37 and AC-38 (shown as the API computes; mixed units per row), AC-48 and AC-49 (required, the screen's row number).
