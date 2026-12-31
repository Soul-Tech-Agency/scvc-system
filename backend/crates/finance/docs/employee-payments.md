# Employee payments

## Employee payments

What the company pays each employee, recorded as it is paid. Decided by the user: "record only what is paid", with no payroll computed. The only thing the system takes off by itself is the advance, off the automatic salary of its month; what else adds or is taken off is typed by who has the accountant's numbers (user, 2026-12-29). Each payment has its type and its month of reference. That gives each employee's cost per month, and a payroll computed later can fill the same records. Spec: `docs/product/features/employee-pay.md` (at the repository root).

- **The drying cost** (`drying`) counts the dryer staff's pay through an expense category (see `crates/drying/docs/drying-cost.md`). Each payment's category is chosen, so a payment to a dryer operator recorded in that category (e.g., "Salários da secagem") counts there with no other change. Each employee's share, read from these records, is a later `drying` item, with a public query of this module defined then.

- In one transaction, `register` saves the payment and its payable to the employee: one installment, due on `due_on`, in the payment's category, described `{tipo} {mm/aaaa}` (`Salário 09/2026`).
- **A smaller manual Salário asks first (FOL-P13, user 2026-12-29).** When the automatic salaries a manual Salário would cancel still pay more than it (after lines and advances), the registration answers 422 `salary_smaller_than_automatic` until the request brings `confirm_smaller_salary: true`; the message says both amounts, only to who has `employee_payment:read`. Who has not is asked whenever an automatic salary would be canceled, whatever the amount, so that no attempt tells him the salary. Only that month's automatic salary is canceled. A closed month answers before the question.
- **A manual Salário replaces the automatic one (AC-35, ADR 0015 C1-S1b).** When the clerk registers a `Salary`, the same commit looks at the registered `scheduled_salary` Salário payments of that employee and reference month: each one whose payable has **no settlement at all** is canceled as `cancel` does (payment `Canceled`, payable removed), with the clerk as actor and `employee_payment:create` enough; its audit `finance.employee_payment.cancel` carries `reason: replaced_by_manual` and `manual_payment_id` in `after`; `ScheduledSalaryReplacedByManual` goes to `staff`. One with any settlement (partial included) changes nothing. The 201 answers `salary_duplicate`: `null` when there was no automatic launch (and for every other kind), else `{reference_month, outcome, canceled_payment_ids}` with `outcome` `canceled` (at least one canceled; wins when both kinds exist) or `warning`; `canceled_payment_ids` is `[]` for a caller without `employee_payment:read` (ADR 0015 Delta A.6), the key always present. The month is serialized with `RegisterScheduledSalaryUseCase` by the salary-month lock (`docs/integration.md`, Concurrency).
- With `paid_from` (`account_id`, `settled_on`, and with a card `card_id` and `installments`, `docs/card-bills.md`) the payment was already made: the installment is due and settled on that date, in the same transaction, as an input purchase already paid (`docs/input-purchases.md`).
- The amount is what was paid that day, as is. An advance (vale) is a payment of its own; see Advances and the salary.
- **Advances and the salary (FOL F1, FOL-31, user 2026-12-29).** A registered `Advance` comes off the `scheduled_salary` Salário of the same company, employee and reference month (`application/usecases/employee_payment/salary_advances.rs`):
  - The salary keeps its gross in `gross_amount` (`NULL` while nothing is deducted) and its `amount`, and its payable's, is what is left to pay; the advance keeps the salary it came off and how much (`deducted_from`, `deducted_amount`). So the month's total expense is the same: R$ 500,00 of advance and R$ 2.500,00 of salary are the R$ 3.000,00.
  - Recording the advance deducts it in the same transaction; one recorded before the launch is deducted at the launch. A raise, a retry or a redelivered event brings the gross from `staff` and the deductions are computed again from it, never twice.
  - Canceling the advance gives it back while the salary's payable has no settlement.
  - **A salary with any settlement never changes**: the advance is only recorded, and the screens show the amount to settle by hand. An advance canceled after the salary was paid doesn't change it either; if that payment is reversed, saving the salary's lines or `deduct-advances` takes the old deduction back.
  - At least one cent is left on the salary. What an advance passes of it isn't deducted and never goes to another month: the payment shows the excess, to be decided with the employee.
  - A manual Salário is paid as it was typed; its month's advances aren't deducted from it.
  - A salary launched before this rule isn't rewritten: it shows `undeducted_advances`, and `deduct-advances` takes them off, one salary at a time.
