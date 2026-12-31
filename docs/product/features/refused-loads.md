# Cargas recusadas pelo estoque

The texts on the screen are the ones of [its screen doc](../../../frontend/docs/design/screens/weighing/refused-loads.md); where this spec differs from them, the screen doc is right.

**Route:** `/balanca/tickets/recusados` (no new menu entry) · **Layout:** App · **Users:** clerk and owner (post again), scale operator (reads) · **Open:** owner or `ticket:read` · **Company:** grain merchant only (farm: "not available", 6.7, no call)

API: `GET /tickets/refused?page=&per_page=`, `POST /tickets/{id}/repost` with `{}`. Patterns 6.1, 6.6, 6.13; parts of `tickets.md` and `ticket.md`. Opening the page posts nothing.

**Purpose:** see every load the stock refused until today, why, what the balance would be, and send one or several again.

## How one gets here

| From | Change |
|---|---|
| Bell card "Recusados pelo estoque" (the toast's "Ver avisos" opens it) | href becomes this route; texts and count unchanged |
| Tickets page header | `outline` button "Recusados pelo estoque ({n})" when `GET /scale-reviews/summary.rejected` > 0 |
| Tickets filtered by "Recusado pelo estoque" | "Para relançar várias de uma vez, abra as cargas recusadas." with a link |

The bell leaves out closed months, so this page's total may be larger. The closed-month card keeps its destination.

## Layout

```
| Cargas recusadas pelo estoque                                                      |
| 5 cargas que ainda não entraram no estoque            [ Relançar 2 marcadas ]      |
| «Depois (só esta)» não soma as outras cargas. Relance da mais antiga à mais nova.  |
| [x] Ticket  Quando       Produto/Dono  Peso       Motivo    Saldo hoje  Depois (só esta) |
| [x] 48213   14/10 09:12  Milho Cia.    17.460 kg  Estoque…  9.000 kg    -8.460 kg  [Relançar] |
| De mês fechado. Relance agora e elas entram sozinhas quando o mês for reaberto.    |
| [ ] 47002   28/09 11:02  …             …          Mês 09/2026 fechado      [Relançar] |
```

Phone (360 px):

```
| [ ] 48213  [Saída]  14/10 09:12     |
| Milho · Companhia · 17.460 kg       |
| (!) Quando foi recusada: o estoque  |
|     da companhia não tinha...       |
| Saldo hoje: 9.000 kg                |
| Depois, só esta: -8.460 kg          |
| [          Relançar               ] |
```

## Components

`PageHeader` with breadcrumb, `DataTable` with `mobileRow`, `Checkbox` (as in "Deixar sem safra", plus "Marcar todas"), `Badge` (direction), `Quantity` (`base="kg"`), `DateTime`, `Button`, `ConfirmDialog`, `Dialog` (result), `Empty`, `Alert`, `Skeleton`.

## Columns

| Column | Content | API |
|---|---|---|
| Ticket | code, link; direction below ("M-12", "Manual") | `ticket.scale_code`, `.id`, `.direction` |
| Quando | second weighing | `ticket.second_weighing_at` |
| Produto e dono | product; producer, or "Companhia" (`own_stock`) | `ticket.product`, `participants[producer]` |
| Peso | what goes to the stock | `ticket.final_weight_kg` |
| Motivo | "Quando foi recusada: " + the sentence of the causes table of `ticket.md` (unknown code: its last row), in the past tense | `ticket.stock_rejection` |
| Saldo hoje / Depois (só esta) | right, tabular; negative keeps "-", an `AlertTriangle` and hidden "negativo"; `null`: "—" | `balance_kg`, `balance_after_kg` |

Newest weighing first. `per_page=100`, pager above 100; with more pages: "Há cargas mais antigas na próxima página. Relance essas primeiro." Closed-month rows (`ticket.closed_month`) go in the second group, split within the page.

**Fields of the second server patch** (names *proposed*), and what shows until they come:

| Field | With it | Without it |
|---|---|---|
| `repost_blocker` `insufficient_balance` | no checkbox or button: "Hoje o estoque recusaria de novo: não há saldo." + "Abrir ticket" | the button shows and the balances warn; a refusal comes back after sending |
| `repost_blocker` `old_ticket_in_review` (+ old code) | "Espera a revisão do ticket {código}." | with `can_repost=false`: "Não dá para relançar agora. Abra o ticket para ver o motivo." |
| `repost_blocker` `possible_duplicate` | "Pode ser duplicado do ticket {código}. Confira antes de lançar." | the same, from `ticket.possible_duplicates` |
| balance harvest | under the balance: "Safra {nome}", "Sem safra" or "Várias safras" | "Saldo de onde esta carga entra ou sai." once under the title |
| `rejected_at` | "Recusada em {dd/mm/aaaa}: …" | "Quando foi recusada: …" |

Any other blocker: the "Não dá para relançar agora" line. `can_repost=false` never has a checkbox or button. Deleted at the scale: "Excluído na balança."

## Who sees what

| Person | Sees |
|---|---|
| `ticket:update` and `stock_balance:read` | everything |
| no `stock_balance:read` | no balance columns or lines; "Você não tem permissão para ver os saldos." Relançar works |
| no `ticket:update` | no checkboxes or buttons; "Peça a quem pode corrigir tickets para relançar." |

## Actions

**Relançar (one).** `ConfirmDialog` "Relançar o ticket {código} no estoque?" with weight, product, owner. Extra lines, when they apply:
- exit: "Já lançou esta carga à mão como saída no Estoque? Se sim, não relance: use «Não lançar» no ticket, senão o grão conta duas vezes." with the link "Abrir ticket";
- an older refused load of the same owner and product is listed: "Há uma carga mais antiga deste dono e produto. Relance a mais antiga primeiro.";
- closed month: "O mês {mm/aaaa} está fechado. A carga espera e entra sozinha quando ele for reaberto."

Buttons "Cancelar" / "Relançar". The ticket's harvest is kept (to change it, open the ticket).

**Relançar várias.** "Relançar {n} marcadas" (disabled at 0: "Marque as cargas que quer relançar."). Dialog "Relançar {n} cargas?": "Vão uma de cada vez, da mais antiga à mais nova. Uma recusa não impede as outras." and, with any exit, "Alguma já foi lançada à mão como saída no Estoque? Desmarque, senão o grão conta duas vezes." On since 2026-12-30, together with the company's stock below zero (EST-10).

One request per ticket, **oldest weighing first**, each only after the previous ticket left `requested` (or 90 s). A refusal does not stop the next.

**Result.** Sending is not posting, so the words are "enviada" until the stock answers. The dialog shows "Enviando 3 de 5…"; then the list is read again (6.13, every 5 s, up to 90 s) until no sent ticket is `requested`.

```
| 5 cargas enviadas ao estoque.                                  |
| 3 entraram.                                                    |
| Recusadas de novo (2): 48190 · {novo motivo}; 48102 · {motivo} |
|                                                     [ Fechar ] |
```

Groups only when they happen: "Não foram aceitas" (API message), "Esperando o mês reabrir", "Ainda sem resposta do estoque. Confira daqui a pouco.", "Não foram enviadas" (connection lost). One load alone: toast "Ticket 48213 enviado ao estoque.", then "…entrou no estoque." or "…foi recusado de novo: {motivo}". The dialog closes only after sending ends.

**After posting.** List and bell summary are read again: what is still there was refused again, with the new reason and balances. Checkboxes clear; focus goes to the heading.

## States

| State | What the user sees |
|---|---|
| Loading | header at once; 5 skeleton rows (3 cards); reloading at `opacity-60`, `aria-busy` |
| Empty | `PackageCheck`, "Nenhuma carga recusada", "Todas as cargas que o estoque recusou já foram resolvidas.", "Ver tickets" |
| Only closed month | "Nenhuma carga para corrigir agora." above that group |
| Error / no permission | `Alert` with the API message and "Tentar de novo" / `ForbiddenState` |

## Responsive and accessibility

- 320 px: one column, no horizontal scroll; buttons full width, 44 px; "Relançar {n} marcadas" sticky at the bottom when n > 0.
- `caption` "Cargas recusadas pelo estoque"; "Marcar o ticket {código}", "Relançar o ticket {código}".
- Progress and result in a `role="status"` region, one announcement per step.
- Words and icons, never color alone; existing tokens, light and dark.
