# Editar a baixa

**Route:** none of its own: a `Dialog` opened from the Baixas table of the conta's page (`title.md`), and from the extrato through the conta's page (below) · **Layout:** App · **Users:** the financial clerk, the owner · **Permission:** owner or `settlement:update` [name proposed by the PO; the Architect may rename it]; `settlement:create` and `settlement:delete` alone do not allow it (AC-22); choosing the account needs `account:read` · **Company kinds:** farm and grain merchant

Feature: `docs/product/features/finance-entry-correction.md`, S2 (AC-12 to AC-24). Rules: `backend/crates/finance/docs/titles-and-settlements.md` (Settlement, Installment), `accounts-and-transactions.md` (Transaction). Patterns: `design-system.md` 6.4, 6.5, 6.12 (finance pickers), 7.1, 7.5, 9. The dialog is `settlement-dialog.md` (Dar baixa) in edit mode: same fields, masks, and messages, with the differences below.

## Purpose

Fix the date, the account, the value, the juros e multa, or the desconto of a baixa in place, without estornar and dar baixa again. The baixa's lançamento moves with it in the same commit, and the parcela, the conta, the extrato, and the reports follow (AC-12). Real cases: a receipt dated with the NF-e date instead of the PIX date, a baixa on the wrong account, a wrong value.

```mermaid
flowchart TD
    A["Baixas da conta: Editar"] --> B["Dialog com os valores salvos"]
    B -->|"Salvar"| C["update of the settlement, with the conta's version"]
    C -->|"200"| D["toast Baixa corrigida; a conta é lida de novo"]
    C -->|"422 no campo"| B
    C -->|"409 conflict"| E["Alert Atualizar: a conta e a baixa são lidas de novo"]
    C -->|"404"| F["toast Essa baixa não existe mais; a conta é lida de novo"]
```

## Entry points

| Where | What | Visible when |
|---|---|---|
| Conta's page (`title.md`), Baixas table, from 1280 px | "Editar" (`outline`, `sm`) before "Estornar"; its name carries the date: "Editar a baixa de 25/09/2026" | owner or `settlement:update`, and the baixa is not "Compensado na troca" |
| Conta's page, a baixa as a block (below 1280 px) | "Editar" as an `outline` button beside "Estornar", both 44 px | same |
| Extrato (`transactions.md`), row of a baixa's lançamento | "Editar a baixa" in the row menu, under "Ver a conta": goes to the conta's page with `?baixa={settlement_id}`, which opens this dialog on that baixa | owner or `settlement:update`, and the list item gives the baixa's id [open point 1]; without it, only "Ver a conta" |

A baixa "Compensado na troca" (barter) has no "Editar" (AC-18, decision 3); its estorno stays as `contract-barter.md` says. A baixa of a generated conta (sale, purchase, freight, payroll, NF-e duplicatas…) has "Editar" exactly like a manual conta's (AC-17); the conta's total and parcelas are still changed only at the operation.

## Layout

Conta a receber, desktop:

```
+--------------------------------------------------------------+
| Editar a baixa de 25/09/2026                            [x]  |
| TX · Venda soja TX · conta a receber                         |
| Parcela 1 de 1 · vence 30/09/2026                            |
|                                                              |
| Hoje: R$ 48.000,00 em 25/09/2026, na conta Banco do Brasil PF|
|                                                              |
| Receber na conta                                             |
| [ Sicredi PJ                                             v ] |
|                                                              |
| Valor recebido                    Data da baixa              |
| [ R$ 50.000,00 ]                  [ 03/10/2026 ]  [cal]      |
| Esta baixa pode ir até R$ 50.000,00.                         |
|                                                              |
| > Juros, multa ou desconto (opcional)                        |
|                                                              |
| Entra na conta Sicredi PJ: R$ 50.000,00                      |
| Os comprovantes continuam ligados a esta baixa.              |
|                                                              |
|                              [ Cancelar ] [ Salvar ]         |
+--------------------------------------------------------------+
```

A conta a pagar says "Pagar com", "Valor pago", "Sai da conta …". `sm:max-w-lg`; below 640 px full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4).

