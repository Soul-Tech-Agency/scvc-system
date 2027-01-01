# Cadastrar ou editar conta bancária, caixa ou cartão

**Routes:** `/financeiro/contas/nova` (register) and `/financeiro/contas/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner and the financial clerk · **Permission to open:** `account:create` (new), `account:read` (view), `account:update` (edit), `account:delete` (remove) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/accounts-and-transactions.md` (Account, Account usecases: register, update, remove, Errors). Correction of the opening: feature `docs/product/features/finance-entry-correction.md`, S3 (AC-25 to AC-27, decision Q-A (a)). The kind Cartão: spec `docs/product/features/shared-company-accounts.md` S2 (AC-15 to AC-17, #78) and ADR 0025, section "S2 first". Both features number some criteria AC-25 to AC-27; in this page they are always named with their feature (entry-correction AC-25…27 here; the #78 AC-25…27 are the assistant and do not touch this form). Contract: `src/infra/http/account.rs`. Patterns: `design-system.md` 6.3, 6.5, 7.1, 7.5, 8, 9.

## Purpose

Register a place for money: a conta bancária, a caixa, or a cartão (the company's credit card), with its opening balance and the date of that balance. Few fields, in the order the person has them in hand. After the first lançamento the type is locked; the opening balance and its date can still be corrected, by the owner only, because a change moves every balance of the account (entry-correction S3). The name and the bank details stay editable with `account:update`. A cartão follows the same rule as the other kinds.

## Layout

```
+------------------------------------------------------------------+
| Contas e caixa / Nova conta                                      |
|                                                                  |
| Nova conta                                  [ Remover conta ] (edit) |
|                                                                  |
| Tipo                                                             |
| (•) Conta bancária     ( ) Caixa     ( ) Cartão                  |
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

`max-w-2xl`. Choosing "Caixa" or "Cartão" removes the three bank fields. In edit mode the title is the account's name and "Remover conta" is an `outline` destructive button in the `PageHeader` actions (owner or `account:delete`).

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `RadioGroup` (two bordered options), `Input`, `MoneyInput`, `Checkbox` ("Saldo negativo"), `DateInput`, `Alert`, `FormActions`, `ConfirmDialog` (`simple`), `LabeledValue` (read-only and locked parts), `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo | `RadioGroup`: "Conta bancária" (`bank`), "Caixa" (`cash`, with the line "Dinheiro guardado na própria companhia."), "Cartão" (`card`, not offered once credit cards are, see `cards.md`; with the line "Cartão de crédito da companhia. As compras deixam o saldo negativo até a fatura ser paga.") | yes | Conta bancária | "Escolha o tipo." | `kind` |
| Nome | `Input`, text, max 200 characters (the API's limit) | yes | empty; autofocus (new) | "Informe o nome da conta." · from the API (`account_name_in_use`, 409, no `field`) when it is taken: "Já existe uma conta ou um cartão com este nome nesta companhia." | `name` |
| Código do banco | `Input`, text, `inputMode="numeric"`, `max-w-32`, placeholder "001"; no mask and no length rule, because the API takes any text up to 200 characters (7, "never stricter") | bank only | empty | "Informe o código do banco." | `bank.bank_code` |
| Agência | `Input`, text, `inputMode="numeric"` (letters and a dash are kept) | bank only | empty | "Informe a agência." | `bank.branch` |
| Número da conta | `Input`, text, `inputMode="numeric"` | bank only | empty | "Informe o número da conta." | `bank.number` |
| Saldo inicial | `MoneyInput` (7.1), zero allowed | yes | R$ 0,00 | "Informe o saldo inicial. Use R$ 0,00 se a conta começa zerada." | `opening_balance` (cents, negative when "Saldo negativo" is checked) |
| Saldo negativo | `Checkbox` under the value | no | unchecked; checked on an existing negative balance | — | the sign of `opening_balance` |
| Data do saldo inicial | `DateInput` | yes | today | "Informe a data do saldo inicial." · "Data inválida. Use dd/mm/aaaa." | `opening_on` |

- **After the first lançamento** (the screen knows it from `has_transactions` in the account's response; entry-correction S3; the same for every kind, Cartão included, #78 AC-17 "the rule of the other accounts"):
  - **"Tipo"** is always a `LabeledValue` in edit, with the line "O tipo não muda depois do primeiro lançamento." when the account has lançamentos (entry-correction AC-26; #78 AC-17).
  - **The owner** keeps "Saldo inicial", "Saldo negativo", and "Data do saldo inicial" editable (entry-correction AC-25, AC-27). Under them, a `FieldDescription` replaces the creation helper (the general one and the cartão one): "Corrigir o saldo inicial muda o saldo atual e o saldo depois de cada lançamento pela mesma diferença. Nenhum lançamento ou baixa muda."
  - **The date is limited by the first lançamento** (entry-correction AC-26): its helper says "Pode ir até {data}, a data do primeiro lançamento." and a later date is refused by the screen with the API's own message, "A data de abertura não pode ficar depois do primeiro lançamento ({data})." [the screen needs the first lançamento's date, see Open points; without it the helper is left out and only the API's refusal shows].
  - **A member who is not the owner** (with `account:update`) sees the three as `LabeledValue`s with the line "Depois do primeiro lançamento, só o dono da companhia pode corrigir o saldo inicial e a data." (entry-correction AC-27); the name and the bank details stay editable for them, and the screen never sends `opening_balance` or `opening_on`.
  - Before the first lançamento nothing changes: `account:update` edits the three as today.
  - [For the PO] #78 AC-17 reads "its kind, opening balance and date cannot change (the rule of the other accounts)"; the rule of the other accounts is now entry-correction S3, and the S2 frontend as built (`build/fe-78-s2-card` 4815bed8) applies S3 to a cartão. See Open points.
- **While the account has a closed month** (`last_closed_month` not null; #129 AC-15, `period-lock.md`), with or without lançamentos: everyone, the owner too, sees "Saldo inicial" and "Data do saldo inicial" as `LabeledValue`s with the line "Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura." (it takes the place of the owner-only line). The name and the bank details stay editable, and the screen never sends `opening_balance` or `opening_on`.
- **A caixa and a cartão have no bank**, so the three bank fields are absent for them, and switching the type of a new account clears them. The type of an account that already exists never changes. A cartão asks for nothing else: no closing day, due day, or fatura (#47, out of scope).
- **The opening balance of a cartão** is the fatura still open on that date, as a negative balance: for `card`, before the first lançamento, the help under "Saldo inicial" reads "Para um cartão, informe o valor da fatura em aberto nesta data e marque Saldo negativo. Use R$ 0,00 se não há fatura em aberto." (instead of the general line). The checkbox is not pre-checked: a zero balance is the common case, and the API accepts any sign.
- **The date of the opening balance** is when the balance was true; no lançamento can be before it (the lançamento forms say so).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit, view) | loads the account | `GET /accounts/{id}` (`finance_account_get`) |
| Cadastrar conta (submit; Enter) | on 201: toast "Conta cadastrada.", back to `/financeiro/contas` | `POST /accounts` with `name`, `kind` (`bank`, `cash`, or `card`), `bank: { bank_code, branch, number }` (required for `bank`, absent for `cash` and `card`), `opening_balance` (cents, may be negative), `opening_on` (`yyyy-MM-dd`) (`finance_account_register`) |
| Salvar (edit) | sends only what changed (the bank details as a whole); toast "Alterações salvas."; back to the list. When the account has lançamentos and the opening balance or date changed, the confirmation "Corrigir a abertura" (below) comes first; then the toast is "Abertura da conta corrigida." | `PATCH /accounts/{id}` with any of `name`, `kind`, `bank`, `opening_balance`, `opening_on` (`finance_account_update`); an unknown field is a 400 |
| Remover conta (edit) | the `simple` `ConfirmDialog` of `accounts.md`; success: toast "Conta removida." and back to the list | `DELETE /accounts/{id}` |
| Cancelar | back to `/financeiro/contas`; with unsaved changes, asks "Descartar as alterações?" | none |

### Corrigir a abertura (`ConfirmDialog`, `simple`; S3)

Shown when the owner saves an account that has lançamentos with the opening balance or the date changed, so the effect on the balance is read before it happens (real case 4: one typo moved R$ 811.563,00).

```
+--------------------------------------------------------------+
| Corrigir a abertura de Sicredi PJ?                           |
|                                                              |
| Saldo inicial     R$ 812.000,00  →  R$ 437,00                |
| Saldo atual       R$ 951.230,00  →  R$ 139.667,00            |
|                                                              |
| O saldo depois de cada lançamento cai R$ 811.563,00.         |
| Nenhum lançamento ou baixa muda.                             |
|                                                              |
|                  [ Cancelar ] [ Corrigir abertura ]          |
+--------------------------------------------------------------+
```

- The rows are a `dl`: "Saldo inicial" before → after, "Saldo atual" before → after (`balance` of the account now, plus the difference; `Money`, negative with the minus sign and `text-destructive`), and "Data de abertura" before → after when the date changed. The arrow is text ("→") with the hidden words "passa para".
- The line says the difference with its direction: "O saldo depois de cada lançamento cai R$ 811.563,00." or "…sobe R$ …". A change of the date alone has no balance rows, only "Data de abertura 01/01/2026 → 15/12/2025" and the line "Os saldos não mudam: só a data de abertura." Always the last line "Nenhum lançamento ou baixa muda."
- Buttons "Cancelar" (first focus, 6.5) and "Corrigir abertura" (default variant, not destructive: a new correction undoes it). Pending: "Corrigindo…", both disabled; the dialog does not close until the API answers. A refusal (`account_has_transactions` on the date, `period_closed`, 403, 409) closes the dialog and shows as in the table below; the fields keep what was typed. After a refusal or "Cancelar", "Salvar" asks again.
- No reason is asked (decision 6); the change is in the account's history (AC-27).

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`bank` fields under theirs); a field not in the form goes to an `Alert` at the top. For a cartão the form never sends `bank`; if the API still answers `invalid` on `bank` ("Cartão não tem banco, agência e número."), it is a client bug and the message goes to the `Alert` at the top |
| 409 `account_name_in_use` | under "Nome": the API's message, "Já existe uma conta ou um cartão com este nome nesta companhia.", with the focus on the field. The generic 409 `conflict` (two registrations at the same time) is a toast and the person tries again |
| 422 `account_has_transactions` on the opening date (AC-26: a date after the first lançamento, which may have been registered meanwhile) | under "Data do saldo inicial", the API's message, "A data de abertura não pode ficar depois do primeiro lançamento ({data}).", with the focus on the field |
| 422 `account_has_transactions` otherwise (the type, or the account got its first lançamento meanwhile and the member is not the owner) | `Alert` destructive at the top with the API's message and the button "Atualizar", which reloads the account (the fields lock as above) |
| 403 `forbidden` on the opening (a member who is not the owner, after the account got a lançamento meanwhile; AC-27) | `Alert` destructive at the top: the API's message and the line "Depois do primeiro lançamento, só o dono da companhia pode corrigir o saldo inicial e a data.", with "Atualizar" |
| 422 `period_closed` (a new account, or a change of the opening, on a date that is not after a closed month of the company) | under "Data do saldo inicial", the API's message, "O mês {mm/aaaa} está fechado no financeiro. Escolha uma data de um mês aberto.", with the focus on the field |
| 422 `period_closed` when a month of the account was closed while the page was open | the account is read again, so the opening locks as above, with the focus on its sentence (the fields that had it are gone), and what was typed in the other fields stays and can be saved |
| 422 `account_has_balance` on "Remover conta" | as in `accounts.md` |
| Not found (edit) | the not-found state (6.7), "Voltar para contas e caixa" |
| Read-only (edit without `account:update`) | the fields as `LabeledValue`s ("Tipo" — Conta bancária, Caixa, or Cartão —, "Nome", the three bank fields only for a conta bancária, "Saldo inicial", "Data do saldo inicial"), no buttons except an `outline` "Voltar" (full width on a phone), and `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| Opening locked for a member who is not the owner (the account has a lançamento; any kind) | "Saldo inicial" and "Data do saldo inicial" as `LabeledValue`s with the line "Depois do primeiro lançamento, só o dono da companhia pode corrigir o saldo inicial e a data." The type is always a `LabeledValue` in edit |
| History (owner or `change_record:read`) | under the form, the link "Ver o histórico desta conta" to `/auditoria/alteracoes?entidade=account&registro={id}` (before and after, entry-correction AC-27) |
| No permission | `ForbiddenState` |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the three bank fields stacked; the value and the date stacked; `FormActions` is a sticky bottom bar. The three type options stack (each a 44-px bordered option, its help line inside it). From 640 px they sit in one row of three.

## Accessibility

- The type is a `fieldset` with a legend and real radios (arrow keys move and select, Tab leaves the group, as WAI-ARIA radio group); the explanations of "Caixa" and "Cartão" are tied to their radios by `aria-describedby`. The order of the focus is Tipo, Nome, the bank fields (bank only), Saldo inicial, Saldo negativo, Data do saldo inicial, Cancelar, Cadastrar conta. When the type changes the fields that appear or go away are announced politely, in a hidden `aria-live="polite"` paragraph: "Campos da conta bancária mostrados" and "Campos da conta bancária ocultos" (the same two texts when the change is to or from Cartão) (the same word as the fiscal form, "Campos da nota ocultos"; the code as built says "escondidos").
- The "Saldo negativo" checkbox is tied to the value field by `aria-describedby`; the saved negative balance is read with its minus sign.
- Locked values keep their reason as visible text.
- The helper of the opening balance and of the date (the effect and the limit) are tied to their fields by `aria-describedby`. The confirmation's title is its name and the `dl` its description, so a screen reader reads the before → after when it opens.

## Acceptance criteria covered

Entry-correction S3: AC-25 (the opening balance corrected after the first lançamento, with the effect shown before saving), AC-26 (the date limited by the first lançamento, its message; the type locked), AC-27 (owner only once there are lançamentos, the state for the others, the history link).

Shared accounts #78 S2:

- **AC-15**: kind Cartão with only a name, no bank fields; the name unique (`account_name_in_use` as today).
- **AC-16**: the opening balance may be negative (the open fatura); the balance is computed as for any account.
- **AC-17**: the kind locked after the first lançamento; the opening balance and date follow the rule of the other accounts (entry-correction S3, as built; PO confirmation in Open points).

Period close #129: **AC-15** (the opening locked while the account has a closed month, and a new account in a closed month).

Also derived from Account: a bank account needs its three bank fields and a caixa or a cartão has none; the name is unique among the accounts not removed; `kind` does not change after the first transaction, and `opening_balance` and `opening_on` change after it only by the owner, with `opening_on` not after the first transaction; the balance is never stored.

## Open points

- **Cartão and the opening correction (#78 AC-17 × entry-correction S3), for the PO:** #78 AC-17 says a cartão's opening balance and date "cannot change (the rule of the other accounts)"; since entry-correction S3 the rule of the other accounts lets the owner correct them. The S2 frontend as built applies S3 to a cartão (owner corrects, others locked). Confirm that AC-17 means "as the other accounts" (then its wording can follow S3) or that a cartão stays locked for everyone (then the form needs a change).
- **Cartão (#78 S2), for the PO:** the help texts of "Cartão" and of its opening balance assume the user's case (a credit card whose fatura is paid by a transfer from a bank account, AC-16 [A]). If the user also wants debit or prepaid cards, the help line needs a more neutral text ("Cartão da companhia."); the data does not change.

- `has_transactions` in the account's response tells the form which fields to lock.
- [S3, for the Architect] The date of the account's first lançamento (for example `first_transaction_on` in `GET /accounts/{id}`), so the date's limit is said before saving.
- The bank code is a free text for the API (the module's example is `001`), so the field has no mask; the placeholder shows the example.
