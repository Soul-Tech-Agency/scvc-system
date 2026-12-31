# Pago por outra pessoa

**Where:** a dialog of the conta a pagar (`title.md`), the parcela it marks, and the section "Cartões de outras pessoas" of Contas e caixa (`cards.md`) · **Users:** the owner and the financial clerk · **Permission:** `settlement:create` to register and `settlement:delete` to undo; `account:read` to see the labels, `account:create`, `account:update` and `account:delete` to change them · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/paid-by-other.md`, `docs/product/features/credit-and-debit-cards.md` (AC-28, AC-28b), ADR 0053. Contract: `finance_title_paid_by_other_*` and `finance_card_label_*`. Patterns: `design-system.md` 6.4, 6.5, 7.1, 8.

While `CREDIT_CARDS_OFFERED` is `false` only the reimbursement is offered, and the section is hidden. What was already recorded is always shown, and can always be undone.

## Purpose

Someone who isn't the company paid a conta of it with their own money or card. The screen asks one thing before saving: will the company pay the person back?

- **No:** the parcela is paid, under a label. The label is only for money the company will not pay back, and the field says so.
- **Yes:** the same conta stays open, now owed to that person. It is paid later as any other conta.

## Dialog "Pago por outra pessoa"

Opened by "Pago por outra pessoa" in "Mais ações" of the conta. It is offered on a conta a pagar that isn't between companies, with a parcela that has something open and isn't marked yet. The description is "{quem recebe} · {conta}".

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Parcela | with more than one parcela in the conta, a `Select` of the open ones not marked, empty when there is more than one to choose from; with one, the line "Parcela 1 de 1 · vence {data} · falta {valor}" | yes | "Escolha a parcela." | `installment_number` |
| Data em que a pessoa pagou | `DateInput`, today | yes | "Informe a data em que a pessoa pagou." · "A data não pode ser depois de hoje." | `paid_on` |
| A companhia vai devolver este dinheiro? | `RadioField`, **nothing chosen**: "Não" ("A conta fica paga e a companhia não deve a ninguém.") and "Sim, reembolsar" ("A conta continua em aberto, agora para essa pessoa.") | yes | "Responda se a companhia vai devolver este dinheiro." | `reimburse` |
| Cartão de outra pessoa (with "Não") | `PickerSelect` of the labels, with "Novo cartão de outra pessoa" at the end for `account:create`; helper "Só um rótulo, para gastos que a companhia não vai devolver: não gera fatura nem dívida." | yes | "Escolha o cartão de outra pessoa." | `label_id` |
| Nome do novo cartão (with "Novo cartão de outra pessoa") | `Input`, in the place of the picker; the same helper and "Use só um apelido, como Cartão do João. Nunca digite o número."; "Escolher um cartão já cadastrado" goes back to the picker | yes | "Informe o nome do cartão." · "Use até 200 caracteres." · from the API: a card number in the name, a name in use | `name` of `POST /card-labels` |
| Quem pagou (with "Sim, reembolsar") | `PartnerCombobox` | yes | "Informe quem pagou." | `partner_id` |

There is no amount: it is all that is open on the parcela. When the person paid only a part, the clerk splits the conta first.

On a payment to an employee or a tax guide, "Sim, reembolsar" is disabled with "Folha de pagamento e guia de impostos não podem ser marcadas para reembolso.".

"Salvar" registers the new label first, when there is one, and then the payment. When the payment is refused, the label stays registered and chosen. Both carry the company of the page and an `Idempotency-Key`. Toasts: "Conta paga com cartão de outra pessoa." and "Conta marcada para reembolso.". Refusals show the API's message, on the field they name or above the form; a `conflict` shows "Esta conta foi alterada por outra pessoa. Atualize e tente de novo." with "Atualizar". The `version` sent is the one of the conta the dialog opened with, replaced only by "Atualizar"; when no parcela can be marked any more, the dialog closes with "Esta conta não tem mais parcela em aberto para marcar.". Nothing typed is kept in the browser. After saving, the focus goes to the heading "Parcelas".

## In the conta

- **Marked to be paid back:** under the parcela's situation, "A reembolsar: {pessoa}", "Pago à {loja} em {dd/mm/aaaa}" ("Pago em {dd/mm/aaaa}" without a payee) and the buttons "Anexar comprovante (opcional)" and "Desfazer reembolso a pagar". The first is for `settlement:create` or `title:update`, not on a conta whose documents are restricted; it opens the dialog "Anexar documento" of the conta with the type "Outro" and the description "Comprovante do pagamento", both changeable. It never opens by itself and nothing is asked when it is not used. "A conta" shows the row "A reembolsar" with the person, after "Pagar a". "Como pagar" is hidden when every open parcela is marked, because it shows the store's account. "Dar baixa" shows "A reembolsar: {pessoa}" under the parcela. The list of contas adds "· A reembolsar: {pessoa}" to the second line. "Dívida perdoada pelo credor" isn't offered. Removing the conta, and reversing or giving another amount to what was paid before the mark, show the API's message (`title_marked_for_reimbursement`, `installment_marked_for_reimbursement`).
- **Paid under a label:** a baixa with "Pago com cartão de outra pessoa: {rótulo}" in the place of the account, "—" as the money that left an account, no "Editar", no "Comprovante", and "Desfazer pagamento" in the place of "Estornar", with the date and, when two are of the same day, the parcela in its accessible name.

## Undoing

| | Title | Text | Button | Toast |
|---|---|---|---|---|
| a payment under a label | "Desfazer pagamento feito por {rótulo}?" | "{valor} da parcela {n} voltam a ficar em aberto. Nenhuma conta muda de saldo." | "Desfazer pagamento" | "Pagamento desfeito." |
| a mark to be paid back | "Desfazer reembolso a pagar?" | "A parcela volta a ser devida a quem estava na conta. O valor e o vencimento não mudam." | "Desfazer reembolso a pagar" | "Reembolso a pagar desfeito." |

Refusals (`period_closed`, `reimbursement_has_payment`, `conflict`) show the API's message in the dialog. What was already undone closes it with "Isso já foi desfeito.".

## Section "Cartões de outras pessoas"

In Contas e caixa, after the cards, only when there is a label: the helper of the field, and a list of the names. Row menu "Ações de {nome}": "Mudar o nome" (a dialog with "Nome") and "Remover" (`ConfirmDialog`: "Remover {nome}?" · "Ele sai da lista de cartões. O que já foi pago com ele continua com o nome dele."). Toasts "Nome alterado." and "Cartão removido.". A label is registered in the dialog of the conta, not here.

A label's name is a person's name: it is never in a URL.
