# Cadastrar ou editar conta bancária ou caixa

**Routes:** `/financeiro/contas/nova` (register) and `/financeiro/contas/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner and the financial clerk · **Permission to open:** `account:create` (new), `account:read` (view), `account:update` (edit), `account:delete` (remove) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/accounts-and-transactions.md` (Account, Account usecases: register, update, remove, Errors). Contract: `src/infra/http/account.rs`. Patterns: `design-system.md` 6.3, 6.5, 7.1, 7.5, 8, 9.

## Purpose

Register a place for money: a conta bancária or a caixa, with its opening balance and the date of that balance. Few fields, in the order the person has them in hand. After the first lançamento the type, the opening balance, and its date are locked, because the balance is built on them; the name and the bank details stay editable.

## Layout

```
+------------------------------------------------------------------+
| Contas e caixa / Nova conta                                      |
|                                                                  |
| Nova conta                                  [ Remover conta ] (edit) |
|                                                                  |
| Tipo                                                             |
| (•) Conta bancária     ( ) Caixa                                 |
| Nome                                                             |
| [ Sicredi Principal____________________________ ]                |
|                                                                  |
| Código do banco   Agência        Número da conta                 |
| [ 748 ]           [ 0101 ]       [ 12345-6 ]                     |
|                                                                  |
| Saldo inicial                      Data do saldo inicial         |
| [ R$ 120.000,00 ]                  [ 01/10/2026 ] [cal]          |
| [ ] Saldo negativo                                               |
| O saldo que a conta tinha na data acima. Os lançamentos contam  |
| a partir dela.                                                   |
|                                                                  |
|                        [ Cancelar ] [ Cadastrar conta ]          |
+------------------------------------------------------------------+
```

