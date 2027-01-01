# Faturas do cartão

**Route:** `/financeiro/contas/cartoes/{id}/faturas` (a card's bills), `/financeiro/contas-a-pagar/faturas/{id}` (one bill) · **Layout:** App · **Users:** the owner and the financial clerk · **Permission:** `title:read`; `settlement:create` to pay and `settlement:delete` to undo; `transaction:create` for a charge or a refund and `transaction:delete` to undo it; `settlement:update` to move an entry and to take the rest of a bill; `account:read` adds the card's own link, and paying needs it to choose the account · **Company kinds:** farm and grain merchant

Rules: `docs/product/features/credit-and-debit-cards.md` (AC-8, 9, 15 to 25) and `backend/crates/finance/docs/card-bills.md`. Contract: `GET /cards/{id}/bills`, `GET /card-bills/{id}`, `POST /card-bills/{id}/payments`, `DELETE /card-bill-payments/{id}`, `POST /cards/{id}/charges`, `POST /cards/{id}/refunds`, `POST /card-entries/{id}/move`, `DELETE /card-entries/{id}`, `POST /card-bills/{id}/carry`. Patterns: `design-system.md` 6.1, 6.6, 6.9, 7.1.

## Purpose

See what a credit card charges in each month, what is still open, and what was bought and paid. A bill is not an expense: the purchases are.

## The card's bills

Reached by "Ver faturas" on the card's page and in its row menu. h1 "Faturas {cartão}", with the count ("3 faturas"). Breadcrumb: "Contas e caixa" and the card with `account:read`; "Contas a pagar" without it. Table "Lista de faturas do cartão", latest first, paginated:

| Column | Shows | API field |
|---|---|---|
| Vencimento | the date, link to the bill | `due_on` |
| Fechamento | the date | `closes_on` |
| Situação | the badge; under it "Fatura atual" on the card's current one, and "Pago {valor} de {valor}" when part is paid | `state`, `paid` |
| Total | what the printed bill shows, `total - credit_in` | |
| Em aberto | money | `open_amount` |

On a phone: "Vence em {data}", the badge, the total, and "Em aberto {valor}" when it differs from the total. Empty: "Nenhuma fatura ainda" · "As faturas aparecem quando uma compra é feita no cartão.".

| `state` | Badge |
|---|---|
| `open` | "Aberta", `outline` |
| `closed` | "Fechada", `secondary` |
| `partially_paid` | "Parcialmente paga", `info` |
| `overdue` | "Vencida", `destructive` |
| `paid` | "Paga", `success` |

## One bill

h1 "Fatura {cartão}, vence {dd/mm/aaaa}", with the badge. It works with `title:read` alone.

- **A fatura:** Fechamento, Vencimento, Total, Pago ("Pago {valor} de {valor}" when part is paid), Em aberto. With a credit from the bill before, "Compras e encargos" and "Crédito da fatura anterior" come before the total.
- **O que está na fatura:** Data ("—" for what was already owed), Descrição (link to the conta when there is one, cut after 200 characters with "…"; whole without a conta, as no other page shows it; "2 de 3" when there is more than one installment), Valor. A reversed line stays, struck through and marked "Estornada", with "O que foi estornado continua na lista e não entra no total." under the table. Empty: "Nada foi lançado nesta fatura.". With `lines: null`: "Os lançamentos desta fatura não podem ser mostrados aqui.".
- **Pagamentos:** Data, Conta, Valor, Juros e multa. An undone payment is struck through and marked "Estornado"; one without a document is marked "Sem comprovante". Empty: "Nenhum pagamento nesta fatura.".
- "Ver faturas" goes to the card's bills.
- A credit is a negative value, with "−". A moved entry says "Movido uma fatura para a frente" or "Movido uma fatura para trás" (`shift`).
- What was taken to the next bills comes under the values of "A fatura" (`carries`): "{valor} levados para a fatura de {data}", or "{valor} levados em {n} partes, a partir da fatura de {data}", with "Estornar"; an undone one is struck through and marked "Estornado".

## Encargo, reembolso, mover e levar

All of it is shown only while `CREDIT_CARDS_OFFERED` is on (`cards.md`), with the permission, and not on a removed card. Under "O que está na fatura" and in the header of the card's bills: "Adicionar encargo" and "Lançar reembolso". Each line has the menu "Ações de {descrição}":

| Item | On | Permission |
|---|---|---|
| Lançar reembolso | a purchase or a charge | `transaction:create` |
| Mover para a próxima fatura · Mover para a fatura anterior | a purchase, a charge or a refund, up to one bill from the one its date gives | `settlement:update` |
| Estornar | a charge, a refund, or a lançamento bought on the card, with all its installments; the rest of another bill. What pays or receives a conta is undone in the conta | `transaction:delete`; `settlement:update` |

A payroll line (`payroll`) is "Pagamento de pessoal", with its date and amount and without a menu, for who has no `payroll:read`: the API answers 404 to its refund, move and estorno. For who sees Contas a pagar without the pay (#158) it also comes without `title_id`, `settlement_id` and `intercompany`, so it has no link; a null `settlement_id` never offers "Estornar" there. A purchase is reversed on its conta. A reversed line, and what was already owed, have no menu.

- **Adicionar encargo** (`Dialog`, described by the card): "O que é" (Juros, Anuidade, IOF, Outro; "Escolha o que é o encargo."), "Descrição" with Outro only ("Informe a descrição." · "Use no máximo 10.000 caracteres."; no limit shown (10.000 at most)), "Valor", "Data do encargo" (today, never later: "A data não pode ser depois de hoje."; "A data diz em qual fatura ele entra."), "Categoria da despesa". The API has one `description`: the choice's name, or what was typed. With `settlement:create`, the bill it enters and the warnings of a purchase, said of the charge (`settlement-dialog.md`). Toast "Encargo adicionado na fatura que vence em {data}.".
- **Lançar reembolso:** from a line, described by "Reembolso de {descrição}" (`entry_id`), with "Até o valor da compra, menos o que já foi reembolsado."; from the button, for a purchase that is not in the system, with "Categoria da despesa" (`category_id`) and a text that says where to refund one that is. "Valor do reembolso", "Data do reembolso" (today, never later: "A data não pode ser depois de hoje."). 422 `card_refund_over_purchase` shows on the value. Toast "Reembolso lançado na fatura que vence em {data}.".
- **Mover:** `ConfirmDialog` "Mover para a próxima fatura?" · "{descrição} sai desta fatura e entra na seguinte. A data, o valor e a despesa não mudam."; with installments, "As {n} parcelas mudam juntas, uma fatura cada.". It sends the entry's `shift` plus or minus one. Toast "Movido para a fatura que vence em {data}.".
- **Levar para a próxima fatura:** in the header of a bill that closed and has something open. "Falta pagar {valor}. Tudo isso vai para a próxima fatura ou, em partes iguais, para as próximas.", "Em quantas partes" (1 to 99, starts at 1; "Informe de 1 a 99 partes."), "Não é uma despesa e nenhum dinheiro sai das contas.". It sends the open amount shown; a 409 `conflict` works as in a payment. Toast "{valor} levados para a próxima fatura." or "… para as próximas {n} faturas.".
- **Estornar:** `ConfirmDialog` "Estornar {descrição}?", with what comes back for each kind. Toast "Lançamento estornado."; when someone else did it, "Este lançamento já foi estornado.".

Every dialog carries the company of the page. A charge, a refund and the rest of a bill carry an `Idempotency-Key` with the rules of a payment. The API's refusals (`card_bill_has_payment`, `card_purchase_has_refund`, `card_before_start`, `card_bill_open`, `card_removed`, `period_closed`) show in the dialog. The focus goes to "O que está na fatura"; after taking the rest, to "A fatura".

## Pagar fatura

"Pagar fatura" is in the header with `settlement:create` while something is open; an open bill may be paid early. It opens a `Dialog` "Pagar fatura", described by the bill's title, that starts with "Falta pagar {valor}.":

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Pagar com | `AccountSelect`, bank and cash accounts only; starts with the card's bank account | yes | "Escolha a conta." | `account_id` |
| Valor do pagamento | `MoneyInput`, starts with what is open; below it, "Continua em aberto: {valor}." | yes | "Informe o valor." · "O valor passa do que falta pagar desta fatura." (also 422 `card_bill_overpaid`) | `amount` |
| Data do pagamento | `DateInput`, today | yes | "Informe a data do pagamento." · "A data não pode ser depois de hoje." · from the API (422 `card_before_start`) | `paid_on` |
| Juros e multa (opcional) | `MoneyInput`; helper "Os juros são uma despesa e não mudam o total da fatura." | no | the money messages | `interest` |
| Categoria dos juros | `CategorySelect`, expense; shown while there is interest | with interest | "Escolha a categoria dos juros." | `interest_category_id` |

The last line is "Sai de {conta}: {valor com juros}". Buttons "Cancelar" and "Pagar fatura" ("Pagando…"). Toast "Pagamento da fatura registrado."; the focus goes to "Pagamentos".

- The payment sends the open amount the dialog shows (`expected_open_amount`). A 409 `conflict` shows the API's message with "Atualizar", which reads the bill again and starts from the new open amount. When nothing is open any more, the dialog closes with "Esta fatura já foi paga.".
- It carries the company of the page and an `Idempotency-Key`, kept until there is an answer: after a lost answer the same payment is sent with the same key. The texts and "Registrar outro" are those of the other registrations; the link is "Ver a fatura".
- Without `account:read` the dialog says who to ask and does not send.

## Estornar um pagamento

"Estornar" on each standing payment, with `settlement:delete`, unless the card was removed (its `GET /cards/{id}` answers 404). `ConfirmDialog` "Estornar o pagamento de {data}?" · "{valor com juros} voltam para {conta}. A fatura volta a dever {valor}. O pagamento continua na lista, como estornado."; with interest, "voltam para {conta} e a despesa dos juros é desfeita". A refusal (422 `card_credit_in_closed_bill`, `period_closed`, 409 `conflict`) shows the API's message in the dialog. Toast "Pagamento estornado."; when someone else undid it, "Este pagamento já foi estornado.".

## Comprovantes

The section "Comprovantes" comes after the payments, with `settlement:read` and at least one payment. Each payment has the heading "Pagamento de {data}, {valor com juros}", its documents with the items of `document-attachments.md` (ver, editar, substituir, desvincular "do pagamento de {data}"), or "Nenhum documento neste pagamento."; with `documents_restricted`, only "Os comprovantes deste pagamento não podem ser mostrados aqui.". And, with `settlement:create`, "Anexar comprovante". The dialog "Anexar comprovante ao pagamento de {data}" offers Comprovante, Recibo and Outro, and links to this payment only. An undone payment keeps its documents, marked "Pagamento estornado", and takes no new one. At 10 documents: "Este pagamento já tem 10 documentos.". Attaching takes "Sem comprovante" out of the payment.

## Accessibility

- Captions: "Lista de faturas do cartão", "Lançamentos da fatura", "Pagamentos da fatura". Each section is named by its heading.
- A reversed row says so in words, not only by the line through the value.
