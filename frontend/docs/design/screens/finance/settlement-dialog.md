# Dar baixa e estornar a baixa

**Route:** none of its own: a `Dialog` opened from the lists of contas (`titles.md`, row menu) and from the conta's page (`title.md`, header and parcelas table), and a `ConfirmDialog` for the estorno, opened from the baixas table of the conta · **Layout:** App · **Users:** the financial clerk, the owner · **Permission:** owner or `settlement:create` (dar baixa), owner or `settlement:delete` (estornar); choosing the account also needs `account:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/titles-and-settlements.md` (Settlement, Installment, Settlement usecases, Errors), `backend/crates/finance/docs/accounts-and-transactions.md` (Transaction), Concurrency in `backend/docs/database.md`. Contract: `src/infra/http/settlement.rs` (`finance_settlement_register`, `finance_settlement_remove`). Patterns: `design-system.md` 6.4, 6.5, 6.12 (finance pickers), 7.1, 7.5, 9.

## Purpose

A baixa is the payment of a parcela: money leaves (a pagar) or enters (a receber) an account of the company, on a date. It is the most frequent action of the financial clerk, so the dialog is built for the keyboard: the account, the value (already filled with what the parcela owes), the date (today), and Enter.

A baixa makes one lançamento in the account, of the value plus juros e multa minus the desconto. The dialog says that sum before the person confirms. The estorno undoes the baixa and its lançamento.

```mermaid
flowchart TD
    A["Dar baixa (lista ou página da conta)"] --> B["Dialog: parcela, conta, valor, data (juros, multa e desconto opcionais)"]
    B -->|"Dar baixa"| C["POST /settlements"]
    C -->|"201"| D["toast Baixa registrada; a conta e a lista são lidas de novo"]
    C -->|"422 no campo"| B
    C -->|"409 conflict"| E["Alert Atualizar; a conta é lida de novo"]
    F["Estornar (página da conta)"] --> G["ConfirmDialog"]
    G -->|"Estornar baixa"| H["DELETE /settlements/{id}"]
    H -->|"200"| I["toast Baixa estornada; a parcela volta a ficar em aberto"]
```

## Layout

Dar baixa, a conta a pagar with a partial payment possible, desktop:

```
+--------------------------------------------------------------+
| Dar baixa em Compra de Soja em 14/10/2026               [x]  |
| João da Silva · conta a pagar                                |
|                                                              |
| Parcela                                                      |
| [ 2 · vence 13/12/2026 · falta R$ 10.980,00              v ] |
|                                                              |
| Pagar com                                                    |
| [ Sicredi Principal   Banco 748 · R$ 120.000,00          v ] |
|                                                              |
| Valor pago                        Data da baixa              |
| [ R$ 10.980,00 ]                  [ 10/11/2026 ]  [cal]      |
|                                                              |
| > Juros, multa ou desconto (opcional)                        |
|                                                              |
| Sai da conta Sicredi Principal: R$ 10.980,00                 |
|                                                              |
|                         [ Cancelar ] [ Dar baixa ]           |
+--------------------------------------------------------------+
```

A parcela someone else paid shows "A reembolsar: {pessoa}" under it (`paid-by-other.md`). The "Parcela" field shows only when the conta has more than one parcela not settled and the dialog did not come from a parcela's own button; otherwise the line under the title says "Parcela 2 de 2 · vence 13/12/2026 · falta R$ 10.980,00". The collapsible, open:

```
| v Juros, multa ou desconto (opcional)                        |
|   Juros e multa            Desconto                          |
|   [ R$ 0,00 ]              [ R$ 0,00 ]                       |
```

A conta a receber says "Receber na conta", "Valor recebido", and "Entra na conta Sicredi Principal: R$ …". The button is "Dar baixa" in both.

`sm:max-w-lg` (a dialog with a form, 2.3). Below 640 px it is full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4).

## Components

