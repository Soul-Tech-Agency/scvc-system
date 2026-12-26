# Designed document editor: the page, layout, header, footer and states (V-8a)

**Route:** `/formularios/modelos/{id}/editar` (a `Documento`; unchanged) · **Users:** office clerk and owner · **Permission:** `printable_form_template:manage` · **Slices:** V-8a (this file and `designed-editor-style.md`), V-8b and V-8c (`designed-editor-blocks.md`), V-10b (`designed-editor-claude.md`) · **Covers:** AC-78, AC-79, AC-86 to AC-90, AC-93, AC-94, AC-97, AC-99.

This amends `document-editor.md`: what is not said here stays as there (text rules, chips, autosave, publish, problems, limits of the text). The panel of `document-editor-panel.md` stays as it is. One job: turn a draft into a version people can issue. Primary action: **Publicar**.

While `GET /printable-forms/limits` says `format: 2` is off (ADR 0035 A3.10), the screen is today's editor, unchanged.

## What changes

| Today | New |
|---|---|
| Three panes: panel, text, preview | The page is the editor. Two regions: the page and one side panel |
| The preview pane | "Ver como imprime" shows the engine's pages in the same region |
| Tabs "Texto", "Dados e campos", "Prévia" | Gone |

## Layout

```
+-------------------------------------------------------------------------------------------+
| Fichas e formulários / Modelos / Contrato de compra de grãos                               |
| Contrato de compra de grãos [Documento] [Rascunho]        Salvo às 14:32 [...] [Publicar]   |
| [Parágrafo v] N I S | alinhar | listas | quebra | desfazer | Inserir v | Inserir variável  |
+----------------------------------------------------------------+--------------------------+
|  [Ver como imprime]                 Ajustar · 100% · 150%       | (selected item's card,   |
|        +------------------------------------------+             |  only with a selection)  |
|        | [logo]  CONTRATO DE COMPRA               |             |--------------------------|
|        |         Safra 2026/27                    |             | [Estilo] [Dados e campos]|
|        |  [ quadro resumo ]                       |             |  ...                     |
|        |  VENDEDOR: [Vendedor › Nome], ...        |             |                          |
|        |- - - - - - - - - - - a página 2 começa aqui |             |                          |
|        |  ...                                     |             |                          |
|        | Cerealista · CNPJ      Nº ____  1 de 2   |             |                          |
|        +------------------------------------------+             |                          |
|        1.250 de 50.000 caracteres · 12 de 300 variáveis         |                          |
+----------------------------------------------------------------+--------------------------+
```

| Width | Layout |
|---|---|
| ≥ 1024 px | page region (flexible, scrolls) and side panel 320 px (scrolls). Zoom opens at "Ajustar" |
| 768 to 1023 px | page region only; the toolbar gains **"Ajustes"**, which opens the panel in a right `Sheet` |
| < 768 px | see "Phone" |

- The header is the app's `PageHeader`: the template's name, the badges, the save status, the menu "Mais ações do modelo" (which has "Renomear modelo") and one main action, "Publicar".
- The toolbar and the side panel are `surface` cards on the page's background; the sheet lies directly on that background.
- The side panel has `Tabs` "Estilo" (default when the template is designed) and "Dados e campos" (default on an empty new draft).
- Selecting an image, a table, the header or the footer puts its card **above** the tabs ("Imagem", "Tabela", "Cabeçalho", "Rodapé"). The tab never changes by itself and focus never moves by selecting.
- "Inserir" is one `DropdownMenu` in the toolbar: "Inserir imagem", "Inserir tabela", "Inserir quadro resumo", "Quebra de página", "Cabeçalho", "Rodapé", "Assinaturas".
- Shapes, spacing, shadows and pills come from the approved app look through the shared tokens and components. No color token changes. No radius or shadow value is set in this feature. The A4 sheet itself keeps square corners and paper colors (`--paper`, `--paper-foreground`) in light and dark.

## The page (AC-88)

