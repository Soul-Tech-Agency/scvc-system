# Editar lançamento

**Route:** `/financeiro/lancamentos/{id}/editar` (`id` of a manual lançamento, or of either side of a transfer) · **Layout:** App · **Users:** the financial clerk, the owner · **Permission to open:** owner or `transaction:update` [name proposed by the PO; the Architect may rename it]; `transaction:create` and `transaction:delete` alone do not open it (AC-9); choosing accounts and categories needs `account:read` and `category:read`; the plantio needs `field:read` · **Company kinds:** farm and grain merchant

Feature: `docs/product/features/finance-entry-correction.md`, S1 (AC-1 to AC-11). Rules: `backend/crates/finance/docs/accounts-and-transactions.md` (Transaction, transfer), `categories-and-report.md`, `planting-expenses.md`. Patterns: `design-system.md` 6.3, 6.5, 6.7, 6.12 (finance pickers), 7.1, 7.5, 8, 9. The form is `transaction-form.md` in edit mode: same layout, fields, masks, and messages, with the differences below.

## Purpose

Fix a typo in a manual lançamento or a transfer in place (value, date, account, category, description, plantio), without removing and typing again. The balances, the extrato, and the reports follow at once. The audit keeps before and after (decision 6: no reason is asked, no "corrigido" mark is shown).

A baixa's lançamento is not edited here: it is edited through the baixa, on the conta (`settlement-edit-dialog.md`, AC-6).

## Entry points

| Where | What | Visible when |
|---|---|---|
| Extrato (`transactions.md`), row menu | "Editar", first item of the menu | owner or `transaction:update`, and the origin is manual or transfer |
| Extrato, row menu of a baixa's lançamento | "Editar" disabled, with the second line "Vem de uma baixa: edite a baixa na conta." (the same shape as "Remover"); "Ver a conta" is right above it | owner or `transaction:update` |
| A link or a typed URL | the page itself | — (see States for a baixa's lançamento, a removed one, and no permission) |

A transfer can be edited from either side (AC-5): both rows of the transfer open the same form, always shown in the transfer's direction (origin → destination), never in the direction of the side clicked.

## Layout

Manual saída, desktop:

```
+------------------------------------------------------------------+
| Lançamentos / Editar lançamento                                  |
|                                                                  |
| Editar lançamento                                                |
|                                                                  |
| Tipo de lançamento                                               |
| Saída                                                            |
| Para trocar saída por entrada, remova o lançamento e lance de    |
| novo.                                                            |
|                                                                  |
| Conta                                                            |
| [ Caixa                                                   v ]    |
| Valor                              Data                          |
| [ R$ 580,00 ]                      [ 12/10/2026 ] [cal]          |
| Descrição                                                        |
| [ Conserto do secador____________________________ ]              |
| Categoria                                                        |
| [ Manutenção                                              v ]    |
| > Mais detalhes (opcional)                                       |
|                                                                  |
|                                   [ Cancelar ] [ Salvar ]        |
+------------------------------------------------------------------+
```

Transfer:

```
| Tipo de lançamento                                               |
| Transferência entre contas                                       |
| Os dois lados mudam juntos.                                      |
| Sai da conta                       Entra na conta                |
| [ Sicredi PJ                 v ]   [ Banco do Brasil PF     v ]  |
| Valor                              Data                          |
| [ R$ 4.500,00 ]                    [ 11/10/2026 ] [cal]          |
| Descrição                                                        |
| [ Retirada_______________________________________ ]              |
```

`max-w-2xl`, as `transaction-form.md`. No "Registrar e adicionar outro".

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `LabeledValue` (the kind), `AccountSelect`, `MoneyInput`, `DateInput`, `Input`, `CategorySelect`, `PlantingPicker` (6.12), `Collapsible`, `FormActions`, `Alert`, `ConfirmDialog`, `Skeleton`, `Spinner`, `ForbiddenState`, the not-found state of 6.7.

## Fields

Every field starts with the saved value. Labels, masks, required marks, and validation messages are those of `transaction-form.md`; only the differences are listed.

| Label | Kinds | Edit-mode behavior | API field |
|---|---|---|---|
| Tipo de lançamento | all | **Locked** (AC-3): a `LabeledValue` "Entrada", "Saída", or "Transferência entre contas", not a disabled radio. Under it: "Para trocar saída por entrada, remova o lançamento e lance de novo." (an entrada: "…trocar entrada por saída…"); a transfer: "Os dois lados mudam juntos." The direction is never sent | — |
| Conta | entrada, saída | editable; the list leaves out removed accounts. A saved account removed since: locked, see below (Q-1) | `account_id` |
| Sai da conta / Entra na conta | transferência | both editable, the destination list without the origin (as on creation); "Escolha uma conta diferente da de origem." | the transfer's origin and `to_account_id` [the shape is the Architect's] |
| Valor | all | editable; "Informe um valor maior que zero." | `amount` |
| Data | all | editable; the helper names the opening date of the account chosen now ("O saldo inicial desta conta é de 01/01/2026."); a transfer's helper names the later of the two dates. Changing the account updates the helper | `occurred_on` |
| Descrição | all | editable, required, max 200 characters | `description` |
| Categoria | entrada, saída | editable; only categories of the lançamento's kind (receitas for an entrada, despesas for a saída), so a mismatch can only come from the API (a category changed meanwhile) | `category_id` |
| Safra, Talhão (opcional) | saída, inside "Mais detalhes (opcional)" | editable (AC-2): set, change, or clear with "Limpar talhão" (sends `null`). The `Collapsible` opens by itself when a plantio is set | `planting_id` |