- **Salary lines (FOL F3, FOL-23, user 2026-12-29).** A `scheduled_salary` Salário carries up to 30 `SalaryLine`s (`salary_lines`): a name, `add` or `deduct`, an amount in cents and an optional remark, the texts of up to 200 characters. The system suggests no line, rate or tax:
  - What is paid is the gross, plus and minus the lines, minus the advances; the gross is kept in `gross_amount` while there is any line.
  - Deductions that, with the whole of the advances, leave less than one cent are refused (`salary_deductions_exceed`), with how much they pass. An advance recorded later keeps the one-cent floor above.
  - A raise keeps the lines and computes again; one that wouldn't leave a cent is refused to `staff` with the same code, and the month keeps its amount.
  - A salary with any settlement never changes, and a manual Salário has no lines.
  - "Usar o líquido do contador", on Conciliação (payroll, FOL F12), saves the difference as one line here, "Ajuste ao líquido do contador"; doing it again replaces it.
  - The lines are in the audit as personal data (`/lines`, read with `employee_payment:read`) and in the export (`Acréscimos e descontos`).
- **Repeating lines (FOL F5, FOL-34, user 2026-12-29).** `RepeatingSalaryLines`, one per employee (`finance.repeating_salary_lines`), holds periods: a first month and up to 30 lines that hold until the next period. A line has a name, `add` or `deduct`, an amount or a percentage of the gross (a `WithholdingRate`, half up to the cent), an optional last month and an optional remark. The system suggests no line and no percentage:
  - The launch puts the month's repeating lines on the salary. When they leave less than one cent, the launch is refused (`salary_deductions_exceed`): `staff` shows the month as failed and asks again every day.
  - Saving from a month takes the place of everything set for it and later, and changes the salaries launched already from it on. One that would be left with less than one cent refuses the whole change, naming its month. A salary with any settlement never changes.
  - On the salary they are `salary_lines` with `repeating` and `rate`; a raise counts the percentages again. `set_salary_lines` replaces only what was typed for that month.
  - A closed month refuses the whole save (`period_closed`): the first month typed, or a later one whose launched salary would change. Start from an open month, or the owner reopens it (`docs/period-close.md`).
  - Lock order: the employee's repeating lines, then the salary month; a launch or a change that raced decides again (`SALARY_MONTH_CHANGED`).
  - Export: `acrescimos_e_descontos_que_se_repetem.csv`.
