# Registrar pagamento a funcionário

**Route:** `/financeiro/pagamentos-a-funcionarios/novo` · **Layout:** App · **Users:** the financial clerk, the owner · **Permission to open:** owner or `employee_payment:create`; the pickers need `partner:read`, `category:read`, and, for a payment already made, `account:read` · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/finance/docs/employee-payments.md` (Employee payments, EmployeePayment, EmployeePaymentKind, Usecases: register, Routes, Errors), `backend/crates/finance/docs/input-purchases.md` (a payment already made, as an input purchase). Features: `docs/product/features/employee-pay.md` (AC-1 to AC-4, AC-2a, AC-8), `docs/product/features/closed-month-payroll.md` (AC-1 to AC-5, AC-11 to AC-16), `docs/product/features/salary-advance-carry.md` (AC-18). Patterns: `design-system.md` 6.3, 6.12 (pickers), 6.20 (step forms), 7.1, 7.5, 9. Model: `input-purchase-form.md`.

## Purpose

Record one payment to an employee: who, what kind, which month it refers to, how much, and whether it is still to pay or already paid. One step does two things: the payment is kept, and its **conta a pagar** is made (described "Salário 09/2026"), or made and settled when the payment already happened.

The system computes nothing: the amount is what was paid that day. An advance (vale) is a payment of its own; it comes off the automatic salary of its month while that salary has no payment.

The form has **10 questions** in its largest branch (employee, type, the days of a Diária, month, amount, how it was paid, the account and the date of a payment already made, category, notes), so it is a step form (6.20, and the user's rule for forms of 6 or more). The clerk fills it several times on the day the team is paid, so "Registrar e adicionar outro" keeps what repeats.

**Diária.** A diarista is paid per day worked. The type "Diária" asks for **the days it pays** (whole or half days: 4 or 4,5) and the amount paid for them; nothing is computed from a rate, and the form only shows the value of a day (amount divided by days) so the clerk sees if it looks right. Any type can be chosen for any employee (`finance` does not know who is a diarista); the form **proposes** "Diária" when the chosen person is a diarista and "Salário" otherwise.

## Steps

| # | Step | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | O pagamento | Funcionário · Tipo · Dias pagos (only for Diária) · Mês de referência · Valor | always | `employee_id`, `kind`, `days`, `reference_month`, `amount` |
| 2 | A conta | Como foi pago · Vencimento, or Pago com a conta and Data do pagamento · Categoria · Observações (opcional) | always | `due_on` or `paid_from`, `category_id`, `notes` |

- **No `Conferir`.** Two data steps (6.20); the consequence is the line above the buttons of step 2.
- **Consequence line** (an `Alert` `info`, `role="status"`, in step 2, updating as the answers change): with "A pagar", "A conta a pagar será descrita como “Salário 09/2026” e vence em 05/10/2026."; with "Já foi pago", "A conta a pagar nasce já paga: saem R$ 2.500,00 da conta Banco do Brasil em 05/10/2026." Both end with "Quem vê Contas a pagar vê este pagamento." The description follows the type: Salário, Diárias (followed by the days: “Diárias 09/2026 (4,5 dias)”, “(1 dia)”, “(0,5 dia)”), Adiantamento, Hora extra, Férias, 13º salário, Rescisão, Prêmio, and "Pagamento" for Outros.
- **`formId`** `pagamento-a-funcionario`; **`draftVersion`** 1; **`sensitive`:** none (an amount, a month, and a chosen record are kept in the draft).
- **`another`:** label "Registrar e adicionar outro", announcement "Pagamento registrado. Formulário limpo." It **keeps** the type, the month, how it was paid with its due date or account and date, and the category; it **clears** the employee, the days, the amount, and the notes, except the sentence of "Lançar em 12/2026" (below; the announcement then ends with "Formulário limpo, menos a observação do mês fechado."). The form reopens on step 1 (the employee is empty), so a day of salaries is: choose the employee, type the amount, Continuar, Registrar e adicionar outro.
- **`apiErrors`:** `partner_not_employee` → `employee_id` (step 1); `invalid` with `field` `kind`, `days`, `reference_month`, `amount` → that field (step 1); `due_on`, `notes` → that field (step 2); `category_kind_mismatch` → `category_id` (step 2); `not_found` and `conflict` → `"alert"` (step 2); `period_closed` → by its `field` (see "Closed month"); `network` → `"toast"`.
- **Opening:** step 1. A link carries no preset.

## Layout

Desktop, step 1:

```
+------------------------------------------------------------------+
| Pagamentos a funcionários / Registrar pagamento                  |
|                                                                  |
| Registrar pagamento a funcionário                                |
|                                                                  |
|  (1) O pagamento --------- ( 2 ) A conta                         |
|                                                                  |
| Etapa 1 de 2                                      [ X Cancelar ] |
| O pagamento                                                      |
|                                                                  |
| Funcionário                          Tipo                        |
| [ José da Silva           v ]        [ Salário             v ]   |
| Mês de referência                    Valor                       |
| [ 10/2026 ] [cal]                    [ R$ 2.500,00        ]      |
| O mês a que o pagamento se refere: o salário de setembro pago    |
| em 05/10 é de 09/2026.                                           |
|                                                                  |
|                                                  [ Continuar ]   |
+------------------------------------------------------------------+
```

Step 2, a payment still to pay:

```
| Etapa 2 de 2                                      [ X Cancelar ] |
| A conta                                                          |
|                                                                  |
| Como foi pago                                                    |
| (•) A pagar    ( ) Já foi pago                                   |
| Vencimento                           Categoria                   |
| [ 05/10/2026 ] [cal]                 [ Salários            v ]   |
| Observações (opcional)                                           |
| [                                                    ]           |
|                                                                  |
| (i) A conta a pagar será descrita como “Salário 09/2026” e vence|
|     em 05/10/2026. Quem vê Contas a pagar vê este pagamento.     |
|                                                                  |
|        [ Voltar ] [ Registrar e adicionar outro ] [ Registrar pagamento ] |
```

With "Diária" chosen, step 1 gains the field between "Tipo" and "Mês de referência":

```
| Funcionário                          Tipo                        |
| [ Antônio Lima            v ]        [ Diária              v ]   |
| Sugerido: Antônio é diarista.                                    |
| Dias pagos                           Mês de referência           |
| [ − ]  4,5  [ + ] dias               [ 09/2026 ] [cal]           |
| Dias inteiros ou meios dias.         O mês dos dias pagos.       |
| Valor                                                            |
| [ R$ 450,00      ]   R$ 100,00 por dia                           |
```

With "Já foi pago", "Vencimento" is replaced by "Pago com a conta" (`AccountSelect`) and "Data do pagamento" (`DateInput`), as in `input-purchase-form.md`. Phone (360 px): as 6.20: one column at 44 px, the `Progress` bar, a sticky bar with `Voltar` and `Continuar`; "Registrar e adicionar outro" is an `outline` button, full width, above the bar on the last step.

## Components

`PageHeader` with `Breadcrumb`, `StepForm` (`StepProgress`, `StepActions`), `FieldGroup`, `Field`, `PartnerCombobox`, `Select`, `DaysInput` (local to `features/finance`), `MonthInput` (7.5), `MoneyInput`, `RadioGroup`, `DateInput`, `AccountSelect`, `CategorySelect`, `Textarea`, `Alert`, `Spinner`, `Skeleton`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Funcionário | `PartnerCombobox` fixed to the type `employee`: it lists the people registered as Funcionário, a former employee too (a termination is paid after he leaves). Nothing found: "Nenhum funcionário encontrado." with, for a member with `employee:create`, the link "Cadastrar funcionário" | none | yes | empty; focus per 6.20 | "Escolha o funcionário." · from the API: `partner_not_employee` ("Esta pessoa não está cadastrada como funcionário.") | `employee_id` |
| Tipo | `Select`: Salário, Diária, Adiantamento (vale), Hora extra, Férias, 13º salário, Rescisão, Prêmio, Outros, in this order. Nine fixed short options read faster in a list than through a search, so it is a `Select` and not a combobox. Under "Adiantamento (vale)": "Cada vale é um pagamento. Ele é descontado do salário do mês de referência, quando o salário é lançado automaticamente."; and, under the month, for who reads the payments, one of: "Este vale será descontado do salário de 11/2026, que ainda não foi pago." · "O salário de 11/2026 já tem pagamento e não muda. Este vale não será descontado: acerte R$ 500,00 à mão." With a vale that goes on to other months, the split of the section "How a vale will be split" takes their place | none | yes | Diária when the chosen employee is a diarista, Salário otherwise (the proposal is applied when the employee is chosen, only while the clerk has not touched the type, and says "Sugerido: {nome} é diarista." or nothing) | "Escolha o tipo." | `kind` (`salary`, `daily_wage`, `advance`, `overtime`, `vacation`, `thirteenth_salary`, `termination`, `bonus`, `other`) The suggestion follows an employee chosen in the open form; a restored draft keeps its Tipo and its month. |
| Dias pagos | `DaysInput` (local to `features/finance`): a number with a decimal comma and the stepper buttons "−" and "+" that move by half a day (44 px each on a phone); `inputMode="decimal"`; suffix "dias". Shown only for Diária | `0,0` (halves only) | when Diária | empty | "Informe os dias pagos." · "Use dias inteiros ou meios dias, como 4 ou 4,5." · "Use de 0,5 a 31 dias." · from the API: `invalid` on `days` ("Informe os dias pagos, em dias ou meios dias, só para Diária.") | `days` (a decimal string, `"4.5"`; omitted for any other type) |
| Mês de referência | `MonthInput` (7.5): a masked text and a button that opens a grid of months; helper "O mês a que o pagamento se refere: o salário de setembro pago em 05/10 é de 09/2026." For a Diária: "O mês dos dias pagos. Dias de dois meses são dois pagamentos." | `00/0000` | yes | the current month | "Informe o mês." · "Mês inválido. Use mm/aaaa." | `reference_month` (`yyyy-MM`) |
| Valor | `MoneyInput` (7.1). For a Diária, the line beside it, in text, shows the value of a day: "R$ 100,00 por dia" (amount divided by the days in integer math, rounded half up to the cent; display only: the API stores no rate) | `R$ 0,00` | yes | empty | "Informe um valor maior que zero." | `amount` (cents) |
| Como foi pago | `RadioGroup`: "A pagar", "Já foi pago" | none | yes | A pagar | none | `due_on` or `paid_from` (one of them) |
| Vencimento | `DateInput` | `dd/mm/aaaa` | when "A pagar" | today | "Informe o vencimento." · "Data inválida. Use dd/mm/aaaa." | `due_on` (`yyyy-MM-dd`) |
| Pago com a conta (with cards: Pago com) | `AccountSelect` (6.12) with the cards, as in `input-purchase-form.md` | none | when "Já foi pago" | the only account, when there is one | "Escolha a conta." | `paid_from.account_id` |
| Data do pagamento | `DateInput` | `dd/mm/aaaa` | when "Já foi pago" | today | "Informe a data do pagamento." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser depois de hoje." · from the API: a date before the account's opening | `paid_from.settled_on` |
| Categoria | `CategorySelect` of despesas (6.12) | none | yes | the company's category named "Salários", when it has one; otherwise empty | "Escolha a categoria." · from the API: `category_kind_mismatch` + "Escolha uma categoria de despesa." | `category_id` |
| Observações (opcional) | `Textarea`, 2 rows, no limit shown (10.000 at most) | none | no | empty | "Use no máximo 10.000 caracteres." | `notes` |

The screen sends **either** `due_on` **or** `paid_from`, never both and never neither (the API answers 422 `invalid` on `due_on` otherwise; the radio makes it impossible). A payment to a **former employee** is allowed. An `Income` category is refused by the API (`category_kind_mismatch`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Continuar (step 1) | checks the step | none |
| Registrar pagamento (step 2 submit; Enter) | on 201: toast "Pagamento registrado.", goes to the payment's page | `POST /employee-payments` `{ employee_id, kind, reference_month, amount, days? (only for daily_wage), category_id, notes?, due_on }` or `{ …, paid_from: { account_id, settled_on } }` (`finance_employee_payment_register`) → 201 with the payment and its conta (`title_id`, `title_status`, `open_amount`) |
| Registrar e adicionar outro | the same call, toast "Pagamento registrado.", keeps what the `another` rule says | `POST /employee-payments` |
| Cancelar | back to `/financeiro/pagamentos-a-funcionarios`; a dirty form asks "Descartar as alterações?" (6.20); a new one without `employee_payment:read` goes to `/`, and the list in the breadcrumb is not a link | none |

## States and texts

| State | What the user sees |
|---|---|
| Submitting | the button "Registrando…" with `Spinner`; the step disabled |
| 422 `partner_not_employee` | under "Funcionário", back to step 1: the API's message, "Esta pessoa não está cadastrada como funcionário."; focus on it |
| 422 `category_kind_mismatch` | under "Categoria": the API's message and "Escolha uma categoria de despesa." |
| 422 `salary_smaller_than_automatic` | `ConfirmDialog` "Cancelar o salário automático?" with the API's message (both amounts, only to who reads employee payments) and "Registrar assim mesmo", which sends `confirm_smaller_salary: true`; "Voltar" saves nothing, keeps what was typed and shows the message in the `Alert` at the top. Only when "É o salário inteiro" wasn't the answer in "Part of a salary" |
| 422 `salary_month_already_paid` (#183, AC-18) | the same window, titled "Registrar outro salário de 12/2026?", with the API's message: "O salário de 12/2026 já tem R$ 1.000,00 pagos e R$ 2.000,00 em aberto. Este pagamento seria mais um salário do mesmo mês."; paid in full, "… já foi pago: R$ 3.000,00. …"; without `employee_payment:read`, "… já tem pagamento. …", with no amount. The yes is the same field and is never sent before a refusal. Only when "É outro pagamento" wasn't the answer in "Part of a salary" |
| 422 `period_closed` | see "Closed month" |
| 422 `invalid` | the API's message under the field in `field`, back to its step; a field not in the form goes to an `Alert` at the top of step 2 |
| 404 `not_found` (the employee, category, or account was removed) | `Alert` destructive at the top of step 2 with the API's message, and the pickers are refreshed (section 9: the API gives no `field`) |
| 409 `conflict` | toast with the API's message; the pickers are refreshed. In a part of a salary, the `Alert` at the top of step 2 |
| 403 `forbidden` | `Alert` destructive at the top with the API's message |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top of the step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the step, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver pagamentos a funcionários", in another tab (only with `employee_payment:read`), and the button "Registrar outro"; what was typed stays |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or "as categorias", "as contas"); a required one keeps the button disabled, with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Success | the toast above; a member without `employee_payment:read` goes to `/`, which opens the first page he can read |

## Closed month

The server refuses a payment of a closed month (#174). Everything typed stays, and nothing is saved.

| `field` of the refusal | What the user sees |
|---|---|
| `reference_month` | the API's message in the `Alert` at the top of step 2, focused, and under it "Lançar em {mês atual}", the month of the refusal, not of when the form was opened; not for Salário nor 13º salário, nor when the closed month is the current one |
| `reference_month`, Salário | the same `Alert`, no button, and "Salário não passa para outro mês, porque trocaria o salário automático dele." |
| `reference_month`, 13º salário | the same `Alert`, no button, and "13º salário não passa para outro mês: a folha usa o mês para saber se é a 1ª ou a 2ª parcela." For the same reason, choosing this type also takes out the sentence about the closed month, as Salário does |
| `due_on` or `paid_from.settled_on` | the API's message under "Vencimento" or "Data do pagamento", focused; no button. Another account clears the one under "Data do pagamento" |
| none (an older server) | the `Alert` with the API's message only |

The owner also gets the link "Ir para o fechamento" to the closed month, under the message.

"Lançar em 12/2026" sets "Mês de referência" to the current month and writes "Referente a 11/2026, lançado depois do fechamento." in "Observações", on a new line after what is there and only once. The text is never cut: past 10.000 characters the field shows its own error. The `Alert` goes away, focus goes to "Observações", the consequence line follows the new month, and an `info` `Alert` over "Observações", also said by a polite status, says "Mês de referência mudou para 12/2026 e a observação foi preenchida. Nada foi salvo ainda."

A vale also gets "O vale conta no salário de 12/2026, não no de 11/2026. Se você digitar esse salário à mão, desconte o vale nele.", because who pays may be taking it off by hand from the closed month, and the system only takes it off the automatic salary. Step 2 repeats for every vale the notice that step 1 gives about the salary of the month; when that salary already has a payment, it is the only one, because the vale comes off no salary.

**How a vale will be split** (salary-advance-carry AC-1, AC-4). With the type "Adiantamento (vale)", the employee, the month and the amount filled, and `employee_payment:read`, the form reads `GET /employee-payments/advance-split`, 0.4 s after the last key. `data: null` (the vale stays in its month, always while the server's switch is off), a refusal or an error: the texts above, and saving is never held. Otherwise, in the place of every other notice about the vale:

| Answer | Text |
|---|---|
| one salary takes it whole | "Este vale será descontado do salário de 12/2026, que ainda não foi pago." |
| more than one month | "Este vale será descontado em mais de um mês: R$ 2.999,99 do salário de 12/2026 e R$ 800,01 do próximo salário." Every salary already launched has its part; what waits is "dos próximos salários" when it is more than the largest part |
| `no_deduction_reason` `salary_paid` | "O salário de 12/2026 já tem pagamento e não muda. Este vale será descontado do próximo salário." |
| `month_closed` | "O mês está fechado e o salário de 12/2026 não muda. Este vale será descontado do próximo salário." |
| `salary_used_up` | "O salário de 12/2026 já foi todo usado por outros descontos. Este vale será descontado do próximo salário." |
| `salary_not_launched` | "Este vale será descontado quando o próximo salário for lançado." |
| `first_salary_not_launched` | "Este vale será descontado do salário de 12/2026, quando ele for lançado. O que passar vai para os próximos salários." |
| no salary takes it, for a code the screen doesn't know | "Este vale será descontado a partir do próximo salário lançado automaticamente." |

When a later salary already takes it, the first sentence of the first three comes before the split. The help under "Tipo" becomes "Cada vale é um pagamento. Ele é descontado do salário do mês de referência e, se não couber, dos próximos."

"acerte R$ 500,00 à mão" shows only after the answer `null`. Before it, with the amount empty or while it reads, a salary with a payment says only "O salário de 12/2026 já tem pagamento e não muda."; if it fails, also "Não foi possível conferir se este vale passa para o próximo salário."

**A Salário typed by hand while a vale waits** (AC-20). The form reads the employee's vales up to the month (`GET /employee-payments?kind=advance&status=registered&to_month=`). With something waiting (`meta.totals.waiting_advances`), or taken by the automatic salary of the month that this one would replace: "Há R$ 500,00 de vale a descontar, que não sai de um salário lançado à mão. Digite o valor já sem ele." It is a notice under the month or, when the form will ask if it is a part, part of the text of "É o salário inteiro" (or "É outro pagamento"). Nothing waiting: nothing. The question of AC-19, for a later month not launched, isn't built.

While another amount is read, or when reading it again fails, the previous split leaves the screen; the same for the vale of AC-20.

After "Registrar e adicionar outro" the sentence, and only it, is in the next payment too, because the month is still the same; changing the month or the date there takes it away. So does choosing Salário, always. The same `Alert` and polite status then say "A observação sobre o mês fechado foi retirada."

## Part of a salary

A salary launched automatically can be paid in parts (#174). A part is a baixa on the bill "Salário 12/2026", never a second payment, so what is left stays in Contas a pagar.

**When it asks:** on "Registrar pagamento" or "Registrar e adicionar outro", before anything is sent, for a Salário whose month has one automatic salary with something open. With no baixa yet, when the value is smaller than it; partly paid, when the value is up to what is left. Any other value goes on as before. A month paid in full, a value above what is left, or a salary that can't be read asks nothing here: the server does (`salary_month_already_paid`, `salary_smaller_than_automatic`, above).

`salary-part-dialog.tsx`, an `AlertDialog`:

```
O salário de 12/2026 tem R$ 3.000,00 em aberto. Este pagamento é uma parte dele?
Depois de pago em parte, o salário não muda mais: vale e aumento são acertados à mão.
[ É uma parte ]          Faltarão R$ 2.000,00.
[ É o salário inteiro ]  O salário lançado automaticamente, de R$ 3.000,00, será
                         cancelado e R$ 2.000,00 deixam de aparecer em Contas a pagar.
                                                                          [ Voltar ]
