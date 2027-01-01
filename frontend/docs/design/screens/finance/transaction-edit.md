# Editar lançamento

**Route:** `/financeiro/lancamentos/{id}/editar` (`id` of a manual lançamento, or of either side of a transfer) · **Layout:** App · **Users:** the financial clerk, the owner · **Permission to open:** owner or `transaction:update` [name proposed by the PO; the Architect may rename it]; `transaction:create` and `transaction:delete` alone do not open it (AC-9); choosing the category needs `category:read`; the plantio needs `field:read` · **Company kinds:** farm and grain merchant

Feature: `docs/product/features/finance-entry-correction.md`, S1 (AC-1 to AC-11). Rules: `backend/crates/finance/docs/accounts-and-transactions.md` (Transaction, transfer), `categories-and-report.md`, `planting-expenses.md`. Patterns: `design-system.md` 6.3, 6.5, 6.7, 6.12 (finance pickers), 7.1, 7.5, 8, 9. Since 2026-12-29 (FIN-S7) the account, the value, the date and the kind never change: they are shown, not edited.

## Purpose

Fix the description, the category or the plantio of a manual lançamento, or the description of a transfer, in place. For another account, value, date or kind, the person reverses it and registers it again. The audit keeps before and after (decision 6: no reason is asked, no "corrigido" mark is shown).

A baixa's lançamento is not edited here: the baixa is reversed and registered again, on the conta (`settlement-edit-dialog.md`, AC-6).

## Entry points

