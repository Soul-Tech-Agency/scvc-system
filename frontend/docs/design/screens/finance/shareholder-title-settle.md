# Baixar contra a conta corrente

**Route:** none of its own. A dialog opened from the conta's page (`title.md`, a conta a pagar or a receber) and from the row menu of the lists (`titles.md`); plus the labels of the automatic ones in the Baixas table · **Layout:** App · **Users:** the office clerk and the owner · **Permission:** owner, or `shareholder_account:read` + `shareholder_account:post` + `settlement:create` · **Company kinds:** `grain_merchant` only · **Status:** proposed

Rules: SA ("Existing titles of a sócio"); AC-32, AC-20 (the credit of the sócio's grain), AC-11, AC-14; ADR 0047 D4 (D4.1 rules, D4.2 the baixa, D4.3 grain sold, D4.4 reversal), D8.1. Contract: `finance_shareholder_title_settle` (`POST /titles/{id}/shareholder-settlement`); `offset_is_shareholder_ledger` on the generic offset and baixa routes. Patterns: `settlement-dialog.md` (the baixa with money), `patterns-dialogs.md`. Texts: all proposto unless *existente*.

## Purpose

A conta the company already has with a **sócio** (a payable for his grain, a receivable for grain sold to him, any origin but salaries) is settled **against his current account**, by hand, one parcela at a time. No bank account moves, no lançamento, no comprovante. The conta closes in that amount and the same amount enters his ledger: **crédito** for a conta a pagar (the debt is now in the account), **débito** for a conta a receber. Undoing is done on the ledger entry (the statement's "Estornar"), which reopens the parcela.

```mermaid
flowchart TD
    A["Conta a pagar/receber de um sócio"] --> B{"Mais ações: Baixar contra a conta corrente"}
    B --> C["Dialog: parcela, valor, data, descrição"]
    C -->|"Baixar"| D["POST /titles/{id}/shareholder-settlement"]
    D -->|"201"| E["Parcela fechada no valor; lançamento no extrato do sócio"]
    D -->|"422 / 409"| C
    E --> F["Estornar no extrato: a parcela volta a ficar em aberto"]
```

## 1. Where the action is

| Screen | Where | Visible when |
|---|---|---|
| Conta's page (`title.md`) | menu "Mais ações", item **Baixar contra a conta corrente** (`BookUser`). Not a button: "Dar baixa" stays the primary action | the member may use it (permission above); `open_amount` > 0; the conta's **partner is a current sócio**; origin is not `employee_payment`, `monthly_withholding`, an inter-company origin, a payroll conta; not `title_reversed`; no live shareholder bill link (those are paid with money, `shareholder-bill.md`) |
| Lists (`titles.md`) row menu | the same item, named "Baixar a conta {descrição} contra a conta corrente"; reads `GET /titles/{id}` first when the row has no `version` | same |

When a rule hides the item nothing explains it (the clerk never asked for it). One case is worth saying: a conta of a **former sócio** shows the item disabled with the second line "Só um sócio cadastrado nas configurações tem conta corrente." *(existente)* (AC-11). If the clerk reaches the API with a salary conta, the text is "Salários não entram no acerto do sócio." *(existente)*.

## 2. The dialog

A `Dialog` (fields), `sm:max-w-md`, **one step**: the effect is shown live under the fields and the API checks everything on "Baixar". No preview call exists and none is needed (no money moves, one conta, one parcela).

```
+--------------------------------------------------------------+
| Baixar contra a conta corrente                          [x]  |
| Compra de milho 23/09/2026 · Marco Antônio Martins Ramos     |
| Conta a pagar · em aberto R$ 150.000,00                      |
|                                                              |
| Parcela *   [ 1 · vence 30/09/2026 · aberto R$ 150.000,00 v ]|
| Valor *     R$ [ 150.000,00 ]                     [ Tudo ]   |
| Data *      [ 20/01/2026 ] [cal]                  [ Hoje ]   |
| Descrição (opcional)  [                                   ]  |
|                                                       0/200  |
|                                                              |
| O que acontece                                               |
| - A parcela 1 fecha R$ 150.000,00. Nenhuma conta do banco    |
|   é mexida.                                                  |
| - Entra um crédito de R$ 150.000,00 na conta corrente de     |
|   Marco: a Cerealista continua devendo, agora pela conta.    |
| - O saldo passa de "Zerado" para "A favor de Marco:          |
|   R$ 150.000,00".                                            |
|                                                              |
|                     [ Cancelar ] [ Baixar ]                  |
+--------------------------------------------------------------+
```

### Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Parcela | `Select` of the **open** parcelas ("{n} · vence {data} · aberto {R$}"); drawn only when more than one is open; with one, a read-only line | yes | the oldest open parcela | "Escolha a parcela." | `installment_number` |
| Valor | `MoneyInput` (7.1); the link `Tudo` puts the parcela's open amount back | yes | the parcela's open amount | "Informe um valor." · "Informe um valor maior que zero." · "O valor passa do que está em aberto." (API `settlement_exceeds_installment`) | `amount` (cents) |
| Data | `DateInput` + "Hoje"; max today; the month must be open | yes | today | "Informe a data." · "A data não pode ser depois de hoje." | `occurred_on` |
| Descrição | single-line `Input`, counter "{n}/200", trimmed; goes to the ledger entry's description (the baixa's own reason is the fixed system text “Baixa contra a conta corrente”) | no | empty | "Use no máximo 200 caracteres." | `description` |
| (hidden) | the conta's `version` read when the dialog opened | — | — | — | `version` |

- **"O que acontece"** is computed by the screen from the typed value and the sócio's current balance (arithmetic), `role="status"`, polite, after a pause in typing. The first line is always there. The second by direction: a payable → "Entra um crédito de R$ {x} na conta corrente de {nome}: a Cerealista continua devendo, agora pela conta."; a receivable → "Entra um débito de R$ {x} na conta corrente de {nome}: ele continua devendo, agora pela conta.". The third shows the balance before and after in words.
- One conta and one parcela per request, never automatic: no "Baixar tudo" and no bulk control anywhere.
- **Submit** ("Baixar"; pending "Baixando…", fields and buttons disabled, Esc and X blocked): `POST /titles/{id}/shareholder-settlement` `{ installment_number, amount, occurred_on, description, version }`. **201:** closes; toast "Baixa contra a conta corrente lançada."; the page reads the conta again and the sócio's statement is invalidated; focus goes to the heading of "Baixas". Toast and status carry no names or amounts.

### Errors (the dialog stays open and keeps what was typed)

| Answer | Where | Text |
|---|---|---|
| 422 `invalid` (amount, date, description) | under the field | the API's message |
| 422 `settlement_exceeds_installment` | under "Valor" | "O valor passa do que está em aberto." |
| 422 `period_closed` | under "Data", with the link "Ver o fechamento de {mm/aaaa}" | "O mês {mm/aaaa} está fechado. Lance com uma data de um mês aberto." (API) |
| 422 `not_a_shareholder` | `Alert` | "Só um sócio cadastrado nas configurações tem conta corrente." *(existente)* |
| 422 `shareholder_bill_salary`, `offset_title_intercompany`, `title_reversed` (a stale screen) | `Alert` destructive, button "Fechar" | the API's message ("Salários não entram no acerto do sócio." *(existente)*) |
| 409 `conflict` | `Alert` + "Atualizar" | "Esta conta mudou desde que você abriu. Atualize e tente de novo." |
| 404 | closes; toast "Esta conta não existe mais."; reads again | — |
| 403 | `Alert`; permissions refreshed | "Você não tem permissão para esta ação." |
| Network | `Alert` | "Sem conexão com o servidor. Confira a internet e tente de novo." |

## 3. In the Baixas table (`title.md`)

Every baixa made against the ledger is a row **labelled by its origin**, never "Compensado na troca" (that is barter) and never with a bank account:

| Origin | Row text (proposto) | Row actions |
|---|---|---|
| Baixar contra a conta corrente (this dialog) | "Baixa contra a conta corrente · {descrição}" with the link "Ver na conta corrente" (`shareholder_entry_id`, needs `shareholder_account:read`) | no "Editar", no "Estornar a baixa": the item is disabled with "Esta baixa é da conta corrente de um sócio: estorne pela conta corrente." (API `offset_is_shareholder_ledger`) and that link |
| The sócio's grain priced (a purchase of a sócio, D4.3) | "Venda de grão do sócio · quitada na conta corrente de {nome}" | none; undone with the purchase |
| The conversion of the grain debt (D6) | "Dívida de grão cobrada · quitada na conta corrente de {nome}" | none; undone with “Estornar a cobrança” (`shareholder-conversion.md`) |
| The history move (S5) | "Lançamento do histórico" | none; estorno only on the ledger, owner only |

The conta's status becomes Paga/Recebida as for any full settlement; no new status. To remove or undo the conta's operation while such a baixa lives, the disabled item's second line reads "Estorne a baixa contra a conta corrente antes." (the user's word is "antes").