With a talhão chosen, the warning of an expense that may count twice, as in `transaction-form.md`.

- **A saved account removed** (decision Q-1 (a), 2026-11-09): the correction may not change that account's balance. "Conta" (a transfer: the removed side, and the other side too, because moving the transfer moves both) and "Valor" are `LabeledValue`s, the account read "{nome} (removida)"; "Data", "Descrição", "Categoria", and the plantio stay editable. An `Alert` (info) at the top says: "A conta {nome} foi removida. Você pode corrigir a data, a descrição, a categoria e o talhão. Para mudar o valor ou a conta, restaure a conta antes." (a transfer: "…a data e a descrição…"). The date keeps the removed account's opening date as its limit.
- **The plantio without `field:read`:** a farm company's saída with a plantio, edited by a member without `field:read`, shows in "Mais detalhes" the line "Esta saída está ligada a um talhão. Ela continua ligada." and the screen never sends `planting_id`, so the link is not cleared by someone who cannot see it.
- **No balance line.** The creation form's "Saldo da conta" and "ficará com saldo negativo" lines are not shown here: the balance today already holds this lançamento, and a projection would be wrong for a change of date or account. The extrato shows the result after saving.
- **What is sent:** only the fields that changed [proposal, so the audit and a concurrent edit see only the real change; if the Architect asks for the whole body, the screen sends every editable field]. Plus the concurrency token the read gives (`version` or what the Architect chooses for AC-8).
- **Autofocus:** the value (the most common correction). Enter submits. The filled value is selected, on the first click or tap too, so what is typed replaces it (2026-12-24).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the lançamento; a transfer side also gives the other side (its account) | `GET /transactions/{id}` (`finance_transaction_get`) [a transfer needs the counterpart's account id and the transfer's id: open point 1] |
| Salvar (submit; Enter) | on 200: toast "Lançamento corrigido." ("Transferência corrigida."), back to where the person came from (the extrato with its filters), else to `/financeiro/lancamentos?conta={conta}` with the month of the new date. With no change, no call: back with the toast "Nenhuma alteração para salvar." | a manual lançamento: the update of the lançamento; a transfer: the update of the transfer, both sides in one commit [routes and names are the Architect's: open point 2] |
| Cancelar | back; with unsaved changes, "Descartar as alterações?" (6.3) | none |
| Ver histórico (link under the form, owner or `change_record:read`) | `/auditoria/alteracoes?entidade=transaction&registro={id}` | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real header; the fields as `Skeleton`s |
| A baixa's lançamento (the read says origin `settlement`, or the API answers 422 `transaction_from_settlement`) | no form: an `Alert` (info) "Este lançamento é de uma baixa: corrija a baixa." with the link "Ver a conta" (to the conta of the baixa) and the button "Voltar" |
| Not found (404 on open: removed, another company's, or never existed; AC-7) | the not-found state of 6.7: "Lançamento não encontrado", "Ele pode ter sido removido.", button "Ir para os lançamentos" |
| No permission (no `transaction:update`; AC-9) | `ForbiddenState`; the extrato never offers "Editar" to this member |
| Submitting | "Salvando…" with `Spinner`; the form disabled; never submitted twice (6.3) |
| 422 `invalid` on a field | the API's message under the field, focus on it: `amount`, `occurred_on` (the opening-date message names the date), `description`, `account_id`, `to_account_id` ("Escolha uma conta diferente da de origem."), `planting_id` |
| 422 `invalid` on `direction` | an `Alert` at the top with the API's message ("Não é possível trocar entrada por saída. Remova o lançamento e lance de novo."); the screen never sends the direction, so this only shows if the API is called otherwise |
| 422 `invalid` on `account_id` with a removed account (Q-1; the account was removed after the page opened) | `Alert` destructive at the top with the API's message, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes.", and "Atualizar", which reads the lançamento again and locks the fields as above |
| 422 `category_kind_mismatch` | under "Categoria", the API's message; the category list is read again |
| 404 on save | the lançamento was removed meanwhile: toast "Este lançamento não existe mais." and back to the extrato. When the read still finds it (a 404 of an account or category removed meanwhile), an `Alert` at the top with the API's message and the pickers are read again (9) |
| 409 `conflict` (someone changed it first; AC-8) | `Alert` destructive at the top: "Este lançamento foi alterado por outra pessoa. Atualize e tente de novo." (a transfer: "Esta transferência foi alterada…"), with the button "Atualizar", which reads it again and refills the form with the saved values (what was typed is lost, the `Alert` says it: "Ao atualizar, o que você digitou é trocado pelo que está salvo.") |
| 403 `forbidden` | `Alert` destructive with the API's message; the permissions are read again (8) |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| A picker without permission | as in `transaction-form.md`; the saved account or category shows by name as a `LabeledValue` and is kept |

## Responsive

As `transaction-form.md`: 360 px one column, fields full width at 44 px, the two transfer accounts stacked, `FormActions` a sticky bottom bar with "Cancelar" and "Salvar". The extrato's row menu on a phone is the item's `MoreHorizontal` (44 px target), with "Editar" first.

## Keyboard

The page opens with focus on "Valor"; Tab follows the visual order (account, value, date, description, category, "Mais detalhes", Cancelar, Salvar); Enter submits from any field; Esc does nothing on a page (only a dialog closes with Esc). After success focus goes to the extrato's heading, and a polite status says "Lançamento corrigido.".

## Accessibility

- The locked kind is text with its explanation tied by `aria-describedby`, never a disabled control (a disabled radio is skipped by the keyboard and its reason is lost).
- The helper of the date changes when the account changes; it is tied to the field by `aria-describedby` and not announced on each change.
- The 409 `Alert` takes focus (`tabIndex=-1`) so the person hears it; "Atualizar" is the next stop.
- WCAG 2.2 AA: targets 44 px on phones (24 px minimum elsewhere), focus visible, no information by color alone, reflow at 320 CSS px.

## Acceptance criteria covered

AC-1 (all fields of a manual lançamento, same id), AC-2 (plantio set, changed, cleared; never on an entrada), AC-3 (direction locked and its message), AC-4 (validations of `register`), AC-5 (transfer, both sides, from either side, same account refused), AC-6 (a baixa's lançamento), AC-7 (not found), AC-8 (conflict), AC-9 (permission and no "Editar"), AC-10 (the history link; the record is the backend's). AC-11 (the assistant) has no screen.

## Open points (for the Architect, Prancheta)

1. `GET /transactions/{id}` of a transfer side must give the counterpart's account id (today the list gives only `counterpart_account_name`) and the transfer's id, so the form fills both accounts.
2. The routes, the body (partial or whole), and the concurrency token of AC-8 (`version` on the lançamento, or another way). The screen sends the token it reads and handles 409 `conflict` as above.
3. The permission name `transaction:update` and its pt-BR label in the members' permissions screen ("Editar lançamentos", with the others of "Lançamentos").
