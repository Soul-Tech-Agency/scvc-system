# Lines on vacation, 13th, termination, bonus and overtime payments (backlog #171)

**Status:** specified (2026-12-30); slice 1 waits for the owner's yes to replace two database checks (question 74), and the other slices wait for slice 1; no other question · **Track:** Full (money, migration) · **Modules:** `finance` (owner), frontend (`finance`) · **Company kinds:** both · **Input:** user, 2026-12-29 (FOL-34, FOL-23) · **Extends:** [employee-pay](employee-pay.md); the salary's lines and repeating lines stay as they are · **Rules:** [Salary lines, Repeating lines](../../../backend/crates/finance/docs/employee-payments.md)

All names and figures here are invented.

## Problem

The accountant sends Bruno's vacation: R$ 3.000,00, plus R$ 1.000,00 of the third, minus R$ 400,00 of INSS. The system takes only one number, so the clerk does the sum on paper, types R$ 3.600,00, and nobody can see later where it came from. The monthly salary already shows its parts; these five payments don't.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| Configuring these payments | to the rule "Hora extra, Férias, 13º salário, Rescisão, Prêmio… pelo valor digitado, sem cálculo nem desconto": "quero que haja uma forma do contador/financeiro fazer a configuração dessas contas" | FOL-34 |
| Who defines it | "o contador/financeiro conseguir definir tudo isso relacionado ao salário" | FOL-23 |
| A wrong payment | canceled and registered again; one already paid isn't canceled | FOL-36, FOL-37 |
| Closed month | refuses registering and canceling these payments; they can still be paid | 2026-12-30, question 3 |

**Reading taken:** "essas contas" are the sums that make each payment, not bank accounts or categories. The accountant or the finance sets, once for each type, the lines it has; whoever registers a payment fills them in. The system adds and subtracts what was typed. It never suggests a line, a rate or a legal amount, and never says that a value is right.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- The list is one per company and type, not per person: vacation has the same lines for everybody.
- A percentage is over the typed base only. Whatever is counted over base plus additions is typed as an amount.
- "Outros", which the rule he answered also names, keeps one value, because it has no usual parts to set; so do "Diária", "Adiantamento (vale)" and a "Salário" typed by hand.
- A deduction creates no bill: the INSS or IRRF guide is still a bill of its own, typed by hand.
- A vale isn't taken off here: it comes off the monthly salary, as today.

## User stories

- **US-1** As the accountant, I want to set the lines of each type of payment once, so that everyone fills the same thing.
- **US-2** As the finance clerk, I want to type the parts and see what is left to pay, so that I don't do the sum on paper.
- **US-3** As the owner, I want a payment to show how its value was made, so that I can check it with the accountant.

## Acceptance criteria

### The list of each type

- **AC-1** Given nobody set a list, then nothing changes: the form has only "Valor". "Adicionar linha" is there for who needs it.
- **AC-2** Given "Linhas por tipo de pagamento", on "Pagamentos a funcionários", when the accountant sets for Férias "1/3 de férias" (soma) and "INSS" (desconta), then each line has a name, "Soma" or "Desconta", and one of: "Digitar em cada pagamento", a fixed amount, or a percentage of the base. It starts empty, with no example filled in, and takes up to 30 lines.
- **AC-3** Given two people edit the same list, then the second to save gets 409 `conflict` and loses nothing typed. Two types never conflict.
- **AC-4** Given the list changes, then no registered payment changes. The next one starts from the new list.

### The payment

- **AC-5** Given the list of AC-2, when the clerk registers Férias of 11/2026 with base R$ 3.000,00, third R$ 1.000,00 and INSS R$ 400,00, then the form shows "A pagar R$ 3.600,00" before saving. The payment, its bill, the baixa, the month's cost and the reports have R$ 3.600,00.
- **AC-6** Given INSS set as 7,50%, then it is R$ 225,00 of R$ 3.000,00, half a cent rounded up. 33,33% would give R$ 999,90, not R$ 1.000,00: the form shows each line's amount before saving, and the exact third is typed.
- **AC-7** Given a termination of base R$ 2.200,00 with "13º proporcional" R$ 800,00, "Férias proporcionais" R$ 600,00 and "INSS" R$ 250,00, then it pays R$ 3.350,00. In one payment, any line can be added, changed or taken off, and the list stays as it was.
- **AC-8** Given a line left without a value, then it isn't saved: 422 `invalid` on `lines`, "Informe o valor da linha «INSS» ou remova a linha."
- **AC-9** Given base R$ 500,00 and a discount of R$ 500,00, then 422 `salary_deductions_exceed`, the text that exists: "Os descontos passam em R$ 0,01 do que há para pagar. Pelo menos R$ 0,01 precisa sobrar."
- **AC-10** Given lines sent for "Outros", then 422 `invalid` on `lines`: "Este tipo de pagamento não tem linhas."
- **AC-11** Given a 13º of R$ 1.500,00 without lines, then what is saved is exactly what is saved today.
- **AC-12** Given the payment of AC-5, then it and its bill show "Valor base R$ 3.000,00", "1/3 de férias +R$ 1.000,00", "INSS −R$ 400,00" and "A pagar R$ 3.600,00". "Salário bruto" stays only on salaries.
- **AC-13** Given a wrong line, then the payment is canceled and registered again; with any baixa, 422 `title_has_settlements`, as today. In a closed month both are refused (`period_closed`), a rule of these payments that is built apart (FEC-12); the list, which is only a model, can always change.
- **AC-14** Given the same request sent again with the same `Idempotency-Key`, then one payment exists. The key with other lines: 422 `idempotency_key_reused`.