### The sócio's grain sold to the company (S4, AC-20)

No screen of its own. When a sócio's purchase is priced, its conta a pagar is created and **already settled** against his ledger (a no-bank baixa and a credit "Venda de grão do sócio"). On the purchase's page and in the compras list the conta shows the status "Quitada" with the muted line "Na conta corrente de {nome}, sem pagamento em dinheiro."; no "Pagar" button is offered. The purchase's figures, stock and harvest position are the usual ones. If the pricing happened with nobody signed in (an integration), the conta is **open** and an item “A lançar” exists for the clerk (`shareholder-pending.md`). When the purchase is undone, the credit is reversed first and the conta follows the purchase's ordinary undo; in a closed month an event undo posts the estorno in the first open month and the line says so (the API's reason text "mês fechado: lançado em dd/mm/aaaa").

## 4. Responsive and accessibility

- 360 px: full-width dialog with 16 px margins, footer stacked with "Baixar" on top; "Tudo" and "Hoje" under their fields at 44 px; the "O que acontece" list is plain text lines.
- Focus: opening focuses "Valor" (or "Parcela" when drawn); closing returns to the menu button (or the "Baixas" heading when the row changed). The effect list is announced politely. Direction is words (crédito, débito, “a favor de”), never colour. The menu item names the whole conta on lists.

## Acceptance criteria covered

AC-32 (one conta, one parcela, amount up to the open amount, date, no account, crédito/débito linked to the baixa, one at a time; salaries refused), AC-20 (a sócio's priced purchase is already settled against the ledger, no cash payment due), AC-11 (a former sócio: refused with the AC-1 text), AC-14 and AC-8 (reversal on the ledger reopens the parcela), AC-9 (audited by the API).

## Contract gaps and questions

1. **`GET /titles/{id}`** must say, per baixa, `shareholder_entry_id` and the kind of ledger offset (`ledger_kind`: `title_settlement`, `grain_sale`, `grain_debt_charge`, `history`), so the Baixas table labels it and hides "Estornar a baixa".
2. **Is the partner a current sócio?** The page needs `partner_is_shareholder` on the conta to draw or hide the item without a second call.
3. **Q-UX-5 (usuário): descrição da baixa.** O motivo fixo da baixa é “Baixa contra a conta corrente”; o texto livre vai só para o lançamento do sócio. Recomendado: manter assim (o extrato do sócio é onde o contador lê). Alternativa: repetir o texto também na baixa da conta.
