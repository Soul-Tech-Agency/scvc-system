# Employee pay (pagamentos a funcionários)

**Status:** ready · **Modules:** `finance` (a new `EmployeePayment` with its payable, `TitleOrigin::EmployeePayment`, the `PartnerDirectory` method `types`); `shared_kernel` (`PartnerType::Employee`, from [employees](employees.md)); `app` (the port's adapter) · **Company kinds:** `Farm`, `GrainMerchant`

Backlog #37. Depends on #34's shared change (the partner type) and #9; it can be built in `finance` while `staff` is built. Related to #38 ([drying-cost](drying-cost.md), in `drying`).

Rules: [finance, employee payments](../../../backend/crates/finance/docs/employee-payments.md) (Employee payments, EmployeePayment, Usecases, Routes, Errors), [Title](../../../backend/crates/finance/docs/titles-and-settlements.md#title), [Title usecases](../../../backend/crates/finance/docs/titles-and-settlements.md#title-1), [Title routes](../../../backend/crates/finance/docs/titles-and-settlements.md#routes), [Settlement](../../../backend/crates/finance/docs/titles-and-settlements.md#settlement), [Category errors](../../../backend/crates/finance/docs/categories-and-report.md#errors), [finance, Ports and Audit](../../../backend/crates/finance/docs/integration.md#ports), [finance permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions).

## Problem

The user: "Let's record only what is paid; could it be improved in the future?" The pay is recorded by type (salary, overtime...), so that computing the payroll can come later on top of it. The drying cost per saca needs the dryer staff's pay.

## Decisions

| Topic | Decision | Where |
|---|---|---|
| What is recorded | a payment record (employee, type, month of reference, amount, due date or already paid) that generates its payable; no payroll computed | Employee payments |
| Types | `Salário`, `Diária`, `Adiantamento (vale)`, `Hora extra`, `Férias`, `13º salário`, `Rescisão`, `Prêmio`, `Outros`, fixed | EmployeePaymentKind |
| Diárias | a diarista is paid per day worked: a `Diária` payment carries the days it pays (half days allowed, "meia diária") and the amount paid; nothing computed from a rate; any type to any employee, the screen proposing `Diária` for a diarista | Employee payments |
| INSS and FGTS | the monthly guide stays a manual payable to the government, not split per employee | Employee payments |
| Advances | each one is a payment; it comes off the automatic salary of its reference month while the salary has no payment (user, 2026-12-29, replaces "nothing deducted") | Employee payments |
| Who sees the pay | "only who can see the finance": the payments' list needs `employee_payment:read`; the payables, settlements, transactions, and report show to whoever reads them, as any payable | Employee payments |
| The employee's own payments on his phone | not now | out of scope |
| Where it lives | `finance`: the payable is created in the same transaction, as for an input purchase | Employee payments |

## User stories

- As a financial clerk, I want to record each payment to an employee with its type and month, so that the company knows what each person cost, month by month.
- As a financial clerk, I want to record a payment already made, from an account and on a date, so that I don't open and settle a payable by hand.
- As a financial clerk, I want to record a diarista's diárias with the days they pay, so that the company knows his days worked and their cost even when he doesn't punch the clock.
- As an owner, I want the totals per employee, month, and type, so that I see the payroll's weight.

## Acceptance criteria

Rules in [finance, employee payments](../../../backend/crates/finance/docs/employee-payments.md) unless noted.

- **AC-1** Given José, a partner of type `Funcionário`, when the clerk records "Salário" for 09/2026, R$ 2.500,00, due on 05/10/2026, in `Salários`, then the payment is saved and a payable of R$ 2.500,00 to José, due on 05/10/2026, in `Salários`, described "Salário 09/2026", appears in "Contas a pagar".
- **AC-2** Given the same payment with "Já pago" from the account "Banco do Brasil" on 05/10/2026, then its payable is settled in the same operation and the account has one outflow of R$ 2.500,00 ([Settlement](../../../backend/crates/finance/docs/titles-and-settlements.md#settlement)).
- **AC-2a** Given Antônio, a diarista, when the clerk records a "Diária" of 09/2026 for 4,5 days, R$ 450,00, already paid in cash on 12/09/2026, then the payable "Diárias 09/2026 (4,5 dias)" of R$ 450,00 is settled, and the payment shows R$ 100,00 per day. A "Diária" without days, with days not in halves (4,3), or days on another type, answers 422 `invalid` on `days` ("Informe os dias pagos, em dias ou meios dias, só para Diária."); the summary shows the month's days paid to Antônio.
- **AC-3** Given a partner without the type `Funcionário`, then 422 `partner_not_employee` ("Esta pessoa não está cadastrada como funcionário."); a partner of another company or removed, 404 `not_found`. A former employee (terminated) can still be paid.
- **AC-4** Given an amount of 0 or less, no type, or no month, then 422 `invalid` on that field; both `due_on` and "Já pago", or neither, 422 `invalid` on `due_on`; an `Income` category, 422 `category_kind_mismatch` ([Category errors](../../../backend/crates/finance/docs/categories-and-report.md#errors)).
- **AC-5** Given payments of José and Maria in September and October, when the owner lists "Pagamentos a funcionários" filtered by employee, a range of months, and type, then each line shows the employee, type, month, amount, days (a Diária's), and its payable's status, next due date, and whether it is overdue (`title_status`, `title_next_due_on`, `title_overdue`), with the total of the filter. The summary shows, per employee and month, the total, the total per type, and the days of his diárias ([Routes](../../../backend/crates/finance/docs/employee-payments.md#routes), [Usecases](../../../backend/crates/finance/docs/employee-payments.md#usecases)).
- **AC-6** Given an unpaid payment, when it is canceled, then it shows "Cancelado" and its payable is gone; given one already paid, then 422 `title_has_settlements` ("A conta já tem baixas. Estorne as baixas antes.").
- **AC-7** Given the generated payable, when someone changes its total, then 422 `title_total_fixed`, except the last salary launch of a terminated employee, whose amount the manager may adjust while unpaid ([employees](employees.md), AC-31); changing its due date while unpaid works ([Title usecases](../../../backend/crates/finance/docs/titles-and-settlements.md#title-1)).
- **AC-8** Given a member without `employee_payment:read`, then he doesn't list the payments (403); without `:create` or `:delete`, he can't record or cancel one. A member with `title:read` sees the payables, as any payable ([finance permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions)).
- **AC-9** Every record is audited (`finance.employee_payment.register`, `.cancel`), `/notes` a personal field, the employee in `subject_ids`; a partner's purge keeps the payments with his id, as titles are kept ([finance, Audit](../../../backend/crates/finance/docs/integration.md#audit)).
- **AC-10** The company's data export adds `financeiro/pagamentos_a_funcionarios.csv`, and `titulos.csv` names their payables' origin "Pagamento a funcionário" ([finance, Public queries](../../../backend/crates/finance/docs/integration.md#public-queries)).
- **AC-11** Given a payment to the dryer operator recorded in the category the drying cost counts (e.g., "Salários da secagem"), then the drying cost counts it as it counts that category's other expenses ([drying, drying cost](../../../backend/crates/drying/docs/drying-cost.md)).
- **AC-12** Both company kinds; nothing existing changes ([production data](../../../backend/docs/production-data.md)).
- **AC-13** (backlog #74, scheduled salary, user 2026-11-04) Given an employee with a fixed salary ([employees](employees.md), AC-17 to AC-29), then each month's "Salário" is created by the system as an `EmployeePayment` (type `Salário`, month of reference = the previous month worked, see [employees](employees.md), AC-19; due date by the employee's rule) with its payable, with no "Já pago"; it is a system-generated payable and keeps its payee ([payables-without-payee](payables-without-payee.md), AC-3).
- **AC-14** Given the system launched a month, when the clerk records a manual "Salário" for the same employee and month, then 409 `payment_exists` is **not** raised (several payments per month are allowed, as advances are); the screen warns "Já existe um salário lançado para 10/2026." **[recommended default, Q-P1]**. When the launched one has any payment, the server asks before saving (AC-18 of [salary-advance-carry](salary-advance-carry.md), user 2026-12-30).
- **AC-15** Given launched salary payables, then they show in "Pagamentos a funcionários" with an origin mark "Lançado automaticamente" and in "Contas a pagar" as any payable; settling one works as AC-2 for a payable already open.
- **AC-16** Given a launch on a day the clerk already settled the month manually, then it is the clerk's duty to cancel the duplicate; the system never cancels a settled payable.
- **AC-17** `titulos.csv` names these payables' origin "Pagamento a funcionário" (as AC-10); the export marks automatically launched ones in the payment CSV (`lancado_automaticamente`).
- **AC-18** (user, 2026-12-29) Given a salary of 11/2026 launched automatically at R$ 3.000,00, when an "Adiantamento (vale)" of R$ 500,00 of 11/2026 is recorded, before or after the launch, then the payable shows R$ 2.500,00 with the lines "Salário bruto R$ 3.000,00" and "Vale -R$ 500,00"; canceling the vale gives the R$ 500,00 back while the salary has no payment; a raise changes the gross and the vale comes off once ([finance, employee payments](../../../backend/crates/finance/docs/employee-payments.md)).
- **AC-19** Given the month's salary with any payment, when a vale is recorded or canceled, then the salary doesn't change; the form warns before and says how much to settle by hand.
- **AC-20** Given a vale equal to or above the salary, then the payable keeps one cent and the screen shows the excess; nothing goes to another month.
- **AC-21** Given a salary launched before this rule with a vale of its month, then nothing changes by itself: it shows "Há vale deste mês não descontado" and the button "Descontar".
- **AC-22** (user, 2026-12-29) Given the automatic salary of R$ 3.000,00 with a vale of R$ 500,00, when "INSS" R$ 250,00 is typed as a discount and "Hora extra" R$ 100,00 as an addition in "Salários do mês", then the payable shows R$ 2.350,00 and the payment shows each line. No tax, rate or line is suggested.
- **AC-23** Given discounts that leave less than one cent, then nothing is saved and the message says by how much they pass.
- **AC-24** Given the month's salary with any payment, or one recorded by hand, then its row is only read. The screen opens with `employee_payment:read` and is changed with `employee_payment:create` too; the assistant has no access.
- **AC-25** (user, 2026-12-29) Given "Todo mês" of an employee with 7,50% of the gross as a discount from 11/2026, then the automatic salary of R$ 3.000,00 of 11/2026 and later is launched with "7,50% de R$ 3.000,00", R$ 225,00 less; the percentage is always typed, none is suggested.
- **AC-26** Given a change of what repeats from a chosen month, then the salaries launched already from that month on change, except one with any payment, and earlier months stay. A line may have a last month.

- **AC-27** (user, 2026-12-29) Given an automatic salary of R$ 3.000,00 with no payment, when a manual Salário of R$ 1.000,00 of the same month is registered, then "O automático de R$ 3.000,00 será cancelado e R$ 2.000,00 deixam de aparecer em Contas a pagar." asks for a confirmation, and nothing is saved without it, by any client. The next months stay.

## Out of scope

- Computing the payroll (gross, INSS and IRRF withheld, FGTS, net, payslips), overtime from the time clock, vacation and 13th salary accruals.
- The employee seeing his payments on his phone.
- Hiding the pay from finance's other lists.
- Each employee's share in the drying cost: a later `drying` item, reading these records through a `finance` public query defined then.

## Open questions

Q-P1: the warning on a duplicate month (default in AC-14). Others in [employees](employees.md#pj-kind-and-the-scheduled-salary-backlog-74-user-2026-11-04).

## Notes for the team

- Shared: `finance`'s `PartnerDirectory` gains `types(company_id, ids)`, with its adapter in `app` over `party::find_partners` (which already returns the types); `PartnerType::Employee` must exist first.
- New `TitleOrigin::EmployeePayment(id)` (`employee_payment`), only added to the `CHECK`; no new system category (the category is chosen, as an input purchase's).
- Additive only: one new table, `finance.employee_payments`.
