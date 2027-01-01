# staff: integration

## Concurrency

- `Employee` and `TimePunch` have a `version` (see Concurrency in `backend/docs/database.md`).
- The salary ledger: the employee row, then his ledger rows `FOR UPDATE`, then the decision, for every writer (use cases, the job, finance's answers); see Concurrency in `docs/salary.md`.
- Adding, changing, or disregarding a punch, closing or reopening a month, and setting or removing a work schedule or an absence lock the employee's row (`FOR UPDATE`) first, so a closing never races an adjustment of the same month. An own punch locks it too, so two taps at once are written one after the other.
- The order of a punch and a closing (see A closed month never changes in `docs/time-clock.md`) is decided under that lock. An own punch takes its time after reading the closed months, and re-checks them under the lock: a month closed meanwhile answers 409 `conflict`, and the employee punches again. A closing takes the count and the versions of the employee's punches, and his schedules and absences, before it reads the sheet and compares them under the lock: if any was recorded or changed meanwhile, whatever its time, it answers 409 `conflict`, and the manager closes again.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `find(company_id, ids)`: the `name`, `document`, and `types` of the partners that exist and aren't removed; `phone(company_id, id)`: the main phone of one, to compare with the invited one | `party::find_partners`, `party::find_partner_details`, and `party::find_partners_for_print` |
| `MembershipDirectory` | `is_member(company_id, user_id)`; `members(company_id, user_ids)`: each linked account's phone, whether it is an owner, and the Brasília day its current membership began, for the members among them; `account_with_phone(phone)`: the confirmed account that proved the phone, member or not, for the invitation to the time clock; `user_names(user_ids)`: the names of the users who adjusted, closed, or reopened (users not removed, members or not) | `party::find_membership`, `party::find_member_contacts`, `party::find_user_by_contact`, and `party::find_user_contacts` |
| `CompanyDirectory` | `find(company_id)`: the company's `name` and `document`, for the sheet's header | `party::find_companies` |
| `CostCenterDirectory` | `exists(company_id, cost_center_id)`: whether the company has that payroll cost center, not removed (a sector set on an employee) |
| `FinanceDirectory` | `categories(company_id, ids)`: `name`, `kind` (`Expense`/`Income`) of the categories not removed; `salary_payments(company_id, launch_ids)`: per launch, the payment and payable finance holds; `salary_payment_months(company_id, partner_ids, months)`: the (partner, month) pairs with a registered `Salário` payment of any origin (Erratum 4) | `finance::find_categories`, `finance::find_scheduled_salary_payment_states` and `finance::find_salary_payment_months` (`app`'s `FinanceSalaryDirectory`, wired through `router_with_finance`) |

Internal, not implemented by `app`: the `Clock` trait (also the salary's "today") (`application/ports/clock.rs`), the server's time of an own punch. The router builds its system implementation (`infra/clock.rs`); tests use a fixed one.

## Gateways

Second slice only (`docs/face-check.md`): the shared `FileStorage` (`crates/shared_kernel/docs/file-storage.md`, feature `storage`) and `FaceVerification`.

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company(company_id)` | The company's files for its data export, in `funcionarios/`. `funcionarios.csv`: id, partner id, kind (`Registrado` or `Diarista`), function, admission, termination, linked user id, notes, created at, removed at; the name and CPF are in `companhia/parceiros.csv`, joined by the partner id. `marcacoes_de_ponto.csv`: id, employee id, date and time with seconds, origin (`Funcionário` or `Gestor`), disregarded (`Sim`/`Não`), created at, and, appended, the role the employee picked, whether it was accepted, checked by, checked at, reason; with the second slice, the check's status, cause, and review. `ajustes_de_ponto.csv`: id, punch id, kind (`Inclusão`, `Alteração`, `Desconsiderada`), before, after, reason, user id, at. `meses_fechados.csv`: id, employee id, month (`mm/aaaa`), signed on, closed by, closed at, reopened at, reopened by, reason. `funcionarios.csv` also has (appended) salary, pay day, salary category id, the month informed as paid (`mm/aaaa`), and whether he appears on the day view without a punch (`Sim`/`Não`, blank when no one chose), and the cost center id of his sector, and the kind `PJ`. `salarios_lancados.csv`: id, employee id, due month and reference month (`mm/aaaa`, both, N2), amount, due date, category id, status in words (`Pendente`, `Lançado`, `Falhou`, `Cancelando`, `Cancelado`, `Mantido (pago)`), payment id, title id, created at. `horarios_previstos.csv`: employee id, first day, the hours of each weekday (`8h00`), saved by and at, removed by and at. `ausencias.csv`: id, employee id, kind (`Férias`, `Folga`, `Falta justificada`, `Falta`), first and last day, registered by and at, removed by and at; the removed ones are in both. With the second slice, `consentimentos.csv`: id, employee id, given on, recorded by, revoked on. Never a photo. Removed employees are included with the date they were removed. The format is that of `crates/data_export/docs/contents-and-format.md`, read in one `REPEATABLE READ` transaction; it reads a removed company. Only stored data, no computed hours | `data_export`, through its `CompanyDataSource` port |
| `find_payroll_employees(company_id, ids)` | the employees not removed, or those of `ids` with the removed ones: partner, kind, function, admission, termination and `cost_center_id` (his sector) | `app`, for `payroll`'s `EmployeeDirectory` |
| `count_employees_with_cost_center(company_id, cost_center_id)` | how many employees have that sector, not removed and whose work hasn't ended (Brasília's day) | `app`, for `payroll`, which refuses to remove a sector in use |
| `find_employee_partner_ids(company_id)` | the partner ids of every employee record of the company, terminated and removed ones included | `app`, for the MCP server's employee filter (`GET /assistant/employees`) |
| `find_employee_salary_flags(company_id, ids)` | the ids among `ids` of employees of the company that have salary terms | `app`, for the assistant gate (it refuses update, terminate and remove on them; ADR 0015, Erratum 3) |
| `is_employee_linked(company_id, employee_id, user_id, today)` | whether the employee is linked to that account, not removed, and not terminated before `today` | `party`, through its `EmployeeDirectory` port, before adding the released person as a member |
| `will_launch_salary(company_id, partner_id, month)` | whether the salary of that reference month is launched by itself for this partner: an employee not removed, with salary terms, from the first due month to the last one of a termination, and a month not stopped. A Salário typed by hand isn't seen here: `finance` knows it | `app`, for `finance`'s `SalaryLaunchDirectory` |
| `salary_to_launch(company_id, partner_id, month)` | the same salary as the ledger would ask it now (the amount in force for that month, by the days worked, its due date and category); `None` also when the month was launched already, even if canceled in `finance` since. A refused one may still be asked again, so it is answered | `app`, for `finance`'s `SalaryLaunchDirectory` |
| `find_employee_people(company_id, partners, today)` | `partners` is `All` or `Only(ids)`. One `EmployeePerson` per partner with an employee record in the company, removed and terminated ones included, ordered by partner id: `partner_id`, `current` (a current record on `today`, see Employee in `docs/employees.md`), and `user_id`, the account linked to that current record (`None` without a current record, whatever older or future records hold). Ids of another company or without a record are left out. Never the name, CPF, phone, function, or dates (ADR 0021, Decision 3 and Delta 2 M2) | `app`, for `tasks`' `EmployeeDirectory` (ADR 0021): current employees, people by partner, and partners of users. The caller validates every `employee` reference through it, never trusting an id from a request |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `EmployeeSalaryLaunchRequested` | a month is launched or asked again (register, update, terminate undone, the job) | `company_id`, `launch_id`, `partner_id`, `reference_month`, `amount`, `due_on`, `category_id` | `finance` |
| `EmployeeSalaryLaunchWithdrawn` | a launched month is withdrawn (terminate, remove, a stop, or a registration that arrives after the withdrawal was asked) | `company_id`, `launch_id`, `reason` (`terminated`/`removed`/`stopped`) | `finance` |
| `EmployeeTerminated` | when a termination takes effect (see Terminating in `docs/employees.md`): in the transaction of the write that sets a `terminated_on` already in effect, otherwise by the daily job | `company_id`, `employee_id`, `user_id: Option<Uuid>` (`None` without an account), `terminated_on` | `party` (removes the membership, never an owner's) |
| `TimeClockReleased` | a manager releases the account of an invited employee, in the transaction that links it (see `docs/time-clock-invitation.md`) | `company_id`, `employee_id`, `user_id` | `party` (adds the member without permissions; someone who is already a member stays as he is) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `ScheduledSalaryRegistered`, `ScheduledSalaryRejected`, `ScheduledSalaryCanceled`, `ScheduledSalaryCancelRefused` | `finance` | the answers about a launch, as `System` in the event's company (`docs/salary.md`); a launch missing in that company is acknowledged with no write |
| `ScheduledSalarySettled` | `finance` | a launched month was settled in full (#74 S2): `staff.ScheduledSalarySettled` ensures the next two due months within the cap of the current month + 2 (`docs/salary.md`, "Launch on settlement"). A removed company, or a launch missing in the company, is acknowledged with no write and no inbox entry for the removed company |
| `ScheduledSalaryReplacedByManual` | `finance` | the clerk registered a manual Salário of a launch's month and finance canceled the unsettled launch (#74 S1b, AC-35): `staff.ScheduledSalaryReplacedByManual` makes the row `withdrawn` (from `launched`, `withdrawing`, `kept` or `requested`), supersedes a pending termination, audits `staff.employee.salary_launch_cancel` with `reason: replaced_by_manual`. A removed company, or a launch missing in it, is acknowledged with no write |
| `CompanyPurged` | `party` | deletes all of the company's employees, invitations to the time clock, work schedules, absences, punches, adjustments, closings, idempotency keys, salary ledger and terms, and, with the second slice, consents and photos (`delete_prefix("staff/<company_id>/")` first, then the rows; the data went to its export first, photos excepted); one `ActionPerformed` (`staff.company_purged`) with counts |
| `PartnerPurged` | `party` | for each employee of that partner, under his row's lock: withdraws his live salary launches as a removal does, deletes his invitation to the time clock and his salary terms (nothing more is launched; the ledger stays as history, as finance keeps the titles), deletes his removed schedules and absences, clears `job_title` (to an empty text) and `notes`, keeps the dates, punches, closings, and the schedules and absences in force (labor records are usually kept for years); with the second slice, deletes his reference photo and pending photos; one `ActionPerformed` (`staff.partner_purged`) with counts |

## Jobs

**Salary launcher** (`staff::launch_salaries(pool, request_id)`, `LaunchSalariesUseCase`, `System`): `app` runs it daily at 00:05 Brasília and once, 1 minute after startup, under its advisory lock (S4). Companies from `staff.employee_salaries` and from months `requested` or `rejected`; per employee with a salary, not removed, not terminated before the previous month, and per employee with a month `requested` or `rejected` (removed or long terminated included), one transaction (see `docs/salary.md`); one employee's or one company's failure is logged, counted in `failed`, and doesn't stop the run, but the run then ends as failed and `app` tries it again (Failures in `app/docs/jobs.md`): a new attempt repeats no request already made, and records only its own `ActionPerformed` `staff.salary_launch_run` with counts, one per run.

**Invitations to the time clock** (`staff::clear_time_clock_invitations(pool, request_id)`, `ClearInvitationsUseCase`, `System`): `app` runs it daily, and one minute after startup. It deletes the invitations older than 30 days and those of an employee linked, terminated, or removed.

**Terminations** (`staff::publish_terminations(pool, companies, request_id)`, `PublishTerminationsUseCase`, `System`): `app` runs it daily at 00:05 Brasília and once, 1 minute after startup, under its advisory lock (#88). For each employee not removed whose `terminated_on` is before Brasília's today and whose `termination_published_at` is empty, and whose account isn't linked to another record, not removed and not ended, that keeps the access (see Rehired with the same account in `docs/employees.md`; while there is one, the termination is neither marked nor published), one transaction marks the row and publishes `EmployeeTerminated`; its first run covers the terminations from before the release. The `UPDATE` that marks takes the row's lock and checks again, so two runs, or a run and a `terminate`, publish once. The mark doesn't change the `version`, and only a changed or undone `terminated_on` clears it. A removed company is skipped, a failure to read one company or to publish one employee is counted, logged, and doesn't stop the run, which then ends as failed and is tried again by `app` (Failures in `app/docs/jobs.md`), and each run records one `ActionPerformed` `staff.termination_run` with counts.

With the face check's slice, a daily job (`System`, run by `app`) deletes the reference photos of employees whose termination took effect; turns the `PendingReview` checks older than 30 days into `Unreviewed` and deletes their photos; retries the deletions that failed. Each run records one `ActionPerformed` with counts.

## Audit

Every record carries the employee's partner and linked user in `subject_ids`, so `PartnerPurged` and `UserPurged` anonymize them. Personal fields: `job_title`, `notes`, every `reason`, the last digits of the invited phone (`phone_ending`), a work schedule's first day and minutes and an absence's kind and days (records readable only with `time_punch:read`), and the salary's `amount` and `pay_day` (records readable only with `employee_payment:read`). Photos never go into a record.

## Tables

| Table | Description |
|---|---|
| `staff.employee_salaries`, `staff.salary_launches` | see `docs/salary.md` |
| `staff.time_clock_invitations` | the last invitation of each employee to the time clock; see `docs/time-clock-invitation.md`; deleted with the employee's row (`ON DELETE CASCADE`), so a version that doesn't know the table still purges; not exported |
| `staff.work_schedules`, `staff.absences` | the hours expected of each registered employee, and his vacation, days off and absences; see `docs/expected-hours.md`; deleted with the employee's row (`ON DELETE CASCADE`) |
| `staff.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
