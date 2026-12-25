# Editor de documento (the document editor): the text, the toolbar, the pages, autosave, and publish

`designed-editor.md` amends this file for the designed documents (V-8a to V-8c).

**Route:** `/formularios/modelos/{id}/editar` (the same route as the builder; the template's kind decides which screen opens: a `Documento` opens this one, a `Ficha` opens `builder.md`) · **Layout:** App, full-width workbench (as `builder.md`) · **Users:** the office clerk and the owner · **Permission to open:** `printable_form_template:manage` · **Company kinds:** `farm` and `grain_merchant` (the data source "Contrato de compra" only on a `grain_merchant`) · **Desktop-first** (designed for 1280 px and up); usable from 360 px with tabs · **Slice 1**

Companion spec: `document-editor-panel.md` (the variable picker and chips, "Dados do documento", "Campos livres", "Assinaturas"). Rules: `docs/product/features/printable-forms.md` v6: AC-1, AC-3 to AC-6, AC-50, AC-51 to AC-58, M-1 to M-3, M-17 to M-20, M-23; "Notes for the team", "Designer". Patterns: `index.md` (page preview, autosave, `SaveStatus`), `builder.md` (the workbench, autosave, conflict, leaving; **read it first: this file lists only what is different**), `design-system.md` 6.3, 6.4, 6.5, 10.

Technical names are those of ADR 0035 Amendment 2 (A2.14, A2.15); the alignment points are resolved, see `index.md`, "Alignment with ADR 0035 Amendment 2".

## Purpose

Let the office write a document's text once (a contract, a ficha de compra), put variables in it instead of typing data, and publish it. One job: **turn a draft into a version people can issue**. The primary action is "Publicar".

## Layout

At 1440 px and up, three panes under the toolbar row; each scrolls inside itself, so the toolbar and "Publicar" never leave.

```
+------------------------------------------------------------------------------------------------+
| Fichas e formulários / Modelos / Contrato de compra de grãos                                   |
| Contrato de compra de grãos (lápis) [Documento] [Rascunho]  Salvo às 14:32  [ ... ] [ Publicar ]|
+----------------------+-------------------------------------+-----------------------------------+
| Dados e campos       | Texto                               | Prévia                  [Ajustar|100%|150%]
|                      | [Parágrafo v][N][I][S] | [=][=][=][=]|  [aviso: 2 páginas]               |
| Dados do documento   | [1.][•] [Quebra] [Inserir variável] |  Página 1 de 2                    |
| [Contrato de compra v]| [Atalhos]                          |  +-----------------------------+ |
| Nos contratos de     | +---------------------------------+ |  | CONTRATO DE COMPRA E VENDA  | |
| compra, o parceiro é | |  CONTRATO DE COMPRA E VENDA     | |  | DE GRÃOS Nº [Contrato ›     | |
| o vendedor.          | |  DE GRÃOS Nº [Contrato › Número]| |  | Número]                     | |
|                      | | VENDEDOR: [Vendedor › Nome], ...| |  | VENDEDOR: [Vendedor › Nome],| |
| Campos livres  (2)   | | ...                             | |  | ...                         | |
| Local de entrega  [..]| +---------------------------------+ |  | Nº ____        Página 1 de 2| |
| [ Novo campo livre ] | 1.250 de 50.000 caracteres ·        |  +-----------------------------+ |
|                      | 12 de 300 variáveis                 |  Página 2 de 2                    |
| Assinaturas          | Digite [ ou use "Inserir variável". |  ...                              |
| [ Adicionar assinaturas ]|                                 |                                   |
+----------------------+-------------------------------------+-----------------------------------+
```

| Width | Layout |
|---|---|
| ≥ 1440 px | three panes: "Dados e campos" (320 px), "Texto" (flexible, at least 520 px), "Prévia" (flexible) |
| 1024–1439 px | two panes: "Texto" on the left; on the right a `Tabs` with "Prévia" (default) and "Dados e campos"; a click on a chip that is a free field, or on a problem about the panel, opens "Dados e campos" |
| 768–1023 px | one pane with `Tabs` "Texto", "Dados e campos", "Prévia"; the toolbar row wraps |
| < 768 px (phone) | the same three tabs, a sticky bottom bar (`border-t`, safe area) with `SaveStatus` and **Publicar** (`lg`, 44 px); the editor toolbar is described below; the dismissible `Alert` `info` of `builder.md` says "O construtor é mais confortável no computador. Você pode editar daqui, mas a página fica pequena." (the same text: it is about the workbench) |

The toolbar row, "Mais ações do modelo" (Renomear modelo, Copiar modelo, then Descartar rascunho or Excluir modelo), the badges, `SaveStatus`, the status of a published template without a draft, the archived state and the 404/403 states are those of `builder.md`. New in the row: the badge **"Documento"** (`outline`, `FileText`) before the status badge, so the kind is visible in the page itself.

## The text (AC-52)

An editor with a **closed set of content**: the document is structured data, never HTML (M-3). The editor is a rich-text component on a ProseMirror-style schema (the library is `frontend-dev`'s choice, see "Shared changes needed" in `index.md`); what the screen requires of it, whatever the library:

| Rule | Detail |
|---|---|
| Closed schema | block nodes: Título, Subtítulo, Parágrafo, item of numbered list, item of bulleted list (one level), Quebra de página; inline: text with the marks bold, italic, underline; the line break (Shift+Enter); the **variable chip** (an atom). Nothing else can exist in the document, whatever is pasted, dropped, or typed |
| Defaults | a new paragraph is justified; a Título is centered; Subtítulo and Parágrafo follow their alignment (left, center, right, justified are the four choices) |
| Enter, Shift+Enter | Enter starts a paragraph (in a list, a new item; on an empty item, leaves the list); Shift+Enter is a line break inside the paragraph |
| Tab | **never indents and never inserts a character**: it leaves the editor (no nested lists, so no keyboard trap; WCAG 2.1.2) |
| What the editor shows | the formatting (bold, italic, underline, alignment, list marks) and the relative size of Título, Subtítulo and Parágrafo. It is **not** the print: fonts, margins and page breaks are the preview's (the line under the toolbar says so once: "A página impressa aparece na prévia.") |
| Quebra de página | a block drawn as a dashed rule with the words "Quebra de página"; it is deleted with Backspace or Delete when selected; accessible name "Quebra de página" |
| Drop | dropping text or files into the editor is refused; files and images are ignored silently (the rule is the closed schema); a dropped text is handled as a paste |

### The toolbar (`EditorToolbar`, AC-52)

`role="toolbar"`, `aria-label` "Formatação do texto", `aria-controls` the editor. Built on the Radix `Toolbar` primitive (roving tabindex): **one Tab stop**, arrow keys move inside it, Home and End go to the ends, Esc returns focus to the text at the same place. **Alt+F10** from the editor moves focus to the toolbar. The groups, in order (separators between groups are visual only):

| Group | Control | Visible | Accessible name | Shortcut | Behavior |
|---|---|---|---|---|---|
| Style | `Select` (compact, 128 px) showing the current style | "Parágrafo" / "Subtítulo" / "Título" | "Estilo do texto" (the options "Título", "Subtítulo", "Parágrafo") | none | changes the block under the cursor (or every block in the selection); the paragraph's alignment goes to the style's default only when the block was at the default of the old style |
| Marks | `ToggleGroup` type multiple, three `Toggle` icon buttons (`Bold`, `Italic`, `Underline`) | icon | "Negrito", "Itálico", "Sublinhado" | Ctrl+B, Ctrl+I, Ctrl+U (`aria-keyshortcuts`) | `aria-pressed` follows the selection; a mixed selection is not pressed |
| Alignment | `ToggleGroup` type single, four items (`AlignLeft`, `AlignCenter`, `AlignRight`, `AlignJustify`) | icon | "Alinhar à esquerda", "Centralizar", "Alinhar à direita", "Justificar" | none | acts on the paragraph(s) of the selection |
| Lists | two `Toggle`s (`ListOrdered`, `List`) | icon | "Lista numerada", "Lista com marcadores" | none | turns the paragraph(s) into list items and back; pressing the other one switches the kind |
| Page | `Button` (`outline`, `SeparatorHorizontal`) | icon | "Quebra de página" | none | inserts a Quebra de página after the paragraph under the cursor (never inside a list: it ends the list) |
| History | two `Button`s (`Undo2`, `Redo2`) | icon | "Desfazer", "Refazer" | Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z | the editor's own history; disabled when empty, with `aria-disabled` |
| Variable | `Button` (`outline`, `Braces`) | **the words "Inserir variável"** | "Inserir variável" | typing `[` | opens the picker (`document-editor-panel.md`) |
| Help | `Button` (`ghost`, `Keyboard`) | icon | "Atalhos do teclado" | none | a `Popover` listing the shortcuts: Ctrl+B, Ctrl+I, Ctrl+U, "[ abre as variáveis", "Shift+Enter quebra a linha", "Alt+F10 vai para a barra de ferramentas", "Esc volta para o texto" |

Targets: 32 px high on desktop (24 px minimum, WCAG 2.5.8, with 4 px between), 44 px on phones. Icon-only buttons have a `Tooltip` on desktop with the name and the shortcut ("Negrito (Ctrl+B)"); the accessible name is the name alone. The toolbar is **sticky** at the top of the Texto pane.

**Phone (360 px):** two rows. Row 1: the style `Select`, "Negrito", "Itálico", "Sublinhado" and "Mais formatação" (`MoreHorizontal`, a `Popover` whose items are text buttons of 44 px: "Alinhar à esquerda", "Centralizar", "Alinhar à direita", "Justificar", "Lista numerada", "Lista com marcadores", "Quebra de página", "Desfazer", "Refazer"). Row 2: **"Inserir variável"** as a full-width 44 px button, because the variables are what the screen is for. The "Atalhos do teclado" button is not drawn on a phone.

### The line under the text

| Part | Content |
|---|---|
| Counters (`aria-describedby` of the editor) | "{n} de 50.000 caracteres · {v} de 300 variáveis" (a variable counts as one character; the limits come from `GET /printable-forms/limits` under `document`, never hard-coded). From 90% of a limit the counter is bold with a `TriangleAlert` icon; past it, `text-destructive` with the message "O texto pode ter no máximo 50.000 caracteres." or "O texto pode ter no máximo 300 variáveis." (the API's) |
| Hint | "Digite [ ou use “Inserir variável” para colocar no texto um dado do sistema." (shown while the text has no variable, then hidden) |
| Print note | "A página impressa aparece na prévia." |

### Paste from Word or the web (AC-52, M-19)

The paste handler turns the clipboard into the closed schema **before** it reaches the document:

- keeps bold, italic, underline, alignment, lists, line breaks; Word "Título 1" becomes Título, "Título 2" and below Subtítulo, every other style Parágrafo;
- drops fonts, sizes, colors, images, links (the link text stays), table borders (a table's cell texts become one paragraph each, in reading order (ruling of 2026-12-21)), soft hyphens, zero-width characters and every invisible control; a tab becomes one space;
- after a paste that dropped something other than invisible characters, a polite line under the toolbar (`role="status"`, `Info` icon, closed by the next keystroke or by "Fechar"): "Colado só com a formatação que o documento usa. Fontes, cores, imagens e tabelas ficaram de fora." Nothing is said for a plain paste;
- a character the print fonts can't draw is **not** removed by the editor (it can't know): the API refuses it as AC-23, see "Errors on the text" below.

A pasted `[Vendedor › Nome]` typed by hand is plain text, not a chip. Copying chips inside the editor (or from another document of this company) keeps them as chips; the clipboard carries the chip as a private node, and a paste into another application becomes the bracketed text.

### Errors on the text

| Error | Where it shows |
|---|---|
| "O texto tem caracteres que não podem ser impressos." (422 on save or preview) | `Alert` `destructive` (`role="alert"`) under the editor with the button "Ir ao caractere"; **the first offending character is highlighted in the text** (a wavy underline plus a `bg-destructive/10` background: not color alone, because of the underline and the message) and selected by the button. The position comes from the API's `details[].path` (`body.<i>.content.<j>`, or `body.<i>.items.<k>.content.<j>` in a list) plus `offset` inside that text node |
| "O texto pode ter no máximo 50.000 caracteres." / "…300 variáveis." | the counter (above) and a `FieldError` under it |
| A chip the data source doesn't offer | the chip itself, see `document-editor-panel.md` |

The editor keeps what the person typed in every case (nothing is lost on a 422).

## The preview (AC-57, `PagesPreview`)

A new shared component that stacks `PagePreview` (`index.md`, rule 1) pages one under the other: `PagesPreview`.

| Part | Rule |
|---|---|
| Source | `POST /printable-forms/templates/document-preview` with the unsaved `definition`; the answer is `pages[]` of SVG (**at most 10**), `page_count` (may pass 10) and `too_long`. When `too_long`, the screen draws the 11th page itself as an A4 placeholder with the warning (no image from the API). Same engine that prints, every variable as its name in brackets and highlighted ("[Vendedor › Nome]", "[Campos livres › Local de entrega]"), the footer "Nº ____" at the left and "Página {n} de {total}" at the right |
| Debounce | about **400 ms** after the last change; one request at a time; the rest as `index.md`, rules 1 and 3 (the `notice` line, 422, 429, 503, network) |
| Pages | each page is an `<img>` from a `blob:` URL (ADR D8, never inline SVG), A4 ratio fixed, white in the dark theme (paper). A `figure` per page with a visible `figcaption` "Página {n} de {total}" over it (AC-57). Pages after the first load lazily (`loading="lazy"`), with the A4 skeleton |
| Zoom | the `ToggleGroup` of `index.md` ("Ajustar", "100%", "150%"), the same names; on a phone the pages open at 100% in a container that scrolls on both axes, with "Ampliar" per page |
| Page count | a text line above the pages: "{n} páginas" ("1 página"), `text-muted-foreground`; when the count changes after settling, the polite status says "O documento tem {n} páginas." (once per change, not per keystroke) |
| Over 10 pages | `Alert` `warning` above the pages: "O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos." (`role="status"`); after the tenth page, an A4-shaped box with a dashed border (no image) holding the text "O documento passa de 10 páginas." (this is "over the 11th page", AC-57); **nothing is drawn after it**; "Publicar" is `aria-disabled` with `aria-describedby` on the alert, and a click only moves focus to the alert (as `builder.md`) |
| Empty text | the first page blank with the footer; no alert (the problem is told at publish: "Escreva o texto do documento.") |
| Alt | each page: "Prévia da página {n} de {total} do modelo {nome}, com os nomes das variáveis entre colchetes" |
| No real data | never. The builder shows names, not records (M-18); there is no "test with a record" |
| Statuses | `loading` (first: "Montando a prévia…"), `updating` (old pages at `opacity-60`, "Atualizando a prévia…"), `stale`, `error` (keeps the last pages with the `notice`) |

A click on a page does nothing (no block overlays: the document has no blocks to select; this is the difference from the builder). The text and the page are linked only by the person's reading.

## Autosave (as `builder.md`)

Same sequence: `SaveStatus`; the save 800 ms after the last change, one at a time, at once on leaving, on switching tab and on "Publicar"; `PUT /printable-forms/templates/{id}/draft` `{ definition, row_version }` (the document definition of A2.3); 409 `conflict` opens the same `AlertDialog` "Este rascunho mudou" with "Recarregar" (the cursor goes to the start of the text); 422 marks the text, the panel and the signature lines by `details[].path` (`body.<i>.content.<j>`, `free_fields.<id>.<prop>`, `signatures.lines.<i>.label`), `SaveStatus` reads "Não salvo" and the `Alert` `destructive` at the top of the active pane says "Corrija os campos marcados para salvar o rascunho."; network or 5xx retries in 5, 15 and 45 seconds. Leaving with a failed save asks "Sair sem salvar?" as `builder.md`. Typing is never blocked by a save, and **the editor is never remounted** when a save or a preview ends (the cursor and the selection stay).

A status read by screen readers once per change: "Salvo." only the first time after a failure (as `builder.md`).

## Publish (AC-56)

```mermaid
flowchart TD
  A[Publicar] --> B{Mais de 10 páginas na prévia?}
  B -->|sim| C[Sem efeito: foco no aviso O documento passa de 10 páginas]
  B -->|não| D[Salva o rascunho agora]
  D -->|falha| E[Não salvo]
  D -->|ok| F[Diálogo: Publicar a versão n?]
  F -->|Cancelar| G[Volta ao editor]
  F -->|Publicar| H[POST publish com row_version]
  H -->|200| I[Toast Modelo publicado. Vai para Modelos]
  H -->|422 invalid| J[Alert O modelo tem itens incompletos. + cada problema no seu lugar]
  H -->|422 document_too_long| K[Aviso das 10 páginas]
  H -->|409 conflict| L[Diálogo Recarregar]
```

- **Dialog** (`ConfirmDialog` `simple`): title "Publicar a versão {n} de {nome}?"; body "Depois de publicada, a versão não muda. Para alterar, você cria uma nova versão." and, from version 2, "Quem estiver emitindo este documento agora precisará conferir a prévia e emitir de novo." (the fichas' sentence with the word "documento"); buttons "Cancelar" (focus starts here) and "Publicar" (pending "Publicando…"). Success: toast "Modelo publicado." and the page goes to `/formularios/modelos` with the row's "Emitir documento" button focused.
- **422 `invalid`**: the dialog closes; **`PublishProblems`** (`builder.md`; one component for both kinds) shows an `Alert` `destructive` (`role="alert"`) at the top of the active pane: title "O modelo tem itens incompletos.", the count "{n} problemas" and **every problem at once** (AC-56), each a link that moves focus to its place:

| Problem (text from the spec) | Link text | Where focus goes |
|---|---|---|
| "Escreva o texto do documento." | "Texto: Escreva o texto do documento." | the editor |
| "Esta variável não existe para os dados escolhidos." | "Texto, variável {Vendedor › CPF/CNPJ}: Esta variável não existe para os dados escolhidos." | the chip (selected) |
| "Este campo livre foi removido." | "Texto, campo livre {rótulo}: Este campo livre foi removido." | the chip |
| "Informe o rótulo da assinatura." | "Assinaturas, linha {n}: Informe o rótulo da assinatura." | the line's label field (panel; the tab opens if needed) |
| a limit: "O texto pode ter no máximo 50.000 caracteres." / "…300 variáveis." / "O modelo pode ter no máximo 30 campos livres." / the signatures' limits | "{Parte}: {mensagem}" | the counter, the free fields list, or the signatures |
| "O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos." | "Documento: {mensagem}" | the page-count alert |

  The marks stay where the problem is (the chip, the field, the line) until fixed; a polite status says "Todos os problemas foram corrigidos." when the list empties. "Fechar" dismisses the alert (the marks stay).
- A chip the data source does not offer is marked **as soon as it happens** (not only at publish), see `document-editor-panel.md`, so the person sees it when they change the data source.

## Components

`PageHeader`/toolbar row (as `builder.md`), `SaveStatus`, `TemplateStatusBadge`, `Badge` ("Documento"), `Button`, `DropdownMenu`, `Tooltip`, `Alert`, `AlertDialog` (conflict), `ConfirmDialog` (`simple`), `Dialog` (rename, copy, new free field), `Popover` + `Command` (picker), `Sheet` (picker and "Mais formatação" on phones), `Select`, `Toggle`, `ToggleGroup`, `Tabs`, `ToggleGroup` (zoom), `Skeleton`, `Spinner`, `Separator`, `ScrollArea`; local to `features/printable_forms`: `DocumentEditor`, `EditorToolbar`, `VariableChip`, `VariablePicker`, `DataSourcePanel`, `FreeFieldsPanel`, `FreeFieldDialog`, `SignaturesPanel`, `PublishProblems`; shared: `PagesPreview` (over `PagePreview`).

## Actions and calls

| Action | Call |
|---|---|
| Open | `GET /printable-forms/templates/{id}` (with the draft), `GET /printable-forms/limits`, and the variable catalog `GET /printable-forms/document-catalog` (labels, samples and sources; the picker's "ex." texts come from its `sample`) |
| Edit, save | `PUT /printable-forms/templates/{id}/draft` |
| Preview | `POST /printable-forms/templates/document-preview` |
| Publicar | `PUT .../draft`, then `POST /printable-forms/templates/{id}/publish` |
| Rename, copy, discard, delete, create the next version | as `builder.md` and `templates.md` |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the toolbar row with the real name; `Skeleton` of the three panes (toolbar of the editor, 8 lines of text, an A4 block) |
| Empty text | the editor with its hint; the preview a blank page; `SaveStatus` as it is |
| Preview over 10 pages | as above |
| Preview busy or limited | the `notice` rows of `index.md`, rule 3 |
| Save failed, conflict, 422 | as `builder.md` |
| Published template, no draft | `Empty` "Este modelo está publicado" with "Criar nova versão" (as `builder.md`) |
| Archived template | `Alert` `info` "Este modelo está arquivado. Reative-o para editar." and every control disabled; the text and the preview still show |
| 404 / 403 | `Not found` "Voltar para Modelos" / `ForbiddenState` |
| Data source not available (a `Farm` opens a template whose source is "Contrato de compra" by address) | the API answers `not_found` for the preview; the panel shows "Contratos de compra não existem em uma fazenda." and the preview shows the `notice` of the 404 (only reachable by a hand-made request) |

## Accessibility (WCAG 2.2 AA)

- Landmarks: `main` with three `section`s named "Dados e campos do modelo", "Texto do documento" and "Prévia das páginas"; one `h1` (the name; `<title>` "Editor: {nome} · {APP_NAME}"); each section an `h2`.
- The editor is `role="textbox"` `aria-multiline="true"` `aria-label` "Texto do documento", `aria-describedby` the counters and the hint. Chips are announced by their accessible names (below), and Backspace or Delete on a selected chip announces "Variável removida: Vendedor, CPF/CNPJ" (polite); inserting announces "Variável inserida: Vendedor, CPF/CNPJ".
- **Keyboard only:** every function has a button or a shortcut: marks (Ctrl+B/I/U), the rest by the toolbar (Alt+F10), the picker (`[` or the button), the page break (button), the panel's fields by Tab. No function is drag-only (2.5.7). No single-character shortcut (2.1.4): `[` only opens a list the person can close with Esc, and the `[` stays as typed text.
- Focus: after inserting a variable, focus is back in the text, after the chip; after "Publicar" with problems, on the `PublishProblems` heading; after a problem link, on its place. The focus ring is 2 px (10). Reduced motion: nothing animates.
- Color is never the only signal: a chip in error has an icon, a dashed border and text in the problems list; the character highlight has an underline and a message; the counters have an icon and bold.
- Contrast: the chip uses `bg-accent` and `text-accent-foreground` with a `border` (3:1 against the editor's background); the editor text is `foreground`.
- Reflow at 200% or 320 px: the three panes become the tabs; the pages are the one two-dimensional content.
- Page images have `alt`; the same information is in the text, so a screen reader user writes the document without the image.

## Acceptance criteria covered

AC-1 (draft saved as edited, the conflict; v6 starts with an empty text), AC-3 (versions: "Editar", discard), AC-5 and AC-50 (copy and rename, in the row menu), AC-51 (the kind shown, not changeable), AC-52 (toolbar, shortcuts, paste, limits), AC-53 to AC-55 and AC-58 (through `document-editor-panel.md`), AC-56 (publish, every refusal at once), AC-57 (the preview), AC-64 (footer shown in the preview), M-3, M-17 to M-20, M-23.
