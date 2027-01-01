# A bought order becomes a bill by itself (backlog #181, number proposed)

**Status:** slices 1 (2026-12-31) and 2 (2027-01-01) built, for the big release; slice 2 stays hidden until the server's `input_receipts_active` (#107); no question for the owner · **Track:** Full (it creates bills) · **Modules:** frontend (`procurement`, with fields of `finance`); no change in the server · **Company kinds:** farm and grain merchant · **Input:** user, 2026-12-29 (FAZ-36, FAZ-37), and item 60 of the list of 2026-12-30 · **Completes:** [purchase-requests-and-quotes](purchase-requests-and-quotes.md) (#40) · **Rules:** [The expense of a purchase request](../../../backend/crates/finance/docs/purchase-request-expenses.md), [Choosing and buying](../../../backend/crates/procurement/docs/choosing-and-buying.md)

All names and figures here are invented. "Order" is the pedido de compra and "bill" the conta a pagar.

## Problem

Order 012/2026 asks for 20 pares de luvas. Ana buys them at Loja Exemplo for R$ 410,00 and presses "Marcar compra". The order goes to "Falta lançar", the bell tells finance, and João opens the bill already filled in, picks the supplier, the category and the due date, and saves. On the day João is away, the bill exists nowhere.

## What he said, and what is already decided

"Acho interessante sim quando um pedido foi comprado ser lançado de forma automática" (FAZ-36). "Aí no caso, pode haver uma notificação para as pessoas responsáveis pelo financeiro fazer esse lançamento" (FAZ-37).

