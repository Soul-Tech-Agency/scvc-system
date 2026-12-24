# Cartões de débito

**Route:** a section of `/financeiro/contas`; `/financeiro/contas/cartoes/novo`, `/financeiro/contas/cartoes/{id}` · **Layout:** App · **Users:** the owner and the financial clerk · **Permission:** `account:read` to see; `account:create`, `account:update`, `account:delete` for the actions; `change_record:read` for "Ver histórico" · **Company kinds:** farm and grain merchant

Rules: `docs/product/features/credit-and-debit-cards.md` (AC-2, 3, 5, 6, 7, 27) and `backend/crates/finance/docs/cards.md`. Contract: `/cards` (`finance_card_*`). Patterns: `design-system.md` 6.1, 6.5, 6.6, 7.1, 8.

## Purpose

A debit card has no balance: a payment made with it leaves its bank account on the same day. The screens register the card and let a payment say which card was used. Only debit cards are here; the form shows the type as text, with no choice.

## Section "Cartões" in Contas e caixa

```
| Cartões                                                                      |
| +--------------------------------------------------------------------------+ |
| | Cartão          Tipo               Bandeira           Conta         [..] | |
| |--------------------------------------------------------------------------| |
| | Cartão da loja  Cartão de débito   Visa · final 1111  Débito em ... [..] | |
| +--------------------------------------------------------------------------+ |
```

It is shown only when there is a card, or when the cards could not be read (the table's own error with "Tentar de novo"). Cards enter neither the count nor the "Saldo total" of the page. On a phone each card is a row: the name, "Débito em {conta}", and "Cartão de débito · {bandeira} · final {4 dígitos}".

Row menu "Ações do cartão {nome}": "Editar" (or "Ver" without `account:update`), "Ver histórico", "Remover".

## Form

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Tipo | text, "Cartão de débito" | — | — | `kind` (`debit`) |
| Nome | `Input`, up to 200 | yes | "Informe o nome do cartão." · from the API: a name in use by an account or a card, a card number in the name | `name` |
| Bandeira | `Input`, up to 200 | yes | "Informe a bandeira do cartão." · "A bandeira não pode ter números." | `brand` |
| 4 últimos dígitos | `Input`, `inputMode="numeric"`; helper "Nunca digite o número inteiro, o código de segurança nem a validade." | yes | "Informe os 4 últimos dígitos do cartão." · "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos." | `last_digits` |
| Conta do débito | `AccountSelect`, bank accounts only, empty text "Nenhuma conta do tipo Banco encontrada."; on edit, helper "Trocar a conta vale só para os próximos pagamentos." | yes | "Escolha a conta do débito." | `bank_account_id` |

"Cadastrar cartão" and "Salvar" go back to Contas e caixa with the toast "Cartão cadastrado." or "Alterações salvas.". A `PATCH` sends only what changed, with `version`. A 409 `conflict` shows "Este cartão foi alterado por outra pessoa. Atualize e tente de novo." with "Atualizar". Without `account:update` the page shows the same values as text. A 404 on saving reads the accounts again: when it is the account that is gone, the field is emptied and shows "Escolha a conta do débito."; otherwise the API's message is a toast. There is no field for the full number, the security code or the expiry date.

## Remover

`ConfirmDialog` (`simple`): "Remover {nome}?" · "Ele sai da lista de cartões. Os pagamentos feitos com ele continuam com o nome dele. Esta ação não pode ser desfeita." · "Cancelar" and "Remover". Toast "Cartão removido.". A card already gone closes the dialog and reloads the list. An account a card debits can't be removed: the account's dialog shows the API's message.

## Paying with a card

- In "Dar baixa" and "Editar baixa" the account's picker also lists the cards, each with "Débito em {conta}" on its second line. The groups are "Contas" (or "Desta companhia" when other companies offer accounts), "Cartões", and "De outras companhias".
- While there is a card in the list, the picker's placeholder is "Escolha a conta ou o cartão" and its empty error "Escolha a conta ou o cartão."; without cards they stay "Escolha a conta" and "Escolha a conta.".
- The focus goes to the picker when the accounts and the cards arrive, unless the person already used the form.
- Choosing a card sends `card_id` and its bank account as `account_id`. Choosing an account sends no card, and on an edit clears the saved one. When the saved card debits another account now, the payment stays on its account until the card is chosen again; choosing it sends the card and its new account.
- 409 `card_account_changed` lands under the field, and the cards are read again.
- If the cards can't be read, the group shows "Não foi possível carregar os cartões." and the accounts are still offered.
- The conta's payments show "Com {nome}" under the account, and the extrato shows it after the origin ("Baixa de conta a pagar · Com {nome}"), also when the card was removed since.

## Accessibility

- The table's `caption` is "Lista de cartões"; the section is named by its heading.
- After a removal the focus goes to the page heading. A conflict moves the focus to its alert.
