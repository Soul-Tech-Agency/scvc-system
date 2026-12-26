# Cartões

**Route:** a section of `/financeiro/contas`; `/financeiro/contas/cartoes/novo`, `/financeiro/contas/cartoes/{id}` · **Layout:** App · **Users:** the owner and the financial clerk · **Permission:** `account:read` to see; `account:create`, `account:update`, `account:delete` for the actions; `change_record:read` for "Ver histórico" · **Company kinds:** farm and grain merchant

Rules: `docs/product/features/credit-and-debit-cards.md` (AC-1 to 9, 27) and `backend/crates/finance/docs/cards.md`. Contract: `/cards` (`finance_card_*`). Patterns: `design-system.md` 6.1, 6.5, 6.6, 7.1, 8.

## Purpose

A debit card has no balance: a payment made with it leaves its bank account on the same day. The screens register the card and let a payment say which card was used. A credit card has bills: what is bought with it falls in a bill, and the bill is paid from a bank or cash account.

**Credit cards are not offered yet.** `CREDIT_CARDS_OFFERED` in `src/lib/credit-cards.ts` is the only switch, and it is opened with the server's constant of the same name. Only the build of the browser tests turns it on before that (`E2E_CREDIT_CARDS`, `docs/deploy/ci.md`). While it is `false` the form shows the type as text ("Cartão de débito"), "Nova conta" keeps the type "Cartão", and a conta can't be paid with a credit card. While it is `true` the form offers both types, "Nova conta" has no "Cartão", and "Pagar com" has the credit cards. A credit card the API returns is always shown, whatever the switch says. The dashboard follows the same switch: "Total devido nos cartões" is in the gallery and among the names of the formulas only while it is `true`; a saved card or formula that has it keeps its name, its number, and its editing.

## Section "Cartões" in Contas e caixa

```
| Cartões                                                                      |
| +--------------------------------------------------------------------------+ |
| | Cartão          Tipo               Bandeira           Conta         [..] | |
| |--------------------------------------------------------------------------| |
| | Cartão da loja  Cartão de débito   Visa · final 1111  Débito em ... [..] | |
| +--------------------------------------------------------------------------+ |
```