- **Question 40** asked which of the two comes first. Item 60 of his current list answers it: finance is told, with the bill filled in (built, it goes in the big release), and the bill created by itself comes after. This spec is the "after".
- **The receiving of farm inputs** ([farm-input-receipt](farm-input-receipt.md), #107) decides one half: the bill is born at the purchase, and only the stock waits. It doesn't decide the other half, and puts a condition: somebody has to answer "O insumo já chegou?". So an order of a stock product comes in slice 2, after it.

**Reading taken:** a bill needs a registered supplier, a category and a due date, and the order has none of them: its store is a name typed by hand, as the user decided on 2026-11-27. The system doesn't guess them. "By itself" means that who marks the purchase gives the three in the same window, and nobody opens a second screen.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- The three fields are optional, together: who doesn't know them goes on as today, and finance is told.
- Creating a bill stays a permission (`title:create`). Who buys without it sees the window of today; the owner may give it.
- One installment, of the value bought. Several installments, card, or already paid: "Lançar despesa", as today.
- The purchase never waits for the bill: when the bill is refused, the purchase stays marked.

## User stories

- **US-1** As who buys, I want the bill created when I mark the purchase, so that nobody has to remember it.
- **US-2** As finance, I want to be told only of what is still missing, so that the list "Falta lançar" is short and true.

## Acceptance criteria

**P** = order 012/2026, 20 pares de luvas, no stock product, Loja Exemplo, R$ 410,00. Ana may buy and create bills; José may only buy.

### An order without a stock product (slice 1)

- **AC-1** Given Ana opens "Marcar compra" on P, then after today's fields there is "Conta a pagar (opcional)", with "Fornecedor", "Categoria" and "Vencimento" empty, and the text "Com os três preenchidos, a conta é criada junto. Sem eles, o financeiro é avisado para lançar. Se o item entra no estoque, deixe os três em branco e, depois de marcar, use “Lançar despesa”." (on a farm, "Se o item entra no estoque, ou a despesa é só de um talhão, deixe os três em branco…"). "Fornecedor" opens searching "Loja Exemplo", and none is chosen by itself.
- **AC-2** Given the three filled, then the last sentence changes to "Ao marcar, o pedido passa para Comprado e a conta a pagar de R$ 410,00 é criada junto.". After "Marcar compra": P is "Comprado", with "Despesa lançada: R$ 410,00" and "Ver a conta a pagar"; there is one bill, of that supplier, category and date, "Pedido 012/2026: 20 pares de luvas"; the message is "Compra marcada e conta criada."; and P isn't in "Falta lançar".
- **AC-3** Given the three empty, then everything is as today.
- **AC-4** Given one or two filled, then each empty one says "Preencha, ou deixe os três em branco." and nothing is saved, the purchase included.
- **AC-5** Given José, then the window is the one of today, without the three fields.
- **AC-6** Given the bill is refused (closed month, a category of the payroll, an equal bill of this supplier) or the connection falls, then the purchase stays marked, P is in "Falta lançar", and the message "A compra foi marcada, mas a conta não foi criada: {motivo}" has "Lançar despesa". An equal bill is confirmed there, by today's warning.
- **AC-7** Given "Marcar compra" pressed twice, or sent again after the connection fell, then there is one purchase and one bill. The bill is only of the purchase that the window showed: when P was meanwhile bought in another store, or for another value, no bill is created, and the message "A conta não foi criada, porque a compra marcada no pedido é outra: Loja Dois, cotação de R$ 380,00." has "Lançar despesa". When P already has its expense, also one saved meanwhile by another person, no other bill is created, and the message is "Compra marcada. O pedido já tem despesa lançada, e nenhuma conta nova foi criada.".
- **AC-8** Given P with its bill, then "Desfazer compra" is refused, as today; with the bill removed, P goes back to "Falta lançar", as today.
- **AC-9** The same window and the same rules from the list, from the order's page and from a task. Choosing a store without buying, and sending to approval, don't show the three fields.

### An order of a stock product (slice 2)

- **AC-10** Given an order of 2.000 kg of Adubo Exemplo and #107 in use, then the window also asks the quantity in the product's unit and "O insumo já chegou?", with nothing marked. With everything filled, the purchase of inputs is registered, and its bill and its stock follow #107. With everything empty, as today.
- **AC-11** Given who may not register a purchase of inputs, or an item that doesn't go to the stock (fuel put straight into a car), then "Lançar despesa", as today.

## Data that exists and older versions

Nothing changes in what exists: the orders already in "Falta lançar" stay there for finance. No migration and no new field: the server has all of it in the version before, so going back only brings today's window back.

## Notes for the Architect

- Two calls, one after the other: `POST /purchase-requests/{id}/buy`, which answers the order with its new `version`, and `POST /titles` with `purchase_request_id`, `purchase_request_version` and an `Idempotency-Key`. The server already allows one live expense for each order, refuses the payroll, and warns of an equal bill (409 `possible_duplicate_title`).
- `choose-buy-dialog.tsx:209` (the save) and `235` (the sentence), opened at `purchase-request-page.tsx:680`, `row-dialogs.tsx:32` and `task-quotes.tsx:364`. The bill's description and the kind suggested are in `lib/expense.ts`; the rights, in `useExpenseRights` (`request-expense.tsx`).
- The category field belongs to `finance`, and a feature doesn't import from another: the routes hand it over, as `invoice-route.tsx` does with `renderCategory`. Three routes: the list, the order and the task.
- Slice 2 sends `POST /input-purchases` in place of `POST /titles`, with the product, the quantity, the value bought as its cost, and `awaits_delivery`. The routes also hand over whether receiving is on, read from `GET /finance/settings` as the purchase form does.
- A fallen connection on the second call: AC-6 rereads the order before saying that the bill is missing, since the server may have saved it.

## Slices (each at most a day; none has a migration)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The bill born with the purchase, for what isn't stock (AC-1 to AC-9) | frontend `procurement` and its routes | nothing: it goes in the big release, beside the notice to finance (item 60) |
| 2 | The purchase of inputs born with it (AC-10, AC-11) | the same | 1, and #107 in use: built, hidden until `input_receipts_active` |

**Out of scope:** a supplier, a category or a due date kept for each store; several installments, card and "já paguei" in the window; notices by WhatsApp or e-mail (user, 2026-12-29).
