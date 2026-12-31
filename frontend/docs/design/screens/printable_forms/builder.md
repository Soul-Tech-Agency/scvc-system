# Construtor (the builder): the workbench, the block list, the preview, autosave, and publish

**Route:** `/formularios/modelos/{id}/editar` · **Layout:** App, full-width workbench (no `max-w`) · **Users:** the office clerk and the owner · **Permission to open:** `printable_form_template:manage` · **Company kinds:** `farm` and `grain_merchant` (the list "Talhões" only on a farm) · **Desktop-first:** designed for 1280 px and up; works from 360 px with tabs, and the page says so (see "Responsive")

**v6:** this screen is for a **ficha** (kind `form`, slice 3). A **document** template opens `document-editor.md` on the same route.

Companion specs: `builder-properties.md` (what each block and field type asks, the limits, the validation messages per block, the paths of the API's details), `builder-header-logo.md` (the three logo choices and the picker). Rules: `docs/product/features/printable-forms.md` (AC-1 to AC-3, AC-5, AC-8 to AC-14, AC-21, AC-22, AC-39), ADR 0035 D2, D4, D8, D12. Patterns: shared rules of `index.md` (page preview, autosave), `design-system.md` 6.3, 6.4, 6.5, 6.21 (rows that move), 10.

## Purpose

Let the office build a form from blocks, see the A4 page while building, and publish it. One job: **turn a draft into a version people can fill**. The primary action is "Publicar". There is no free positioning (D-13): the page is one column of blocks, from top to bottom.

## Layout

At 1280 px and up, three panes in a row under a toolbar. The page does not scroll as a whole; each pane scrolls inside itself (so the toolbar and the "Publicar" button never leave).

```
+--------------------------------------------------------------------------------------------+
| Fichas e formulários / Modelos / Ficha de Aplicação                                        |
| Ficha de Aplicação (lápis)  [Rascunho da v2]   Salvo às 14:32   [ ... Mais ]  [ Publicar ] |
+--------------------+----------------------------------------+------------------------------+
| Blocos             |  Página               [Ajustar|100%|150%]| Propriedades: Tabela        |
| 9 de 30 · Campos   | [aviso: O modelo passa de uma página.]  |                              |
| 12 de 40           |  +----------------------------------+   | Linhas  [ 13 ]               |
|                    |  | [logo]        FICHA DE APLICAÇÃO |   | Colunas                      |
| 1 Cabeçalho   (cad)|  |               Preencher no campo…|   | 1 PRODUTO           v ^ x    |
| 2 Linha: TALHÃO    |  |                         Nº ____  |   | 2 L. ALQ            v ^ x    |
| 3 Linha: TRATORISTA|  | TALHÃO: ________                 |   | 3 L. BOMBA          v ^ x    |
| 4 ...              |  | TRATORISTA: ____  Q/BOMBA: ____  |   | [ + Adicionar coluna ]       |
| 7 Tabela  <sel>    |  | ...                              |   |                              |
|    [↑][↓][...]     |  | [PRODUTO][L. ALQ][L. BOMBA]      |   | Coluna 3: L. BOMBA           |
| 8 Nota fixa        |  |  ...rows...                      |   |  Rótulo [L. BOMBA]  0/30     |
| 9 Assinaturas      |  +----------------------------------+   |  Calculada [x] L. ALQ × Q/BOMBA |
|                    |                                         |  ...                         |
| [ + Adicionar bloco]|                                        |                              |
+--------------------+----------------------------------------+------------------------------+
```

- **Toolbar** (a `div` with `role="toolbar"` and `aria-label` "Ferramentas do modelo"; one row, wraps on narrow widths): the breadcrumb above; then the name with a ghost pencil button "Renomear modelo" (opens `RenameTemplateDialog`, `templates.md`), the badges `TemplateStatusBadge` (`Rascunho` for a never published template, `Rascunho da v{n}` for a new version), `SaveStatus` ("Salvando…", "Salvo às 14:32", "Não salvo"), the menu "Mais ações do modelo", and the one primary button **Publicar** (`default`, `lg` only on phones).
- **Mais ações do modelo** (`DropdownMenu`, `MoreHorizontal`): "Renomear modelo", "Copiar modelo", then a separator and "Descartar rascunho" (a new draft of a published template) **or** "Excluir modelo" (a template never published), the same dialogs as `templates.md`. "Arquivar" is not here: an unpublished draft has nothing to archive, and a published template is archived from the list.
- **Left pane, "Blocos"** (`nav`-like `section` named "Blocos do modelo", 280 px): the counters line, the list of blocks, and "Adicionar bloco" at the bottom (sticky).
- **Center pane, "Página"**: the zoom control, the `notice` line, the one-page warning, and `PagePreview` (index, rule 1). The page is centered; at "Ajustar" it takes the pane's width up to 794 px (A4 at 96 dpi).
- **Right pane, "Propriedades"** (340 px; 380 px from 1536 px): the editor of the **selected** block (`builder-properties.md`). With nothing selected: "Escolha um bloco na lista ou na página para mudar as propriedades."

## The block list

A `ul` (`aria-label` "Blocos do modelo"); each `li` has:

- the position number (1 is the header), an icon by kind, the **kind name** in `text-sm font-medium`, and a **summary** line in `text-sm text-muted-foreground` truncated to one line:

| Kind (list name) | Icon | Summary |
|---|---|---|
| Cabeçalho | `PanelTop` | the title ("FICHA DE APLICAÇÃO") |
| Linha de campos | `Columns3` | "2 colunas: TRATORISTA, Q/BOMBA" (a cell with no field reads "vazia") |
| Título de seção | `Heading` | the text |
| Nota fixa | `StickyNote` | the text |
| Tabela | `Table2` | "13 linhas: PRODUTO, L. ALQ, L. BOMBA" |
| Caixa de texto | `TextCursorInput` | "OBS: · 6 linhas" |
| Assinaturas | `PenLine` | "3 linhas: ASSINATURA DO TRATORISTA, …" |

- a **problem mark** at the right when the block has any: `CircleAlert` + the visible word "Corrigir" for a hard error (a limit or a safety rule, the 422 on save), `TriangleAlert` + "Incompleto" for incompleteness (a list without options, a computed column without source, options that do not fit, an empty required text), `TriangleAlert` + "Não cabe" for the first block that passes the page. A block may have the last two together. The word is always visible (never color alone); a `title` tells the count ("2 problemas").
- the select button is the whole row (the name and summary); the selected one has `aria-current="true"`, a `bg-accent`, and a 3 px left border in `primary`.

The **header** (block 1) has a `Lock` icon with the hidden text "Fixo no topo" and no move or remove actions (AC-8). It is selectable.

**Moving, duplicating, removing.** The selected block shows two ghost icon buttons "Subir o bloco {n}: {nome}" and "Descer o bloco {n}: {nome}" (`ChevronUp`, `ChevronDown`, 32 px on desktop, 44 px on phones, `Tooltip` on desktop), and every block has the "Ações do bloco {n}: {nome}" `DropdownMenu` with **Subir, Descer, Duplicar, Remover**. "Subir" is disabled on block 2 (the header cannot be passed) and "Descer" on the last, each with its reason as a visible helper only in the menu ("Já é o primeiro bloco depois do cabeçalho."). **Keyboard:** the block's select button handles `Alt+↑` and `Alt+↓` (move) and `↑` / `↓` (move the focus to the neighbor's select button; they never select by themselves); no single-character shortcut exists (WCAG 2.1.4). After a move, focus stays on the moved block and a polite status says "Bloco {n} movido para a posição {m} de {total}." There is no dragging, so 2.5.7 is met without an alternative.