```

| Case | What changes |
|---|---|
| The value is all that is left | under "É uma parte": "O salário fica pago por inteiro." |
| "Observações" filled | also under "É uma parte": "A observação que você escreveu não fica guardada na baixa." |
| Partly paid | the second button is "É outro pagamento": "O salário de 12/2026 passa a ter R$ 2.000,00 a mais do que os R$ 3.000,00 já lançados." |
| "A pagar", or a bill split into installments | no "É uma parte"; "Dê baixa só do valor pago na conta do salário. O resto continua em aberto." and, with `title:read`, the link "Abrir a conta do salário", which leaves the form with nothing saved |
| Without `employee_payment:read` or `settlement:create` | "Este pagamento é uma parte do salário de 12/2026?", with no amount and no part: "O salário deste mês pode já estar em Contas a pagar. Se for só uma parte do salário, peça a quem dá baixa em Contas a pagar." The buttons are "É o salário inteiro" and "Voltar". Without `employee_payment:read` the form can't know that there is a salary, so it asks for every Salário |

| Answer | What it does |
|---|---|
| É uma parte | `POST /settlements` on the salary's bill, with the value, the account or card and the day typed; no payment is made and the category isn't used. Toast "Baixa feita. Faltam R$ 2.000,00 do salário de 12/2026.", from the salary read again; "Baixa feita. O salário de 12/2026 está pago." when nothing is left; "Baixa feita." when it can't be read. Then the bill (with `title:read`) or the list |
| É o salário inteiro | registers the payment and answers `salary_smaller_than_automatic` by itself, once, without the other window. If somebody paid the salary meanwhile, "Registrar outro salário de 12/2026?" asks |
| É outro pagamento | registers the payment and answers `salary_month_already_paid` by itself, once. If the baixa was undone meanwhile, "Cancelar o salário automático?" asks |
| Voltar, Esc | nothing is sent, what was typed stays, and focus returns to the button |

While it applies, for who can choose the part, the notice of step 1 is "Já existe um salário lançado automaticamente para 12/2026. Se este pagamento for uma parte dele, você escolhe ao registrar.", and the consequence line doesn't say that the automatic salary will be canceled.

**Refusals of a part:** one of the account or of the date, `period_closed` included, goes under that field. `settlement_exceeds_installment`, `conflict`, `not_found` and `forbidden` go to the `Alert` at the top of step 2 with the API's message; the salary is read again, and the next save asks again. In a closed month a part is accepted, because paying is free, and "É o salário inteiro" gets the `Alert` of "Closed month".

**A month not launched yet** (#183, AC-19 and AC-20; `salary-to-launch-dialog.tsx`; the texts are proposed, but the title of the question and the two sentences about the vale). For a Salário of any month the form reads `GET /employee-payments/month-salary` with the employee and the month; the question of the first row below is only for a month after the current one. When the month won't be launched, the form is the one above, and who can't see the payments is not asked if it is a part of a later month. The vale is confirmed whether or not the month will be launched, and the month is read again after each answer, right before the whole salary is sent. Leaving the screen during one of these reads saves nothing: "O pagamento não foi registrado: você saiu da tela antes de o mês ser conferido."

| Case | What the window says |
|---|---|
| The value is below what is left | "O salário de 01/2027 ainda não foi lançado. Este pagamento é uma parte dele?", "Faltam R$ 2.000,00 a pagar, já sem os vales e os descontos.", "Nada foi registrado ainda." "É uma parte": "Fica registrado como Adiantamento (vale) de 01/2027 e sai do salário automático, se ele for lançado." "É o salário inteiro": "O salário automático de 01/2027 não será lançado." and, with a vale, "O vale não sai de um salário lançado à mão. Digite o valor já sem ele." |
| The value is what is left, or more; or the whole salary of a month with a vale | another window, so that a screen reader says its title and text: "Registrar o salário inteiro de 01/2027?", with no "É uma parte": what is left, "O valor digitado paga ou passa do que falta." when it does, with a vale "O vale não sai de um salário lançado à mão. Digite o valor já sem ele.", and, when the month will be launched, "O salário automático de 01/2027 não será lançado." "Voltar" (the focus) and "Registrar o salário inteiro" |
| The month has a vale | in both: "Há R$ 1.000,00 de vale de 01/2027 registrado." (the sum has vales still to pay, so it never says "pagos") |
| Any month, the automatic salary launched with no payment, the vale already off it, and a value equal to what it has open, or above it; also when the read of the month fails | "Registrar o salário inteiro de 12/2026?", the vale, "O vale já foi descontado do salário lançado automaticamente, que tem R$ 2.500,00 em aberto. O valor digitado é maior: se for o salário cheio, o vale será pago outra vez." (for an equal value, "É o mesmo valor digitado." instead of the last sentence; with the month unread, "Não foi possível conferir se há outro vale de 12/2026." instead of the vale), "Para pagar o salário, abra a conta e dê baixa." (without `title:read`, "Para pagar o salário, peça a quem dá baixa em Contas a pagar."), "Se você registrar assim mesmo, o salário lançado automaticamente será cancelado." First the button "Abrir a conta do salário", then "Voltar" (the focus) and "Registrar assim mesmo" (`outline`). Only with `employee_payment:read` |
| The vale changed between an answer and the save | the same window again, starting with "O vale de 01/2027 mudou desde a sua resposta." and, with none left, "Não há mais vale de 01/2027 registrado." |
| The month changed since what the person saw | the form sends back the `month_seen` of the read behind what the person saw, only with a Salário. The refusal `salary_month_changed` (409) shows the API's message in the `Alert` at the top of step 2, what was typed stays, and the next save reads the month again and asks what is needed |
| The read fails, an older server too | after the form above: "Não foi possível conferir se há vale de 01/2027. Registrar assim mesmo?", "O vale não sai de um salário lançado à mão.", "Se o salário automático de 01/2027 ainda não foi lançado, ele não será mais.", "Nada foi registrado ainda." "Voltar" and "Registrar" |
| Without `employee_payment:read` | whatever the value, the question of the first row, because an answer that changed with the value would tell the salary (FOL-P13). No amount and nothing about what is left: "Há vale de 01/2027 registrado." and "O vale não sai de um salário lançado à mão. Peça o valor já sem ele a quem vê os pagamentos."; "É uma parte": "Fica registrado como Adiantamento (vale) de 01/2027. O salário automático, se for lançado, desconta só o que couber nele." |

"É uma parte" sends the same payment with `kind: advance`; the whole salary is registered as typed, and if the month was launched meanwhile the server's question comes.

At 320 px each button takes the full width, with its sentence right under it (`aria-describedby`), and the window scrolls. Focus starts on "Voltar".

## Sending again

The same rules as in `title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/employee-payments`. It is stored apart from the draft of the steps; both stay after a lost answer, also when the member leaves the form before it comes.
- The `Alert` is at the top of the step, and the link and the button come right under it. "Registrar outro" after "Registrar e adicionar outro" clears the form for another, opened on the first step with a required question empty, and otherwise goes to the payment.
- After a lost answer or an earlier record the payments, the summary, the contas a pagar, the extrato and the balances are read again, so the sentence about the automatic salary shows how it is now.
- **Automatic salary:** a repeated payment taken as a success says that it was already saved, and goes to the list instead of the payment. When its answer warns that an automatic salary of that month still stands, the warning shows as in a first answer, also after "Registrar e adicionar outro", before "Formulário limpo." Otherwise nothing is said about the automatic salary: the answer doesn't tell whether one was canceled, and the list shows it.
- **A confirmed Salário** is sent again with the same yes: neither window asks twice about the same data.
- **A part of a salary** has the pending key of `/settlements`, one per bill, the same as "Dar baixa" there. After a lost answer the same data is sent again without asking; changed data asks again. Under an earlier record the link is "Abrir a conta do salário" (with `title:read`), and "Registrar outro" gives another baixa.
- **Payroll:** the `Alert` says only its message. It never names the payment found, its value, the employee or the automatic salary, whether or not the member can see them.

## Responsive

6.20 on a phone. The month grid opens as a bottom `Sheet`, like the calendar. The type `Select` keeps a 44-px trigger and opens its list under the field.

## Accessibility

- 6.20 for the steps. The consequence line is `role="status"` and updates politely, at most once per second.
- After "Registrar e adicionar outro" a polite status says "Pagamento registrado. Formulário limpo. Etapa 1 de 2." and focus follows 6.20.
- The helper under "Mês de referência" and under the vale is tied to its field by `aria-describedby`.
- After a lost answer or an earlier record found, focus lands on the `Alert`; the next stops are the link and "Registrar outro", when they are shown.

## Acceptance criteria covered

| AC | Where |
|---|---|
| employee-pay AC-1 (Salário 09/2026, R$ 2.500,00, due 05/10/2026, in Salários: a payable described "Salário 09/2026") | the fields and the consequence line |
| AC-2 (already paid from "Banco do Brasil" on 05/10/2026: the payable is settled in the same operation) | "Já foi pago" |
| AC-2a (a "Diária" of 09/2026 for 4,5 days, R$ 450,00, already paid in cash on 12/09/2026: the conta “Diárias 09/2026 (4,5 dias)” is settled, R$ 100,00 per day; without days, with 4,3 days, or days on another type: `invalid` on `days`) | "Dias pagos", the value-of-a-day line, the consequence line, and the API's message under the field |
| AC-3 (a partner without the type: `partner_not_employee`; a former employee can be paid) | the picker, the API's message under the field |
| AC-4 (amount 0 or less, no type, no month: `invalid`; both or neither of `due_on` and "Já pago"; an Income category) | the validations and the states |
| AC-8 (without `employee_payment:create` no recording) | the button and the route |
| closed-month-payroll AC-1 to AC-5 (a closed month refuses every type; the current month is offered, never for Salário nor 13º salário; the refused date says it in its field) | "Closed month" |
| closed-month-payroll AC-11 to AC-16 (a part is a baixa on the salary's bill and the rest stays open; another payment when it is partly paid; no amount without the permissions) | "Part of a salary" |
| salary-advance-carry AC-18 (one more Salário of a month already paid is saved only when confirmed) | the state `salary_month_already_paid` |

## Open points

- A payment is never edited: a wrong amount is fixed by canceling it and recording it again (`employee-payment.md`).
- A "folha do mês" screen (one row per active employee, an amount each, one confirmation) would serve the day the team is paid better than six passes through this form. It is not in the spec and not designed; "Registrar e adicionar outro" is the answer for now.
- **How the form knows a person is a diarista.** `finance` does not read `staff`, but the frontend can: after the employee is chosen, a small hook in `lib/` (not in `features/staff`, because a feature never imports another) asks `GET /employees?partner_id={id}&status=all` (needs `employee:read`) and takes the kind of the most recent record. Without that permission, or if the call fails, the proposal is "Salário" and nothing is said.
- The default category is the company's "Salários"; the form does not create it. The `CategorySelect` offers "Cadastrar categoria" to a member who may.
