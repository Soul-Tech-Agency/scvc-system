# Home: "Avisos" and "Meu painel"

**Route:** `/` and `/painel` (both render this page; only `/` can redirect, ADR 0030 D11) · **Layout:** App · **Users:** owner or manager (the figures they follow), office clerk, any member who has a card or a notice · **Permission:** none to open; each card and each notice follows its own source's permission · **Company kinds:** every kind; the catalog and the suggestions follow the company's modules and kind · **Backlog:** #80, slice S1

Rules: `docs/product/features/custom-dashboard.md` (AC-1 to AC-8b, AC-15, AC-16), `docs/adr/0030-custom-dashboard.md` (accepted 2026-11-26, with its Delta 3 answering the designer's API questions Q-H1, Q-H2, Q-H3, Q-H5 and Q-H6; D2, D6, D7, D11) and its OpenAPI fragment. Patterns: `design-system.md` 3.5 (page header), 6.5 (confirmations), 6.6 to 6.8 (states, toasts), 6.21 (order buttons), 7.1, 7.2, 7.10, 7.12 (figures), 8 (permissions), 9 (errors), 10 (accessibility), 11 (voice).

The files of this folder:

| File | What it specifies |
|---|---|
| `home.md` (this one) | the page, "Avisos", "Meu painel", who lands here, the empty states, loading and partial failure, refresh, reorder, remove, clear, conflict, busy |
| `card.md` | one card on the page: its anatomy, formats, units warning, one line per harvest, and every card state |
| `card-editor.md` | the page that creates and edits a card: title, size, format, preview, saving, conflict |
| `formula-builder.md` | the "O que mostrar" block: the measure picker, the filters (product, safra, tipo, account, date), fixed numbers, operations, groups, and how it becomes the formula tree |
| `suggestions.md` | "Começar com sugestões" |
| `texts.md` | every pt-BR text of #80 in one table, with the ones that need the user's approval marked |

## Purpose

One page where the member sees, on top, what needs attention today ("Avisos", the cards that exist already) and, below, the figures they chose ("Meu painel"). The page is read-first: values are computed live when it opens and on "Atualizar". Editing is one click away and never mixed with reading, except the explicit "Organizar" mode.

## Who lands here (AC-1, Q-B)

| Member | `/` does |
|---|---|
| Has at least one card in "Meu painel", or an "Avisos" card they may see | shows this page, **on `/` itself, with no redirect** (`/` and `/painel` render the same page component; ADR 0030 D11). The check reads `GET /dashboard` (`cards` length above 0) together with the "Avisos" permissions |
| Has neither | redirects to the first menu entry, as today (`navigation.md`, Q144); nobody lands on an empty page |

The sidebar entry **"Resumo"** (group "Geral", `LayoutDashboard`) is visible to **every member of every kind** (it was `contract:read` only), because every member has a dashboard and the entry is how a member with no card starts building one. It opens `/painel`, which always renders this page and never redirects (ADR 0030 D11). `/` keeps the landing rule above. `alsoActiveFor: ['/']` so the entry is current on both addresses.

A member who opens "Resumo" with nothing yet sees the empty state of "Meu painel" below, and no "Avisos" section.

## Layout

Desktop (1280 px), a member with notices and 5 cards, one of them with one line per harvest:

```
+-----------------------------------------------------------------------------------------+
| Resumo                                                                                  |
|                                                                                         |
| Avisos                                                                                  |
| +-------------------------+ +-------------------------------------------------------+   |
| | Contratos sem via ...   | | Contratos: compra e venda                             |   |
| | 12  ...                 | | ...                                                   |   |
| +-------------------------+ +-------------------------------------------------------+   |
|                                                                                         |
| Meu painel                                 Atualizado às 14:32  [Atualizar] [Adicionar card] [⋯]
| 5 de 24 cards                                                                           |
| +---------------------+ +---------------------+ +---------------------+                 |
| | Saldo das contas  ⋯ | | A receber em aberto⋯| | A pagar em aberto ⋯ |                 |
| |                     | |                     | |                     |                 |
| | R$ 182.340,55       | | R$ 96.210,00        | | R$ 41.870,30        |                 |
| | Todas as contas e c…| | Todos os vencimentos| | Todos os vencimentos|                 |
| +---------------------+ +---------------------+ +---------------------+                 |
| +---------------------+ +-------------------------------------------+                   |
| | Caixa projetado   ⋯ | | Estoque · Milho                         ⋯ |                   |
| | R$ 236.680,25       | | Milho 2026/27            1.200,00 sc      |                   |
| | Saldo + A receber   | | Milho safrinha 2027        800,00 sc      |                   |
| | − A pagar           | | Safra atual · Estoque da companhia        |                   |
| +---------------------+ +-------------------------------------------+                   |
+-----------------------------------------------------------------------------------------+
```

Regions, top to bottom:

1. **`PageHeader`**: `h1` "Resumo", no description, no actions (the actions belong to "Meu painel").
2. **Section "Avisos"** (`h2`): the grid of notices **as they are today** (their own specs: `contract-signed-copies.md`, `contracts-totals-home-card.md`, the incomplete partners). Only the heading changes from "Precisa de atenção" to "Avisos". The "Saldos negativos" alert card of #72 is **not** there (decided 2026-11-26). The section is not drawn when no notice is visible. Notices cannot be removed, moved, or edited by the member and have no ⋯ menu.
3. **Section "Meu painel"** (`h2`): a toolbar and the card grid.

### The toolbar of "Meu painel"

| Item | Component | What it does |
|---|---|---|
| "5 de 24 cards" | muted text, `tabular-nums` | the count against the limit; only when there is at least one card |
| "Atualizado às 14:32" | muted text, `time` | `evaluated_at` of the last answer, in Brasília time (11, "A figure read live") |
| "Atualizar" | `Button` `outline` `sm`, icon `RefreshCw` | reads the values again (all cards); pending: `Spinner` + "Atualizando…" |
| "Adicionar card" | `Button` `default` `sm`, icon `Plus` | goes to `/painel/novo` (`card-editor.md`). It is the page's one primary action |
| ⋯ | `DropdownMenu`, `Button` `ghost` `icon`, name "Mais ações do painel" | "Organizar cards" and "Limpar painel" |

With no card the toolbar is only the section heading: the empty state carries the actions. At 24 cards "Adicionar card" is `disabled` and the line "O painel tem o máximo de 24 cards. Remova um para adicionar outro." is shown beside it (not a tooltip only).

Phone (360 px): the heading, then a row with "Atualizado às 14:32" and the count; then "Adicionar card" full width at 44 px; "Atualizar" and ⋯ as 44 px buttons in the same row as the timestamp. See Responsive.

### The grid

A 3-column grid on 1024 px and wider; 2 columns from 640 to 1023 px (a card of width 3 spans both); one column below 640 px. Each card's `width` (1, 2, 3) is how many columns it spans; the order of the layout is the reading order, left to right and then down. `gap-4`. The card itself is specified in `card.md`.

## Empty states (AC-2)

"Meu painel" has no card.

```
Meu painel
+-----------------------------------------------------------------+
|                          [LayoutDashboard 24 px]                |
|                       Seu painel está vazio                     |
|     Monte seu painel com os números que você acompanha.        |
|                                                                 |
|        [ Começar com sugestões ]   [ Adicionar card ]           |
|  As sugestões seguem o que a sua companhia usa e o que você     |
|  pode ver. Você muda ou remove qualquer uma depois.             |
+-----------------------------------------------------------------+
```

`Empty` with the icon `LayoutDashboard`, the title, the sentence from AC-2, "Começar com sugestões" (`default`) and "Adicionar card" (`outline`), and the muted help line below the buttons. The two buttons are 44 px on phones, stacked, the suggestions first. Variants:

| Case | What the member sees |
|---|---|
| The member may read at least one catalog measure | the state above |
| The catalog came back with **no measure** (the member may read nothing the company's modules have) | `Empty`, icon `Lock`, title "Você ainda não pode ver dados no painel", sentence "Peça a um dono da companhia para liberar o acesso.", **no buttons** |
| The catalog failed (500, network) | `Alert` `destructive` "Não foi possível carregar os dados do painel." with "Tentar de novo"; the two buttons are `disabled` until it loads |
| A suggestion call added nothing | the state stays and an `Alert` `info` says "Não há sugestões para o que você pode ver agora. Use “Adicionar card” para montar o seu painel." (`suggestions.md`) |

"Começar com sugestões" exists **only here** (AC-2: the action is offered only while the dashboard is empty). After "Limpar painel" the member is back at this state and gets it again.

## States of the section

| State | What the member sees |
|---|---|
| **Loading, first load** | the `h2` "Meu painel" is real. The layout (`GET /dashboard`) is fast: as soon as it arrives, each card is drawn with its **real title** and a `Skeleton` in the value's place (the card's shape; no layout shift), `aria-busy="true"` on the grid. While the layout itself loads: 3 skeleton cards in the grid. "Atualizado às …" is not shown yet |
| **Layout failed** (`GET /dashboard` error) | `Alert` `destructive` in the section "Não foi possível carregar o seu painel." with "Tentar de novo" (reads only the layout and the values again). "Avisos" is never blocked |
| **Values arrived** | the cards with their values; "Atualizado às 14:32"; a polite status "Painel atualizado às 14:32." for screen readers |
| **One card failed** (state `failed`) | that card shows "Não foi possível calcular." with its own "Tentar de novo"; the other cards and "Avisos" are untouched (AC-6, `card.md`) |
| **All values failed** (the request itself: network, 500) | `Alert` `destructive` on top of the grid "Não foi possível calcular os números do painel." with "Tentar de novo"; the cards stay drawn with their titles and the failed body **without** their own button (the Alert's button is the retry) |
| **Busy** (503 `busy`) | the page retries **once after 2 s** by itself (the cards keep their skeletons); if it is busy again, `Alert` `warning` "O painel está ocupado. Tente de novo em instantes." with "Tentar de novo" |
| **Refreshing** (`Atualizar`) | old values stay at `opacity-60`, `aria-busy="true"`, the button shows "Atualizando…"; no skeleton, no layout shift; on error the old values stay and a toast says "Não foi possível atualizar o painel." (stays until dismissed, 6.8) |
| **Dashboard too heavy** | the API refuses a save or a preview that needs more than 48 source reads with 422 `invalid`. The text is shown in an `Alert` `destructive` at the place of the action (the editor, the layout save): "O painel tem dados demais para calcular de uma vez. Remova alguns cards." with no retry button; the member removes a card |
| **No permission for a card** | per card, `card.md`. The page itself never shows a "no permission" screen |

Values are read when the page opens and on "Atualizar" only. **No automatic refresh on window focus** (unlike the "Avisos" counters): each evaluation is bounded and capped per member and company (ADR 0030 D7), and a refresh on every focus would spend that budget for no new information. Decided by the user (Q-H4).

## Card menu: edit and remove

Each card has a ⋯ `DropdownMenu` (`Button` `ghost` `icon`, name "Ações do card {título}"): **"Editar"** (goes to `/painel/{id}`) and **"Remover"** (`ConfirmDialog` `simple`):

- Title: "Remover o card {título}?" (the member's own title, cut at 40 characters with "…" in the dialog title).
- Body: "Ele sai do seu painel. Os outros cards e os avisos não mudam. Esta ação não pode ser desfeita."
- Buttons: "Cancelar", "Remover" (`destructive`). Pending "Removendo…".
- Call: `PUT /dashboard` with the current `version` and the cards without it. Success: toast "Card removido."; the layout takes the answer's `version`; the values already read stay (no new evaluation). Focus goes to the next card's ⋯ button, or to "Adicionar card" when it was the last, or to the empty state's heading when none is left.
- 409 `conflict`: see Conflict below. 422: toast with the API's message.

A member sees the ⋯ menu on every card, including cards in `no_permission`, `unavailable` or `failed`, so a card that cannot be read can always be fixed or removed.

## Organizar (reorder)

"Organizar cards" in the panel's ⋯ menu turns the section into the reorder mode (AC-5). **Nothing is saved until "Salvar ordem"** (ADR 0030 D11: every `PUT` writes an audit record, so no save per step).

```
Meu painel · Organizando
[ Salvar ordem ]  [ Cancelar ]     Use Subir e Descer para mudar a ordem.
+--------------------------+  +--------------------------+
| 1 de 5  Saldo das contas |  | 2 de 5  A receber ...    |
|          [Subir][Descer] |  |          [Subir][Descer] |
```

- The toolbar is replaced by "Salvar ordem" (`default`, disabled until the order differs from the saved one) and "Cancelar" (`outline`). The text "Use Subir e Descer para mudar a ordem." sits beside them.
- Each card shows a compact header ("2 de 5" and the title) and two icon buttons `Subir` (`ChevronUp`) and `Descer` (`ChevronDown`) named "Subir o card {título}" and "Descer o card {título}", `Tooltip` on desktop; the first cannot go up and the last cannot go down (`disabled`). **There is no drag**: the same rule as 6.21 ("no drag-only way"), and buttons work on a phone with one thumb. In the grid, "Subir" moves a card one place earlier in the reading order.
- While organizing, the values are hidden (a skeleton-free compact card shows only the title, the position, and the buttons), so the member moves cards of the same height and nothing recomputes. ⋯ menus, "Atualizar" and "Adicionar card" are not shown. Leaving the page or pressing Esc asks nothing if the order is unchanged; with a changed order the browser's `beforeunload` guard and a `ConfirmDialog` `simple` on "Cancelar" ("Descartar a nova ordem?" / "A ordem dos cards volta a ser a de antes." / "Voltar" and "Descartar") protect it.
- A polite status says "Estoque · Milho movido para a posição 1 de 5."; focus stays on the button just pressed (on the other one when it became disabled).
- "Salvar ordem": `PUT /dashboard` with the new order and the `version`. Success: toast "Ordem salva.", back to the normal mode with the values re-shown (the old ones, no new evaluation); focus on "Organizar cards"'s trigger (the ⋯ button).

## Limpar painel (reset)

"Limpar painel" in the ⋯ menu, only with at least one card. `ConfirmDialog` `simple`:

- Title: "Limpar o painel?"
- Body: "Todos os {n} cards saem do seu painel. Os avisos de cima não mudam. Esta ação não pode ser desfeita." With 1 card: "O card sai do seu painel. Os avisos de cima não mudam. Esta ação não pode ser desfeita."
- Buttons: "Cancelar", "Limpar painel" (`destructive`); pending "Limpando…".
- Call: `DELETE /dashboard` with `{ version }`. Success: toast "Painel limpo."; the empty state shows (with "Começar com sugestões" again); focus goes to its heading.
- A stale `version` is a conflict (below).

## Conflict (409 `conflict`, ADR 0030 D2)

The same member opened the dashboard in two tabs or on two devices, and the other one saved first. Every write of the home (remove, "Salvar ordem", "Limpar painel", "Começar com sugestões") and of the editor can answer 409 `conflict`.

`AlertDialog` (closes only by its button; focus on it):

```
+--------------------------------------------------+
| O painel foi alterado em outra tela              |
| Recarregue para ver a versão atual.              |
| (when the member had changed the order:)         |
| A nova ordem não foi salva.                      |
|                                  [ Recarregar painel ] |
+--------------------------------------------------+
```

- The body is "Recarregue para ver a versão atual." (the title already says what happened; the API's `message` is not shown), plus, for the reorder mode, the line "A nova ordem não foi salva." and, for a removal or a clear, nothing more.
- "Recarregar painel" reads `GET /dashboard` and `GET /dashboard/values` again, leaves the reorder mode, closes the dialog, and moves focus to the section heading. A removal or clear the member wanted is **not repeated** by itself: they look at the current panel and do it again if it still makes sense.
- The editor's conflict is different (the typed card is kept): `card-editor.md`.
- `dashboard_not_empty` (409) on the suggestions: `suggestions.md`.

```mermaid
flowchart TD
  A[Member does a write: remove, Salvar ordem, Limpar, suggestions] --> B{PUT or DELETE or POST with version}
  B -- 200 --> C[Toast, new version, keep values]
  B -- 409 conflict --> D[AlertDialog: O painel foi alterado em outra tela]
  D --> E[Recarregar painel: GET layout + values]
  E --> F[Member sees the current panel and decides again]
  B -- 422 invalid --> G[Alert with the API message at the action]
  B -- 403 --> H[Page error state: Sem permissão]
```

## Components

`PageHeader`, `Card` (`CardHeader`, `CardContent`), `Button`, `DropdownMenu`, `Empty`, `Alert` (`AlertTitle`, `AlertDescription`), `AlertDialog`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `Tooltip`, `sonner`. Icons: `LayoutDashboard`, `RefreshCw`, `Plus`, `Ellipsis`, `ChevronUp`, `ChevronDown`, `Lock`. Feature-local (`features/dashboard`): `DashboardHome` (the section), `DashboardToolbar`, `DashboardGrid`, `DashboardCard` (`card.md`), `OrganizeBar`, `ConflictDialog`. "Avisos" keeps its own components (`ContractsSummaryHome` and siblings).

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the layout, then the values | `GET /dashboard`, then `GET /dashboard/values` (the values start as soon as the layout has arrived; "Avisos" reads on its own) |
| Atualizar | reads the values again | `GET /dashboard/values` |
| Tentar de novo (a card) | evaluates only that card | `POST /dashboard/preview` with `{ card_id }` of the stored card (ADR 0030 D6, Delta 3; a `card_id` no longer in the layout is 404, handled as the editor's "not found"); counted in the same caps as any evaluation; the answer replaces that card's value only |
| Tentar de novo (section) | reads layout and values again | the two reads above |
| Adicionar card / Editar | goes to the editor | `/painel/novo`, `/painel/{id}` |
| Remover (confirmed) | removes the card | `PUT /dashboard` (`version`, cards without it) |
| Salvar ordem | saves the order | `PUT /dashboard` |
| Limpar painel (confirmed) | empties the panel | `DELETE /dashboard` (`version`) |
| Começar com sugestões | fills the empty panel | `POST /dashboard/suggestions` (`version`) |

The page keeps the layout's `version` of its last read or write and sends it on every write. The catalog (`GET /dashboard/catalog`) is read when the empty state, the editor, or the card menu's "Editar" needs it, not on every open of a populated page.

## Permissions and company kinds

- Opening the page needs nothing; the page asks nothing of "Avisos" that its own cards don't. A card whose source the member cannot read shows "Sem permissão…" and **is not removed** (AC-16); it comes back by itself when the permission returns.
- The catalog, and so the editor and the suggestions, offer only what the member may read and what the company's kind and modules have (AC-17): a farm never sees the lousa, the receiving capacity, the purchase side of contracts, or the position measures. A farm member **may** add "Contratos: a entregar" by hand.
- A member of two companies has one dashboard in each: switching company in the header reloads the page for the new company, with its own layout and `version`.
- Integration keys get 403 on the routes; not a screen concern.

## Responsive behavior

- **Below 640 px (360 px target):** one column; every card full width whatever its `width`; the toolbar as described; touch targets 44 px (⋯ at 44 px); the card's lines never scroll horizontally; the long titles wrap to two lines then cut with an ellipsis (the full title is the `title` attribute and the accessible name).
- **640 to 1023 px:** two columns; a `width: 3` card spans both, a `width: 2` card spans both too.
- **1024 px and up:** three columns as stored.
- The reorder mode is one column on a phone and the same grid elsewhere.
- Reflow at 320 px and 400 % zoom: one column, nothing clipped.
- Dark mode: semantic tokens only.

## Accessibility

- `h1` "Resumo"; `h2` "Avisos" and "Meu painel"; each card is a `section` with `aria-labelledby` its title (`h3`). The grid is a plain list of sections in the reading order; the order of the DOM is the order of the layout on every width.
- The refresh result is announced by a polite status ("Painel atualizado às 14:32."); a loading grid has `aria-busy="true"`; no live region on the cards (they would read out on every refresh).
- Errors: `role="alert"` for the section's errors after an action; `role="status"` for the others. A card's own state is text in the card, read in its place, with an icon that is `aria-hidden`.
- Reorder: the buttons are real buttons in tab order with the card's title in their names; the position is announced politely; the mode has the visible text "Use Subir e Descer para mudar a ordem."; no gesture is required.
- Focus: after a removal, to the next card's menu (or the fallback above); after the conflict dialog, to the section heading; after "Limpar painel", to the empty state's heading; the dialogs return focus to their trigger when they close without removing it.
- Color is never the only signal: states carry an icon and words; negative money carries the minus sign.
- Contrast of every text and boundary follows `tokens-color.md` (muted text 4.5:1; card borders 3:1).
- `prefers-reduced-motion`: no skeleton shimmer, the spinner is static.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (Avisos on top unchanged and renamed; "Meu painel" below; who lands; the menu entry) | Who lands here, Layout |
| AC-2 (empty state, its sentence and two actions) | Empty states |
| AC-5 (reorder, edit, remove; saved for that member and company only) | Organizar, Card menu, Actions |
| AC-6 (each card on its own; "Não foi possível calcular."; "Tentar de novo"; "Atualizado às 14:32") | States of the section, `card.md` |
| AC-15 (only the member's own dashboard) | Permissions (no screen shows another member's) |
| AC-16 (a lost permission keeps the card) | Permissions, `card.md` |
| AC-17 (catalog follows the kind) | Permissions |

## Open points

Closed by ADR 0030 Delta 3 (2026-11-26): Q-H1 (`/painel` always renders the page; `/` redirects only who has nothing), Q-H2 (the editor is a page), Q-H3 (per-card retry is `POST /dashboard/preview` by `card_id`), Q-H5 (the API applies the card's `format`), Q-H6 (`reason` on `unavailable` and `failed`).

Decided by the user: Q-H4 (no automatic refresh on window focus), Q-H7 (the editor keeps what was typed after a conflict, `card-editor.md`), Q-H8 (the readout shows the precedence parentheses, `formula-builder.md`). Open for the Architect: whether the formula tree's depth of 5 counts the leaf (`formula-builder.md`, Groups). The texts marked "approve" are in `texts.md` and are approved later on a review page.