- **Duplicar** inserts a copy right below, selects it, and focuses its first property; ids are new (a duplicated field is another field). It is offered only while the limits allow (fields, tables, text boxes, blocks) and is disabled with the reason otherwise (see "Limits"). A signatures block cannot be duplicated (one per template).
- **Remover** opens a `simple` `ConfirmDialog`: "Remover o bloco {nome}?" with the body "Ele sai do modelo, com os campos que tem. Esta ação não pode ser desfeita." and "Cancelar" / "Remover". A block with no text and no field (just added) is removed with no question. When a **field of the block is used by a computed column** the dialog is not offered: the menu item shows "Remover" with its helper "Este campo é usado no cálculo de {coluna}." (a table removed whole takes its computed column with it). After removing, focus goes to the next block's select button (or the previous one, or "Adicionar bloco").

**"Adicionar bloco"** (`outline` button with `Plus`, full width of the pane) opens a `DropdownMenu` titled "Adicionar bloco" with six items, each with a one-line hint:

| Item | Hint | New block (defaults) |
|---|---|---|
| Linha de campos | "Um, dois ou três campos lado a lado." | 1 column, one empty cell |
| Título de seção | "Um título em verde, como PRODUTOS." | empty text |
| Nota fixa | "Um texto impresso que ninguém preenche." | empty text, style normal |
| Tabela | "Linhas e colunas para preencher, com cálculo opcional." | 5 rows, 2 columns (text, text) |
| Caixa de texto | "Uma caixa grande para observações." | label "OBS:", 6 lines, limit 1.000 |
| Linhas de assinatura | "De 1 a 4 linhas para assinar à mão." | 1 line, empty label |

