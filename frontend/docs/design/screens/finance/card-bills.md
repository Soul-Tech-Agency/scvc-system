# Faturas do cartão

**Route:** `/financeiro/contas/cartoes/{id}/faturas` (a card's bills), `/financeiro/contas-a-pagar/faturas/{id}` (one bill) · **Layout:** App · **Users:** the owner and the financial clerk · **Permission:** `title:read`; `settlement:create` to pay and `settlement:delete` to undo; `account:read` adds the card's own link, and paying needs it to choose the account · **Company kinds:** farm and grain merchant

Rules: `docs/product/features/credit-and-debit-cards.md` (AC-8, 9, 15 to 18) and `backend/crates/finance/docs/card-bills.md`. Contract: `GET /cards/{id}/bills`, `GET /card-bills/{id}`, `POST /card-bills/{id}/payments`, `DELETE /card-bill-payments/{id}`. Patterns: `design-system.md` 6.1, 6.6, 6.9, 7.1.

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
- **O que está na fatura:** Data ("—" for what was already owed), Descrição (link to the conta when there is one; "2 de 3" when there is more than one installment), Valor. A reversed line stays, struck through and marked "Estornada", with "O que foi estornado continua na lista e não entra no total." under the table. Empty: "Nada foi lançado nesta fatura.". With `lines: null`: "Os lançamentos desta fatura não podem ser mostrados aqui.".
- **Pagamentos:** Data, Conta, Valor, Juros e multa. An undone payment is struck through and marked "Estornado"; one without a document is marked "Sem comprovante". Empty: "Nenhum pagamento nesta fatura.".
- "Ver faturas" goes to the card's bills.

## Pagar fatura

"Pagar fatura" is in the header with `settlement:create` while something is open; an open bill may be paid early. It opens a `Dialog` "Pagar fatura", described by the bill's title, that starts with "Falta pagar {valor}.":

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Pagar com | `AccountSelect`, bank and cash accounts only; starts with the card's bank account | yes | "Escolha a conta." | `account_id` |
| Valor do pagamento | `MoneyInput`, starts with what is open; below it, "Continua em aberto: {valor}." | yes | "Informe o valor." · "O valor passa do que falta pagar desta fatura." (also 422 `card_bill_overpaid`) | `amount` |
| Data do pagamento | `DateInput`, today | yes | "Informe a data do pagamento." · from the API (422 `card_before_start`) | `paid_on` |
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
