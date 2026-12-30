# staff: the scheduled salary

A `Registrado` (CLT) or `PJ` employee has a fixed monthly salary. `staff` keeps the terms and decides which months are launched; `finance` creates each month's `EmployeePayment` (kind `Salário`) and its payable from an event, and answers. Decision: `docs/adr/0015-employee-scheduled-salary.md` (build from its Erratum 1); spec: `docs/product/features/employees.md`, "PJ kind and the scheduled salary", AC-17 to AC-27.

## Salary terms

`SalaryTerms` (value object, part of the `Employee` aggregate, table `staff.employee_salaries`, one row per salaried employee):

| Field | Rules |
|---|---|
| amount | cents, more than zero, at most R$ 100 bi (`MAX_SALARY`) |
| due rule | `Registrado`: `FifthBusinessDay`; `PJ`: `FixedDay(pay_day)`, 1 to 28, kept as is on Sundays and holidays (Q-E1, Q-E6) |
| category | a finance category of the company, `expense`, not removed (`FinanceDirectory::categories`); 422 `invalid` on `salary_category_id` when missing, `category_kind_mismatch` when `income` |
| starts month | the month the salary was first set, `C` (Brasília's today); never backfilled (Q-E7). For an employee admitted before `C` (AC-26, or a register with an earlier admission), `staff` first asks `finance` (`FinanceDirectory::salary_payment_months`) whether the partner already has a registered `Salário` payment, of any origin, for `reference_month_for(C)`. If none, `C`; if one, `C + 1`, so a manually paid salary is not launched again (Erratum 4, E4-1, user answer 1a). A new hire admitted in `C` is not checked. Read before the save's transaction; the employee's `version` check on save serializes it, and a manual payment created meanwhile is the accepted AC-14 race When `finance` has none but `reference_month_for(C)` is already past its due date, the member says whether it was paid (`previous_month_paid`; see Informed as paid) |

- **Register:** a `Registrado` or `PJ` needs `salary` and `salary_category_id`, a `PJ` also `pay_day` (AC-18); a `Diarista` refuses every salary field ("Diarista é pago por dia trabalhado.").
- **Admission:** moving `admitted_on` later is refused while a month not `withdrawn` (from the salary's start) falls before the new first due month: 422 `invalid` on `admitted_on`, "O salário de mm/aaaa já está nos lançamentos deste funcionário. A admissão pode ir até dd/mm/aaaa." (CR M1; the month may be pending or refused, QA I-4). The use case checks it, and `decide` checks it again on the locked rows (CR D1-L1).
- **Update:** the salary may be set on an employee registered before (AC-26: nothing is launched for one without it) or changed field by field; `null` answers 422 ("Para não lançar mais, use Parar de lançar na página do funcionário."); a terminated employee (`status` `terminated`) refuses any salary field ("Funcionário desligado: nenhum mês novo é lançado."). A new amount applies from a reference month (#74 S3, user 2026-11-13, replaces Q-E3 for the amount): `salary_starts_reference_month`, the current month when absent, at most the next one. Launched months from it on without any settlement change amount; a settled month and a manual payment never change. A new payment day applies only to months not launched yet. The change asks again at once the months finance refused.
- The kind never changes, so neither does the due rule's kind.

## The duplicate guard (#74 S1, AC-33, AC-34, AC-36)

- Every launch decision (the daily job, and the reconcile after register, update, termination and termination undone) first reads `FinanceDirectory::salary_payment_months` for the employee's window, before the transaction (E5-4). The answer is `paid: BTreeSet<Month>` of reference months, carried by `LedgerCommand::Reconcile` and `LedgerCommand::Job`.
- `decide` (`schedule`) leaves out a planned month with no ledger row whose `reference_month` is in `paid`. It writes no row and no event; the calendar window moves on by itself, and the month is re-checked on every run. `LedgerEffects.skipped_paid` counts them; the run record `staff.salary_launch_run` carries `skipped_paid`. It counts the same month on every run while it stays in the window, so read it as "skips this run", not "months skipped".
- A `rejected` row whose reference month is in `paid` is not asked again, by the daily job or by a terms change: it stays `rejected` (no write, no event), counts in `skipped_paid`, and is re-checked on each decision, so a manual payment canceled later frees it (ADR 0015 Delta A.3). A request stuck in `requested` for a day is still re-sent: `paid` cannot tell finance's own registered payment from a manual one (accepted until S1b).
- The guard keys on the reference month: a salary due in December refers to November, so a manual `Salário` of reference November blocks the December launch, not January's.
- Only a registered `Salário` counts, of any origin; canceled payments and other kinds (Adiantamento, Diária) do not. A manual payment canceled later frees the month, and the next run launches it while it is still inside the window. Another company's payment never counts (the port is scoped by company).
- A month the ledger already holds is never touched: `schedule` skips held months before it looks at `paid`, so an automatic launch (also a registered `Salário` in finance) is neither skipped, withdrawn nor re-decided. The port does not need to tell the two origins apart.
- The preview applies the same set. The first-set rule of AC-26 (`starts_month`) is unchanged.
- Accepted race (class of employee-pay AC-14): a manual payment committed between the port read and finance's registration of the launch gives two payments; the clerk cancels one. A manual payment registered after an automatic launch exists is not handled here (AC-35 is open).

## Which months are launched

All of it in `enterprise/value_objects/salary.rs`, one place, so the PO can still adjust it:

- `reference_month_for(due_month)`: **the month before the due month** (user's answer to U-2, 2026-11-05: the salary due on 07/11/2026 is October's).
- `salary_window`: from the later of the starts month and the month after the admission month, up to the next month (two open launches, Q1); at the hire, when the first due month is already the next month, also the month after it. A termination keeps up to `last_due_month(terminated_on)`, the month after the termination month (it pays it); later months are withdrawn (Q-E2). A current month already overdue is launched as due on its date, unless it was informed as already paid when the salary was first set (see Informed as paid). *Rule derived by Maestro from the U-2 answer; the PO confirms.*
- **The admission month is proportional (FOL F2, user 2026-12-29).** It pays the salary times the calendar days from the admission to the month's end, over the days of the month, half up to the cent, at least one cent (admitted on 20/11 with R$ 3.000,00: 11 of 30 days, R$ 1.100,00). It applies to `Registrado` and `PJ`. The days are kept on the row (`salary_launches.worked_days`), so a raise changes the month in proportion, and a corrected admission recounts the launched months with no settlement (409 `salary_launch_pending` while one is still being launched). The new days wait in `pending_worked_days` and become `worked_days` only when finance accepts the amount; refused (the month has a settlement), the month keeps its days and its amount, and a later save asks again. A row launched before this rule has `worked_days` `NULL` and keeps its full amount. `worked_days` in the launches and in the preview is `null` on a full month. *The base, days of the month or 30, is the accountant's to confirm.*
- The termination month is launched in full, without proration (Erratum 4, E4-2, user answer 2a), unless it is also the admission month: then only the days between the two dates count (admitted on the 20th, terminated on the 22nd: 3 days), and a termination set, moved or undone in it recounts the month. To pay less, a member edits the amount of the unpaid month (see Editing the amount of one month).
- Examples: salary set in November for an employee admitted in 2024 → due November (October's) on 07/11 and December (November's) on 05/12; a hire admitted in November → due December and January; terminated on 31/10 → November kept, December withdrawn.
- Due date: the 5th business day of the due month, Monday to Saturday, without national holidays (`shared_kernel::calendar`, Q4, Q-E5), or the PJ's day.

## Launch on settlement (#74 S2, AC-37 to AC-42)

`ScheduledSalarySettled { company_id, launch_id, employee_payment_id, title_id, settled_on }` (finance publishes it when a commit leaves a scheduled salary payable fully settled). `staff.ScheduledSalarySettled` (`LaunchOnSettlementUseCase`, `System`):

1. A removed company (`CompanyDirectory::find` is `None`) gets no scheduled work: acknowledged, no write, no inbox entry. A launch unknown in the company (purged) is acknowledged too.
2. The port `salary_payment_months` is read before the transaction for the reference months of the two candidates (S + 1, S + 2) within the cap (E5-4).
3. `LedgerCommand::Settled { launch_id, today, paid }` runs `decide` under the usual lock order (employee row, then the ledger rows `FOR UPDATE`). For S, the settled launch's due month, each month N in S + 1, S + 2 is launched, as `requested` with `EmployeeSalaryLaunchRequested`, only when: `N <= C + 2` (C is Brasília's current month, the P2 cap); `N <= last_due_month(terminated_on)` when terminated; `N >= first_due_month`; the employee is not removed and has terms; no live row holds N; and `reference_month_for(N)` is not paid by hand (the S1 guard, a skipped month leaves no row and counts as present).
4. Audit `staff.employee.salary_launch_settled` (`settled_due_month`, `launched_due_months`), only when a month was launched.

The effect is an ensure: a redelivery (the inbox), a re-settlement after an estorno, or a settlement of a later month inserts nothing twice, and a reversal withdraws nothing (AC-41). Partial settlements, cancellations and manual payments publish no event, so they launch nothing early (AC-38). The daily job stays the floor (AC-40): it launches C and C + 1 whether anything is paid, and skips a removed company, the resend of stuck requests and the retry of rejected ones included. A company whose read fails is counted `failed` and the run goes on.

**The job ensures too (AC-42, ADR 0015 Delta A.4).** Per employee, before the transaction, the job reads his `launched` rows (`SalaryLedgerRepository::launched`) and asks `FinanceDirectory::salary_payments` for them; a due month whose payment is `registered` and whose payable is `settled` goes in `LedgerCommand::Job.settled`. After `schedule`, `decide` runs the same `ensure_after` as the `Settled` event for each of those months, so a month settled before the update, or a lost or late event, is healed on every run (the first one a minute after startup). It is idempotent, a partial, reverted (`open`), removed or canceled payable launches nothing, and the references of candidates past the window (C + 2) are added to the manual-payment read. The job reads only `launched` rows from the current month on (an older settled month cannot produce a candidate), and each candidate beyond the window that is skipped for a manual payment counts once in `skipped_paid`. The paid read covers the window widened to C + 2, within the termination bound (Delta A.5), so a rejected C + 2 row paid by hand is not asked again on a terms change. The ensure writes the audit `staff.employee.salary_launch_settled` as the event does. The run record carries `ensured_on_settlement`; `launched` includes those months. Cost: one ledger read and one finance read more per salaried employee per daily run.

## Stopping and resuming the launches (FOL F7, user 2026-12-29)

`POST /employees/{id}/salary-launches/stop` with `month` (the reference month, `yyyy-mm`), `only_this_month` and `reason`, and `POST .../resume` with `month`, by who may edit a month's amount. The stopped months are in `staff.salary_stops`: `first_month` to `last_month`, or on until resumed when `last_month` is null.

- **Stop** (`LedgerCommand::Stop`): one month, or from it on. The launched months it covers with no payment are withdrawn as on a termination (reason `stopped`, `cancel_reason` `stopped`); one with any payment stays, and finance refuses the cancellation of one paid meanwhile (`kept`). The employee stays active, with access and time clock. 422 `salary_not_set` without a salary, `salary_already_stopped` when the month is already covered.
- **While stopped** nothing launches those months: `schedule` (job, raise, any reconcile), the ensure after a settlement and the retry of refused months all skip them, and the preview doesn't show them. The question about previous months ignores them.
- **Resume** (`LedgerCommand::Resume`): from `month` on nothing is stopped, single months included; the stopped months before it are never launched. The missing months of the window are launched at once; one finance is still canceling is launched by the next daily job. 422 `salary_not_stopped` when no month from it on is stopped.
- Audit `staff.employee.salary_stop` (months, the canceled ones, and the reason, personal) and `staff.employee.salary_resume`, both with `read_permission` `employee_payment:read`.
- The stops go with the salary terms on a purge, and are exported in `funcionarios/salarios_parados.csv`.

## Editing the amount of one month (FOL F2, user 2026-12-29)

`PUT /employees/{id}/salary-launches/{launch_id}/amount` with `amount` and `reason` (`EditSalaryLaunchAmountUseCase`, `LedgerCommand::EditAmount`), by a member with `employee:read`, `employee_payment:read` and `employee_payment:create`:

- Any `launched` month whose payable has no settlement, the last one of a terminated employee included. With a settlement, 422 `salary_launch_settled`; canceled or never launched, 422 `salary_launch_not_editable`; still being launched, or with a change waiting for finance, 409 `salary_launch_pending`.
- Finance gets the same `EmployeeSalaryLaunchAmountChanged` a raise sends, and answers the same way: the new amount is `pending_amount` until then, and finance checks the settlement again.
- `salary_launches.scheduled_amount` keeps what the salary gives for the month; `NULL` when the amount wasn't edited. A raise or a corrected admission updates it and leaves the amount, so the list shows the difference. Editing back to it ends the edit. An edited month that already has a payment, partial included, keeps its days and its `scheduled_amount` when the admission or the termination changes.
- Audit `staff.employee.salary_launch_edit`: both amounts and the reason, all personal, `read_permission` `employee_payment:read`.

## The ledger (`staff.salary_launches`)

One row per launched month, `id` = the `launch_id` finance keeps as its `origin_id`. Unique among rows not `withdrawn`: `(company_id, employee_id, due_month)`, so a month is launched once (AC-22) and comes back only after the system withdrew it.

| Status | Means | API |
|---|---|---|
| `requested` | asked to finance, no answer yet (`withdrawal_requested_at` set: a withdrawal waits for the answer) | `pending` |
| `launched` | finance registered the payment and payable | `launched` |
| `rejected` | finance refused (`rejection_code`: `partner_not_employee`, `not_found`, `category_kind_mismatch`, `invalid`, `period_closed`: it enters by itself after the reopen, `salary_deductions_exceed`: the repeating deductions pass the salary), or it was not asked because of another record of the person (`waiting_cancellation`, `another_salary_paid`, `other_record_salary`) | `failed` |
| `withdrawing` | asked finance to cancel; stays here with `rejection_code = period_closed` while the reference month is closed in finance; back to `launched`, with its amount, when the termination or the stop is undone during that wait | `canceling` (`failure_code: period_closed` during that wait, "Aguardando reabrir o mês") |
| `withdrawn` | canceled, or never launched | `canceled` |
| `kept` | finance refused the cancellation (the payable has settlements, AC-16) | `kept` |

The decisions are the pure domain service `enterprise/services/salary_ledger.rs::decide`; the repositories call it on the locked state and write what it returns. Every row write bumps `version`.

| Trigger | What happens |
|---|---|
| register, update, terminate (`Reconcile`) | withdraw the months after `last_due_month`; keep a `requested` month, or a `withdrawing` one held by a closed month, a termination undone brings back; on a terms change ask again the `rejected` months with the new terms; launch the missing months of the window |
| remove (`Remove`) | withdraw every month (reason `removed`) |
| another record of the person (same partner) holds the reference month | the month is written without asking finance: `rejected` with `waiting_cancellation` while that record's cancellation has no confirmation (`withdrawing`, or `requested` with a withdrawal waiting; a refusal with `period_closed` is no answer), with `another_salary_paid` when it is `kept`, or with `other_record_salary` when it is `launched` and finance still has a salary of the month (a rehire in the month of the dismissal, whose salary is not withdrawn, open or paid). Every answer about one record runs `AskWaiting` on the person's others: confirmed, the month is asked; kept, it is never asked. The daily job does the same for an answer that was missed. The screen shows "Aguardando" with the reason |
| daily job (`Job`) | send again the withdrawals of `withdrawing` months without an answer for 12 hours; re-send the `requested` months stuck 24 hours (same launch, `attempts + 1`, E1-L4) of **every** employee, removed or long terminated included, so a waiting withdrawal always ends; ask again, while the employee has terms, the `rejected` months last asked 12 hours ago inside the schedule (the month that pays the termination month included, after the month turn too); ask again, for every employee, what a closed month refused: the withdrawal of a `withdrawing` row, or the pending new amount of a `launched` one with its same `change_id` (`rejection_code = period_closed`, `SalaryLaunch::is_held`), so both enter by themselves after the reopen; launch the missing months |
| `ScheduledSalaryRegistered` | `requested` → `launched` (audit `staff.employee.salary_launch`), or `withdrawing` and `EmployeeSalaryLaunchWithdrawn` when a withdrawal waited |
| `ScheduledSalaryRejected` | `requested` → `rejected`, or `withdrawn` when a withdrawal waited; ignored when answered before the row was last asked (a late copy of an earlier attempt, CR L1). `another_salary_paid` stays `rejected`, shown as failed with its message; the job asks again, so it is launched if that payment is reversed. `other_record_salary` (two records asked for the same month, e.g. both refused by a closed month, or a rehire before finance answered about the old record) stays `rejected` and is asked again when the other salary is canceled |
| `ScheduledSalaryRejected` with `code = paid_by_hand` | `requested` → `withdrawn` for good, `withdrawal_requested_at` cleared (finance found a registered manual Salário of the month); the job never retries it, and S1's guard keeps the month skipped while that payment stays registered |
| `ScheduledSalaryReplacedByManual` | `launched`, `withdrawing`, `kept` or `requested` → `withdrawn`, `withdrawal_requested_at` cleared; audit `reason: replaced_by_manual` (S1b, AC-35) |
| `ScheduledSalaryCanceled` / `CancelRefused` | `withdrawing` → `withdrawn` / `kept` (audit `staff.employee.salary_launch_cancel`); refused with `period_closed` it stays `withdrawing`, audited once, and the daily job asks again. A `Canceled` that reaches a `launched` row (undone while finance was taking the withdrawal) still ends it `withdrawn`, and the next daily job launches the month again. A new amount refused with `period_closed` stays pending the same way; a new edit or raise replaces it |

`cancel_reason` of the launches list is derived, not stored (Delta A.2): `terminated`/`removed` while `withdrawal_requested_at` is set (`stopped` when the row's `stopped` is true); `replaced_by_manual` for a `withdrawn` row with none, which only the two S1b transitions above produce (a unit test pins it); the manual payment id is not exposed. A pending S3 amount change on the row is cleared too once S3 exists.

Invariant (Erratum 2, E2-3): `staff` never enqueues `EmployeeSalaryLaunchWithdrawn` for a launch whose `ScheduledSalaryRegistered` it hasn't applied; a re-send of a `requested` month is always a `Requested`. A payment that already exists, canceled by a clerk or not, is answered `Registered` (E2-1): the month is `launched` and the list shows `payment_status: canceled`; it is never launched again.

Withdrawing: `launched` → `withdrawing` and the event; `requested` → stays, `withdrawal_requested_at` set (the answer decides, so a withdrawal never reaches finance before its payment); `rejected` → `withdrawn`. A month withdrawn after a termination that is then undone is launched again by the next job run.

**Clock skew (CR D1-I1).** "Today" is the server's clock in Brasília. A server whose clock is off around a month turn launches the new month one run early or late. Nothing is doubled, because the key is `due_month`, and a month missed by a late run is launched by the next daily run, since the job fills the whole window each time.

## Concurrency (Erratum 1, E1-M1)

One lock order for everyone: the employee row, then his ledger rows `FOR UPDATE`, then `decide`. The company purge locks all the company's employee rows first, `PartnerPurged` each of the partner's employees.

- Use cases (register, update, terminate, remove): the employee `INSERT`/`UPDATE` with the version read takes the row; ledger rows are written without an optimistic check (the row is held), so a racing answer never makes the user's request fail.
- The job and finance's answers lock the employee with `FOR NO KEY UPDATE` and **without** the `deleted_at` filter (a removed employee still receives his cancellations, N1). A launch, or its employee, missing in the event's company (purged, or another company) is acknowledged with no write. A versioned row update that hits 0 rows is an error, and the outbox redelivers.
- An insert of a month uses `ON CONFLICT (company_id, employee_id, due_month) WHERE status <> 'withdrawn' DO NOTHING RETURNING id`; under the lock a conflict is an error, never a skip.

## Purge (E1-M2)

`purge` answers 422 `employee_has_salary_launches` ("Remova o funcionário antes: isso cancela os salários lançados ainda não pagos.") while a month is `requested`, `launched` or `withdrawing`; the repository re-checks under the employee's lock (409 `conflict`). Then it deletes the ledger and the terms before the employee; the purge record has `after.salary_launches`. Finance keeps its payments and payables.

## Permissions (Decision 7, amendment `f6ce8bba`, user 2026-11-05)

Checked only in `application/usecases/salary/access.rs` (`staff` checks `finance`'s permissions there and nowhere else; `FINANCE_PERMISSIONS` is exported for `app`'s catalog test):

| Action | Needs |
|---|---|
| register a `Registrado` or `PJ`; any salary field on update | `employee_payment:read` + `employee_payment:create` (owner passes) |
| on an employee with a salary: undo a termination or move it later (`PATCH`, or `POST /terminate` on an existing termination), or change `admitted_on` (`PATCH`), which launch months again (Sec L-1) | `employee_payment:read` + `employee_payment:create` |
| see the salary fields, `launched_months`, `canceled_months` | `employee_payment:read`; without it they are `null` |
| `GET /employees/{id}/salary-launches` | `employee:read` + `employee_payment:read` |
| `PUT /employees/{id}/salary-launches/{launch_id}/amount`, `POST /employees/{id}/salary-launches/stop`, `POST /employees/{id}/salary-launches/resume` | `employee:read` + `employee_payment:read` + `employee_payment:create` |
| `GET /employees/salary-preview` | `employee:create` or `employee:update`, + `employee_payment:read`; with `employee_id` also `employee:read` (Sec L-2) |
| terminate (a first termination, or moved earlier), remove | unchanged: stopping payables needs no finance permission |

A 403 for a missing `employee_payment:*` carries `"reason": "salary_permission"` in the error object (`infra/http/error.rs`), so the screen tells it apart from any other `forbidden`.

## Routes

| Route | Answers |
|---|---|
| `POST /employees` | `salary`, `pay_day`, `salary_category_id` in the body; `data.launched_months` |
| `PATCH /employees/{id}` | the same fields; `data.launched_months` (months this change requested) |
| `POST /employees/{id}/terminate`, `DELETE /employees/{id}` | `data.canceled_months` (due months whose withdrawal started) |
| `GET /employees/salary-preview?kind&pay_day&admitted_on&employee_id&partner_id` | `today`, the months (`due_month`, `reference_month`, `due_on`, `overdue`) the schedule would launch, `already_in_finance` (the reference months left out because finance has a salary of the person in them, which the register form says are not launched), and `paid_reference_month` (the salary finance already paid, E4-1; `partner_id` on register, the employee's partner with `employee_id`), and `previous_month` (see Informed as paid; `previous_month_paid` in the query is the answer); nothing saved |
| `GET /employees/{id}/salary-launches` | the ledger, newest due month first, with finance's payment and payable (`FinanceDirectory::salary_payments`, one call per page) `failure_message` for a refused month, and `stops`, the stopped months |

The employee's answers carry `salary`, `pay_day`, `salary_due_rule`, `salary_category_id`, `salary_category_name`, `salary_starts_month`, `salary_informed_paid_month`.

### Informed as paid (FOL F2b, user 2026-12-29, FOL-57)

Setting a salary for the first time on someone admitted before `C`, when `reference_month_for(C)` is past its due date (due before today) and `finance` has no `Salário` payment for it:

- `previous_month_paid` absent: 422 `previous_month_unanswered`, and nothing is written. The default is the form's, never the API's.
- `true` (the form's default): nothing is launched for that month, the schedule starts at `C + 1`, and the month is kept in `employee_salaries.informed_paid_month` (`salary_informed_paid_month` in the answer). No payable is created and no account changes.
- `false`: the month is launched as due on its date and shows overdue.
- `GET /employees/salary-preview` answers `previous_month` (`since_reference_month`, `reference_month`, `due_on`) when there is something to ask, whatever the answer sent, so the form says it before saving. In every other case the field is ignored.
- **Admission moved back.** On an employee with a salary, an earlier `admitted_on` asks the same about the months it opens: past due, before his old first month, not in the ledger, and with no payment in `finance`. The months launched never go before the starts month. With more than one, a single answer covers them all: `true` moves the start past the last one and keeps that one as informed; `false` launches them as overdue. The preview with `employee_id` and the new date answers the same `previous_month`.
- Any other change of the salary keeps the start and the month informed, and existing payables are never touched.

## Audit (Decision 11)

- `staff.employee.salary_set`: before and after of the terms; personal `/amount`, `/pay_day`; `read_permission` `employee_payment:read`. The register and update records never carry the salary. At a first set, or an admission moved back, that asked about previous months, `after` also has `previous_month_since`, `previous_month` (`yyyy-mm`), and `previous_month_paid`.
- `staff.employee.salary_launch` (on `ScheduledSalaryRegistered`): due and reference month, `launch_id`, payment and title ids, amount; personal `/amount`; `read_permission` `employee_payment:read` (AC-27).
- `staff.employee.salary_launch_cancel`: the withdrawal's outcome (`withdrawn` or `kept`, with the finance `code`), or a replacement by a manual payment (`withdrawn`, with `reason: replaced_by_manual`), with `read_permission`.
- `staff.salary_launch_run`: one per job run, counts only.

All with the employee's partner (and linked user) in `subject_ids`; the actor is `System` for the job and the answers.