The new block is inserted **right after the selected block** (at the end when nothing is selected or the header is), selected, and the **first property control takes focus**; a polite status says "Bloco {n} adicionado." A **limit** that is reached disables the item and writes the reason under it (visible, not only a tooltip): "O modelo pode ter no máximo {n} tabelas.", "O modelo pode ter no máximo {n} caixas de texto.", "O modelo pode ter no máximo {n} blocos." (AC-14's text, the plural by kind) and, for assinaturas already in the template, "O modelo já tem linhas de assinatura. Edite o bloco que existe." (new text). The counters line at the top of the pane reads "Blocos 9 de 30 · Campos 12 de 40" and turns bold with a `TriangleAlert` icon (not color alone) from 90% of a limit. The limits are read from `GET /printable-forms/limits` once when the page opens.

## The page and the block overlays

`PagePreview` receives the `blocks[]` of the last answer. A click on the page selects the block under it (the block list shows it and scrolls to it), the list's selection draws the outline on the page, and "the first block that does not fit" is marked in both places. **Over one page** (AC-22): the line "O modelo passa de uma página." in an `Alert` `warning` above the page, `role="status"`, with the second line "Passa {excess} mm. Remova blocos ou diminua linhas." and a ghost button "Ir ao bloco" that selects `first_block_not_fitting`; "Publicar" is `aria-disabled` with `aria-describedby` pointing at that alert, and a click on it only moves focus to the alert (a disabled button that cannot say why is the problem 6.5 avoids).

The preview is **blank**, with `Nº ____`, by the same engine that prints (AC-21). A header with "Logotipo da companhia" and a company with no logo shows over the page's top, outside the image, the line "A companhia não tem logotipo. Cadastre-o nas configurações da companhia." (`Alert` `info`, `role="status"`; with the link "Abrir os dados da companhia" to `/companhia#logotipo` for the owner or a member with `company:update`, and for the others the second sentence "Peça a um dono da companhia." ), and **never blocks anything** (AC-39).

A header whose logo is not found (422 on the header, AC-39) shows **no page**: a `Empty` in its place, icon `ImageOff`, title "A prévia espera o logotipo", text "Logotipo não encontrado. Envie o logotipo de novo, escolha outro ou mude a escolha do cabeçalho.", and the button "Ir ao cabeçalho".

## Autosave

A draft is saved as the member edits (AC-1). The save and the preview are **two separate calls of the same state**: the preview takes the unsaved definition, so it never waits for the save.

```mermaid
sequenceDiagram
  participant U as Ana
  participant B as Builder
  participant API as API
  U->>B: edits a property
  B->>B: marks "Salvando…" after 800 ms without typing
  B->>API: PUT /templates/{id}/draft { definition, row_version }
  alt 200
    API-->>B: Template (new row_version)
    B->>B: "Salvo às HH:MM"
  else 409 conflict
    API-->>B: Este rascunho foi alterado por outra pessoa...
    B->>U: blocking dialog, "Recarregar"
  else 422 invalid
    API-->>B: details[path]
    B->>B: marks the blocks and fields, "Não salvo"
  else network or 5xx
    B->>B: "Não salvo", retry in 5, 15, 45 s
  end
  par preview
    B->>API: POST /templates/preview { definition } (400 ms)
    API-->>B: { svg, fits, blocks, details, company_logo }
  end
```

- The save runs **800 ms** after the last change, at most one at a time (the next waits for the last to end and sends the newest state), and at once when the member leaves the page, switches tab, or presses "Publicar".
- **409 `conflict`** (two people on one draft): an `AlertDialog` (no Esc: the member must choose), title "Este rascunho mudou", body "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual. O que você mudou depois do último salvamento será perdido.", one button "Recarregar" (`default`). It reloads the template and keeps the selected block when it still exists. (The spec's sentence is the second one; the first and the last are new.)
- **422** on a save marks the fields by `details[].path` (see "Paths" in `builder-properties.md`), the status reads "Não salvo", and a one-line `Alert` `destructive` at the top of the properties pane says "Corrija os campos marcados para salvar o rascunho." The member's edits stay on the screen; nothing is lost.
- **Leaving** the page (a link, Back, or the tab) with a pending or failed save: while only pending, the save runs and the page leaves; when the last save **failed**, a `ConfirmDialog` "Sair sem salvar?" with "O que você mudou depois do último salvamento será perdido." and "Continuar editando" / "Sair". The browser's own warning covers closing the tab.
- A **new draft** of a published template (`Editar`) is created when the member chooses "Editar" in the list (`templates.md`); reaching `/editar` of a published template with no draft by address shows `Empty` "Este modelo está publicado" (text "Para mudar, crie uma nova versão. A versão publicada continua valendo até você publicar a nova.", button "Criar nova versão" = `POST .../draft`).

## Publish

**"Publicar"** is the primary action and the only one that creates something nobody can change afterwards. Flow:

```mermaid
flowchart TD
  A[Publicar] --> B{A prévia cabe em uma página?}
  B -->|não| C[Botão sem efeito: foco no aviso O modelo passa de uma página]
  B -->|sim| D[Salva o rascunho agora]
  D -->|falha| E[Não salvo: corrija e tente de novo]
  D -->|ok| F[Diálogo: Publicar a versão n?]
  F -->|Cancelar| G[Volta ao construtor]
  F -->|Publicar| H[POST publish com row_version]
  H -->|200| I[Toast Modelo publicado. Vai para Modelos]
  H -->|422 invalid details| J[Alert O modelo tem blocos incompletos. + marca em cada bloco]
  H -->|422 template_overflow| K[O modelo passa de uma página. + bloco marcado]
  H -->|409 conflict| L[Diálogo Recarregar]
```

- **Dialog** (`ConfirmDialog` `simple`): title "Publicar a versão {n} de {nome}?"; body "Depois de publicada, a versão não muda. Para alterar, você cria uma nova versão." and, from version 2 on, "Quem estiver preenchendo a ficha agora precisará conferir a prévia e emitir de novo."; buttons "Cancelar" and "Publicar" (pending "Publicando…"). Focus starts on "Cancelar".
- **200:** toast "Modelo publicado." and the page goes to `/formularios/modelos` with the row's "Preencher" button focused. (The publish `Template` answer carries the new version; the list reloads.)
- **422 `invalid`** (the general message "O modelo tem blocos incompletos."): the dialog closes, the **`PublishProblems`** `Alert` (`destructive`, `role="alert"`) appears at the top of the left pane: title "O modelo tem blocos incompletos.", the count "{n} problemas", and one link per problem ("Bloco 7, Tabela: Escolha uma coluna de número e um campo de número do cabeçalho."), each selects the block and focuses the field. **Every refusal comes at once** (AC-2): the blocks get "Incompleto" or "Corrigir" and each field its own message. The alert stays until the problems are gone or the member dismisses it with "Fechar" (a polite status says "Todos os problemas foram corrigidos." when the list empties).
- **422 `template_overflow`:** the page warning above (AC-22) with `block` selected and `excess_mm`.
- **Nothing is published twice:** the button is disabled during the call, and the dialog's Enter does nothing while it runs.
- After publishing, the template is **fillable**, and "Editar" in the list creates the next draft.

## Limits

Read once from `GET /printable-forms/limits` (`TemplateLimits`: fields 40, blocks 30, tables 2, text boxes 3, signature blocks 1, and the per-field ranges; **the screen never hard-codes a number**, because D-19 lets them change without a new ADR). The builder blocks what it can know (the counters, the menu items, the `max` of each control) and the API stays the authority: a 422 on save or preview marks the field with its message.

## Components

`PageHeader` (breadcrumb; the workbench uses its own toolbar row instead of the standard actions), `SaveStatus`, `TemplateStatusBadge`, `Button`, `DropdownMenu`, `Tooltip`, `Alert`, `Empty`, `AlertDialog` (conflict), `ConfirmDialog` (`simple`), `Dialog` (rename, copy: `templates.md`), `Tabs` (below 1024 px), `ToggleGroup` (zoom), `Skeleton`, `Spinner`, `PagePreview`, `BlockList`, `BlockListItem`, `AddBlockMenu`, `PropertiesPanel`, `PublishDialog`, `PublishProblems`, `Separator`, `ScrollArea` (the panes; a native scroll container is acceptable, with `tabindex="0"` and a name so the keyboard can scroll it).

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open | loads the template, its draft, its newest published version, and the limits | `GET /printable-forms/templates/{id}` (`printable_forms_template_get`; with `manage`, `draft` comes too), `GET /printable-forms/limits` |
| Edit anything | updates the local state; schedules the save and the preview | none yet |
| Save (autosave) | saves the draft | `PUT /printable-forms/templates/{id}/draft` `{ definition, row_version }` (`printable_forms_template_draft_save`) |
| Preview | blank page of the unsaved state | `POST /printable-forms/templates/preview` `{ definition }` (`printable_forms_template_preview`) |
| Publicar | saves, asks, publishes | `PUT .../draft`, then `POST /printable-forms/templates/{id}/publish` `{ row_version }` (`printable_forms_template_publish`) |
| Add, move, duplicate, remove a block | edits the local state | none (the autosave sends it) |
| Rename, copy, discard, delete | the dialogs of `templates.md` | `PATCH`, `POST .../copy`, `DELETE .../draft`, `DELETE .../{id}` |
| Create the next version | `Criar nova versão` | `POST .../draft` |

Ids of blocks and fields (`b_` or `f_` + 8 base32 characters) are created by the builder when it adds one and are never reused for another kind of field (ADR D2); the screen keeps them stable while editing.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the toolbar with the real name; `Skeleton` in the three panes (6 list rows, an A4-shaped block, 4 property rows) |
| Preview loading, first | the A4 skeleton and "Montando a prévia…" (`aria-busy`) |
| Preview updating | the old page at `opacity-60`, "Atualizando a prévia…" with `Spinner` |
| Empty template | a new template has only the header; the list shows "Adicione o primeiro bloco." under it (text) and the button is the pane's last control |
| One page exceeded | `Alert` `warning` above the page (see above); the block marked |
| Incomplete | marks in the list, `Alert` only after a publish try |
| Save failed | "Não salvo" + `role="alert"` "Não foi possível salvar o rascunho. Vamos tentar de novo." (once) and the button "Tentar de novo" |
| Conflict | the `AlertDialog` above |
| Preview busy or limited | the `notice` rows of `index.md`, rule 3 |
| Published template, no draft | `Empty` "Este modelo está publicado" |
| Archived template | (open question 4: option **(a)** read-only) `Alert` `info` "Este modelo está arquivado. Reative-o para editar." and every control disabled; the page and the list still show |
| Never published, only draft | normal; "Excluir modelo" is in the menu |
| 404 | `Not found` of 6.7 "Voltar para Modelos" |
| 403 | `ForbiddenState` |
| Publish succeeded | toast "Modelo publicado." |

## Responsive (desktop-first)

| Width | Layout |
|---|---|
| ≥ 1280 px | the three panes as drawn |
| 1024–1279 px | two panes: left = a `Tabs` with "Blocos" and "Propriedades" (the second opens by itself when a block is selected by a click on the page), right = "Página" |
| 768–1023 px | one pane with `Tabs` "Blocos", "Propriedades", "Página"; the toolbar wraps; the counters line is inside "Blocos" |
| < 768 px (phone) | the same three tabs, a sticky bottom bar (`border-t`, safe-area) with the `SaveStatus` text and **Publicar** (`lg`, 44 px); an `Alert` `info` at the top, dismissible for the session: "O construtor é mais confortável no computador. Você pode editar daqui, mas a página fica pequena." (not a block: question 3 of the report); the block list rows are 56 px; "Adicionar bloco" is a full-width 44 px button above the bar; the page tab opens at 100% with scroll |

On a phone, "Subir" and "Descer" are always visible on every row (no selection needed), since a long-press menu is not a path for everyone. The toolbar's name button and "Mais ações" stay at the top.

## Accessibility

- **Landmarks and names:** `main` holds three `section`s named "Blocos do modelo", "Propriedades do bloco {n}: {nome}" and "Prévia da página"; the toolbar is `role="toolbar"`. One `h1` (the template's name, the same as the `<title>` "Construtor: {nome} · {APP_NAME}"), each section an `h2`.
- **Tab order:** toolbar, block list (select buttons and menus), "Adicionar bloco", properties, page controls (zoom, "Atualizar a prévia", "Ampliar"), the page image (it is an `img`, not a tab stop). The overlays are not focusable.
- **Focus:** after "Adicionar bloco" to the first property; after "Remover" to the neighbor; after "Duplicar" to the new block's first property; after "Publicar" with problems to the `PublishProblems` heading; after a problem link to the field. The focus ring is 2 px (10); no focus is lost when the preview updates (the image is replaced in place; the `img` is never remounted).
- **Live regions:** a visually hidden `role="status"` announces, once per change and not per keystroke: "Bloco {n} adicionado.", "Bloco {n} movido para a posição {m} de {total}.", "Bloco removido. {k} blocos.", "A prévia agora passa de uma página." and "A prévia voltou a caber em uma página." (only when the state changes), "Salvo." (only the first time after a failure). The failure of a save is `role="alert"`.
- **Color is never the only signal:** the problem marks have an icon and a word, the selected block has a border and `aria-current`, the over-page block has the word "Não cabe".
- **Keyboard only:** every action has a button; moving blocks has `Alt+↑/↓`; the zoom is a `ToggleGroup` (arrow keys); the options of a list and the columns of a table move with their own "Subir" and "Descer" (`builder-properties.md`).
- **Reflow and zoom:** at 200% or 320 px the panes become the tabs above; the page (the preview) is the one two-dimensional content, scrolling inside its container (1.4.10's exception).
- **Targets:** 24 px at least on desktop, 44 px on phones, with space between.
- **Reduced motion:** nothing animates; the only change is the replaced image.
- **Page image:** its `alt` is short; the same content is in the list and the properties, so a screen reader user builds the form without the image. The one-page and the "first block that does not fit" are text.
- **Names of the repeated controls** (to be merged into `system/accessibility.md`): "Subir o bloco {n}: {nome}", "Descer o bloco {n}: {nome}", "Ações do bloco {n}: {nome}", "Remover o bloco {nome}", "Renomear modelo", "Mais ações do modelo", "Atualizar a prévia", "Ampliar a página", "Zoom da página: ajustar à largura", "Zoom da página: 100%", "Zoom da página: 150%".

## Acceptance criteria covered

AC-1 (draft saved as edited, the conflict), AC-2 (publish and its refusals), AC-3 (new version, discard), AC-5 (the name of a copy), AC-8 (header fixed), AC-14 (limits: not offered), AC-21 (live preview), AC-22 (one-page warning, publish disabled), AC-39 (the hint "A companhia não tem logotipo…", the logo not found), plus the block and field ACs through `builder-properties.md`.
