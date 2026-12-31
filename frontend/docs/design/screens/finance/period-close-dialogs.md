# Fechamento: os diálogos

**Route:** none of their own: dialogs opened from `period-close-month.md` and `reconciliation.md` · **Layout:** App · **Users:** the finance clerk (upload only), the owner (all the rest) · **Permission:** upload: owner or `bank_statement:create`; every other dialog: owner only · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/period-close.md`. Feature: `docs/product/features/period-close.md`, AC-1 to AC-5, AC-11 to AC-14, AC-18, AC-19, AC-20, AC-35 to AC-38. Patterns: 6.4, 6.5, 6.17, 6.28, 7.1, 7.5, 9. Calls are proposed. Texts: approved by the user on 2026-12-15 and 2026-12-16 (voice rules of `voice-tone.md` apply). The statement import is OFX only (decided 2026-12-15): no CSV step, no account-confirmation checkbox.

One shared rule for all: pending button shows `Spinner` and the "-ndo" label, both buttons disabled; a business error (`period_not_reconciled`, `period_close_order`, `period_closed`, `statement_*`) is an `Alert` destructive inside the dialog with the API's message and the form's data stays; network failure: "Sem conexão com o servidor. Confira a internet e tente de novo."; a 403 shows the API's message. On success the dialog closes, a toast (6.28) appears, the page that opened it reads its data again, and focus goes to the page heading (or to the row's button when it still exists). `sm:max-w-lg`; below 640 px full width at the bottom, with rounded top corners, footer stacked with the confirm on top, inputs at 44 px.

## 1. StatementUploadDialog: Enviar extrato

`Dialog`. One task, one field (6.4). Opened from the account's row, or the reconciliation header.

```
+--------------------------------------------------+
| Enviar extrato                              [x]  |
| Sicredi Principal · novembro de 2026             |
|                                                  |
| Arquivo do extrato                               |
| [ Escolher arquivo ]  extrato-nov.ofx (84 KB) [x]|
| Arquivo OFX do banco, até 2 MB e 5.000           |
| lançamentos, de uma só conta.                    |
|                                                  |
| (i) Este extrato troca o que já foi enviado. ... |
|                                                  |
|                 [ Cancelar ] [ Enviar extrato ]  |
+--------------------------------------------------+
```

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Arquivo do extrato | `FileInput` single (6.17), `accept=".ofx"`, `maxBytes` 2 MB | none | yes | none | "Escolha o arquivo do extrato." · "Use o arquivo OFX, com final .ofx." · "O arquivo passa de 2 MB. Escolha um menor." · "O arquivo está vazio." | `file` (multipart) |

The account and month are read-only text in the description; they come from the page, never typed. The replace notice appears only when the account already has a statement: `Alert` info "Este extrato troca o que já foi enviado. As conciliações feitas à mão continuam quando a linha for a mesma no novo arquivo." (AC-5). The confirm label is "Enviar extrato" or "Substituir extrato" accordingly. Pending: "Enviando…".

Result: toast "Extrato enviado." or "Extrato substituído." and the reconciliation shows the counts: the page's description says "{n} lançamentos lidos · {m} conciliados sozinhos" (singular: "1 lançamento lido · 1 conciliado sozinho"; "1 lançamento lido · 0 conciliados sozinhos") for the first view after an upload (`Alert` success dismissible, `role="status"`). A member without `transaction:read` and `account:read` gets only the counts in the toast and does not go to the page (`reconciliation.md`, "Upload without the full permissions").

| Error code | Text (the API's message is shown as it comes; these are the approved texts) | Status |
|---|---|---|
| `statement_wrong_account` | "O extrato é de outra conta (banco {banco}, agência {agência}, conta {número})." Without `account:read` the API sends only "O extrato é de outra conta." and the dialog shows it as it comes | approved (AC-2) |
| 409 `conflict` (close or reopen at the same time as another person, any dialog of this file) | `Alert` destructive "Outra pessoa mexeu neste fechamento ao mesmo tempo. Tente de novo." the dialog stays open and keeps the reason; the page refetches | approved |
| `statement_incomplete_period` | "O extrato não cobre o mês inteiro de {mm/aaaa}: vai de {dd/mm/aaaa} a {dd/mm/aaaa}." | approved (AC-3) |
| `statement_invalid` | "Não foi possível ler o extrato: {motivo}" | approved (AC-4; wording of 2026-12-19, by the Maestro under the user's delegation) |
| `period_not_ended` | "O mês {mm/aaaa} ainda não terminou." | approved (AC-1; 2026-12-19, by the Maestro under the user's delegation) |
| 403 (integration key) | "Chaves de integração não enviam nem conciliam extratos." (the screens never meet it: a key has no session) | approved (AC-1; 2026-12-19, same) |
| `period_closed` | `PeriodLockNotice` (account) | approved (AC-16) |

The file is kept in the dialog after an error ("Trocar arquivo" is the next step).

An account marked "sem extrato" never shows this dialog (AC-35): its button is "Conferir saldo". On a credit card with bills the summary is "Total impresso na fatura: {valor}." (`reconciliation.md`).

## 2. CloseAccountDialog: Fechar a conta no mês

`ConfirmDialog` simple, `default` button. Title: "Fechar {conta} em {mm/aaaa}?". Body, in this order:

1. "Depois de fechada, ninguém lança, altera nem remove movimentos desta conta em {mês por extenso}. Só o dono pode reabrir, com um motivo."
2. A summary line, read from `balances` of the account row (or of the reconciliation: `statement_cents`, `system_cents`, `difference_cents`): "Saldo do sistema e do extrato: {valor}." (com extrato) or "Saldo contado e do sistema: {valor}." (sem extrato; the counted balance is the one typed on the page).
3. When this is the last required account: the line "Esta é a última conta aberta: o mês {mm/aaaa} também fecha e trava notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários. Lance antes as contas e os salários que faltam." (with `locks.stock` true: "…notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha, pagamentos a funcionários e estoque. Lance antes…") and, muted and only while `locks.stock` is false, "O mês fechado ainda não trava o estoque." User, 2026-12-29: only what the server locks today.
Buttons: "Cancelar" and "Fechar conta"; pending "Fechando…". Success toasts: "Conta fechada." or "Conta fechada. O mês {mm/aaaa} também foi fechado.".

The dialog is opened only when the screen's pre-check passes (the button in the page is disabled with its reason otherwise, `reconciliation.md`); the API's `period_not_reconciled` and `period_close_order` still show as an `Alert` in the dialog ("Ainda há {n} diferenças." (singular: "Ainda há 1 diferença.") · "O saldo do sistema difere do extrato em {valor}." · "Feche {mm/aaaa} desta conta antes." with the link "Ir para {mm/aaaa}"). For an account without statement the counted balance is typed on the page (not here) and sent with the close: `counted_balance_cents`.

Call: `POST /accounts/{id}/period-closes` `{ month: "yyyy-MM", counted_balance_cents? }` (`finance_account_period_close`; AC-11, AC-12). Closing or reopening an account or a month carries the company that was active when the dialog opened (`X-Company-Id`).

## 3. ReopenAccountDialog: Reabrir a conta

`Dialog` with `ReasonField` (6.28), `default` button. Title: "Reabrir {conta} em {mm/aaaa}?". Description: "Fechada em {dd/mm/aaaa} por {nome}."

```
+--------------------------------------------------+
| Reabrir Sicredi Principal em 11/2026?       [x]  |
| Fechada em 03/12/2026 por Magno.                 |
|                                                  |
| Motivo                                           |
| [ Chegou uma nota de novembro depois do ...  ]   |
| 44/200                                           |
|                                                  |
| (i) Isto também reabre:                          |
|  · Sicredi Principal em 12/2026                  |
|  · O mês 11/2026 (valores não cobrados, contas   |
|    pagas por outra pessoa, pagamentos entre      |
|    companhias, folha, pagamentos a funcionários  |
|    e estoque)                                    |
|  · O mês 12/2026 (valores não cobrados, contas   |
|    pagas por outra pessoa, pagamentos entre      |
|    companhias, folha, pagamentos a funcionários  |
|    e estoque)                                    |
| Os outros donos serão avisados aqui no sistema,  |
| com o seu nome e o motivo.                       |
|                                                  |
|                 [ Cancelar ] [ Reabrir conta ]   |
+--------------------------------------------------+
```

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Motivo | `ReasonField` (single-line `Input`, "{n}/200") | none | yes, 10 to 200 characters | empty; autofocus | "O motivo precisa ter de 10 a 200 caracteres." (AC-18) | `reason` |

"Fechada em {dd/mm/aaaa} por {nome}" reads `close` (`closed_at`, `closed_by_name`) of the account row or of `Reconciliation`. "Isto também reabre" reads `reopen_preview` (`account_months`, `company_months`: the account's later closed months, and each closed month of the company that required it; Q-7, AC-18, ADR 0045 R5.1); the client computes nothing; only `locks.stock` comes from the month. It is shown only when `reopen_preview` is not null and the list is not empty; each item is plain text. Texts: the heading "Isto também reabre:" and the items "{conta} em {mm/aaaa}" and "O mês {mm/aaaa} (notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários)" (with `locks.stock` true: "…pagamentos entre companhias, folha, pagamentos a funcionários e estoque)"). The list of items is the API's (`account_months`, `company_months`); the parenthesis is fixed text drawn for each company month, not read from the API. Closing line "Os outros donos serão avisados aqui no sistema, com o seu nome e o motivo." (AC-36; the bell, category "Fechamento": "Conta {nome} reaberta" or "Mês reaberto", "{mm/aaaa}, por {nome} em {dd/mm/aaaa}. Motivo: {motivo}", leaving 7 days after it closes again). If `owner_count` (of `MonthDetail` or `Reconciliation`) is 1, the line is "Fica registrado quem reabriu e o motivo.". Buttons: "Cancelar" and "Reabrir conta"; pending "Reabrindo…"; toast "Conta reaberta.".

Call: `POST /accounts/{id}/period-closes/{yyyy-MM}/reopen` `{ reason }` (`finance_account_period_reopen`). 409 `period_not_closed` where it was already reopened or never closed (ADR 0045 R5.2; 404 `not_found` is only for an account that is not the company's): info toast "Essa conta já tinha sido reaberta." and the page refetches. The screen tells it from 409 `conflict` (the case above, dialog stays open) by `error.code`.

## 4. CloseMonthDialog: Fechar mês

Only for a month reopened alone (Q-9b); a month closes by itself otherwise. `ConfirmDialog` simple, `default`. Title: "Fechar o mês de {mês por extenso}?" Body: "O mês volta a travar notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários. As contas continuam fechadas." (with `locks.stock` true: "…notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha, pagamentos a funcionários e estoque."), then, while `locks.stock` is false, the muted "O mês fechado ainda não trava o estoque." of dialog 2. Buttons "Cancelar", "Fechar mês"; pending "Fechando…"; toast "Mês fechado.". Call `POST /period-closes/months/{yyyy-MM}/close` (`finance_month_close`). If an account is open (changed under the person) the API's message shows in an `Alert` and the page refetches: AC-38.

## 5. ReopenMonthDialog: Reabrir mês

`Dialog` with `ReasonField`. Title: "Reabrir o mês de {mês por extenso}?" Description: "Fechado em {dd/mm/aaaa}." (from the month's live close). Reopening something already reopened or never closed is 409 `period_not_closed`, handled as in dialog 3 (info toast "Esse mês já tinha sido reaberto.", page refetches). Info lines: "Só o mês reabre: notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários deste mês voltam a aceitar alterações. As contas continuam fechadas." (with `locks.stock` true: "…notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha, pagamentos a funcionários e estoque deste mês…") and "Fica registrado quem reabriu e o motivo.", whatever the number of owners: nobody is told when only the month is reopened (user, 2026-12-29). The AC-37 warning, under the info line: "Os meses seguintes continuam fechados, mas o saldo de estoque e o Funrural acumulado que eles mostram podem mudar enquanto este mês estiver reaberto." (farm: "Os meses seguintes continuam fechados, mas o saldo de estoque que eles mostram pode mudar enquanto este mês estiver reaberto."; approved by the Maestro under the user's delegation of 2026-12-19; its component and placement are the designer's). Buttons "Cancelar", "Reabrir mês"; pending "Reabrindo…"; toast "Mês reaberto.". Call `POST /period-closes/months/{yyyy-MM}/reopen` `{ reason }` (`finance_month_reopen`; AC-37). Reopening an **account** of a closed month is a different action and reopens the month with it (dialog 3 says so): the screens never offer to reopen "the month" and an account together in one dialog.

## 6. AccountCloseSettingsDialog: Configurar fechamento

`Dialog`, owner only, from the row menu of the month page. Title: "Configurar o fechamento de {conta}". Two questions:

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Como esta conta é conferida | `RadioGroup` of two bordered options: "Com extrato do banco" (hint "Você envia o extrato OFX todo mês.") · "Sem extrato" (hint "Você confere o saldo contado, como no caixa."). For a cash or card account "Com extrato do banco" stays visible but disabled, with the reason "Só contas bancárias recebem extrato." tied by `aria-describedby`; "Sem extrato" is fixed (R2.9 F5) | none | yes | the account's current value; for a new setting `Bank` "Com extrato", `Cash` and `Card` "Sem extrato" (AC-35) | "Escolha como a conta é conferida." | `statement_mode` |
| Primeiro mês a fechar | `MonthInput` (7.5) | `mm/aaaa` | yes, before the first close | the current value; empty otherwise | "Informe o mês." · "Mês inválido. Use mm/aaaa." · the API's message when refused | `first_close_month` |

Hint under the month (Q-31 answered (a): months before the first closed month stay locked while the account has a closed month): "Os meses antes deste também ficam travados enquanto a conta tiver mês fechado. Feche os seguintes em ordem." With Q-23 (a), a second sentence is added: "A conta só é exigida a partir deste mês.". Both fields are disabled with a visible reason once the account has a closed month: "Não dá para mudar com meses fechados. Reabra a conta antes.". The disabled state also holds while a statement exists for "sem extrato" (the API decides; Q-D2 below). Buttons "Cancelar", "Salvar"; pending "Salvando…"; toast "Configuração salva.". Call `PATCH /accounts/{id}/close-settings` `{ statement_mode, first_close_month, close_settings_version }` (the version comes from the row's `close_settings_version`; a 409 `conflict` is handled as above) (`finance_account_close_settings`).

The first month is the owner's choice after the production corrections (Q-8): the dialog adds a hint line "Escolha depois de acertar os lançamentos antigos.".

## States and texts

Per dialog the states are: default, pending, business error (`Alert`), network error, success (toast and the page refreshed), and a 403 (API message). Loading is not a state of a dialog (it opens with the data the page already has); the summary, "Fechada em", "Isto também reabre" and the one-owner line read `balances`, `close`, `reopen_preview` and `owner_count` that the page already has.

## Responsive

As stated above; the reason input is a single line at 44 px with the counter on its own line.

## Accessibility

- `Dialog` is named by its title; `AlertDialog` for the close confirmations (6.5: closes only by its buttons and Esc); initial focus: `Cancelar` in the confirmations, the first field elsewhere; focus returns to the opening button.
- The consequence lines are tied with `aria-describedby`; the counter updates politely at most once per second.
- The month in titles is spelled out ("novembro de 2026").
- The "Isto também reabre" list is a real `ul` under its heading.
- The file chosen is announced politely (6.17).

## Acceptance criteria covered

AC-1 to AC-5 (upload and its refusals), AC-11 to AC-14, AC-18, AC-19, AC-20, AC-35 to AC-38 as listed at the top.

## Open points

- **Q-D2 Changing "sem extrato" or the first month later.** The docs do not say when the setting may change. Options: (a) only while the account has no closed month (as drawn); (b) any time for the setting, and only the first month stays fixed once a month is closed. Recommended: (a); simple and cannot invalidate a close.
- **Q-D4 Choosing the first month on the first close.** Today an account with no first month cannot be closed until the owner opens "Configurar fechamento". Option: the close dialog asks "Este é o primeiro mês que você fecha desta conta?" and records it. Recommended: keep the explicit dialog (one decision, in one place, with the Q-8 reminder), unless the owner finds it a detour.