| Where | What | Visible when |
|---|---|---|
| Extrato (`transactions.md`), row menu | "Editar", first item of the menu | owner or `transaction:update`, and the origin is manual or transfer |
| Extrato, row menu of a baixa's lançamento | "Editar" disabled, with the second line "Vem de uma baixa: peça a quem pode corrigir a baixa." (the same shape as "Estornar"); "Ver a conta" is right above it | `transaction:update`, without what "Corrigir a baixa" asks (`transactions.md`) |
| A link or a typed URL | the page itself | — (see States for a baixa's lançamento, a removed one, and no permission) |

A transfer can be edited from either side (AC-5): both rows of the transfer open the same form, always shown in the transfer's direction (origin → destination), never in the direction of the side clicked.

## Layout

```
| Tipo de lançamento                                               |
| Saída                                                            |
| Conta, valor, data e tipo não mudam. Para corrigir, estorne o    |
| lançamento e lance de novo.                                      |
| Conta                                   Caixa                    |
| Valor                                   R$ 580,00                |
| Data                                    12/10/2026               |
| Descrição                                                        |
| [ Conserto do secador____________________________ ]              |
| Categoria                                                        |
| [ Manutenção                                              v ]    |
| > Mais detalhes (opcional)                                       |
|                                   [ Cancelar ] [ Salvar ]        |
```

A transfer shows "Sai da conta" and "Entra na conta" in place of "Conta", and has only "Descrição". `max-w-2xl`.

## Components

`PageHeader` with `Breadcrumb`, `LabeledValueList`, `Input`, `CategorySelect`, `PlantingPicker` (6.12), `Collapsible`, `FormActions`, `Alert`, `Skeleton`, `ForbiddenState`, the not-found state of 6.7.

## Fields

| Label | Kinds | Behavior | API field |
|---|---|---|---|
| Tipo de lançamento, Conta (a transfer: Sai da conta, Entra na conta), Valor, Data | all | **Shown, never edited.** Under the kind: "Conta, valor, data e tipo não mudam. Para corrigir, estorne o lançamento e lance de novo." (a transfer: "Contas, valor e data não mudam. Para corrigir, estorne a transferência e lance de novo. A descrição muda nos dois lados."). Without `transaction:delete`, `transaction:create` or `account:read` (and `category:read`, except in a transfer): "Para corrigir, peça a quem pode estornar e lançar de novo." An account without a name shows "Conta removida" | not sent |
| Descrição | all | required, no limit shown (10.000 at most) | `description` |
| Categoria | entrada, saída | only categories of the lançamento's kind; of a contract's advance, only text (`contract-advances.md`, section 10) | `category_id` |
| Safra, Talhão (opcional) | saída, inside "Mais detalhes (opcional)" | set, change, or clear with "Limpar talhão" (sends `null`). The `Collapsible` opens by itself when a plantio is set | `planting_id` |

With a talhão chosen, the warning of an expense that may count twice, as in `transaction-form.md`.

- **The plantio without `field:read`:** the line "Esta saída está ligada a um talhão. Ela continua ligada." shows, and the screen never sends `planting_id`.
- **What is sent:** only the fields that changed, plus `version`.
- **Autofocus:** the description. Enter submits.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the lançamento; a transfer side also gives the other side (its account) | `GET /transactions/{id}` (`finance_transaction_get`) [a transfer needs the counterpart's account id and the transfer's id: open point 1] |
| Salvar (submit; Enter) | on 200: toast "Lançamento corrigido." ("Transferência corrigida."), back to where the person came from (the extrato with its filters), else to `/financeiro/lancamentos?conta={conta}` with the month of its date. With no change, no call: back with the toast "Nenhuma alteração para salvar." | a manual lançamento: the update of the lançamento; a transfer: the update of the transfer, both sides in one commit [routes and names are the Architect's: open point 2] |
| Cancelar | back; with unsaved changes, "Descartar as alterações?" (6.3) | none |
| Ver histórico (link under the form, owner or `change_record:read`) | `/auditoria/alteracoes?entidade=transaction&registro={id}` | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real header; the fields as `Skeleton`s |
| A baixa's lançamento (the read says origin `settlement`, or the API answers 422 `transaction_from_settlement`) | no form: an `Alert` (info) "Este lançamento é de uma baixa: estorne a baixa e registre outra." (without `settlement:delete`, `settlement:create`, and `account:read` together: "Este lançamento é de uma baixa: peça a quem pode estornar a baixa e registrar outra.") with the link "Ver a conta" (to the conta of the baixa) and the button "Voltar" |
| Not found (404 on open: removed, another company's, or never existed; AC-7) | the not-found state of 6.7: "Lançamento não encontrado", "Ele pode ter sido removido.", button "Ir para os lançamentos" |
| No permission (no `transaction:update`; AC-9) | `ForbiddenState`; the extrato never offers "Editar" to this member |
| Submitting | "Salvando…" with `Spinner`; the form disabled; never submitted twice (6.3) |
| 422 `invalid` on a field | the API's message under the field, focus on it: `description`, `category_id`, `planting_id` |
| 422 `transaction_edit_ended` | an `Alert` at the top with the API's message; this screen never sends the account, the value, the date or the direction, so it only shows if the API is called otherwise |
| 422 `category_kind_mismatch` | under "Categoria", the API's message; the category list is read again |
| 422 `transaction_of_contract_advance` | under "Categoria", the API's message |
| 404 on save | the lançamento was removed meanwhile: toast "Este lançamento não existe mais." and back to the extrato. When the read still finds it (a 404 of a category removed meanwhile), an `Alert` at the top with the API's message and the pickers are read again (9) |
| 409 `conflict` (someone changed it first; AC-8) | `Alert` destructive at the top: "Este lançamento foi alterado por outra pessoa. Atualize e tente de novo." (a transfer: "Esta transferência foi alterada…"), with the button "Atualizar", which reads it again and refills the form with the saved values (what was typed is lost, the `Alert` says it: "Ao atualizar, o que você digitou é trocado pelo que está salvo.") |
| 403 `forbidden` | `Alert` destructive with the API's message; the permissions are read again (8) |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| A picker without permission | as in `transaction-form.md`; the saved category shows by name as a `LabeledValue` and is kept |

## Responsive

As `transaction-form.md`: 360 px one column, fields full width at 44 px, `FormActions` a sticky bottom bar with "Cancelar" and "Salvar". The extrato's row menu on a phone is the item's `MoreHorizontal` (44 px target), with "Editar" first.

## Keyboard

The page opens with focus on "Descrição"; Tab follows the visual order (description, category, "Mais detalhes", Cancelar, Salvar); Enter submits from any field; Esc does nothing on a page (only a dialog closes with Esc). After success focus goes to the extrato's heading, and a polite status says "Lançamento corrigido.".

## Accessibility

- The locked kind is text with its explanation tied by `aria-describedby`, never a disabled control (a disabled radio is skipped by the keyboard and its reason is lost).
- The 409 `Alert` takes focus (`tabIndex=-1`) so the person hears it; "Atualizar" is the next stop.
- WCAG 2.2 AA: targets 44 px on phones (24 px minimum elsewhere), focus visible, no information by color alone, reflow at 320 CSS px.

## Acceptance criteria covered

AC-1 (description and category), AC-2 (plantio set, changed, cleared; never on an entrada), AC-3 (direction locked and its message), AC-4 (validations of `register`), AC-5 (transfer, both sides, from either side, same account refused), AC-6 (a baixa's lançamento), AC-7 (not found), AC-8 (conflict), AC-9 (permission and no "Editar"), AC-10 (the history link; the record is the backend's). AC-11 (the assistant) has no screen.
