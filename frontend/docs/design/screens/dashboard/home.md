# Home, "Dashboard": the cards

**Route:** `/` (and the stable alias `/painel`, see Q-H1) · **Layout:** App · **Users:** owner or manager (the figures they follow), office clerk, any member who has a card or reads contracts · **Permission:** none to open; each card follows its own source's permission · **Company kinds:** every kind; the catalog and the suggestions follow the company's modules and kind · **Backlog:** #80, slice S1

Rules: `docs/product/features/custom-dashboard.md` (AC-1, AC-4 to AC-8b, AC-15, AC-16), `docs/product/features/custom-dashboard-grid.md` (AC-61 to AC-68), `docs/adr/0030-custom-dashboard.md` (D2, D6, D7, D11) and its OpenAPI fragment. Patterns: `design-system.md` 3.5 (page header), 6.5 (confirmations), 6.6 to 6.8 (states, toasts), 6.21 (order buttons), 7.1, 7.2, 7.10, 7.12 (figures), 8 (permissions), 9 (errors), 10 (accessibility), 11 (voice).

The files of this folder:

| File | What it specifies |
|---|---|
| `home.md` (this one) | the page, the cards, who lands here, the states with no card, loading and partial failure, refresh, reorder, remove, starting over, conflict, busy |
| `card.md` | one card on the page: its anatomy, formats, units warning, one line per harvest, and every card state |
| `card-editor.md` | the page that creates and edits a card: title, size, format, preview, saving, conflict |
| `formula-bar.md` | "Fórmula": the formula as text, with its list, its messages and the filters of each figure |
| `suggestions.md` | the ready-made cards: how "Usar cards prontos" fills an empty dashboard |
| `texts.md` | every pt-BR text of #80 in one table, with the ones that need the user's approval marked |
| `wiring.md` | the plan to put the parts of the grid, the charts and the formula bar on the page, slice by slice |

## Purpose

One page with the member's figures: the cards. The page is read-first: values are computed live when it opens and on "Atualizar". Editing is one click away and never mixed with reading, except in "Editar".

"Avisos" left the page on 2026-12-26, by the user ("ainda está aparecendo o dashbaord acima, eu quero que você remova isso, deixe apenas os cards"). Its three notices are not drawn anywhere else; "Contratos sem via assinada", "Contratos: a entregar" and "Contratos: a receber" stay in the list of elements.

## Who lands here (AC-1, Q-B)

| Member | `/` does |
|---|---|
| Has at least one card, or has `contract:read` | shows this page |
| Has neither | redirects to the first menu entry, as today (`navigation.md`, Q144); nobody lands on an empty page |

The contracts' permission still counts, as it did with the notices: an owner with no card yet lands here and sees the empty dashboard. Nothing is read to decide it but the layout.

The sidebar entry **"Dashboard"** (group "Geral", `LayoutDashboard`) is visible only to who may read some figure of the catalog (AC-66): owner or any of `account:read`, `title:read`, `stock_balance:read`, `contract:read`, and in a cerealista also `finance_report:read`, `receiving_capacity:read`, `board_price:read`. **A figure added to the catalog with another permission changes this list** (`src/lib/navigation.ts`). It opens `/painel`, which always renders this page and never redirects (Q-H1). `/` keeps the landing rule above. `alsoActiveFor: ['/']` so the entry is current on both addresses.

Opening the page writes nothing: `/` lands here for a member without `contract:read` only after they have a card.

## Layout

Desktop (1280 px), a member with 5 cards, one of them with one line per harvest:

```
+-----------------------------------------------------------------------------------------+
| Dashboard                                                                               |
|                                                                                         |
|                                            Atualizado às 14:32  [Atualizar] [Editar] [Adicionar card] [⋯]
| 5 de 24 cards                                                                           |
| +---------------------+ +---------------------+ +---------------------+                 |
| | Saldo das contas  ⋯ | | A receber em aberto⋯| | A pagar em aberto ⋯ |                 |
| |                     | |                     | |                     |                 |
| | R$ 182.340,55       | | R$ 96.210,00        | | R$ 41.870,30        |                 |
| | Todas as contas     | | Sem data limite     | | Sem data limite     |                 |
| +---------------------+ +---------------------+ +---------------------+                 |
| +---------------------+ +-------------------------------------------+                   |
| | Caixa projetado   ⋯ | | Estoque · Milho                         ⋯ |                   |
| | R$ 236.680,25       | | Milho 2026/27            1.200,00 sc      |                   |
| | Saldo + A receber   | | Milho safrinha 2027        800,00 sc      |                   |
| | − A pagar           | | Safra atual · do estoque da companhia     |                   |
| +---------------------+ +-------------------------------------------+                   |
+-----------------------------------------------------------------------------------------+
```

Regions, top to bottom:

1. **`PageHeader`**: `h1` "Dashboard", no description, no actions (the actions belong to the toolbar).
2. **The cards:** a toolbar and the card grid. No heading is shown; an `h2` "Cards" stays for screen readers only, so the order of headings is `h1`, `h2`, `h3`. When it takes the focus, the ring is drawn around the whole section.

### The toolbar of the cards

| Item | Component | What it does |
|---|---|---|
| "5 de 24 cards" | muted text, `tabular-nums` | the count against the limit; only when there is at least one card |
| "Atualizado às 14:32" | muted text, `time` | `evaluated_at` of the last answer, in Brasília time (11, "A figure read live") |
| "Atualizar" | `Button` `outline` `sm`, icon `RefreshCw` | reads the values again (all cards); pending: `Spinner` + "Atualizando…" |
| "Adicionar card" | `Button` `default` `sm`, icon `Plus` | goes to `/painel/novo` (`card-editor.md`). It is the page's one primary action |
| ⋯ | `DropdownMenu`, `Button` `ghost` `icon`, name "Mais ações do dashboard" | "Voltar ao dashboard pronto"; not shown to a member who may read nothing |

With no card there is no toolbar: the states below carry the actions. At 24 cards "Adicionar card" is `disabled` and the line "O dashboard tem o máximo de 24 cards. Remova um para adicionar outro." is shown beside it (not a tooltip only).

Phone (360 px): a row with "Atualizado às 14:32" and the count; then "Adicionar card" full width at 44 px; "Atualizar" and ⋯ as 44 px buttons in the same row as the timestamp. See Responsive.

### The grid

The cards sit on 12 columns, each one in its own cells (AC-70, `lib/grid/`). Rows have a fixed height of `5rem` (80 px, proposed) with `gap-4`, so 2 rows are 176 px: a card never changes height when its value arrives.

- **A card without a place** (every card of release 1) is placed when the page opens: width 1, 2 or 3 is 4, 8 or 12 cells; 2 rows, or 3 with one line per harvest; left to right in the stored order, after the last row of the cards that have a place. **Nothing is written.**
- **Empty rows close by themselves** (D-3, decided on 2026-12-25), on opening and in each change of "Editar"; empty cells beside or under a card stay. Opening still writes nothing: the stored rows change only with "Salvar" in "Editar".
- **The last row is 999.** A card pushed below it, or with no place left after it, goes to the first free place from the top.
- **Order:** the cards are in the DOM by row, then by column, so what is read and what Tab follows is what is seen, on every width.
- **640 to 1023 px:** two columns; a card wider than 6 cells takes both. **Below 640 px:** one column. In both, a card grows with its content, from a minimum of 144 px, and nothing is hidden.
- **Below 1024 px the order is the phone's own** (AC-86): first the cards with a stored `phone`, by it, then the others in the reading order of the grid. A dashboard whose order was never changed on the phone follows the grid.
- A save sends the cards in reading order, with the places they came with.

The card itself is specified in `card.md`.

## No card (AC-61 to AC-68)

A dashboard with no card opens empty and writes nothing (user, 2026-12-26: "não, pode manter vazio"). The ready-made cards come only by click (`suggestions.md`). A dashboard that holds only cards this version does not know is not empty.

