# Cargas recusadas pelo estoque

**Route:** `/balanca/tickets/recusados` (no menu entry) · **Layout:** App · **Users:** clerk and owner (post again), scale operator (reads) · **Open:** owner or `ticket:read` · **Company:** grain merchant only (farm: "not available", 6.7, no call)

API: `GET /tickets/refused?page=&per_page=`, `POST /tickets/{id}/repost` with `{}`. Rules: `backend/crates/weighing/docs/stock.md` (Refused loads). Feature: AC-E6 of `docs/product/features/negative-producer-balance.md`. Patterns 6.1, 6.6, 6.13; parts of `tickets.md` and `ticket.md`. Opening the page posts nothing.

**Purpose:** see every load the stock refused until today, why, what the balance would be, and send it again.

## How one gets here

| From | How |
|---|---|
| Bell card "Recusados pelo estoque" (the toast's "Ver avisos" opens it) | the card leads here (`scale-review-banner.md`) |
| Tickets page header | `outline` button "Recusados pelo estoque ({n})", with `rejected` + `months_closed` of `GET /scale-reviews/summary`, while it is above 0 |
| Tickets filtered by "Recusado pelo estoque" | "Para ver por que o estoque recusou cada carga, abra as cargas recusadas." with a link |

The bell's card counts only `rejected`: the closed months, which this page and the button also count, have a card of their own, which keeps its destination. All of them leave out the tickets whose deletion at the scale was accepted.

## Layout

From 1280 px (narrower, the date goes under the code and the weight under the owner):

```
| Tickets > Cargas recusadas                                                                   |
| Cargas recusadas pelo estoque                                                                |
| 3 cargas que ainda não entraram no estoque                                                   |
| “Depois, só esta” não soma as outras cargas. Relance da mais antiga à mais nova.             |
| Ticket  Quando       Produto e dono    Peso       Motivo                Saldo                |
| 48213   14/10 09:12  Milho             17.460 kg  Quando foi recusada:  Saldo hoje: 9.000 kg |
| [Saída]              Estoque da comp.             o estoque da ...      Depois, só esta:     |
|                                                                         (!) −8.460 kg        |
|                                                                         Sem safra [Relançar] |
| De mês fechado                                                                               |
| O estoque só recebe estas cargas depois que o mês for reaberto. Reabra o mês para lançar.    |
| 47002   28/09 11:02  …                 …          O mês 09/2026 está fechado. Um dono precisa reabrir o mês.     [Relançar] |
```

Phone (360 px):

```
| 48213  [Saída]     14/10/2026 09:12 |
| Milho · Estoque da companhia ·      |
| 17.460 kg                           |
| Quando foi recusada: o estoque da   |
| companhia não podia ficar negativo  |
| (regra antiga).                     |
| Saldo hoje: 9.000 kg                |
| Depois, só esta: (!) −8.460 kg      |
| Sem safra                           |
| [            Relançar             ] |
```

## Columns

| Column | Content | API |
|---|---|---|
| Ticket | code, link; direction and "Manual" below | `ticket.scale_code`, `.id`, `.direction`, `.origin` |
| Quando | second weighing | `ticket.second_weighing_at` |
| Produto e dono | the linked product and producer, or the names as they came; "Estoque da companhia" (`own_stock`) | `ticket.product`, `participants[producer]` |
| Peso | what goes to the stock | `ticket.final_weight_kg` |
| Motivo | "Quando foi recusada: " + the short sentence of the cause, in the past tense ("O estoque recusou esta carga (código {código})." for an unknown one), then what holds it now (below) | `ticket.stock_rejection`, `repost_blocker` |
| Saldo | "Saldo hoje:" and "Depois, só esta:"; negative: "−", `TriangleAlert`, and hidden "negativo"; `null`: "—"; then "Safra {nome}", "Sem safra", "Safra não encontrada", or "Várias safras" (`null` or an empty list: nothing) | `balance_kg`, `balance_after_kg`, `balance_harvests` |

Newest weighing first, 100 a page (`per_page=100`), pager above 100; with more pages: "Há cargas mais antigas na próxima página. Relance essas primeiro." The rows with `ticket.closed_month` go in the second group, split within the page.

## What holds a load

The first line that applies shows under the reason. With one, there is no button, except the closed month's.

| Case | Text | Link |
|---|---|---|
| `ticket.old_ticket_in_review` | "Este ticket pode ser o refeito do ticket {código}, excluído na balança. Enquanto ninguém decidir o {código} em “Exclusões”, este não entra no estoque." (+ "O mês {mm/aaaa} também está fechado.") | "Abrir Exclusões" |
| `insufficient_stock` | "Hoje o estoque recusaria de novo: falta saldo. Registre no estoque a entrada que faltou e depois relance." Without `stock_entry_exit:create` (which `movement:create` includes): "… Peça a quem lança no estoque a entrada que faltou; depois relance." It is a product of the company that isn't grain, so no harvest is named | "Abrir ticket {código}" |
| `awaiting_links` | "Confira o produto e o produtor, vincule ou corrija, e relance." | the same |
| `ticket_not_for_stock` | "Este ticket não vai ao estoque como está: confira o produto e o peso." | the same |
| `application_required` | "Defensivo e fertilizante da fazenda só saem por uma aplicação no talhão, ou com o comprador vinculado no ticket." | the same |
| `ticket_removed_at_scale` | "Excluído na balança. Decida a exclusão antes de relançar." | the same |
| `harvest_not_found` | "A safra escolhida não existe mais ou é de outra cultura. Abra o ticket e relance com outra safra." | the same |
| `possible_duplicate` | the line of `ticket-do-not-post.md`: "Possível duplicado do ticket {código}, …" | the same |
| `product_not_found`, `product_unit_not_kilogram`, `owner_not_found` | the text of the causes table of `ticket.md` | the same |
| any other, or none with `can_repost` false | "Não dá para relançar agora. Abra o ticket para ver o motivo." | the same |
| refused because its note has a purchase of supplies (`stock_rejection` `ticket_note_has_purchase`), even with `can_repost` true | "Desligue a nota do ticket (na página da nota, “Mais ações” e “Desligar do ticket”). Com a nota desligada, relance o ticket na página dele." Without `invoice:read` and `invoice:update`, the first sentence is "Peça a quem pode editar notas para desligar a nota do ticket." No "Relançar" nor checkbox here: the list can't tell whether the note is still tied, and the ticket's page has the button | the same |
| closed month, already refused for it (`period_closed`) | "Este ticket é de {mm/aaaa}, que está fechado. Nada foi lançado no estoque nem na venda. Quando o mês for reaberto, ele entra sozinho." | none |
| another load of the same product was sent from this page and the stock didn't answer yet | "Esperando a resposta do estoque sobre o ticket {código}." | none |
| closed month, refused for another reason | "O mês {mm/aaaa} está fechado. Um dono precisa reabrir o mês." in place of the lack of balance, with "Relançar": the stock checks the month first | none |

## Who sees what

| Person | Sees |
|---|---|
| `ticket:update` and `stock_balance:read` | everything |
| no `stock_balance:read` | no balance column or lines; "Você não tem permissão para ver os saldos." Relançar works |
| no `ticket:update` | no buttons; "Peça a quem pode corrigir tickets para relançar." |

## Actions

**Relançar (one).** `ConfirmDialog` "Relançar o ticket {código} no estoque?", "Vai para o estoque: {a entrada|a saída} de {peso} de {produto} ({dono}).", and the lines that apply:

- "Saldo hoje: {x}. Depois, só com esta: {y}.", and on an exit from several harvests "O grão sai nesta ordem: {safras}.";
- an exit of the company's own grain (EST-10): "O estoque da companhia pode ficar negativo, e a carga vira venda.";
- an older load of the same owner and product that can be sent is on the page: "Há uma carga mais antiga deste dono e produto. Relance a mais antiga primeiro.";
- closed month: "O mês {mm/aaaa} está fechado. Se você relançar agora, o ticket espera e entra sozinho quando o mês for reaberto." and, when the balance is short, "Se ainda faltar saldo nesse dia, o estoque recusa de novo.";
- always: "Já lançou esta carga à mão como {entrada|saída} no Estoque? Se sim, não relance, senão ela conta duas vezes." with the link "Abrir ticket {código}"; on an exit that can be marked "Não lançar", "…não relance: use “Não lançar” no ticket, senão…".

Buttons "Cancelar" / "Relançar". The ticket's harvest is kept (to change it, open the ticket). A refusal of the API shows its sentence in the dialog, with "Fechar", and the list is read again. So does a lost answer (no connection, 408 or 5xx), which says "Não recebemos a resposta. O ticket pode ter sido enviado: confira na lista antes de relançar.": the ticket is not followed, and the server refuses a second sending.

**The answer.** Sending is not posting: toast "Ticket {código} enviado ao estoque.", focus on the heading, and the ticket is asked again every 5 s, up to 90 s (6.13). Then a toast says "Ticket {código} foi lançado no estoque.", "Ticket {código} foi recusado de novo: {motivo}", "Ticket {código} espera o mês reabrir e entra sozinho." or "Ticket {código} ainda sem resposta do estoque. Confira daqui a pouco.", and the list is read again. Until then the other loads of the same product wait, because each balance counts one load alone. Leaving the page ends the wait; the stock decides all the same.

**Relançar várias.** `REPOST_MANY_ACTIVE` in `lib/refused-loads.ts`, on together with the server's `COMPANY_NEGATIVE_ACTIVE` (EST-10): without it an own load beyond the balance is refused again. The region isn't drawn while no load of the page can be sent. A checkbox on each load that has "Relançar"; above the list "Marque as cargas que quer relançar.", "Marcar todas" (this page only) and "Relançar {n} marcadas". Dialog "Relançar {n} cargas?": "Vão uma de cada vez, da mais antiga à mais nova. Uma recusa não impede as outras." and "Alguma já foi lançada à mão no Estoque? Desmarque, senão ela conta duas vezes."; with an exit of the company's own grain among them, also "O estoque da companhia pode ficar negativo, e cada saída de grão dele vira venda." and "Confira se nenhuma foi deixada de fora no fechamento da safra." (the list can't tell which ones the owner left out of a closing). One request per ticket, oldest weighing first, each only after the stock answered the one before; the button counts "Enviando 3 de 5…" and the dialog closes only at the end. Then one line per ticket stays above the list, with the answer or the API's message, and what did not enter stays marked; a lost answer stops the rest ("Ticket {código} não foi enviado.").

## States

| State | What the user sees |
|---|---|
| Loading | header at once, `LoadingState`; reloading at `opacity-60`, `aria-busy` |
| Empty | `PackageCheck`, "Nenhuma carga recusada agora", "Uma carga recém-relançada só volta aqui se o estoque recusar de novo. As excluídas na balança não aparecem aqui." (never that all is solved: a load sent by another person, or before leaving the page, may still have no answer), "Ver tickets" (the list filtered by "Recusado pelo estoque") |
| Empty while a load waits for the stock | "Nenhuma outra carga recusada", "Esperando a resposta do estoque sobre o ticket {código}." |
| Only closed month | "Nenhuma carga para corrigir nesta página", "As que aparecem são de mês fechado e estão abaixo.", above that group |
| Error / no permission | `Alert` with the API message and "Tentar de novo" / `ForbiddenState` |

## Responsive and accessibility

- 320 px: one column, no horizontal scroll; buttons full width, at least 44 px.
- `caption` "Cargas recusadas pelo estoque" (the second table adds ", de mês fechado"); buttons named "Relançar o ticket {código}".
- Words and icons, never color alone; existing tokens, light and dark.
