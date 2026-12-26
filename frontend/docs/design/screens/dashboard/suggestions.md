# The ready-made dashboard

**Not a route.** How "Usar cards prontos" fills a dashboard with no card (`home.md`). Nothing fills by itself (user, 2026-12-26: "não, pode manter vazio"). **Users:** any member who may read some figure and has no card in the active company. **Backlog:** #80, slice G1 (AC-62 to AC-68).

Rules: `custom-dashboard-grid.md` AC-62 to AC-68; `custom-dashboard.md` AC-2 (the list, the expansion, the 24-card stop, "none is added as an empty card"); ADR 0030 D6 (`POST /dashboard/suggestions`, `meta.truncated`).

## The flow

```mermaid
flowchart TD
  A[The page opens and GET /dashboard answers] --> B{Any card, known or not?}
  B -- yes --> G[Grid; nothing is written]
  B -- no --> P{May read some figure?}
  P -- no --> N[No permission; nothing is written]
  P -- yes --> E[Seu dashboard está vazio; nothing is written]
  E -- Usar cards prontos --> C[POST /dashboard/suggestions with version]
  C -- 200, cards > 0 --> G2[Grid with the new cards; values are read]
  C -- 200, cards = 0 --> H[Ainda não há números para mostrar]
  C -- 409 --> I[Read the layout again]
  I -- cards --> G2
  I -- none --> K[Não foi possível montar o seu dashboard]
  C -- error --> K
  K -- Tentar de novo --> C
```

1. **One attempt per click**, with the `version` of the layout on screen, read fresh on this opening. The button leaves the screen while the call runs.
2. **Two tabs:** the server accepts one; the other gets a 409 (`dashboard_not_empty` or `conflict`), reads the layout and shows the same cards, with no dialog and no toast.
3. **The company** of the call is the one of the page that started it, even when the member switches while it runs.
4. **Leaving halfway:** the call ends on the server; the next opening finds the cards.
5. **No toast**; the focus goes to the section heading. The polite status says "Montando seu dashboard…" and then "Dashboard atualizado às 14:32.".
6. **`meta.truncated: true`**: an `Alert` `info` at the top of the cards (`role="status"`, dismissible with "Entendi"): **"Nem todas as sugestões couberam: o dashboard aceita até 24 cards. Remova alguns cards para adicionar outros."** It is not stored.
7. The cards are ordinary cards of the member: nothing is added or changed by itself afterwards, not even when a permission arrives later.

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

## Acceptance criteria covered

AC-62 (opens empty, fills by click), AC-63 (nothing is written for who has cards), AC-64 (two tabs), AC-65 (failure), AC-67 (nothing has a value yet), AC-68 (starting over, `home.md`), AC-3 (no copy from another company), AC-17 (a farm never gets 6, 7, 8).