| Case | What the member sees |
|---|---|
| No card: new member, or the last one was removed | `Empty`, icon `LayoutDashboard`, "Seu dashboard está vazio." / "Adicione cards e arrume do seu jeito.", with "Adicionar card" (`default`) and "Usar cards prontos" (`outline`) |
| Filling | "Montando seu dashboard…" (a polite status says it too) and 3 skeleton cards |
| It failed | `Alert` `destructive` "Não foi possível montar o seu dashboard." with "Tentar de novo", and "Adicionar card" below. The page never repeats the attempt by itself |
| Nothing has a value yet | `Empty`, icon `LayoutDashboard`, "Ainda não há números para mostrar." / "Eles aparecem quando a companhia tiver registros.", with the same two buttons |
| The member may read no figure | `Empty`, icon `Lock`, "Você ainda não pode ver dados no dashboard." / "Peça a um dono da companhia para liberar o acesso.", **no buttons** |

"May read" is the same rule as the menu entry (Who lands here), so the two never disagree. The buttons are 44 px on phones, stacked.

## States of the section

| State | What the member sees |
|---|---|
| **Loading, first load** | The layout (`GET /dashboard`) is fast: as soon as it arrives, each card is drawn with its **real title** and a `Skeleton` in the value's place (the card's shape; no layout shift), `aria-busy="true"` on the grid. While the layout itself loads: 3 skeleton cards in the grid. "Atualizado às …" is not shown yet |
| **Layout failed** (`GET /dashboard` error) | `Alert` `destructive` in the section "Não foi possível carregar o seu dashboard." with "Tentar de novo" (reads only the layout and the values again). |
| **Values arrived** | the cards with their values; "Atualizado às 14:32"; a polite status "Dashboard atualizado às 14:32." for screen readers |
| **One card failed** (state `failed`) | that card shows "Não foi possível calcular." with its own "Tentar de novo"; the other cards are untouched (AC-6, `card.md`) |
| **All values failed** (the request itself: network, 500) | `Alert` `destructive` on top of the grid "Não foi possível calcular os números do dashboard." with "Tentar de novo"; the cards stay drawn with their titles and the failed body **without** their own button (the Alert's button is the retry) |
| **Busy** (503 `busy`) | the page retries **once after 2 s** by itself (the cards keep their skeletons); if it is busy again, `Alert` `warning` "O dashboard está ocupado. Tente de novo em instantes." with "Tentar de novo" |
| **Refreshing** (`Atualizar`) | old values stay at `opacity-60`, `aria-busy="true"`, the button shows "Atualizando…"; no skeleton, no layout shift; on error the old values stay and a toast says "Não foi possível atualizar o dashboard." (stays until dismissed, 6.8) |
| **Dashboard too heavy** | the API refuses a save or a preview that needs more than 48 source reads with 422 `invalid`. The text is shown in an `Alert` `destructive` at the place of the action (the editor, the layout save): "O dashboard tem dados demais para calcular de uma vez. Remova alguns cards." with no retry button; the member removes a card |
| **No permission for a card** | per card, `card.md`. The page itself never shows a "no permission" screen |

Values are read when the page opens and on "Atualizar" only. **No automatic refresh on window focus**: each evaluation is bounded and capped per member and company (ADR 0030 D7), and a refresh on every focus would spend that budget for no new information. Q-H4 asks the user.

## Card menu: edit and remove

Each card has a ⋯ `DropdownMenu` (`Button` `ghost` `icon`, name "Ações do card {título}"): **"Editar"** (goes to `/painel/{id}`) and **"Remover"** (`ConfirmDialog` `simple`):

- Title: "Remover o card {título}?" (the member's own title, cut at 40 characters with "…" in the dialog title).
- Body: "Ele sai do seu dashboard. Os outros cards não mudam. Esta ação não pode ser desfeita."
- When other cards use it (AC-105): "Ele sai do seu dashboard. 1 card usa este na fórmula e vai parar de mostrar o valor: {título}. Esta ação não pode ser desfeita.", or "{n} cards usam este na fórmula e vão parar de mostrar o valor: {títulos}." It is the same dialog for a card of a newer version.
- The last card gets the same body.
- Buttons: "Cancelar", "Remover" (`destructive`). Pending "Removendo…".
- Call: `PUT /dashboard` with the current `version` and the cards without it. Success: toast "Card removido."; the layout takes the answer's `version`; the values already read stay (no new evaluation). Focus goes to the next card's ⋯ button, or to "Adicionar card" when it was the last, or to the heading of the state with no card when none is left.
- A card this version does not know also goes in `remove_unsupported` (`card.md`).
- 409 `conflict`: see Conflict below. 422: toast with the API's message.

A member sees the ⋯ menu on every card, including cards in `no_permission`, `unavailable` or `failed`, so a card that cannot be read can always be fixed or removed.

## Editar

"Editar" (`outline`, `Pencil`) in the toolbar turns the grid into the edit mode (AC-71 to AC-78, `components/edit-grid.tsx`). What follows is from 1024 px; "On the phone" below says what changes under it.

- **Toolbar:** "Salvar" (`default`, disabled without a change; pending "Salvando…"), "Cancelar", "Desfazer" and "Adicionar" (`outline`), and the line that explains the keyboard. "Atualizar", "Adicionar card" and the panel's ⋯ menu are not shown.
- **Grid:** the cells show behind the cards as light `muted` lines that fade in. The values already read stay; the server is asked only for the value of a new element, of one whose filters or format changed, and of the cards that use it. A card has no link and no new try; "Ver tudo" still works.
- **Charts while editing:** they stay, and the ones not read yet are read as on the page. A new chart, or one whose options changed, goes first in the same queue, never more than two at a time; one given up is dropped. When the dashboard changed in another tab, each number and each chart goes on showing what its card in the edit says.
- **Each card** has, in place of its menu, a handle ("Mover: {título}", `GripVertical`) and a ⋯ button ("Ações do card {título}").
- **Handle, by keyboard:** Enter or Space takes the card (a ring around it, `aria-pressed`), the arrows move it, Shift with the arrows resizes it, Enter or leaving the handle drops it, Esc puts it back. The page follows the card and the focus stays on the handle.
- **Background** (2026-12-26): small dots at the corners of the cells, `input`, with no lines and no fill, from 1024 px. They take no room.
- **Dragging** (AC-79 to AC-81, `components/use-drag.ts`): with a mouse, by any part of the card but its buttons; by touch or pen, only by the handle, so a finger on the card scrolls the page. The card follows the pointer, a soft mark shows the cells where it lands, and the others make room. The right side, the bottom and the corner (the corner also by touch) resize it. Near the top or the bottom of the window the page scrolls, faster the deeper the pointer is in the edge, down to the end of the grid. The card also follows the wheel, and goes back when the window gets narrower than 1024 px. Dropping is one change; Esc, or a pointer that is lost, puts the card back. See "Motion".
- **Motion** (2026-12-26, "eu achei que ficou muito \"duro\", quero algo mais suave ao arrastar os cards"):
  - A card that changes cell glides there: 200 ms, `ease-app`, by `transform` only. A card pushed because another one got taller, as below 1024 px when the values arrive, takes its new place at once. This holds for the neighbours of a dragged or resized card, when empty rows close, when a card is added or removed, in a move by the keyboard and in "Subir" / "Descer". A card that changes direction halfway goes on from where it is.
  - The dragged card lifts (scale 1.02, `shadow-md`), follows the pointer once per frame and glides into its cell on the drop, or back on Esc, a lost pointer or another tab in front.
  - In a resize an outline follows the pointer and settles on the cells at the release. The card under it changes cell by cell, so a chart is drawn again only then.
  - The mark is `primary` at 10% with a soft border, fades in and out and glides between cells.
  - A change of cell draws again only the card that changed size: the others keep what they show and only change place, and only those on the screen glide.
  - Hysteresis: the cell changes only when the pointer passes the middle between two cells by 15% of a cell.
  - With "reduce motion": no movement, no scale, no fade.
- **"Adicionar"** (AC-82, AC-83, `components/gallery.tsx`) opens a list beside the grid, at its right, that stays on the screen while the page scrolls. It is above the grid below 1024 px, and wherever the area is narrower than 53 rem, as in a window of 1024 px with the menu open or with a large text: beside the list, the numbers of the cards 3 cells wide would have no room. On top, a search ("Buscar número ou gráfico") and "Fórmula", a link to the page of a new card. Then the figures and the charts the catalog answers, by group ("Compras e vendas" has only charts; a chart has a small drawing of its kind at its right, columns or bars, hidden from a screen reader, which reads "gráfico de colunas" or "gráfico de barras" after the name), from `galleryGroups` in `lib/gallery.ts`, the one list that a new kind of element joins. Esc or "Fechar" closes it, with focus back on "Adicionar".
  - **Click, tap or Enter** on a chart opens its preview (below), and on a number puts the element in the first free place after the last one, with the size of a "Pequeno" card (3 rows when it has one line per harvest); a chart starts at 6 × 4, or 6 × 5 in bars (AC-97), so that the card draws the model its preview showed, with 6 months or "Este mês". A chart that is dragged takes the first grain product by name, or the first category of the catalog, when it needs one; the preview asks for it. A chart that needs a choice the company does not have yet is not in the list. The focus stays in the list, the page shows the element, and the status says its place.
  - **Dragging** it to the grid, with a mouse by any part and by touch or pen only by the grip, marks the cells and shows the element with its value. The drag starts when the pointer leaves the list, so a click that slips is still a click. Dropping it outside the grid, or Esc, adds nothing.
  - With 24 cards the list adds nothing, opens no preview, and says why; each line has the reason as its description.
  - **Preview of a chart** (G15, AC-108 to AC-113, `components/chart-preview-panel.tsx`), in the place of the list. Built in code, not verified.
    - From top to bottom: "Voltar", the name of the chart, one line saying what it shows (`CHART_LINES`), the choice it needs, the real chart, and "Adicionar", which stays at the bottom of the panel while it scrolls. Beside the grid, the panel is at most the height of the window less 16rem, so "Adicionar" is on the window before the page scrolls, however long the chart.
    - The chart has the columns or the bars with their notes, no title of its own and no "Ver tudo"; a screen reader has the table. It uses the member's own figures, by one `POST /dashboard/charts/preview` for the chart opened. The lines of the list ask for nothing. The chart asks again, once, when it is on the grid.
    - **Choice with no default:** a product, or the category of "Uma categoria por mês". The preview asks for it and says "Preencha o que falta para ver o resultado."; "Adicionar" without it adds nothing, puts the focus on the field and says "Falta escolher o produto em {gráfico}." or "Falta escolher a categoria em {gráfico}.". A crop or a harvest starts with the one in progress, or the newest.
    - "Adicionar" puts the chart where the list puts a number, and the list comes back with the focus on its line. "Voltar" or Esc adds nothing and does the same, with the search kept.
    - Loading, no data, no permission, failure and busy are those of the editor's preview (`card-editor.md`). A choice the server refuses (422) shows the API's message under its field, so another one can be chosen; in a chart with no choice the message is above "Adicionar", which does nothing. When the dashboard gets full with the preview open, "Adicionar" does nothing and the reason is above it.
    - The focus starts on the name of the chart, described by its line.
    - Beside the grid, the panel gets 28rem wide over the last cards, and the grid does not move. While the keyboard focus is on the grid, or a card is taken or has its ⋯ menu open, it goes back to the width of the list, so it never covers the focused card. Above it, the panel takes the whole width, up to 70% of the height of the window, with targets of at least 44 px below 1024 px. "Modelo" is not offered there.
- **Panel of an element** (`components/card-panel.tsx`), in the place of the list: title, filters and format; for a formula, title and format; for a chart, title and the options of `charts.md`, changing the chart included. It opens from "Detalhes do número", or "Detalhes do gráfico", in the ⋯ button, and by itself, with focus on the field, for an element that needs a choice. The card on the grid is the preview; one that starts to show a line per harvest grows, and the others make room. Changes in a row to one element are one change for "Desfazer", and none when they end where they started; when a filter is put back in them, the element and the others return to the places they had. After any other change in between, the element keeps the size it grew to. An element not saved yet has "Remover".
- **"Salvar" with a choice missing** saves nothing: an `Alert` says "Falta escolher o produto em {card}." (or the problem of the title or of the filter), and the panel opens at the field.
- **⋯ button:** a `Popover` with "Mover" (four arrows) and "Tamanho" ("Pequeno", "Médio" and "Largo", which are 4, 8 and 12 cells wide, and one-cell steps), and "Modelo", from the richest to the simplest: the one shown is pressed, and one that needs more cells is not selectable and says "precisa de 8 por 6". Each option has a small drawing of how it looks (`components/chart-drawing.tsx`), and the one shown also has a border and a check mark (AC-112; built in code, not verified). With more than one that fits, the richest is the automatic choice; the only one that fits is kept as chosen. A number that reads only past figures has no "Modelo" until the catalog arrives. A number with one line per harvest and a card of a newer version have no "Modelo". It stays where it opened while the card moves, so the arrow stays under the pointer. The moves and sizes done in a row while it is open are one change, and so are the models chosen in a row.
- **One step always shows something:** a step that only pushes a card that comes back when the rows close goes on until the places change. At the edges and at the limits of size it stops. Every step is computed from the places at the start of the change, so going back returns everybody.
- **What counts as a change** is the content: an element added and removed, or a title typed back, leaves nothing to save.
- **Status** (polite), only when the place changes and not while a title is typed, after taking, each step, putting back and undoing: "{título}, coluna {n}, linha {n}, {largura} por {altura}".
- **"Desfazer"** returns the last change, one at a time; after the first change is undone, focus goes to that card's handle, or to "Adicionar" when the card is gone.
- **"Salvar":** one `PUT /dashboard` with every card in reading order, each with its `grid`; everything else goes as it came. Then the normal mode, with focus on "Editar".
- **"Cancelar"** with changes, a link to another page, the browser's Back, the company menu (another company, "Criar companhia", "Companhias removidas"), or "Sair": `ConfirmDialog` "Descartar as alterações?", or "Sair antes de terminar de salvar?" while it saves (`system/patterns-forms.md`). Closing the tab uses the browser's warning. **Limit:** Back asks only where the browser lets a page hold it (`patterns-dialogs.md`, "Back"); elsewhere, and in the other forms of the project, an edit not saved is lost there. Without changes, nothing is asked and nothing is written.
- **409:** the dialog of Conflict adds "Se você recarregar, esta edição será perdida.", with "Voltar" (the edit stays on the screen, focus on "Salvar") and "Recarregar". **422:** an `Alert` with the API's message. **Any other failure:** an `Alert` with "Tentar de novo", and the edit stays.
- **"Remover"** in the ⋯ button takes the card out of the edit, with no question, because "Desfazer" brings it back and only "Salvar" writes. A `ConfirmDialog` asks first when other cards use it (it names them) only; the "Remover" of the panel does the same. "Cancelar" gives the focus back to where it was asked. The cards that used it show "O card usado nesta fórmula foi removido." at once. A card of a newer version also goes in `remove_unsupported`.
- **On the phone, below 1024 px** (AC-85, AC-86): each card has "Subir" (`ChevronUp`), "Descer" (`ChevronDown`) and ⋯, 44 px, in a row under the title; ⋯ has only the details and "Remover". The line "O tamanho se muda no computador." takes the place of the keyboard's. No handle, no drag, no size.
  - "Subir" and "Descer" change **only** the order of the phone: "Salvar" writes `phone`, 0, 1, 2…, on every card, and the same `grid` each one had on the screen. Going back step by step to the order before leaves nothing to save.
  - Without a press of them, no `phone` is written. A new card gets none: it is last on the phone when the phone has its own order, and at the end of the grid in any case.
  - The status says "{título} movido para a posição 2 de 5."; after adding, "{título}, 5 de 5". The focus stays on the button pressed, or goes to the other one at the ends, and the page follows the card.
- **A window that gets narrower** keeps the edit, the toolbar and the list, where a tap adds at the end of the grid; the handles come back at 1024 px.

## Voltar ao dashboard pronto (reset)

"Voltar ao dashboard pronto" in the ⋯ menu, only with at least one card and for a member who may read some figure. `ConfirmDialog` `simple`:

- Title: "Voltar ao dashboard pronto?"
- Body: "Todos os seus cards saem e o dashboard pronto entra no lugar. Esta ação não pode ser desfeita."
- Buttons: "Cancelar", "Voltar ao dashboard pronto" (`destructive`); pending "Montando seu dashboard…".
- Call: one `POST /dashboard/suggestions` with `{ version, replace: true }`. The server works out the cards first and replaces all of them in one write, so no failure loses a card. Focus goes to the section heading and the values are read again.
- The answer has the same `version`: nothing is suggested now. The cards stay and a toast (info) says "Ainda não há números para o dashboard pronto. Seus cards continuam aqui."
- An error, whatever it is: the page reads the layout again before it says anything. A new `version` means it was done, and the new cards show; the same one keeps the cards, with the toast "Não foi possível voltar ao dashboard pronto. Seus cards continuam aqui."; if this read fails too, the toast is "Não foi possível voltar ao dashboard pronto. Recarregue a página para conferir seus cards."
- A stale `version` is a conflict (below).

## Conflict (409 `conflict`, ADR 0030 D2)

The same member opened the dashboard in two tabs or on two devices, and the other one saved first. Every write of the home (remove, "Salvar ordem", "Voltar ao dashboard pronto") and of the editor can answer 409 `conflict`.

`AlertDialog` (closes only by its button; focus on it):

```
+--------------------------------------------------+
| O dashboard foi alterado em outra tela           |
| O dashboard foi alterado em outra tela.          |
| Recarregue para ver a versão atual.              |
| (when the member had changed the order:)         |
| A nova ordem não foi salva.                      |
|                         [ Recarregar dashboard ] |
+--------------------------------------------------+
```

- The body is the API's `message`, as it comes (6.8), plus, for the reorder mode, the line "A nova ordem não foi salva." and, for a removal or a clear, nothing more.
- "Recarregar dashboard" reads `GET /dashboard` and `GET /dashboard/values` again, leaves the reorder mode, closes the dialog, and moves focus to the section heading. A removal or clear the member wanted is **not repeated** by itself: they look at the current panel and do it again if it still makes sense.
- The editor's conflict is different (the typed card is kept): `card-editor.md`.
- A 409 while "Usar cards prontos" runs opens no dialog: `suggestions.md`.

```mermaid
flowchart TD
  A[Member does a write: remove, Salvar ordem, Voltar ao dashboard pronto] --> B{PUT or POST with version}
  B -- 200 --> C[Toast, new version, keep values]
  B -- 409 conflict --> D[AlertDialog: O dashboard foi alterado em outra tela]
  D --> E[Recarregar dashboard: GET layout + values]
  E --> F[Member sees the current panel and decides again]
  B -- 422 invalid --> G[Alert with the API message at the action]
  B -- 403 --> H[Page error state: Sem permissão]
```

## Components

`PageHeader`, `Card` (`CardHeader`, `CardContent`), `Button`, `DropdownMenu`, `Empty`, `Alert` (`AlertTitle`, `AlertDescription`), `AlertDialog`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `Tooltip`, `sonner`. Icons: `LayoutDashboard`, `RefreshCw`, `Plus`, `Ellipsis`, `ChevronUp`, `ChevronDown`, `Lock`. Feature-local (`features/dashboard`): `DashboardHome` (the section), `DashboardToolbar`, `DashboardGrid`, `DashboardCard` (`card.md`), `OrganizeBar`, `ConflictDialog`.

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the layout, then the values | `GET /dashboard`, then `GET /dashboard/values` (the values start as soon as the layout has arrived) |
| Atualizar | reads the values again | `GET /dashboard/values` |
| Tentar de novo (a card) | evaluates only that card | `POST /dashboard/preview` with the stored card (Q-H3); the answer replaces that card's value only |
| Tentar de novo (section) | reads layout and values again | the two reads above |
| Adicionar card / Editar | goes to the editor | `/painel/novo`, `/painel/{id}` |
| Remover (confirmed) | removes the card | `PUT /dashboard` (`version`, cards without it) |
| Salvar ordem | saves the order | `PUT /dashboard` |
| Voltar ao dashboard pronto (confirmed) | replaces every card | `POST /dashboard/suggestions` (`version`, `replace: true`) |
| "Usar cards prontos", or "Tentar de novo" after it failed | fills the dashboard | `POST /dashboard/suggestions` (`version`) |

The page keeps the layout's `version` of its last read or write and sends it on every write. The catalog (`GET /dashboard/catalog`) is read when a card's filters, the editor, or the card menu's "Editar" needs it, not on every open of a populated page.

## Permissions and company kinds

- Opening the page needs nothing; A card whose source the member cannot read shows "Sem permissão…" and **is not removed** (AC-16); it comes back by itself when the permission returns.
- The catalog, and so the editor and the suggestions, offer only what the member may read and what the company's kind and modules have (AC-17): a farm never sees the lousa, the receiving capacity, the purchase side of contracts, or the position measures. A farm member **may** add "Contratos: a entregar" by hand.
- A member of two companies has one dashboard in each: switching company in the header reloads the page for the new company, with its own layout and `version`.
- Integration keys get 403 on the routes; not a screen concern.

## Responsive behavior

- **Below 640 px (360 px target):** one column; every card full width whatever its `width`; the toolbar as described; touch targets 44 px (⋯ at 44 px); the card's lines never scroll horizontally; the long titles wrap and are never cut.
- **640 to 1023 px:** two columns; a card wider than 6 cells spans both.
- **1024 px and up:** the 12-column grid.
- Reflow at 320 px and 400 % zoom: one column, nothing clipped.
- Dark mode: semantic tokens only.

## Accessibility

- `h1` "Dashboard"; `h2` "Cards", for screen readers only; each card is a `section` with `aria-labelledby` its title (`h3`). The grid is a plain list of sections in the reading order; the order of the DOM is the order of the layout on every width.
- The refresh result is announced by a polite status ("Dashboard atualizado às 14:32."); a loading grid has `aria-busy="true"`; no live region on the cards (they would read out on every refresh).
- Errors: `role="alert"` for the section's errors after an action; `role="status"` for the others. A card's own state is text in the card, read in its place, with an icon that is `aria-hidden`.
- Reorder: the buttons are real buttons in tab order with the card's title in their names; the position is announced politely; no gesture is required.
- Focus: after a removal, to the next card's menu (or the fallback above); after the conflict dialog, to the section heading; after "Voltar ao dashboard pronto" and "Tentar de novo", to the section heading; the dialogs return focus to their trigger when they close without removing it.
- Color is never the only signal: states carry an icon and words; negative money carries the minus sign.
- Contrast of every text and boundary follows `tokens-color.md` (muted text 4.5:1; card borders 3:1).
- `prefers-reduced-motion`: no skeleton shimmer, the spinner is static.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1, AC-61, AC-66 (the cards; who lands; the menu entry) | Who lands here, Layout |
| AC-62 to AC-65, AC-67, AC-68 (never empty, one fill, failure, nothing yet, starting over) | No card, Voltar ao dashboard pronto, `suggestions.md` |
| AC-5 (reorder, edit, remove; saved for that member and company only) | Editar, Card menu, Actions |
| AC-6 (each card on its own; "Não foi possível calcular."; "Tentar de novo"; "Atualizado às 14:32") | States of the section, `card.md` |
| AC-70, AC-71 (the opening only: every card on the grid, nothing written) | The grid |
| AC-15 (only the member's own dashboard) | Permissions (no screen shows another member's) |
| AC-16 (a lost permission keeps the card) | Permissions, `card.md` |
| AC-17 (catalog follows the kind) | Permissions |

## Open points

See the questions in the report and in `texts.md` (marked "approve"): Q-H1 (address of the page and the menu entry), Q-H2 (the editor as a page), Q-H3 (per-card retry through preview), Q-H4 (no refresh on focus).