### Who, where and what is recorded

- **AC-15** Registering needs `employee_payment:create`, which also reads the list, without any person's data. Changing the list needs `employee_payment:read` too, the same two that set the salary's repeating lines today. Without them: 403. There is no new permission.
- **AC-16** The base and the lines follow the pay: whoever can't see it ([salary-visibility](salary-visibility.md), #158) sees neither.
- **AC-17** Each company has its own lists. A member of two companies sets each one, and another company's payment is 404.
- **AC-18** The audit of the payment has the base and the lines as personal fields, as the salary's. The list has its own record, before and after, with who changed it.
- **AC-19** The assistant sees and changes none of it (`closed`; FOL-44, FOL-45). An integration key with those permissions can, as it can with the repeating lines.
- **AC-20** The export fills "Valor bruto" and "Acréscimos e descontos" of `pagamentos_a_funcionarios.csv`, columns that exist, and brings `linhas_por_tipo_de_pagamento.csv`.

## What exists, and what an older version does

**No record changes:** the payments already registered keep one value and no lines. Two database checks allow a base and lines only on `salary` (`employee_payments_gross_kind_check`, `employee_payments_salary_lines_kind_check`). Slice 1 replaces both with wider ones that also take these five types, and everything accepted today is still accepted. But replacing a check drops the one that exists, so **slice 1 waits for the owner's yes (question 74)**. An older version reads these payments with the right value to pay, shows the base as "Salário bruto", and cancels them normally. So nothing needs to be read by one release first; going back takes the new migration files, as always. The new table has no key to other modules, and an older version ignores it.

## Notes for the Architect

- Reuse `SalaryLine`, `with_lines`, `gross_amount`, `salary_lines` and `deductions_exceed`. **Don't** reuse `finance.repeating_salary_lines`: every salary launch reads it, and the vacation's lines would enter the salary.
- `POST /employee-payments` takes `lines` (name, `add` or `deduct`, `amount` or `rate`, notes). With lines, `amount` is the base, kept in `gross_amount`, and the payment and its bill take the result.
- Without question 74: two new columns on `finance.employee_payments`, only for these five types, which the repository reads into the same `gross_amount` and `salary_lines`. The payment reads the same and no check is touched; the price is two pairs of columns for one idea, which the export must also know.
- `SalaryLine::of_rate` always marks the line as `repeating`; here it must not, or the screens say it repeats every month.
- *Proposed:* `finance.payment_line_models` (company and type, `version`, the lines), `GET` and `PUT /payment-line-models/{kind}`, company purge included.
- `deduct-advances`, `salary-lines` and the payroll look only at `salary`: a test proves that these five never enter them.
- Docs in the same change: `employee-payments.md`, `integration.md` (export), the feature `employee-pay.md`, and the screens of the form, the payment and the bill.

## Slices

| # | What goes live (at most a day each) | Module | Depends on |
|---|---|---|---|
| 1 | Lines on the five types, in the API, with the two checks replaced (AC-5 to AC-11, AC-13, AC-14, AC-16 to AC-19) | `finance` | the owner's yes to question 74 |
| 2 | The list of each type, in the API, with export and purge (AC-1 to AC-4, AC-15, AC-20) | `finance` | 1 |
| 3 | The form with lines, the payment and the bill (AC-5 to AC-9, AC-12): already useful without the lists | frontend | 1 |
| 4 | "Linhas por tipo de pagamento", and the form that starts from it (AC-1 to AC-4) | frontend | 2, 3 |

## Out of scope

Any legal table, rate or due date; the average of overtime in vacation or 13th; the 13th in two parts (two payments, as today); the receipt; the guides; changing a payment without canceling it.
