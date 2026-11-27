# "Começar com sugestões"

**Not a route.** An action of the empty state of "Meu painel" (`home.md`). **Users:** any member with an empty dashboard in the active company (a new member, or after "Limpar painel"). **Backlog:** #80 S1 (AC-2, AC-3).

Rules: `custom-dashboard.md` AC-2 (the list, the expansion, the 24-card stop, "none is added as an empty card"), ADR 0030 D6 (`POST /dashboard/suggestions`, the expansion table, `meta.truncated`).

## Purpose

A new member gets a useful panel in one click, without building from zero (US-3). The member decides nothing before the click and changes everything after it: the cards are ordinary cards.

## The flow

```mermaid
flowchart TD
  A[Empty state of Meu painel] --> B[Começar com sugestões]
  B --> C[POST /dashboard/suggestions with version]
  C -- 200, cards > 0 --> D[Toast: n cards adicionados]
  D --> E{meta.truncated?}
  E -- yes --> F[Alert info: Nem todas as sugestões couberam]
  E -- no --> G[Grid with the new cards; values are read]
  F --> G
  C -- 200, cards = 0 --> H[Alert info: Não há sugestões para o que você pode ver agora]
  C -- 409 dashboard_not_empty --> I[Reload layout; the cards that exist are shown; toast: Seu painel já tem cards]
  C -- 409 conflict --> J[AlertDialog of the conflict, home.md]
  C -- 5xx --> K[Toast: Não foi possível montar o painel. Tente de novo.]
```

1. **Before the click**: the empty state of `home.md`, with the line "As sugestões seguem o que a sua companhia usa e o que você pode ver. Você muda ou remove qualquer uma depois." The member sees no list of what will be added (the API reads "has a value today" at the call, so a list before the click could be wrong).
2. **The click**: "Começar com sugestões" shows `Spinner` + "Montando seu painel…", both buttons `disabled`, `aria-busy` on the empty state. One call: `POST /dashboard/suggestions` with `{ version }` (the layout's version, 0 for a member who never saved).
3. **Success with cards**: the empty state is replaced by the grid; the values are read at once (`GET /dashboard/values`); a toast says "{n} cards adicionados." (singular: "1 card adicionado."); focus goes to the first card's title. The member's panel is saved (it is a write; one change record, `dashboard.dashboard.suggest`).
4. **`meta.truncated: true`**: an `Alert` `info` at the top of "Meu painel" (`role="status"`, dismissible with "Entendi"): **"Nem todas as sugestões couberam: o painel tem limite de cards e de dados. Remova alguns cards para adicionar outros."** (`truncated` is also true when the 48-read cap of ADR 0030 D7 stops the expansion, not only the 24-card cap, so the text names neither number.) It stays until dismissed or until the page is reloaded (it is not stored). The toast and the alert both appear; the toast carries the count, the alert the instruction.
5. **Success with no card** (`data.cards` empty): the state stays and an `Alert` `info` says **"Não há sugestões para o que você pode ver agora. Use “Adicionar card” para montar o seu painel."**
6. **409 `dashboard_not_empty`**: another tab or device filled the panel meanwhile. The page reads the layout and values again, shows the cards, and a toast says "Seu painel já tem cards." (info toast, 6.8).
7. **409 `conflict`**: the conflict `AlertDialog` of `home.md`.
8. **Errors 5xx / network**: toast "Não foi possível montar o painel. Tente de novo." (stays until dismissed); the empty state stays.

## What is added (for the member and for the tests)

The server decides (ADR 0030 D6); the screen does not filter or reorder. The member may see, in this order, the cards of AC-2:

| # | Card (title) | Who gets it |
|---|---|---|
| 1 | Saldo das contas | `account:read` |
| 2 | A receber em aberto | `title:read` |
| 3 | A pagar em aberto | `title:read` |
| 4 | Caixa projetado (a formula: Saldo das contas + A receber em aberto − A pagar em aberto) | only if the three above are readable |
| 5 | Estoque · {produto}, one per grain product with a positive own balance in a harvest in progress; one line per harvest in progress | stock reader |
| 6 | Contratos: a entregar · {produto}, then Contratos: a receber · {produto}, each side only with an open quantity | cerealista (a farm never) with `contract:read` |
| 7 | Capacidade de recebimento · {produto}, one per product with a lousa in effect | cerealista |
| 8 | Preço médio de compra · {produto}, one per product with purchases in a harvest in progress; one line per harvest | cerealista |
| 9 | Saldos negativos (quantidade), informational, a plain number | stock reader |

A farm gets cards 1 to 5 and 9 (no 6, 7, 8). No suggestion becomes an empty card. A title over 60 characters is cut at 60 with "…" by the server. A card added by the suggestions may later read zero, or "Nenhuma safra em andamento" (`card.md`), like any card.

## States

| State | What the member sees |
|---|---|
| Idle | the empty state, "Começar com sugestões" as the primary button |
| Pending | the button's `Spinner` and "Montando seu painel…" |
| Done | the grid, the toast, the alert when truncated |
| Nothing to suggest | the `Alert` above; "Adicionar card" is the way on |
| Not available | the action **does not exist** when the panel has a card; it is not a menu item and not a disabled button |

## Components

`Empty`, `Button`, `Alert` (dismissible: an `AlertDescription` plus a `Button` `ghost` `sm` "Entendi"), `sonner`, `AlertDialog` (the shared conflict dialog of `home.md`). Feature-local: `SuggestionsButton`, `TruncatedNotice`.

## Responsive and accessibility

- Phone: the two buttons stacked at 44 px, the suggestions first; the alert's "Entendi" at 44 px.
- The pending state is announced: the empty state has `aria-busy="true"` and a polite status says "Montando seu painel…"; on success a polite status says the count; focus moves to the first card's title so the member lands on the result.
- The truncation notice is `role="status"` (it is information after an action that worked, not an error), with an icon and words.

## Acceptance criteria covered

AC-2 (the action, the list in order by what the member reads and the company uses, no empty card, the 24 stop and the notice, offered only while empty), AC-3 (a new member of a company starts empty; no copy from another company), AC-17 (a farm never gets 6, 7, 8).
