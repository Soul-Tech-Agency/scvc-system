# Novo lançamento

**Route:** `/financeiro/lancamentos/novo` (optional `tipo` = `entrada`, `saida`, or `transferencia`, and `conta` = an account's id) · **Layout:** App · **Users:** the financial clerk, the owner · **Permission to open:** owner or `transaction:create` (it covers the transfer too); choosing accounts and categories needs `account:read` and `category:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/accounts-and-transactions.md` (Account, Transaction, Account usecases: transfer, Transaction usecases: register, Routes), `backend/crates/finance/docs/categories-and-report.md` (Category). Contract: `src/infra/http/transaction.rs` and `account.rs`. Patterns: `design-system.md` 6.3, 6.12 (finance pickers), 7.1, 7.5, 8, 9.

## Purpose

Register money that moved in an account without a conta behind it: a deposit, a bank fee, an interest earned, cash taken to pay a small expense, or money moved between two accounts of the company. One page, three kinds, and the form shows only the fields of the kind chosen (the same way `movement-form.md` does).

A payment of a conta is not made here: it is a baixa on the conta (`settlement-dialog.md`), which makes its own lançamento. A lançamento registered here is reversed in the extrato (`transactions.md`) or edited in place (`transaction-edit.md`).

## Layout

```
+------------------------------------------------------------------+
| Lançamentos / Novo lançamento                                    |
|                                                                  |
| Novo lançamento                                                  |
|                                                                  |
| Tipo de lançamento                                               |
| (•) Entrada    ( ) Saída    ( ) Transferência entre contas       |
| Dinheiro que entrou na conta: um depósito, por exemplo.          |
|                                                                  |
| Conta                                                            |
| [ Sicredi Principal   Banco 748 · R$ 120.000,00           v ]    |
| Valor                              Data                          |
| [ R$ 2.300,00 ]                    [ 05/11/2026 ] [cal]          |
| Descrição                                                        |
| [ Depósito de venda no balcão___________________ ]               |
| Categoria                                                        |
| [ Outras receitas                                         v ]    |
|                                                                  |
|          [ Cancelar ] [ Registrar e adicionar outro ] [ Registrar entrada ] |
+------------------------------------------------------------------+
```

The transfer, desktop:

```
| Tipo de lançamento                                               |
| ( ) Entrada    ( ) Saída    (•) Transferência entre contas       |
| Tira o dinheiro de uma conta e põe em outra. Os dois lados      |
| ficam registrados.                                               |
| Sai da conta                       Entra na conta                |
| [ Sicredi Principal          v ]   [ Caixa da balança       v ]  |
| Valor                              Data                          |
| [ R$ 5.000,00 ]                    [ 10/11/2026 ] [cal]          |
| Descrição                                                        |
| [ Transferência entre contas_____________________ ]              |
```

`max-w-2xl`. The kind group is a `RadioGroup` of three bordered options (large rows from 768 px, 44 px rows below), each with a one-line explanation under the group: Entrada "Dinheiro que entrou na conta: um depósito, por exemplo."; Saída "Dinheiro que saiu da conta sem uma conta a pagar: uma tarifa, por exemplo."; Transferência "Tira o dinheiro de uma conta e põe em outra. Os dois lados ficam registrados." With the URL's `tipo` the form of that kind is open; without it the three options show and the kind "Saída" is not preselected (the clerk chooses, because a wrong sign is the costly mistake).

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `RadioGroup`, `AccountSelect`, `MoneyInput`, `DateInput`, `Input`, `CategorySelect`, `FormActions`, `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Kinds | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Tipo de lançamento | all | `RadioGroup` | yes | the URL's `tipo`, else none | "Escolha o tipo de lançamento." | `direction` (`in`, `out`) or the transfer |
| Conta (a saída of a company with cards: Pagar com) | entrada, saída | `AccountSelect`; on a saída also the cards (`cards.md`, "Where an account already paid") | yes | the URL's `conta`, else the only account | "Escolha a conta." | `account_id` |
| Sai da conta | transferência | `AccountSelect` | yes | the URL's `conta` | "Escolha a conta de origem." | the origin account, in the path: `POST /accounts/{id}/transfer` |
| Entra na conta | transferência | `AccountSelect` without the origin | yes | empty | "Escolha a conta de destino." · "Escolha uma conta diferente da de origem." (the API refuses the same account on both sides with a 422 `invalid`) | `to_account_id` |
| Valor | all | `MoneyInput` | yes | empty | "Informe o valor." · "Informe um valor maior que zero." | `amount` |
| Data | all | `DateInput` | yes | today | "Informe a data." · "Data inválida. Use dd/mm/aaaa." · from the API: "A data não pode ser antes da abertura da conta (01/10/2026)." | `occurred_on` |
| Descrição | all | `Input`, text, no limit shown (10.000 at most); no control characters | yes | empty for entrada and saída; "Transferência entre contas" for a transfer | "Informe a descrição." · "Use no máximo 10.000 caracteres." | `description` |
| Categoria | entrada, saída | `CategorySelect` of receitas (entrada) or despesas (saída) | yes | empty | "Escolha a categoria." · from the API: `category_kind_mismatch` | `category_id` |
| Safra, Talhão (opcional) | saída, inside "Mais detalhes (opcional)" | `PlantingPicker` (6.12): a `HarvestSelect` "Safra" (default the safra in progress; its clear option "Limpar safra"; changing or clearing it clears the talhão, with the polite status of 6.12) then the talhão combobox (clear option "Limpar talhão"); helper "Escolha o talhão se esta despesa é só dele (pulverização aérea, colheita terceirizada). Ela entra no custo do talhão, paga ou não, menos os descontos. Juros e multas não entram.", and in its place, while no safra is chosen (the talhão is off), "Escolha a safra primeiro."; a farm company and a member with `field:read` | no | the safra in progress, no talhão | from the API: 404 `not_found` (a plantio removed meanwhile, `screens/farming/planting.md`) | `planting_id` (set only when registered) |

**Expense that may count twice** (2026-12-29; `components/double-count-warning.tsx`). With a talhão chosen (by the category only), an `Alert` (`warning`, `role="status"`) under it when `GET /input-purchases/alike` finds something: "Esta despesa pode contar duas vezes no custo do talhão", then "Nos últimos 120 dias há {n} compras de insumo do mesmo fornecedor ou da mesma categoria. Se for o mesmo gasto, ele já entra no custo quando o produto é aplicado. Você pode registrar mesmo assim." ("há 1 compra de insumo"), and the list "{data} · {fornecedor} · {categoria} · {valor}", up to 10, then "e mais {n}". Without `input_purchase:read` there is no list and no number (the server does not tell how many): "Nos últimos 120 dias há compra de insumo do mesmo fornecedor ou da mesma categoria. …". It never blocks, and when the read fails nothing is shown.

- **The category follows the direction:** an entrada takes a receita and a saída a despesa (the API refuses the other: `category_kind_mismatch`). Switching the kind clears the category with a polite status "Categoria limpa: ela é de outro tipo."
- **Under "Valor"** the account's balance now is shown ("Saldo da conta: R$ 120.000,00"), with `account:read`; for a saída or a transfer that would take it below zero, nothing blocks (an account can be negative: the module has no such rule), and a plain line says "A conta ficará com saldo negativo." in `text-muted-foreground`.
- **On a card:** a debit card shows the balance and the opening date of its bank account; a credit card shows the bills of the purchase in their place. Leaving Saída clears the card ("Cartão limpo: só uma saída é paga com cartão", announced). After saving, the extrato opens on the account that has the lançamento, the card's own for a credit card.
- **The date** can not be before the account's opening date; the helper under it shows that date ("O saldo inicial desta conta é de 01/10/2026."). For a transfer, it applies to both accounts.
- **A transfer needs two accounts**, so the option is disabled when the company has one, with the line "Cadastre outra conta para transferir." (and the link "Cadastrar conta" with `account:create`).
- **Autofocus:** the account (or the origin of a transfer) when the company has more than one; otherwise the value.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar entrada, Registrar saída, Transferir (submit; Enter) | the button is named for the kind. On 201: toast "Entrada registrada." ("Saída registrada.", "Transferência registrada."), back to `/financeiro/lancamentos` with the account and the month of the lançamento | `POST /transactions` with `account_id`, `direction` (`in` or `out`), `amount`, `occurred_on` (`yyyy-MM-dd`), `description`, `category_id` (`finance_transaction_register`); a transfer is `POST /accounts/{origin id}/transfer` with `to_account_id`, `amount`, `occurred_on`, `description` (`finance_account_transfer`; 201 with the two sides, `outgoing` and `incoming`) |
| Registrar e adicionar outro | registers, shows the toast, keeps the kind, the account, and the date, clears the value, the description, and the category, and puts the focus on "Valor" | same call |
| Cancelar | back to `/financeiro/lancamentos`; with unsaved changes, asks "Descartar as alterações?"; a new one without `transaction:read` goes to `/`, and the list in the breadcrumb is not a link | none |

## States and texts

| State | What the user sees |
|---|---|
| Opening | the kind group alone with "Escolha o tipo de lançamento para continuar." when the URL has no `tipo`; otherwise the form of that kind |
| Loading a prefilled account | the field shows a `Skeleton` for the name |
| Submitting | "Registrando…" with `Spinner` on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` at the top |
| 422 `category_kind_mismatch` | under "Categoria": the API's message; the list is fetched again |
| 404 `not_found` (an account or category was removed) | the API answers with no `field`, so the screen does not guess: an `Alert` at the top with the API's message, and the pickers are refreshed |
| 409 `conflict` (the account or the category was removed at the same time) | toast with the API's message; the pickers are refreshed |
| 403 `forbidden` | `Alert` destructive at the top with the API's message |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (`title-form.md`, "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top, focused, with the API's message; under it, the link "Ver lançamentos", in another tab (only with `transaction:read`), and the button "Registrar outro" |
| A picker without permission | "Você não tem permissão para ver as contas. Peça a um dono a permissão “Contas e caixa: Ver”." (or "Você não tem permissão para ver as categorias."); a required one keeps the button disabled, with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Success | the toasts above; a member without `transaction:read` goes to `/`, which opens the first page he can read |

## Sending again

The three kinds follow `title-form.md`, "Sending again", with one key for the form (`/transactions`): changing the kind or an account after a lost answer is an edit, and keeps it. A transfer is one record with two sides: one key covers both, and "Registrar outro" makes both again. After a lost answer, or when the record was already saved, the lançamentos and the accounts are read again, so both balances are current. If the form was left before the answer, the three tell it in a toast.

- **A 200 in any other case** (the form was reloaded or opened again with a pending key, also when it lost another answer; or the first request of a new key was already saved) doesn't clear the form or leave it: "Este registro já tinha sido salvo. Nada foi duplicado." is in the `Alert`, with "Ver lançamentos" and "Registrar outro". The key is kept until "Registrar outro".
- **Known limit:** while a key is pending, a second lançamento identical to the first on purpose is taken as the first sent again. In the form that lost the first answer it gets the toast, and sending it once more registers it; in a form opened again, "Registrar outro" registers it.

## Responsive

360 px: one column, every field full width at 44 px; the three kind options stacked; the origin and destination accounts stacked; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Registrar e adicionar outro" moves to an `outline` button under the title. The account and category pickers are `Select`s (6.12, finance pickers): the trigger is 44 px high and the list opens under it, not as a bottom sheet. The value field has `inputMode="numeric"`.

## Accessibility

- The kind is a `fieldset` with a legend and real radios; the explanation is tied by `aria-describedby`. When the kind changes, the fields that appear or go away are announced politely, in a hidden `aria-live="polite"` paragraph ("Campos de entrada mostrados", "Campos de saída mostrados", "Campos de transferência mostrados"; with a category cleared by the change, the announcement adds "Categoria limpa: ela é de outro tipo.") and focus stays on the radio the person used.
- The balance and the "ficará com saldo negativo" lines are tied to the value field by `aria-describedby`.
- After "Registrar e adicionar outro" focus lands on "Valor" and a polite status says "Entrada registrada. Formulário limpo."

## Acceptance criteria covered

None (no feature spec). Derived from Transaction and Account: a manual lançamento has an account, a direction, an amount above zero, a date not before the account's opening, a description, and a category of the matching kind; a transfer makes two lançamentos (`Out` and `In`) with the same transfer id, between two accounts of the company; both are reversed together.

## Open points

- The transfer's body is `{ to_account_id, amount, occurred_on, description }` on `POST /accounts/{id}/transfer`, as built.
- The transfer's `description` is a required field of the API's body; the form prefills it with "Transferência entre contas" and requires it.