## Components

`Dialog`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `AccountSelect`, `MoneyInput`, `DateInput`, `Collapsible`, `Alert`, `Button`, `Spinner`. The dialog takes the conta (id, kind, description, partner, `version`, parcelas) and the baixa (id, parcela, account, value, juros e multa, desconto, date, whether it has comprovantes).

## Fields

Every field starts with the saved value.

| Label | Edit-mode behavior | Validation message | API field |
|---|---|---|---|
| Parcela | **Locked** (AC-15): no field; the description line says "Parcela 1 de 1 · vence 30/09/2026" | — | not sent |
| Pagar com (a receber: Receber na conta) | editable; it starts with the saved card, when there is one, and offers the debit cards (`cards.md`); removed accounts are not listed. A saved account removed since: see "A saved account removed" below (Q-1) | "Escolha a conta." · from the API: its message | `account_id` |
| Valor pago (a receber: Valor recebido) | editable. The limit is what the parcela owes without this baixa: the parcela's `open` plus this baixa's saved value. Helper: "Esta baixa pode ir até R$ 50.000,00." | "Informe o valor." · "Informe um valor maior que zero." · "O valor não pode passar do que falta: R$ 50.000,00." (the screen's check) · from the API: `settlement_exceeds_installment`, "O valor passa do que falta pagar desta parcela." (AC-14) | `amount` |
| Data da baixa | editable | "Informe a data da baixa." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser depois de hoje." (also for a future date saved before 2026-12-29: it must be corrected to save) · from the API (AC-16): "A data não pode ser antes da abertura da conta." | `settled_on` |
| Juros e multa | editable, zero allowed; the `Collapsible` opens by itself when the saved value is above zero | — · from the API on `interest` | `interest` |
| Desconto | editable, zero allowed; same | — · from the API on `discount` | `discount` |

- **A saved account removed** (decision Q-1 (a), 2026-11-09): the correction may not change that account's balance. The account shows as a `LabeledValue` "{nome} (removida)" and "Valor" as a `LabeledValue` too; the date stays editable, and "Juros e multa" and "Desconto" stay editable only so that the money that moved does not change (raising one by what the other rises). An `Alert` (info) at the top of the dialog says: "A conta {nome} foi removida. Você pode corrigir a data, e juros e desconto sem mudar o total. Para mudar o valor ou a conta, restaure a conta antes." When juros or desconto change the total, the "Entra na conta" line shows the error, and on submit the message "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." appears under "Juros e multa" (the screen's check). From the API the same message comes as 422 `invalid` on `account_id`, and since the account is not a field here it goes to the `Alert` at the top, now destructive.
- **The line "Hoje: …"** states the saved baixa (value, date, account) above the fields, so the person sees what they are changing; it does not change while typing.
- **A value below the limit** reopens the parcela; the line under the value says "Falta R$ 2.000,00 nesta parcela depois da correção." (`text-muted-foreground`, tied by `aria-describedby`; AC-14).
- **The line "Entra na conta {nome}: R$ …"** is `valor + juros e multa − desconto`, as in `settlement-dialog.md`, including its zero-or-below error "O valor que entra na conta precisa ser maior que zero." (AC-13).
- **Comprovantes** (AC-20): when the baixa has any, the line "Os comprovantes continuam ligados a esta baixa." (`text-muted-foreground`). After saving, the "Divergência de valor" badge of the baixa follows the new value, because the conta's documents are read again (`document-attachments.md`).
- **What is sent:** the changed fields and the conta's `version` (AC-19) [proposal; whole body if the Architect asks]. Both come from the conta and the baixa the dialog opened with; only "Atualizar" replaces them.
- **Autofocus:** the value. Enter submits. The filled value, "Juros e multa" and "Desconto" are selected, on the first click or tap too, so what is typed replaces them (2026-12-24).

## Actions