`max-w-2xl`. Choosing "Caixa" removes the three bank fields. In edit mode the title is the account's name and "Remover conta" is an `outline` destructive button in the `PageHeader` actions (owner or `account:delete`).

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `RadioGroup` (two bordered options), `Input`, `MoneyInput`, `Checkbox` ("Saldo negativo"), `DateInput`, `Alert`, `FormActions`, `ConfirmDialog` (`simple`), `LabeledValue` (read-only and locked parts), `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo | `RadioGroup`: "Conta bancária" (`bank`), "Caixa" (`cash`, with the line "Dinheiro guardado na própria companhia.") | yes | Conta bancária | "Escolha o tipo." | `kind` |
| Nome | `Input`, text, max 200 characters (the API's limit) | yes | empty; autofocus (new) | "Informe o nome da conta." · from the API (`account_name_in_use`, 409, no `field`) when it is taken: "Já existe uma conta com este nome nesta companhia." | `name` |
| Código do banco | `Input`, text, `inputMode="numeric"`, `max-w-32`, placeholder "001"; no mask and no length rule, because the API takes any text up to 200 characters (7, "never stricter") | bank only | empty | "Informe o código do banco." | `bank.bank_code` |
| Agência | `Input`, text, `inputMode="numeric"` (letters and a dash are kept) | bank only | empty | "Informe a agência." | `bank.branch` |
| Número da conta | `Input`, text, `inputMode="numeric"` | bank only | empty | "Informe o número da conta." | `bank.number` |
| Saldo inicial | `MoneyInput` (7.1), zero allowed | yes | R$ 0,00 | "Informe o saldo inicial. Use R$ 0,00 se a conta começa zerada." | `opening_balance` (cents, negative when "Saldo negativo" is checked) |
| Saldo negativo | `Checkbox` under the value | no | unchecked; checked on an existing negative balance | — | the sign of `opening_balance` |
| Data do saldo inicial | `DateInput` | yes | today | "Informe a data do saldo inicial." · "Data inválida. Use dd/mm/aaaa." | `opening_on` |

- **Locked after the first lançamento** (the API's rule): "Tipo", "Saldo inicial", "Saldo negativo", and "Data do saldo inicial" are shown as `LabeledValue`s with the line "Não podem mudar depois do primeiro lançamento." The screen knows it from `has_transactions` in the account's response; if the account got a lançamento after the page opened, the API refuses with `account_has_transactions` and the form shows it as below.
- **A caixa has no bank**, so the three bank fields are absent for it, and switching the type of a new account clears them. The type of an account that already exists never changes.
- **The date of the opening balance** is when the balance was true; no lançamento can be before it (the lançamento forms say so).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit, view) | loads the account | `GET /accounts/{id}` (`finance_account_get`) |
| Cadastrar conta (submit; Enter) | on 201: toast "Conta cadastrada.", back to `/financeiro/contas` | `POST /accounts` with `name`, `kind` (`bank` or `cash`), `bank: { bank_code, branch, number }` (required for `bank`, absent for `cash`), `opening_balance` (cents, may be negative), `opening_on` (`yyyy-MM-dd`) (`finance_account_register`) |
| Salvar (edit) | sends only what changed (the bank details as a whole); toast "Alterações salvas."; back to the list | `PATCH /accounts/{id}` with any of `name`, `kind`, `bank`, `opening_balance`, `opening_on` (`finance_account_update`); an unknown field is a 400 |
| Remover conta (edit) | the `simple` `ConfirmDialog` of `accounts.md`; success: toast "Conta removida." and back to the list | `DELETE /accounts/{id}` |
| Cancelar | back to `/financeiro/contas`; with unsaved changes, asks "Descartar as alterações?" | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`bank` fields under theirs); a field not in the form goes to an `Alert` at the top |
| 409 `account_name_in_use` | under "Nome": the API's message, "Já existe uma conta com este nome nesta companhia.", with the focus on the field. The generic 409 `conflict` (two registrations at the same time) is a toast and the person tries again |
| 422 `account_has_transactions` (the account got a lançamento meanwhile) | `Alert` destructive at the top with the API's message ("O tipo, o saldo inicial e a data de abertura não podem mudar depois do primeiro lançamento.") and the button "Atualizar", which reloads the account |
| 422 `account_has_balance` on "Remover conta" | as in `accounts.md` |
| Not found (edit) | the not-found state (6.7), "Voltar para contas e caixa" |
| Read-only (edit without `account:update`) | the fields as `LabeledValue`s ("Tipo", "Nome", the three bank fields when there are any, "Saldo inicial", "Data do saldo inicial"), no buttons except an `outline` "Voltar" (full width on a phone), and `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| Opening balance locked (the account has a lançamento) | "Saldo inicial" and "Data do saldo inicial" as `LabeledValue`s with the line "Não podem mudar depois do primeiro lançamento." The type is always a `LabeledValue` in edit |
| No permission | `ForbiddenState` |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the three bank fields stacked; the value and the date stacked; `FormActions` is a sticky bottom bar. The two type options stack.

## Accessibility

- The type is a `fieldset` with a legend and real radios; the explanation of "Caixa" is tied by `aria-describedby`. When the type changes the fields that appear or go away are announced politely, in a hidden `aria-live="polite"` paragraph: "Campos da conta bancária mostrados" and "Campos da conta bancária ocultos" (the same word as the fiscal form, "Campos da nota ocultos"; the code as built says "escondidos").
- The "Saldo negativo" checkbox is tied to the value field by `aria-describedby`; the saved negative balance is read with its minus sign.
- Locked values keep their reason as visible text.

## Acceptance criteria covered

None (no feature spec). Derived from Account: a bank account needs its three bank fields and a caixa has none; the name is unique among the accounts not removed; `kind`, `opening_balance`, and `opening_on` do not change after the first transaction; the balance is never stored.

## Open points

- `has_transactions` in the account's response tells the form which fields to lock.
- The bank code is a free text for the API (the module's example is `001`), so the field has no mask; the placeholder shows the example.