- A4 surface in the current ProseMirror editor, with the template's font (the same files the engine uses, served from our origin), sizes, accent color, margins, section frames and table looks. Variables and free fields stay chips with their names; the chip is highlighted by background and border, not color alone. No real record is ever shown.
- Everything on the page uses `overflow-wrap: anywhere`: a long word never leaves its block.
- **Page ends** come from `page_starts` of the builder preview, requested about 400 ms after the last change (today's debounce). Between blocks: a dashed rule with "A página {n} começa por aqui". A page where no block begins: the same words in the right margin, beside the block that crosses it. The mark is a guide, not the exact place (see "Known limits"). While updating, the marks are dimmed; with no answer yet there is no mark.
- Under the sheet: today's counters, then the page count "{n} páginas". Over 10 pages: today's `Alert` and "Publicar" `aria-disabled`.
- The counters include the header's title and subtitle and the footer's text, as the API counts them.
- **Notices of the preview** (`warnings`), such as "Um CNPJ com letras ocupa duas linhas na coluna de {campo}. Para evitar, aumente a largura.": an `Alert` (`info`, `role="status"`) above the sheet and above the printed pages, each text once. They never stop saving or publishing.
- **"Ver como imprime"** (`Button` `outline`, `Eye`, `aria-pressed`) swaps the sheet for `PagesPreview`; the label becomes **"Voltar a editar"** (`Pencil`). Toolbar editing controls are disabled meanwhile, with the visible line "Volte a editar para mudar o texto." Returning restores the cursor and the scroll. Line under it: "Estas são as páginas como vão sair no PDF."

## A block the editor doesn't know

A block of the draft whose type, properties, inline content or marks this version of the editor doesn't know opens as a fixed box, in its place: "Este trecho ainda não pode ser editado aqui." It goes back to the API exactly as it came.

- Its buttons are "Mover para cima", "Mover para baixo" (each absent when there is nowhere to go) and "Remover trecho" (`text-destructive`), 44 px high on a phone. Toast after removing: "Trecho removido." with "Desfazer".
- With the box itself selected, typed text, variables and pasted content go into a paragraph after it (the same for an image and a page break).
- Nothing else takes it out: Backspace, cutting, or typing or pasting over a selection of text that holds it changes nothing and shows "Há um trecho que não pode ser editado aqui, e ele ficou no lugar. Para tirar, use Remover trecho."
- It isn't copied with the text around it.
- Its moves go over a whole list, never into it.

## Header and footer (AC-78, AC-79)

Clicking the header or footer on the page, or its item in "Inserir", selects it and shows its card. Their text is typed in the card, not on the page. When absent, the page shows a dashed area "Adicionar cabeçalho" / "Adicionar rodapé" (a real button).

**Card "Cabeçalho"**

| Label | Type | Required | Default | Message | API field |
|---|---|---|---|---|---|
| Mostrar cabeçalho | `Switch` | no | on when added | | `header` (absent when off) |
| Logotipo | `RadioGroup`: "Logotipo da companhia", "Logotipo do modelo", "Sem logotipo" | yes | company when it has a logo, else "Sem logotipo" | "Escolha ou envie o logotipo do modelo." | `header.logo` |
| Título | `Input`, counter from 48 | yes | the template's name, cut at 60 | "Escreva o título do cabeçalho." | `header.title` |
| Subtítulo (opcional) | `Textarea` of 2 rows, no line breaks, counter from 96 | no | empty | "O subtítulo pode ter no máximo 120 caracteres." | `header.subtitle` |

"Logotipo do modelo" follows `builder-header-logo.md` (send, "Escolher entre os já enviados"), with the library of `designed-editor-blocks.md` and purpose `logo` (1 MB). "Logotipo da companhia" without a logo shows "A companhia não tem logotipo." with the link "Abrir os dados da companhia" (`/companhia#logotipo`), or "Peça a um dono da companhia." for who can't change it. Help: "O título quebra em mais linhas se for grande. Ele nunca cobre o logotipo."

**Card "Rodapé"**

| Label | Type | Default | Message | API field |
|---|---|---|---|---|
| Mostrar dados da companhia no rodapé | group of `Checkbox`: "Nome da companhia", "CPF/CNPJ", "Inscrição estadual", "Endereço" | name and CPF/CNPJ | | `footer.company` |
| Texto do rodapé (opcional) | `Input`, counter from 96 of 120 | empty | "O texto do rodapé pode ter no máximo 120 caracteres." | `footer.text` |

Help: "O rodapé sai em todas as páginas. O número do documento e a página saem sempre. Dado que faltar no cadastro fica de fora."

## Draft, published and old layout

| Situation | What shows |
|---|---|
| New draft | badge "Rascunho" |
| Draft of version 2 or later | also the line "A versão {n} continua valendo até você publicar este rascunho." |
| Published, no draft | today's `Empty` "Este modelo está publicado" with "Criar nova versão"; no editing |
| Draft in the old layout (AC-99) | the same sheet with the old metrics. "Cabeçalho", "Rodapé", "Estilo", images and tables are offered. The first use opens `AlertDialog` "Usar o novo visual?" with "Este modelo vai usar o novo visual. As versões já publicadas e os documentos emitidos não mudam." and "Cancelar" (focus) / "Continuar". "Continuar" calls `POST /printable-forms/templates/convert-definition`, then does the action |
| Just converted | toast "Modelo no novo visual." with "Desfazer"; "Desfazer" in the toolbar also goes back while the editor is open |

Opening, saving or publishing never converts. Style, header and footer changes are in the same undo history as the text.

## Saving and conflict (two tabs, another person, Claude)

Autosave, `SaveStatus` and leaving stay as `document-editor.md`.

- When the tab gets focus again, read the template. If `row_version` changed and nothing here is unsaved: reload the draft in place and say "Rascunho atualizado." (with Claude's mark when it applies). If something is unsaved: open the conflict now.
- 409 on save or publish: `AlertDialog` "Este rascunho mudou", "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual. O que você mudou depois do último salvamento será perdido.", buttons **"Recarregar"** and **"Ver meu texto"**.
- "Ver meu texto" closes the dialog. The page stays with her text, read-only and selectable for copying, with a fixed `Alert` `warning`: "Suas mudanças não estão sendo salvas. Copie o que precisar e recarregue." and "Recarregar". Autosave and "Publicar" are off.

## States

| State | What the user sees |
|---|---|
| Loading | real name; `Skeleton` of toolbar, sheet and panel |
| Load failed | `Alert` `destructive` "Não foi possível abrir o modelo." and "Tentar de novo" |
| Fonts still loading | the sheet `Skeleton`; never the text in a substitute font |
| Empty body | hint on the sheet: "Escreva o texto ou insira um quadro resumo." |
| Page preview failed or busy | today's `notice` above the sheet; page marks are removed; typing and saving go on |
| 403 on open | `ForbiddenState` |
| 403 on a save (permission removed) | `Alert` `destructive` "Você não pode mais mudar modelos. Suas mudanças não foram salvas. Peça a um dono da companhia." Page read-only and copyable |
| 404 | "Voltar para Modelos" |
| Archived | today's alert; page and panel read-only |
| 422 | today's marks; new paths `header.title`, `footer.text`, `style.accent`, `body.<i>.image_id`, `body.<i>.rows.<r>.<c>` focus their card or cell |

## Long names

- Template name in the toolbar: one line, truncated, full in `title` and in the rename dialog. The status badges and "Publicar" never wrap off screen; `SaveStatus` moves to a second line first.
- Partner names and addresses appear only as chips here; the print is protected by the engine (AC-85).
- Header title and subtitle and footer text wrap on the sheet.

## Phone (< 768 px, AC-89)

```
+------------------------------+
| < Modelos                    |
| Contrato de compra           |
| [Documento] [Rascunho]  [...]|
| [Parágrafo v] N I S [...]    |
| [Inserir] [Variável] [Tabela]|
|  Ajustar | 100%    [Ver]     |
|  +------------------------+  |
|  |  page, fits width      |  |
|  +------------------------+  |
+------------------------------+
| Salvo  [Ajustes] [Publicar]  |
+------------------------------+
```

- The sheet fits the width by default. "100%" scrolls both ways and is the way to write comfortably; the line "Toque em 100% para escrever." shows once per visit.
- "Mais ações do modelo" is beside the badges. While the page scrolls, the toolbar stays under the app's header and the row with "Ajustar" goes with the page.
- The tools take three rows. The short labels "Variável" and "Ver" have the full names "Inserir variável" and "Ver como imprime". "Tabela" shows only while the cursor is in a table.
- "Ajustes" opens a bottom `Sheet` with the selected item's card and the two tabs.
- The app's bottom bar is hidden on this screen; the editor's bar takes its place and "< Modelos" leads out.
- Allowed: text, style, header, footer, image size and alignment, column width by number, add and remove rows and columns, send an image (file or camera), publish. Nothing depends on drag or hover.

## Keyboard and screen reader

- Today's rules stay: Alt+F10 to the toolbar, Esc back to the text, Ctrl+B/I/U, Ctrl+Z/Y, `[` for variables.
- Tab order: toolbar, "Ver como imprime" and zoom, page, panel, footer of the page region.
- The header, footer, images and tables are reached with the arrows; a selected block has a 2 px `ring` and a polite announcement ("Imagem selecionada."). **Alt+Enter** on a selected block moves focus into its card; **Esc** in the card returns to the block.
- Page-end marks are `aria-hidden`; the page count is announced once when it changes.
- The sheet's text color and accent keep 4,5:1; disabled controls have a visible reason.

## Known limits

- **Page marks are approximate.** `page_starts` says only which block is the first to begin on each page. When the paragraph or list before it continues on that page, the page starts inside that block, some lines above the mark. "Ver como imprime" shows the exact place.
- **A draft changed elsewhere** with nothing unsaved here is loaded again on window focus: the screen is built anew, so the cursor, the scroll and the undo history start over.
- **Fonts:** the four DejaVu Sans files add up to 2.7 MB and load on the first visit, with a placeholder sheet meanwhile. If a font doesn't load, the text shows in the browser's own font with the notice and "Tentar de novo".

## Reuse

`DocumentWorkbench`, `prose-editor`, `editor-toolbar`, `variable-picker`, `panel/*`, `save-status`, `publish-problems`, `PagesPreview`, `useMediaQuery`, today's conflict and leave dialogs and texts. New, local to `features/printable_forms`: `PageSurface`, `HeaderCard`, `FooterCard`, `PageEndMark`.
