# Desfazer uma entrada já usada

**Route:** `/balanca/tickets/{id}/desfazer` (no menu entry) · **Layout:** App · **Users:** who may undo the entry (accepts); who may change the ticket (reads) · **Open:** owner or `ticket:update`, which the preview asks too (its answer tells whether the producer's balance covers the load) · **Company:** grain merchant only (farm: "not available", 6.7, no call)

API: `GET /movements/{id}/reversal-preview?page=&per_page=`, `POST /movements/{id}/reversal-acceptance` with `{ preview_token }`, and `POST /tickets/{id}/revert` with `{ reason }`. The movement is the ticket's `stock_movement_id`; quantities come in grams. Rules: `backend/crates/inventory/docs/tickets-and-purchases.md` (Undoing an entry already used). Features: `docs/product/features/negative-producer-balance.md` (AC-D1 to AC-D6) and `undo-linked-ticket.md` (AC-5).

**Purpose** (user, EST-12): an entry whose grain was already used can be undone, in steps: someone with the permission, a page that explains what will happen, and a button to accept. A page, not a dialog, because the list of exits can be long.

## How one gets here

| From | How |
|---|---|
| Ticket page, `Alert` "Não foi possível desfazer o lançamento." of an **entry** refused with `insufficient_stock` | `outline` button "Ver o que acontece se desfizer", for the owner or `ticket:update`; hidden while the ticket waits for a decision about the scale |
| "Desfazer lançamento" dialog of an **entry** (`ticket.md`), when the preview says `used` (the balance would go below zero) | the reason, the linked records and the confirm give way to "Parte deste grão já foi usada." and the button "Ver o que acontece se desfizer" |

An entry not used, every exit, and an entry whose preview can't be read (an older server too) keep the dialog as it was.

## Layout

```
| Tickets > Ticket 48213 > Desfazer                                        |
| Desfazer a entrada do ticket 48213                                       |
| Ana · Milho · safra Milho 2026 · entrada de 500,00 sc                    |
| Você vai desfazer só a entrada. A compra e o pagamento não são desfeitos.|
|                                                                          |
| (!) O que vai acontecer                                                  |
|     Saldo de Ana hoje: 50,00 sc                                          |
|     Sai a entrada: −500,00 sc                                            |
|     O saldo fica em −450,00 sc (negativo)                                |
|     450,00 sc deste saldo já foram comprados em 12/10/2026.              |
|                                                                          |
| Saídas deste saldo depois da entrada (nada disto é desfeito)             |
| O grão não é separado por ticket: estas são as saídas do mesmo dono, ... |
| Tipo      Data         Quantidade   Descrição                            |
| Compra    12/10/2026    450,00 sc   Compra de Milho, Ana                 |
| [ Mostrar mais ]                                                         |
|                                                                          |
| A compra e o pagamento continuam como estão. Ana fica devendo 450,00 sc. |
| Lançamentos ligados: (NF-e 1234)                                         |
| Motivo  [                                                             ]  |
|                                              [ Cancelar ] [ Aceitar ]    |
```

## Content

- **Lead line**, under the identity of the entry: "Você vai desfazer só a entrada. A compra e o pagamento não são desfeitos."
- **"O que vai acontecer"** (`Alert` `warning`): the balance today, the entry that leaves, and the balance after, with "(negativo)" written when it is below zero. With `purchased_quantity`, one more line: "{450,00 sc} deste saldo já foram comprados em {12/10/2026}."; without the date when it is more than one purchase or the purchase isn't in the exits already loaded. The company's own grain: "Saldo da companhia hoje: …".
- **What left the balance after the entry**, under "Saídas deste saldo depois da entrada (nada disto é desfeito)" (`DataTable`; cards on a phone; caption "Saídas deste saldo"): kind (Compra, Retirada, Venda, Transferência, Perda, Ajuste), date, quantity, and description, which opens the purchase (`purchase:read`; without it, plain text) or the movement. Newest first, 20 and "Mostrar mais", which moves the focus to the first new row. The line under the heading says why it isn't a list "of this ticket": "O grão não é separado por ticket: estas são as saídas do mesmo dono, produto e safra depois desta entrada."
- **What stays**, right above the reason: "A compra e o pagamento continuam como estão. {Ana} fica devendo {450,00 sc}."; without a purchase, "O que já saiu continua como está." instead of the first sentence; the company's own grain, "O estoque da companhia fica negativo em {450,00 sc}." instead of the debt. With the balance at zero or above, neither "negativo" nor "devendo" appears.
- **What is linked to the ticket**: the same block of the dialog in `ticket.md`; "Aceitar" waits for it.
- **Motivo**, required: "Escreva por que o lançamento está sendo desfeito."
- **"Aceitar"** (`destructive`; pending "Desfazendo…") sends the acceptance and then the undo. The acceptance undoes nothing: it lasts 10 minutes and only for who accepted. When the second call fails nothing was undone, and "Aceitar" repeats both.
- **"Cancelar"** goes back to the ticket; with a typed reason it asks first (6.3).
- Quantities in sc for grain and in the product's unit for the rest, with "produto" in place of "grão" in the sentences.
- **Success:** back to the ticket, toast "Desfazendo o lançamento no estoque.", and the wait of 6.13. When the balance changes between the acceptance and the undo, the ticket comes back to No estoque with the refusal and the button of this page.

The numbers and the `preview_token` always come from the same answer, and nothing reads the preview again by itself: what the person accepts is what is on the screen.

## States

| State | What the user sees |
|---|---|
| Loading | the header and a skeleton; no "Aceitar" |
| Preview failed | "Não foi possível calcular o que vai acontecer." with "Tentar de novo"; nothing can be accepted |
| Balance changed (409 `balance_changed`) | the preview is read again; `Alert` `warning` at the top, focused: "O saldo mudou enquanto você lia: era 50,00 sc, agora é 20,00 sc. Confira de novo e aceite."; the reason stays typed. When the new answer has a blocker, only the blocker is shown |
| "Aceitar" refused by something the preview knows (422 `period_closed`, `harvest_closing_in_force`, `insufficient_stock`, `movement_not_reversible`: a month or a harvest closed, or the entry undone in another tab, with the page open) | nothing was written; the preview is read again and its blocker (the rows below), focused, takes the place of the reason and of "Aceitar" |
| `can_accept` false, no blockers | everything is read, without the reason and the buttons: "Só o dono, ou quem tem as permissões “…”, “…” e “…”, pode desfazer esta entrada. Peça a uma dessas pessoas." with the names of `who_can`, and "Voltar ao ticket" |
| Without `stock_balance:read` | no figure of the balance: "Parte deste grão já foi usada. Desfazer a entrada pode deixar o saldo negativo." |
| Without `movement:read` | in place of the exits: "Só quem tem a permissão “Ver Movimentos” vê onde a entrada foi usada." |
| `closed_month` | above all: "O mês {10/2026} está fechado no financeiro. Antes de desfazer, o dono precisa reabrir o mês."; no reason, no "Aceitar" |
| `closed_harvest` | "A safra {nome} está fechada. Antes de desfazer, o dono precisa reabrir a safra." with "Ver fechamento da safra" (`harvest:read` and `finance_report:read`); no reason, no "Aceitar" |
| Month and harvest | both sentences, the month first (the order of `blockers`) |
| `insufficient_stock` (a product of the company that isn't grain, which can't go below zero) | "O estoque da companhia não tem mais esta quantidade e não pode ficar negativo. Registre o que falta no estoque e tente de novo." (without `stock_entry_exit:create`, "… Peça a quem lança no estoque a entrada que faltou; depois tente de novo."); no reason, no "Aceitar", no sentence of what stays |
| Unknown blocker | "Esta entrada não pode ser desfeita agora." |
| `not_posted`, or a ticket that is no longer in the stock | only "Este lançamento já foi desfeito ou mudou." and "Voltar ao ticket" |
| An exit | "Registro não encontrado" (6.7): only entries have a preview |
| No exit since the entry | "Nenhuma saída deste saldo depois desta entrada." |
| "Aceitar" refused by anything else | the API's message at the top of the form, focused; the reason stays typed; the ticket is read again |
| Links not read | the message and "Tentar de novo" of the dialog; "Aceitar" disabled |
| Who can't undo a ticket tied to a nota, a contract or a bill (`undo_refused` of the links, #173) | after the rules above, what is linked and the server's text in place of the reason and of the buttons, with "Voltar ao ticket". A 403 on "Aceitar" reads the links again |

## Phone and accessibility

320 px: one column, each exit a card, full-width buttons with "Aceitar" above "Cancelar". The summary is text, not colour: "(negativo)" is written. The error of the reason is linked to its field. Focus goes to the changed-balance alert, to the refusal or what blocks the undo, to the empty reason, and to the first new exit.

## Likely misunderstanding

That undoing the entry also undoes the purchase and gives the money back. Avoided by the lead line, "(nada disto é desfeito)" over the list, and "A compra e o pagamento continuam como estão." beside the button.

## Not here

"Não lançar" (`ticket-do-not-post.md`) and the reviews of the scale's deletions and corrections (`scale-review.md`) don't lead here: an entry already used is still refused there, with today's texts.