| Action | What it does | Call |
|---|---|---|
| Salvar (submit; Enter) | on 200 the dialog closes, toast "Baixa corrigida.", the conta, its documents, and the lists are read again (the parcela's situation, the conta's situation, and the overdue mark may change). With no change, the dialog closes with no call | the update of the settlement with the conta's `version` [route and name are the Architect's: open point 2] |
| Cancelar, `X`, Esc | closes with no question, as the Dar baixa dialog | none |

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout, focus on the value |
| Submitting | "Salvando…" with `Spinner`; fields and both buttons disabled; the dialog does not close until the API answers |
| 422 `invalid` | the API's message under its field (`amount`, `settled_on`, `account_id`, `interest`, `discount`; the last two open the block); a field not in the dialog goes to an `Alert` at the top |
| 422 `settlement_exceeds_installment` | under "Valor", and the conta is read again so the limit is right |
| 422 `settlement_is_offset` (a compensation; the screen does not offer it) | `Alert` destructive in the dialog with the API's message: "Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la." and the button "Fechar" |
| 422 `invalid` on `account_id` with a removed account (Q-1) | the `Alert` at the top turns destructive with the API's message, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes."; the dialog stays open |
| 409 `conflict` (the conta changed since `version`) | `Alert` destructive: "Esta conta foi alterada por outra pessoa. Atualize e tente de novo." with "Atualizar", which reads the conta again and refills the dialog with the baixa's saved values; if the baixa is gone, the dialog closes with the 404 toast |
| 404 `not_found` (estornada meanwhile, or never existed; AC-21) | the dialog closes, toast "Essa baixa não existe mais.", the conta is read again |
| 403 `forbidden` | `Alert` destructive with the API's message; the permissions are read again (8) |
| Network failure | `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| `?baixa=` names a baixa not in the conta (or a compensation) | the conta's page opens normally, with the toast "Essa baixa não está nesta conta." (a compensation: no toast, no dialog) |
| Success | toast "Baixa corrigida."; focus returns to the same baixa's "Editar" (it still exists, now on the corrected row, which may have moved in the date order) |

## Responsive

360 px: full-width dialog, fields at 44 px, value and date stacked, footer stacked with "Salvar" on top; with the on-screen keyboard open the dialog scrolls inside itself. The account picker is a `Select` (6.12). On the conta's page the baixa block shows "Editar" and "Estornar" side by side, each `flex-1` and 44 px; "Editar" first.

## Keyboard

The correction of several baixas one by one (S4 waits for Q-B) stays short: Tab to the row's "Editar", Enter, type the value or the date, Enter. Focus comes back to that row's "Editar", so Tab reaches the next baixa's "Editar".

## Accessibility

- `role="dialog"` named by the title; the description is the partner line and the parcela line. The "Hoje:" line is plain text after them.
- The "Entra na conta" line is `role="status"`, polite, at most once per second; the limit helper and "Falta …" are tied to the value by `aria-describedby`.
- The table's buttons are named with the date ("Editar a baixa de 25/09/2026", "Estornar a baixa de 25/09/2026"); two baixas on the same date add the parcela ("…de 25/09/2026, parcela 2").
- The 409 `Alert` takes focus (`tabIndex=-1`).

## Acceptance criteria covered

AC-12 (date, account, value; the lançamento and the conta follow), AC-13 (net above zero; juros and desconto editable), AC-14 (limit and reopening), AC-15 (parcela and conta locked), AC-16 (opening date), AC-17 (generated conta), AC-18 (compensation), AC-19 (`version`, 409), AC-20 (comprovantes stay; divergence recomputed), AC-21 (404), AC-22 (permission and no "Editar"). AC-23 is the backend's record (the conta's "Ver o histórico" link shows it); AC-24 (the assistant) has no screen.

## Open points (for the Architect, Prancheta)

1. The extrato's list item should give the baixa's id for a baixa's lançamento (`origin_id`, today only `title_id` reaches the screen), so "Editar a baixa" can open the dialog directly.
2. The route and body of the update (partial or whole), and the permission name `settlement:update` with its pt-BR label ("Editar baixas", with the others of "Baixas").
3. `GET /titles/{id}`'s `settlements` should say whether a baixa has comprovantes (or the screen reads `GET /titles/{id}/documents`, as it does for the badges) and its kind (compensation or not), so "Editar" is left out for a compensation.