- **Diárias:** a diarista (`staff`'s `DayLaborer`) is paid per day worked. A `DailyWage` payment ("Diária") carries the number of days it pays (`days`, half days allowed: "meia diária") and the amount paid for them. The amount isn't computed from a daily rate; the screen shows the amount per day. The month of reference is the month of those days; days in two months are two payments. A diarista without an account isn't in the time clock, so this is where his days worked are recorded.
- Any type can go to any employee: `finance` doesn't read `staff`, so it doesn't know whether a partner is a diarista. The screen proposes `Diária` for a diarista and `Salário` for a registered employee.
- The payroll's INSS and FGTS are paid in one guide a month, to the government. They are not employee payments: the guide is a manual payable (e.g., in `Impostos`), not split per employee.
- The payable is a generated title. Its total is fixed (`title_total_fixed`). Its due date changes through title `update` while it has no settlement. A wrong amount is fixed by canceling the payment and recording it again.
- The payable's screen shows the employee's primary payment account (his PIX), as for any partner (Title routes in `docs/titles-and-settlements.md`).
- **Who sees the pay** (decided: "only who can see the finance"): the list of payments needs `employee_payment:read`. The payable, its settlement, its transaction, and the category report show to whoever has the finance permissions that read them, as for any payable. Nothing is hidden from them.

## Entities

### EmployeePayment

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| employee_id | `Uuid` | a partner of the company, not removed, with the type `Employee` (`PartnerDirectory.types`); without it, `DomainError::Rule` with code `partner_not_employee`. A former employee too: a termination is paid after the person leaves |
| kind | `EmployeePaymentKind` | required |
| reference_month | `NaiveDate` | required; the first day of the month the pay is for (September's salary, paid on 05/10, is September) |
| amount | `i64` | cents; greater than 0 |
| half_days | `Option<i16>` | only for `DailyWage`, and required there: the days paid, in half days (`days` in the API: 5 or 4.5, a multiple of 0.5, from 0.5 to 31); `None` for every other kind (`DomainError::Invalid` on `days` otherwise) |
| due_on | `NaiveDate` | the payable's due date; with `paid_from`, its `settled_on` |
| category_id | `Uuid` | an `Expense` category (`category_kind_mismatch`); the screen proposes the company's `Salários`, when it has one |
| notes | `Option<String>` | |
| origin | `EmployeePaymentOrigin` | `Manual` (a clerk's `register`) or `ScheduledSalary(launch_id)` (launched by the system for a month of an employee's scheduled salary, ADR 0015). Stored as `origin` (`manual` / `scheduled_salary`) and `origin_id` (`NULL` for `manual`, the launch id otherwise), tied by `employee_payments_origin_check`; `(company_id, origin_id)` is unique where `origin_id IS NOT NULL` |
| status | `EmployeePaymentStatus` | `Registered` or `Canceled`; it always has its payable while `Registered` (a title with this payment as origin) |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `EmployeePaymentKind`: `Salary`, `DailyWage`, `Advance`, `Overtime`, `Vacation`, `ThirteenthSalary`, `Termination`, `Bonus`, or `Other`. Stored as `salary` / `daily_wage` / `advance` / `overtime` / `vacation` / `thirteenth_salary` / `termination` / `bonus` / `other`. Shown as `Salário`, `Diária`, `Adiantamento (vale)`, `Hora extra`, `Férias`, `13º salário`, `Rescisão`, `Prêmio`, `Outros`. In the payable's description: `Salário`, `Diárias` (followed by the days: `Diárias 09/2026 (4,5 dias)`, `(1 dia)` for one, `(0,5 dia)` for a half), `Adiantamento`, `Hora extra`, `Férias`, `13º salário`, `Rescisão`, `Prêmio`, and `Pagamento` for `Other`. A fixed list, decided by the user, so a payroll can use it later.
- `EmployeePaymentStatus`: `Registered` or `Canceled`. Stored as `registered` / `canceled`.

### Scheduled salary (ADR 0015, backlog #74)

`staff` decides which months to launch and asks `finance` through `EmployeeSalaryLaunchRequested`; `finance` only executes. No `finance` permission is checked: both usecases require the `System` caller (`Forbidden("system")` otherwise) and act in the event's `company_id`.

- **Register** (`RegisterScheduledSalaryUseCase`): validates as `register` does (the partner has the type `Employee` in that company, the category belongs to that company, is not removed and is an `Expense`; the amount is above zero and under the cap) and creates the `Salary` payment (month of reference and due date as the event says, `origin = scheduled_salary`) with its payable, never "já pago". In the same transaction: the audit `finance.employee_payment.register` (`/amount` and `/notes` personal, `read_permission` `employee_payment:read`, as for every employee-payment record) (actor `System`, `origin`/`origin_id` in `after`), the answer event and the inbox entry. A business refusal commits the audit `finance.employee_payment.scheduled_salary_reject` with `ScheduledSalaryRejected`, and creates nothing. With a registered manual Salário of that employee and reference month, the refusal is `paid_by_hand` (decided under the salary-month lock, C1-S1b). With the reference month closed, it is `period_closed`, and `staff` asks again every day until the reopen (`period-close.md`). When another automatic Salário of that employee and month has any settlement, it is `another_salary_paid`, under the same lock: after "Mudar tipo", a payment of the old record's salary refuses its cancellation, and the new record must not launch the same month too. When that other automatic Salário is registered with no settlement, it is `other_record_salary`: one automatic Salário per person and month, whichever record is asked first (checked again under the lock). In a closed month it is `period_closed`, whatever the other salary. Anything else (database, port) returns `Err` for the outbox to retry.
- **Idempotency:** a request for a launch whose payment exists answers `ScheduledSalaryRegistered` again with the same ids and creates nothing. This holds whatever the payment's status: if a clerk canceled it meanwhile, it answers `ScheduledSalaryRegistered` with the canceled payment's ids (its payable's id too, though removed), and the month is never launched again. Two concurrent first deliveries race on `employee_payments_origin_key`: one fails with a conflict and is redelivered.
- **Withdraw** (`CancelScheduledSalaryUseCase`): the launch's payment `Registered` is canceled and its payable removed in one transaction (audit `finance.employee_payment.cancel`) and `ScheduledSalaryCanceled` is answered. A payable with settlements is never canceled: nothing changes and `ScheduledSalaryCancelRefused` carries `title_has_settlements`; a salary of a closed month neither, with `period_closed`. A payment already canceled, or a launch that has no payment, is answered `ScheduledSalaryCanceled` with no change.
- **Amount change** (`ChangeScheduledSalaryAmountUseCase`, ADR 0015 C1-S3): after a raise from a start reference month, `staff` asks for a launched month's new amount. Only the launch's `scheduled_salary` payment is matched (a manual payment never changes); a canceled payment or a removed payable is refused `payment_canceled`, a payable with any settlement (partial included) `title_has_settlements`, an unknown launch `not_found`, a closed reference month `period_closed`. The amount asked is the gross: the advances already deducted come off it again. The payment's amount and the payable's single installment change together (`EmployeePayment::change_scheduled_salary_amount`, `Title::change_scheduled_salary_amount`: the only exception to `title_total_fixed`, AC-7), saved with both versions; the audit `finance.employee_payment.salary_amount_change` keeps the amounts personal. The answer goes in the same transaction as the inbox entry.
- **Reading:** `find_scheduled_salary_payments(company_id, launch_ids)` (repository) and the public query `find_scheduled_salary_payment_states(pool, company_id, launch_ids, today)` (the payment with the state of its live payable, for `staff`). The list takes the filter `origin` (`manual` or `scheduled_salary`, 422 `invalid` on another value) and every payment carries `origin`; the data export's `pagamentos_a_funcionarios.csv` has the column `Lançado automaticamente` (`Sim`/`Não`) and `Id do lançamento`, and ends with `Valor bruto`, `Descontado do salário`, `Id do salário do desconto` and `Acréscimos e descontos`. A manual "Salário" for a month that was launched is allowed (several payments per month, as advances are).

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `employee_payment:create` | see Employee payments and EmployeePayment; the request has either `due_on` or `paid_from`; with an `Idempotency-Key`, the same request again answers the payment it saved (see Routes) |
| get / list | owner or `employee_payment:read` | filters: `employee_id`, `kind`, `status`, `origin`, and a range of months (`from_month`, `to_month`, as `yyyy-mm`); ordered by `reference_month DESC, created_at DESC, id DESC`; `meta.totals.amount` is the sum of the filtered payments `Registered` |
| summary | owner or `employee_payment:read` | `EmployeePaymentSummaryUseCase`: for a range of months (both required), each employee and month as `{ employee_id, employee_name, month, total, by_kind: { <kind>: amount }, days }`, of the payments `Registered`; `days` is the sum of its `DailyWage` payments' days (a decimal, `0` when none), ordered by month, then name |
| deduct_advances | owner or `employee_payment:create` with `employee_payment:read` | `DeductAdvancesUseCase`: takes the month's advances still not deducted off a registered automatic salary with no settlement (`title_has_settlements`) |
| set_salary_lines | owner or `employee_payment:create` with `employee_payment:read` | `SetSalaryLinesUseCase`: replaces every line of a registered automatic salary with no settlement; it takes the `version` the lines were typed over and answers 409 `conflict` when the payment changed since, saving nothing; the audit has the lines before and after |
| get_repeating_lines / set_repeating_lines | read: owner or `employee_payment:read`; set: with `employee_payment:create` too | `GetRepeatingLinesUseCase`, `SetRepeatingLinesUseCase`: see Repeating lines; the set takes the `version` read (0 when none) and answers 409 `conflict` when it changed |
| cancel | owner or `employee_payment:delete` | `CancelEmployeePaymentUseCase`: only while its payable has no settlement (`title_has_settlements`); the payment becomes `Canceled` and its payable is removed, in one transaction |
| update / remove / purge | — | not exposed: see Employee payments |

## Routes

The standard routes `/employee-payments` (register, get, list), plus `POST /employee-payments/{id}/cancel`, `POST /employee-payments/{id}/deduct-advances`, `PUT /employee-payments/{id}/salary-lines` (`{ version, lines: [{ name, kind, amount, notes }] }`); `GET` and `PUT /repeating-salary-lines/{employee_id}` (`{ version, first_month, lines: [{ name, kind, amount or rate, notes, last_month }] }`); and `GET /employee-payments/summary?from_month=&to_month=`.

- `POST /employee-payments` takes `employee_id`, `kind`, `reference_month` (`yyyy-mm`), `amount`, `days` (only for `daily_wage`, as a decimal: `4.5`), `category_id`, `notes`, and either `due_on` or `paid_from: { account_id, settled_on }`. Both, or neither, answers 422 `invalid` on `due_on`.
- `POST /employee-payments` takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again, with no other payable, settlement, action or cancelation of an automatic Salário. A caller with `employee_payment:read` gets the payable's fields as they are now, and `salary_duplicate` with `outcome: warning` while an automatic launch of that month still stands (`null` otherwise; the launches the first request canceled show in the list). Without it, `salary_duplicate` and the payable's fields are `null`. A payment canceled since answers `idempotency_record_removed`.
- Responses embed `employee_name` (`PartnerDirectory.names`), `category_name`, `days` (a `Diária`'s, as a decimal; `null` for the other types), and the payable's `title_id`, `title_status`, `open_amount`, `title_next_due_on` (its installment's due date while open, `null` once settled), and `title_overdue` (open and past due, Brasília's today), as a title carries them (Title routes in `docs/titles-and-settlements.md`). A canceled payment carries the payable's fields as `null`. `gross_amount` is the automatic salary before its lines and the advances (`null` when it has none), `salary_lines` what was typed (empty on the others), `deducted_amount` what this advance took off (`null` when nothing; always `null` in the `register` of a caller without `employee_payment:read`), and `undeducted_advances` the month's advances not taken off this automatic salary (get and list; 0 in the other answers).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `partner_not_employee` | 422 | Esta pessoa não está cadastrada como funcionário. | `register` with a partner without the type `Employee` |
| `not_scheduled_salary` | 422 | Só o salário lançado automaticamente tem o vale descontado. / Só o salário lançado automaticamente tem acréscimos e descontos. | `deduct-advances` / `salary-lines` on another payment, or on a canceled one |
| `salary_deductions_exceed` | 422 | Os descontos passam em R$ 100,00 do que há para pagar. Pelo menos R$ 0,01 precisa sobrar. | `salary-lines` that leave less than one cent |
| `no_advance_to_deduct` | 422 | Não há vale deste mês para descontar. | `deduct-advances` with nothing left to deduct and the amount already right |
| `period_closed` | 422 | The month lock's own (`docs/period-close.md`, which says what each write locks) | `register` and `cancel` of any kind, and the writes over the automatic salary |

On `register`, `period_closed` carries as `field` the typed date it refused, the first that fits: `paid_from.settled_on` for a closed account, even in the month of reference; `reference_month`; `paid_from.settled_on`, for an account that was removed once and came back; `due_on`. None when the month is that of the automatic salary's bill the payment would change. `cancel` never carries one.

An amount of 0 or less, a missing kind or month, or a month that isn't `yyyy-mm`, answers 422 `invalid` on that field; a `Diária` without `days`, with days not a multiple of 0.5 or outside 0.5 to 31, or `days` on another type, 422 `invalid` on `days` ("Informe os dias pagos, em dias ou meios dias, só para Diária."); an `Income` category, `category_kind_mismatch`; a canceled payment canceled again, `invalid` on `status` ("Este pagamento já foi cancelado.").

## Tables

| Table | Description |
|---|---|
| `finance.employee_payments` | employee payments; with `version`; `origin` and `origin_id` (named CHECKs `employee_payments_origin_kind_check` and `employee_payments_origin_check`, unique `(company_id, origin_id)` where `origin_id IS NOT NULL`); `gross_amount` (only on `salary`), `salary_lines` (a JSON list, only on a `salary` with its gross), `deducted_from` and `deducted_amount` (only on `advance`, together); index on `(company_id, employee_id, reference_month)`; a `CHECK` that `half_days` is set only, and always, for `daily_wage` |