`Dialog`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Select` (the parcela), `AccountSelect`, `MoneyInput`, `DateInput`, `Collapsible`, `Alert`, `Button`, `Spinner`. The estorno: `ConfirmDialog` (`simple`).

The dialog takes the conta (its id, kind, description, partner, `version`, and parcelas) and, optionally, the parcela to start on.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Parcela | `Select` of the parcelas not settled: "{n} · vence {data} · falta {valor}" | yes | the parcela the button came from, else the next one open | "Escolha a parcela." | `installment_number` |
| Pagar com (a receber: Receber na conta) | `AccountSelect`; the company's debit cards come in a second group, "Cartões" (`cards.md`); for a conta a pagar and an owner or a member with `shared_account:use`, a second group "De outras companhias" with the accounts other companies offer (#78, `intercompany-payment.md` section 1) | yes | the only own account, when there is one; else empty (an offered account is never preselected) | "Escolha a conta." · when the account or the card was removed: "Esta conta não está disponível para esta companhia." | `account_id` |
| Valor pago (a receber: Valor recebido) | `MoneyInput` | yes | what the chosen parcela still owes | "Informe o valor." · "Informe um valor maior que zero." · "O valor não pode passar do que falta: R$ 10.980,00." (the screen's own check; the API's `settlement_exceeds_installment`, "O valor passa do que falta pagar desta parcela.", lands under the same field when the parcela changed meanwhile) | `amount` |
| Data da baixa | `DateInput` | yes | today | "Informe a data da baixa." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser depois de hoje." (user, 2026-12-29; also from the API) · from the API: a date before the account's opening is refused ("A data não pode ser antes da abertura da conta.") | `settled_on` |
| Juros e multa | `MoneyInput`, zero allowed | no | R$ 0,00 | — | `interest` |
| Desconto | `MoneyInput`, zero allowed | no | R$ 0,00 | — | `discount` |

- **Changing the parcela** puts its owed value in "Valor pago", unless the person already typed another one.
- **A value below what is owed** is a partial baixa. A line under the field says it: "Falta R$ 3.000,00 nesta parcela." (`text-muted-foreground`); the parcela becomes Parcial.
- **The line "Sai da conta {nome}: R$ …"** (a receber: "Entra na conta …") is `valor + juros e multa − desconto`, updated as the person types. Before an account is chosen it has no name: "Sai da conta: R$ 10.980,00". When that sum is zero or below, the line is `text-destructive` with `AlertCircle` and the message "O valor que sai da conta precisa ser maior que zero." (a receber: "O valor que entra na conta precisa ser maior que zero.") appears under "Valor pago" on submit (the module refuses a lançamento of zero).
- **The "Juros, multa ou desconto" block** is a `Collapsible`, closed; it opens by itself when it has a value or an error.
- **Autofocus:** the account when the company has more than one; otherwise the value. Enter submits; the primary button is the form's submit. The filled value is selected, on the first click or tap too, so what is typed replaces it (2026-12-24).
- **Without `account:read`** the account field is replaced by "Você não tem permissão para ver as contas. Peça a um dono a permissão “Contas e caixa: Ver”." and the button stays disabled, with an `Alert` info at the top (6.12).

### With a credit card

On a conta a pagar, while credit cards are offered (`CREDIT_CARDS_OFFERED`, `cards.md`), "Cartões" also has the credit cards, with "Crédito · total devido {valor}". A conta a receber offers them too (AC-27); a card's own account is in no account picker. When a credit card pays:

- "Parcelas no cartão" (1 to 99, starts at 1; "Informe de 1 a 99 parcelas.") comes under the picker, `installments`; the payment sends the card's own account as `account_id`.
- The bills it enters come from `GET /cards/{id}/purchase-bills`, never from a rule of the screen: "Entra na fatura que vence em {data}.", or one line per installment, "1 de 3 · fatura que vence em {data} · {valor}". On a paid bill: "Esta fatura já foi paga. A compra vai deixar {valor} em aberto nela.", with the bill's `open_amount`; nothing when it is zero, and "Esta fatura já foi paga, e a compra entra nela." when the API sends none. With `refused`: "O mês {mm/aaaa} está fechado. Um dono precisa reabrir o mês.", the month of the purchase, the first one closed. Without `refused`, one warning per bill of `reopened`: "A fatura que vence em {data} volta a ter {valor} em aberto.". Above the limit left: "Esta compra passa do limite do cartão.". They warn and don't block: the server decides.
- The last line is "Compra com {cartão}: {valor}".
- In the baixas of the conta: "Com {cartão}", "Com {cartão}, em {n} parcelas", with "{valor} " before it when the card paid only part of the conta, and one link per bill. There is no "Editar". "Estornar" says "A compra sai das faturas de {cartão} e continua nelas como estornada, fora do total. A parcela {n} volta a ficar em aberto. A baixa continua no registro de alterações.", and shows the API's refusal in the dialog (`card_bill_has_payment`, `card_purchase_has_refund`, `period_closed`).

When a credit card receives (AC-27), the value is a credit in the bill of the date, whole: there is no "Parcelas no cartão" and no preview of the bill. A note says "Este valor vira crédito na fatura de {cartão} e diminui o que há para pagar nela. Nenhum dinheiro entra em conta bancária.", and the last line is "Crédito em {cartão}: {valor}". "Estornar" says "O crédito sai da fatura de {cartão} e continua nela como estornado, fora do total. A parcela {n} volta a ficar em aberto. A baixa continua no registro de alterações.".

### Paying a broker

COR K6 (user, 2026-12-29). On a broker's payable, with `commission:read` and not paying with another company's account, "Comissões pagas (opcional)" lists the brokerage's commissions with something open, oldest first: "Comissão de {data} · falta {valor}", each with a checkbox; marked, a field for the amount paid of it, filled with what is open. "Sem marcar nenhuma, o pagamento vale para as mais antigas." With one marked, "Valor pago" is their sum and read only.

### A bill with an advance to deduct

`contract-advances.md`, section 6 (AC-21): on a load's bill whose contract has a balance, a warning under the title, "Este contrato tem {saldo} de adiantamento para abater.", with "Abater adiantamento", which closes this dialog and opens that one. It blocks nothing and never takes the first focus. While `CONTRACT_ADVANCES_OFFERED` is off, nothing is read or shown.

## Actions

| Action | What it does | Call |
|---|---|---|
| Dar baixa (submit) | on 201 the dialog closes, a toast says "Baixa registrada.", and the conta and the lists are read again. If this was the last parcela, the conta becomes Paga or Recebida (and leaves the default list "Em aberto") | `POST /settlements` with `title_id`, `installment_number`, `account_id`, `amount`, `interest` and `discount` (both default to 0 when left out; the screen sends them), `settled_on` (`yyyy-MM-dd`), and the conta's `version` (optional in the API; the screen always sends it). The answer is the baixa (`net` is what moved in the account) (`finance_settlement_register`) |
| Cancelar, `X`, Esc | closes with no question (the values can be typed again) | none |
| Estornar (in the baixas table) | opens the confirmation below | `DELETE /settlements/{id}` (`finance_settlement_remove`; 200 with the baixa removed; 404 when it is already gone; 409 `conflict` when the conta changed at the same time) |

### Estornar a baixa (`ConfirmDialog`, `simple`)

```
+--------------------------------------------------------------+
| Estornar a baixa de 13/11/2026?                              |
| A baixa é desfeita e o lançamento dela sai da conta          |
| Sicredi Principal. A parcela 1 volta a ficar em aberto.      |
| A baixa continua no registro de alterações.                  |
|                                                              |
| Motivo do estorno                                            |
| [                                                          ] |
|                                                              |
|                      [ Cancelar ] [ Estornar baixa ]         |
+--------------------------------------------------------------+
```

- The body names the account and the parcela ("…o lançamento dela sai da conta Sicredi Principal. A parcela 1 volta a ficar em aberto…"; an account removed since reads "…o lançamento dela sai de uma conta removida.") and, when the conta came from an operation that was undone (Desfeita), replaces the sentence of the parcela with: "A operação desta conta foi desfeita: quando não houver mais baixa, a conta fica estornada, sem nada em aberto."
- **"De qual carga é este valor?"** (user, 2026-12-30): a radio group above the reason, only when the title answers `payment_loads` (a fixation's receivable with an undone load and more than one possible). Helper: "Mais de uma carga está nesta conta, e uma delas foi desfeita. Escolha uma para continuar." Each option: "Carga de {data}, {sacas}, {valor}", with "Saída desfeita. Ela sai do contrato quando o valor dela não estiver mais pago." or "Carga entregue. Continua no contrato." Nothing is preselected and the confirm stays disabled until one is chosen; not asked while correcting ("Corrigir"). The same group is in "Desfazer o uso do crédito", when the use paid this conta, in the "Não cobrar" reversal and in the encontro's.
- The confirm is `destructive`: "Estornar baixa"; pending "Estornando…", both buttons disabled. The dialog does not close until the API answers.
- **Success:** toast "Baixa estornada."; the conta page reloads; the parcela shows its new situation. Focus goes to the "Baixas" heading.
- **Error:** a 404 (someone estornou first) closes the dialog with the toast "Essa baixa não existe mais." and reloads the conta; a 409 `conflict` (the conta changed at the same time) is an `Alert` inside the dialog with the API's message and "Atualizar"; any other error is a toast with the API's message, and the dialog stays open (section 9). A baixa that came from a conta can be estornada only from the conta: the lançamento it made cannot be removed on its own (`transaction_from_settlement`, `transactions.md`).
- **Motivo do estorno** (user, 2026-12-29; replaces Q39): a required `Textarea`, the `reason` of `ConfirmDialog`, sent trimmed as `reason` in the body of the DELETE. Empty or only spaces: "Informe o motivo do estorno." under the field, which takes the focus, and nothing is sent. No visible character limit. A 422 `invalid` on `reason` shows the API's message under the field. Focus still starts on "Cancelar".
- **O que aconteceu com o dinheiro** (user, 2026-12-30), only when the baixa says `refund_proof_required`: three radios above "Motivo do estorno", "O dinheiro foi devolvido" (chosen), with the proof below, "Foi digitado por engano: nenhum dinheiro saiu nem entrou", and "O pagamento existe, lancei com dado errado" (item 81, 2026-12-31). The second hides the proof and sends `no_money_moved: true`; its reason has at least 10 characters, which "Obrigatório, pelo menos 10 caracteres." says under the field: empty shows "Escreva o motivo do estorno (pelo menos 10 caracteres)." under the field, and the API refuses a shorter one with the same sentence. The third does the same with `wrong_data: true`, for a payment that did happen with another amount, account or date, and the owners are told in the bell (`app-shell.md`, row 13a). A refusal on `no_money_moved` or `wrong_data` shows its message in the dialog. The same in "Estornar e lançar de novo". Which baixas ask is the API's: nothing here depends on where the conta came from.
- **Comprovante da devolução** (user, 2026-12-29), only when the baixa says `refund_proof_required`: a required file field above "Motivo do estorno", helper "O comprovante de que o dinheiro voltou, não o do pagamento. PDF, JPG, PNG ou HEIC, até 20 MB.". Confirming uploads it to the baixa (`POST /documents`, `refund=true`) and then reverses.
  - Missing: "Anexe o comprovante para continuar." under the field, which takes the focus; nothing is sent. The alert says "A baixa não foi estornada."
  - An upload refused or lost shows its message under the field, and the baixa stays. Confirming again sends the same `Idempotency-Key`. When only the reversal failed, the file is not sent again.
  - A file already attached elsewhere: "Este arquivo já está anexado em outro lugar. Se é mesmo o comprovante da devolução, confirme o estorno de novo.", with the places; the next confirm attaches it anyway.
  - "Dados do comprovante" (collapsed, optional: date, amount, bank, transaction) below it, closed to edits once the file is sent.
  - Another amount than the baixa's: the alert says both amounts and "Se está certo, confirme de novo."; the next confirm reverses.
  - When the server no longer finds a file already sent, the next confirm sends it again.
  - "Estornar e lançar de novo" never offers this proof to the new baixa.
  - The same field in "Estornar e lançar de novo" and in the estorno of a baixa paid with another company's account (`intercompany-payment.md`). From the side of the account's company there is no field: the API's message names the company where the proof goes, and after it the two radios appear, so a mistake is stated there too.
- **O que fazer com o dinheiro** (user, 2026-12-29), only when the baixa says `can_keep_as_credit` (it asks for `transaction:read` too, as "Devolver" does) and never in "Corrigir": the radios are "Devolver o dinheiro" (chosen; "O dinheiro foi devolvido" when the proof is asked), "Deixar como crédito do cliente" and, when the proof is asked, the mistake above. The credit hides the proof, sends `keep_as_credit: true`, and the description, announced when it changes, says the amount that becomes the credit and that the money stays in its account. The page of every receivable of that customer then shows a notice "Este cliente tem crédito de {total}. O valor não é descontado sozinho de nenhuma conta.", with one line per credit: amount, day, link to the bill it had paid and, only when the API sends them, who left it and the reason. What is done with it there: `title.md` (Crédito do cliente).

**Corrigir uma baixa** is reversing it and opening this dialog filled: `settlement-edit-dialog.md`.

**Conta de outra companhia (#78):** choosing an offered account shows the notice "Conta de outra companhia", names the other company in "Sai da conta", and submits `POST /intercompany-payments` instead of `POST /settlements`; the estorno of such a baixa is `DELETE /intercompany-payments/{id}`. All in `intercompany-payment.md` (sections 2 and 3).

**Troca por insumos (barter, #60 slice 1):** the estorno of a baixa "Compensado na troca" ("Estornar a compensação") is specified in `contract-barter.md`.

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout, with the focus as said above |
| Submitting | "Dando baixa…" with `Spinner` on the button; the fields and both buttons disabled; the dialog does not close until the API answers |
| 422 `invalid` | the API's message under the field in `field` (`amount` under the value, `settled_on` under the date, `interest` or `discount` under theirs, which opens the block); a field not in the form goes to an `Alert` at the top of the dialog |
| 422 `settlement_exceeds_installment` ("O valor passa do que falta pagar desta parcela.") | under "Valor pago" (it has no `field`), and the conta is read again so "falta" is right; the person fixes the value |
| 409 `conflict` (the conta changed since `version`, or at the same time) | `Alert` destructive: "Esta conta foi alterada por outra pessoa. Atualize e tente de novo." with "Atualizar", which reloads the conta |
| 404 `not_found` | the conta is read again. If it is gone, the dialog closes with a toast; on the conta's page the not-found state of 6.7 applies. If it is still there, the account or the card chosen was removed: the dialog stays open, the field is cleared with "Esta conta não está disponível para esta companhia." under it, and the accounts and the cards are read again |
| 403 `forbidden` | `Alert` destructive with the API's message; the member's permissions are refreshed (section 8) |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the dialog that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top, focused, with the API's message; under it, the link "Ver a conta a pagar" ("Ver a conta a receber"), in another tab, and the button "Registrar outro"; the conta is read again |
| Success | the dialog closes and the toast "Baixa registrada." |

**Broker's bill, buyer not paid (COR K4):** on a payable of origin `brokerage`, when the detail's `contract_sales_open_amount` is above zero, a warning under the dialog's title: "O comprador ainda não pagou: {R$} em aberto nas vendas do contrato. A comissão pode ser paga mesmo assim." It never blocks "Dar baixa". The server answers the value only with `sale:read`, and never for a purchase contract. "Pago com cartão de outra pessoa" shows the same warning.

**Reason (CVR-18):** with "Juros e multa" or "Desconto" above zero, "Motivo dos juros ou do desconto" is required ("Explique os juros, a multa ou o desconto.", no limit shown (10.000 at most)). Not asked for another company's account. The account's page shows it under the baixa as "Motivo".

## Sending again

The same rules as in `title-form.md`, "Sending again". What is particular to a baixa:

- The pending key is of the conta (`/settlements` and the conta's id), in the company the dialog opened with. Another conta has its own, and the payment from another company's account shares the key of the conta.
- The dialog sends the `version` of the conta it opened with. Only "Atualizar" replaces it. When it can't read the conta, the one the dialog has stays.
- After a lost answer the conta, the lists and the balances are read again, but the open dialog keeps the conta as it was sent, with its `version`. So sending the same baixa again answers that it was already saved, and not a conflict. A 409 `conflict` then means that the first try saved nothing; "Atualizar" reads the conta, and the same key goes with the new `version`.
- After the dialog is closed or the page is reloaded, the new dialog sends the conta's current `version`. If the first try was saved, the answer is `idempotency_key_reused`, also for the same values, so a second equal part on purpose is never taken for the first one: "Registrar outro" pays it.
- **A 200 in any other case** (the dialog was opened again with a pending key, also when it lost another answer; or the first request of a new key was already saved) doesn't close it and doesn't send the comprovante: "Este registro já tinha sido salvo. Nada foi duplicado." is in the `Alert`, with "Ver a conta a pagar" ("Ver a conta a receber") and "Registrar outro". The key is kept until "Registrar outro", and the conta is read again.
- **With a card:** the card and its account are part of the baixa. After a lost answer they go as in the first try, also when the card was read again with another account or left the list, so the baixa already saved is found. Another card is another baixa for the server, which answers `idempotency_key_reused`. When the first try was not saved, a 409 `card_account_changed` clears the field and the member chooses again; the new account is never sent without that choice.
- Two equal parts of a parcela, on purpose, are two baixas: the key is renewed by each answer.
- **Comprovante:** it is sent only after the baixa is answered, to the baixa saved first when the answer is the 200 of the dialog that lost the first one. In any other 200 it is not sent, so it never goes to an older baixa. If the member left the page and the file fails, the toast says "Baixa registrada. Sem comprovante."
- The dialog doesn't close with Esc or the X while the baixa is going, also when it is paid from another company's account. If the page itself is left, the answer comes in a toast.

## Responsive

360 px: a full-width dialog; fields at 44 px; the value and the date stacked; the footer stacked with "Dar baixa" on top. With the on-screen keyboard open the dialog scrolls inside itself and the focused field is never hidden. The "Parcela" and account pickers are `Select`s (`AccountSelect`, 6.12, finance pickers): the trigger is 44 px high and the list opens under it, not as a bottom sheet.

## Accessibility

- `role="dialog"` with the title as its name and the line under it as its description. Focus starts as said in Fields and returns to the button that opened the dialog, or to the conta's heading when that button is gone (the last parcela was settled).
- The "Sai da conta" line is `role="status"` and updates politely, at most once per second; "Falta R$ …" is tied to the value field by `aria-describedby`.
- The primary button is named "Dar baixa", never "Salvar" or "OK". A destructive confirmation does not take the first focus (6.5): focus starts on "Cancelar".

## Acceptance criteria covered

None (no feature spec). Derived from Settlement: a baixa belongs to one parcela of one conta and to one account of the company; its `amount` is above zero and at most what the parcela still owes; juros e multa and desconto are zero or more; the lançamento it makes is `amount + interest − discount` and must be above zero, `In` for a receber and `Out` for a pagar; the conta and the lançamento are saved in one transaction with the conta's `version`; estornar removes the baixa and its lançamento.

## Open points

- The module has no code for "the parcela is already settled": a baixa on a parcela that someone else settled meanwhile comes back as `settlement_exceeds_installment` (nothing is left to owe), which the dialog handles as above.
- The effect on a conta kept by an undone operation (Q38) is in `design-system.md`, 14.2.