It is shown only when there is a card, or when the cards could not be read (the table's own error with "Tentar de novo"). With credit cards on the page its heading is "Cartões de débito". Cards enter neither the count nor the "Saldo total" of the page. On a phone each card is a row: the name, "Débito em {conta}", and "Cartão de débito · {bandeira} · final {4 dígitos}".

Row menu "Ações do cartão {nome}": "Editar" (or "Ver" without `account:update`), "Ver histórico", "Remover".

## Section "Cartões de crédito"

Above the debit cards, only when there is one. Table "Lista de cartões de crédito":

| Column | Shows | API field |
|---|---|---|
| Cartão | the name (link), and "{bandeira} · final {4 dígitos}" under it | `name`, `brand`, `last_digits` |
| Fatura atual | what the printed bill shows (`total - credit_in`), and "Vence em {dd/mm/aaaa}" under it, a link to the bill with `title:read`; "—" without a bill | `credit.current_bill` |
| Total devido | money | `credit.owed` |
| Limite disponível | money, in the destructive color with "−" when negative; "—" without a limit | `credit.available` |
| Crédito no cartão | money | `credit.credit` |

On a phone each card is a row with the same figures as pairs of label and value; the limit left is hidden without a limit, and the credit when it is zero. The row menu is the debit card's, with "Ver faturas" first, for `title:read` (`card-bills.md`); the card's page has the same link.

## Section "Cartões de outras pessoas"

The labels of what someone else paid and the company will not pay back: `paid-by-other.md`.

## Form

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Tipo | text, "Cartão de débito"; when credit cards are offered, `RadioField` with "Cartão de débito" ("O valor sai da conta no dia do pagamento.", chosen) and "Cartão de crédito" ("As compras entram na fatura, que é paga depois."). On edit it is always text | — | — | `kind` |
| Nome | `Input`, up to 200 | yes | "Informe o nome do cartão." · from the API: a name in use by an account or a card, a card number in the name | `name` |
| Bandeira | `Input`, up to 200 | yes | "Informe a bandeira do cartão." · "A bandeira não pode ter números." | `brand` |
| 4 últimos dígitos | `Input`, `inputMode="numeric"`; helper "Nunca digite o número inteiro, o código de segurança nem a validade." | yes | "Informe os 4 últimos dígitos do cartão." · "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos." | `last_digits` |
| Conta do débito | `AccountSelect`, bank accounts only, empty text "Nenhuma conta do tipo Banco encontrada."; on edit, helper "Trocar a conta vale só para os próximos pagamentos." | yes | "Escolha a conta do débito." | `bank_account_id` |

A credit card's bank account is labelled "Conta que paga a fatura" ("Escolha a conta que paga a fatura."), and the form has two more sections:

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| **A fatura** | | | | |
| Dia de fechamento, Dia de vencimento | `NumberTextInput`, 2 digits; on edit, under both: "Os dias novos valem a partir da fatura seguinte à atual." | yes | "Informe um dia de 1 a 31." | `closing_day`, `due_day` |
| Limite (opcional) | `MoneyInput`; emptied on edit, it clears the limit | no | the money messages | `limit` |
| **O começo do controle** (new card only) | | | | |
| Controlar a partir de | `DateInput`, today; helper "Nenhuma compra entra antes desta data. Depois de salvar, ela não pode ser corrigida." | yes | the date messages | `controlled_from` |
| O que já era devido | a group with no row at first; helper "Se o cartão já devia alguma fatura nesta data, informe cada uma. Não conta como despesa."; "Adicionar fatura" (up to 99) and "Remover" on each row | no | | `opening` |
| — Mês em que a fatura fecha | `MonthInput` | yes | the month messages · "Esta fatura já foi informada." | `opening[].month` |
| — Já devido nesta fatura | `MoneyInput`; note beside it "Confira antes de salvar: depois, este valor não pode ser corrigido." | yes | the money messages | `opening[].amount` |

**Before registering a credit card**, a `ConfirmDialog` (`default`) shows what can't be corrected: "Cadastrar {nome}?" · "Controlado a partir de {dd/mm/aaaa}." · one line for each bill, "Fatura que fecha em {mm/aaaa}: {valor}" · "Total já devido: {valor}", or "Sem valor já devido." · "Depois de salvar, a data e o valor já devido não podem ser corrigidos." · "Cancelar" and "Cadastrar cartão". A refusal closes it and shows on the form.

The form stays on one page, though a new credit card asks more than 5 questions: a step form keeps a draft in the browser (6.20), and nothing typed about a card is kept there.

Registering carries the company of the page and an `Idempotency-Key`; after a lost answer the same card is sent with the same key, with the texts of the other registrations and the link "Ver os cartões".

"Cadastrar cartão" and "Salvar" go back to Contas e caixa with the toast "Cartão cadastrado." or "Alterações salvas.". A `PATCH` sends only what changed, with `version`. A 409 `conflict` shows "Este cartão foi alterado por outra pessoa. Atualize e tente de novo." with "Atualizar". Without `account:update` the page shows the same values as text. A 404 on saving reads the accounts again: when it is the account that is gone, the field is emptied and shows "Escolha a conta do débito."; otherwise the API's message is a toast. There is no field for the full number, the security code or the expiry date.

## Remover

`ConfirmDialog` (`simple`): "Remover {nome}?" · "Ele sai da lista de cartões. Os pagamentos feitos com ele continuam com o nome dele. Esta ação não pode ser desfeita." · "Cancelar" and "Remover". Toast "Cartão removido.". A card already gone closes the dialog and reloads the list. A credit card with something in a bill stays, and the dialog shows the API's message (422 `card_has_balance`). An account a card debits can't be removed: the account's dialog shows the API's message.

## Paying with a card

- In "Dar baixa" and "Editar baixa" the account's picker also lists the cards, each with "Débito em {conta}" on its second line. The groups are "Contas" (or "Desta companhia" when other companies offer accounts), "Cartões", and "De outras companhias".
- While there is a card in the list, the picker's placeholder is "Escolha a conta ou o cartão" and its empty error "Escolha a conta ou o cartão."; without cards they stay "Escolha a conta" and "Escolha a conta.".
- The focus goes to the picker when the accounts and the cards arrive, unless the person already used the form.
- Choosing a card sends `card_id` and its bank account as `account_id`. Choosing an account sends no card, and on an edit clears the saved one. When the saved card debits another account now, the payment stays on its account until the card is chosen again; choosing it sends the card and its new account.
- 409 `card_account_changed` lands under the field, and the cards are read again.
- If the cards can't be read, the group shows "Não foi possível carregar os cartões." and the accounts are still offered.
- The conta's payments show "Com {nome}" under the account, and the extrato shows it after the origin ("Baixa de conta a pagar · Com {nome}"), also when the card was removed since.

## Where an account already paid

The card is chosen in the account's picker, with the texts and the errors above, also in:

| Form | Label with cards · without them | Cards |
|---|---|---|
| Novo lançamento, Saída (`transaction-form.md`) | "Pagar com" · "Conta" | debit and credit |
| Compra de insumos, "Já foi pago" (`input-purchase-form.md`) | "Pago com" · "Pago com a conta" | debit and credit |
| Pagamento a funcionário, "Já foi pago" (`employee-payment-form.md`) | "Pago com" · "Pago com a conta" | debit and credit |

- An entrada, a transfer and "Pagar fatura" offer no card, and a lançamento on a credit card is never edited.
- Credit cards appear while they are offered (`CREDIT_CARDS_OFFERED`). With one, "Parcelas no cartão" and the bills of the purchase come as in `settlement-dialog.md`, "With a credit card".
- With cards in the company nothing is chosen by itself; without them the only account is, as before. An account that Novo lançamento had filled by itself leaves the field when the kind becomes Saída; one that the member picked, or that came in the address, stays.
- A card that leaves the list leaves the field, and the member chooses again.
- **Sending again:** after a lost answer the three, and the baixa, send the card, its account and the rest as in the first try, also when the card was read again with another account or left the list, until another choice, a refusal `card_account_changed` or `not_found`, or "Registrar outro". When the card is no longer in the list, "Registrar outro" sends nothing: the field is cleared and the member chooses again.

## Accessibility

- The table's `caption` is "Lista de cartões"; the section is named by its heading.
- After a removal the focus goes to the page heading. A conflict moves the focus to its alert.
