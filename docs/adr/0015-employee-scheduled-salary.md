# ADR 0015: PJ employees and the scheduled salary (launcher, events, calendar, contract)

**Status:** proposed (2026-11-05, Software Architect; amended 2026-11-05 with the user's answers to Q-D1 and Q-D4; Erratum 1 2026-11-05 with the Database Architect's conditions; Erratum 2 2026-11-05 with rulings on S2 delta 1; Erratum 3 2026-11-05 on the assistant and salaries; Erratum 4 2026-11-05 with the user's answers 1a, 2a, 3a; Erratum 5 2026-11-05 on the audit migration review and S1 rulings, `inbox/reports/dba-review-adr-0015.md`, approved with conditions 0/3/8/6 on `f6ce8bba`), not built · **Spec:** [employees](../product/features/employees.md) "PJ kind and the scheduled salary" AC-17 to AC-27, [employee-pay](../product/features/employee-pay.md) AC-13 to AC-17 (branch `build/po-finance-employees` `9236cab3`) · **Design:** `frontend/docs/design/screens/staff/employee-salary.md` (`build/design-employees-salary` `9fba283e`, Q-D1 to Q-D4) · **User decisions:** `docs/delivery/decisions.md`, "2026-11-04 — Employees: PJ kind, scheduled salary, optional partner phone" (Q1 to Q4) and "2026-11-04 — Payables without a payee" · **Related:** [events and queries](../../backend/docs/events-and-queries.md), [database](../../backend/docs/database.md), [production data](../../backend/docs/production-data.md), [authorization](../../backend/docs/authorization.md), [gateways and audit](../../backend/docs/gateways-and-audit.md), [app jobs](../../backend/app/docs/jobs.md), [staff](../../backend/crates/staff/CLAUDE.md), [finance employee payments](../../backend/crates/finance/docs/employee-payments.md), [finance receiving capacity, business days](../../backend/crates/finance/docs/receiving-capacity.md)

## Context

- An employee of kind `Registrado` or the new `PJ` gets a fixed monthly salary. The system keeps the current and the next month launched as payables (`EmployeePayment` of kind `Salário` with its title), one more each month turn, until termination (user Q1). A current month whose due date already passed is launched anyway, overdue (Q2). CLT is due on the 5th business day of the month; PJ on a fixed day per employee (Q3). Business days are Monday to Saturday, without Sundays and national holidays (Q4).
- The employment (kind, admission, termination) lives in `staff`; the payment and its payable live in `finance`, which "doesn't read `staff`" and records payments as given.
- Boundary rules (`backend/CLAUDE.md`): no module touches another's tables; **ports only read; anything that changes another module's state goes through an event** (transactional outbox, at least once, unordered, inbox for idempotency). A synchronous "create payable" port from `staff` into `finance` is therefore not allowed, and this ADR does not introduce one.
- Only `finance` has a business-day function today (`payment_terms::add_business_days`): Monday to Friday, the **banks'** holidays (adds Carnival Monday/Tuesday and Corpus Christi). The salary rule is a different week and a different holiday list.
- Modules check only their own permissions (no module requires another module's `resource:action` today).
- The MCP catalog keeps every `/employees*` and `/employee-payments*` route out of the assistant's `read` and `partners_titles` scopes (`mcp/src/catalog.rs` test). In the `full` scope (ADR 0004) the employee reads are `full_read` and the employee writes are `write`, so they are reachable there. Finance's employee-payment writes stay `closed`. See Erratum 3 for the salary gate.
- Payables without a payee (#73, `build/be-payables-payee`) keep the payee on every system-generated payable: these titles keep the employee's partner. No change to the titles model.

## Decision 1: `staff` owns the salary terms and the launcher; `finance` executes launches it receives as events

- The salary terms (amount, PJ pay day, category) are employment data and live in `staff`. `staff` decides **which months** are launched, **with which amount, due date and category**, and keeps an idempotency ledger, `staff.salary_launches`, one row per (company, employee record, reference month).
- Writing a ledger row and enqueueing `EmployeeSalaryLaunchRequested` happen in the **same transaction** as the employee change that caused it (register, update, terminate undo) or as the job's run for that employee. So "the employee is saved but the launch was lost" cannot happen: the request is durable with the save (answers Q-D3 for the infrastructure part).
- `finance` subscribes and runs a new `RegisterScheduledSalaryUseCase` as `System` in the event's company: it validates as manual `register` does (partner of type `Employee`, an `Expense` category of the company not removed, amount), creates the `EmployeePayment` (kind `Salary`, `origin = scheduled_salary`, `origin_id = launch_id`, no `paid_from`) and its payable in one transaction, as today, and publishes `ScheduledSalaryRegistered` (with `employee_payment_id`, `title_id`) or, on a business refusal, `ScheduledSalaryRejected` (with the error `code`), in the same transaction as its inbox entry. Transient errors return `Err` and the outbox redelivers.
- `staff` subscribes to the answers and marks the ledger row `launched` (with the payment and title ids, then records the audit `staff.employee.salary_launch` with the payable id, AC-27) or `rejected` (with the code).
- Latency: the dispatcher wakes on `LISTEN outbox` (5 s fallback), so payables appear within seconds of the save. AC-19's "in the same operation" holds as "durably requested in the same transaction, visible in seconds"; the design already covers the gap ("Os meses ainda serão lançados. Isso leva alguns instantes.").

Rejected alternatives: (a) a synchronous write port from `staff` to `finance` (breaks "ports only read", couples transactions across schemas); (b) the launcher in `finance` with a copy of the terms (finance would need termination, kind and admission from `staff` through ports plus its own job, and the salary form saves through `staff`'s `/employees`, so the terms would travel by event anyway; two owners of one rule); (c) `finance` reading `staff` tables (forbidden).

## Decision 2: idempotency keys

> **Erratum 1 applies** (2026-11-05, DBA review): the staff key is `due_month`, not `reference_month` (E1-M3); the finance key is the SQL form `WHERE origin_id IS NOT NULL` (E1-L8).

| Layer | Key | Mechanism |
|---|---|---|
| `staff` ledger | `(company_id, employee_id, reference_month)` among rows whose `status <> 'withdrawn'` | partial unique index; the launcher inserts with `INSERT ... ON CONFLICT DO NOTHING ... RETURNING id`, and enqueues the event and the audit **only for rows actually inserted** |
| `finance` payment | `(company_id, origin_id)` where `origin = 'scheduled_salary'` | partial unique index on `finance.employee_payments`; plus the subscriber's inbox entry. A redelivered request whose payment already exists answers `ScheduledSalaryRegistered` again with the existing ids (no second payment) |
| events | event id | the kernel inbox of each subscriber |

- `employee_id` is `staff`'s employee **record** id (not the partner): a rehire is a new record and a new schedule. `finance` receives the partner id as its `employee_id` (its existing meaning).
- A month launched once is never launched again by the system, whatever happens to its payment afterwards: a clerk who cancels a launched payment (AC-6, AC-16) does not get it back from the job. Only a row the system itself withdrew (Decision 6) frees its key.

## Decision 3: which months are launched (the launcher's rule)

`SalarySchedule` is a pure function in `staff`'s `enterprise` layer, used by register, update, terminate, the preview and the job:

```
today            = Brasília's today
current          = month of today
window_end       = current + 1 month
first            = max(terms.starts_month, month(admitted_on))
last             = min(window_end, month(terminated_on))   (window_end when not terminated)
to_launch        = every month M in [first, last] without a ledger row of status <> 'withdrawn'
due_on(M)        = Registrado: 5th business day of M (Decision 5)
                   PJ: day pay_day of M, kept as is (Q-E1)
amount, category = the terms at the moment of the launch (Q-E3, replaced for the amount by #74 P3, see the questions table)
```

- `terms.starts_month` is the current month when the salary is first set (on register, or later on an existing employee, AC-26/Q-E7). It prevents backfilling an employee admitted in 2024 and closes gaps if the job did not run for a while (every month from `first` up to `window_end` is covered, so a downtime longer than a month never skips one).
- A current month whose due date already passed is launched with that date (Q2, AC-20): nothing in the rule skips it.
- Nothing is launched for a removed employee, a `Diarista`, or one without terms.
- The `reference_month` of the launch is `M` (the due month), as AC-19 literally says ("Salário 11/2026" due 07/11/2026). See Question U-2: `finance`'s manual rule says the reference month is the month **worked** (September's salary paid on 05/10 is September). This is isolated in one function (`reference_month_for(M)`).

## Decision 4: when the launcher runs (on create, daily job, retry)

| Trigger | What happens |
|---|---|
| `register` with terms | ledger rows for `to_launch` (normally current + next) in the register transaction |
| `update` that sets terms for the first time | same, in the update transaction |
| `update` that changes amount, pay day or category | nothing relaunched; only months not yet launched use the new terms (Q-E3); rows `rejected` are re-requested with the new terms (below) |
| `update` with `terminated_on: null`, or `terminate` with a later date | months now inside the window whose rows were `withdrawn` are launched again (new rows) |
| daily job | `staff`'s `LaunchSalariesUseCase` as `System`, run by `app` **daily at 00:05 Brasília** and once one minute after startup (catch-up), under the job's `pg_try_advisory_lock`; one transaction per employee; one `ActionPerformed` `staff.salary_launch_run` per run with counts |
| retry of a rejected launch | the job re-requests every `rejected` row of an employee still with terms, once per day (`attempts`, `last_requested_at`), with the current terms; also immediately on any terms update. The page shows the failure with the reason meanwhile (design 1.3 "Saved but launch failed") |
| transient failures in `finance` | outbox retries with backoff (10 attempts, then `failed_at`, `requeue-failed` by the operator); the row stays `requested` and the page shows "Os meses ainda serão lançados" |

Q-D3 answer: yes, retried. The save never loses a launch; business refusals (category removed, partner no longer `Funcionário` or removed) are retried daily and on every terms change, and shown on the page with their message.

## Decision 5: the business-day calendar lives in `shared_kernel`

- New pure module `shared_kernel::calendar` (no I/O, no tables, no screen): `easter_sunday(year)`, `national_holidays(year) -> BTreeSet<NaiveDate>`, `banking_holidays(year)` (national plus Carnival Monday and Tuesday and Corpus Christi, which `finance` uses today), `BusinessWeek::{MondayToSaturday, MondayToFriday}`, `is_business_day(date, week, holidays)`, and `nth_business_day(year, month, n, week, holidays)`.
- Salary: `nth_business_day(y, m, 5, MondayToSaturday, national_holidays)`.
- **Holiday source (Q-E5 confirmed):** the federal law list, computed per year: 01/01, 21/04, 01/05, 07/09, 02/11, 15/11, 25/12 (Lei 662/1949 with Lei 10.607/2002), 12/10 (Lei 6.802/1980), 20/11 (Lei 14.759/2023, national since 2024), plus Sexta-feira Santa (Easter − 2; a religious holiday under Lei 9.093/1995, observed nationwide; PO default). Carnival and Corpus Christi are *pontos facultativos*, not holidays, so they **count as business days** for the salary (unlike finance's banking calendar). State and city holidays don't count. A new federal holiday is a code change with a test.
- Tests come from the spec: November 2026 → 07/11 (01 Sunday, 02 Finados); December 2026 → 05/12; March 2025 → 06/03 (Carnival 03–04/03 counted as business days).
- `finance`'s `add_business_days` moves to `calendar` (banking set, Monday–Friday) as a follow-up with identical-output tests; not required for this feature.
- Rejected: a holiday table maintained per year (needs a screen or yearly work, nobody owns it); the calendar inside `staff` (a second Easter computation beside `finance`'s).

If the user answers Q-E5 otherwise: "also Carnival/Corpus Christi" → salary uses `banking_holidays` with `MondayToSaturday` (one argument); "state or city holidays" → needs the company's municipality and a maintained source: a new ADR.

## Decision 6: termination, removal, purge (Q-E2)

> **Erratum 1 applies** (2026-11-05, DBA review): the purge rule and its message are replaced by E1-M2.

- `terminate` (and an `update` that sets or moves `terminated_on` earlier) marks every ledger row of a month after the termination month as to be withdrawn, in the same transaction:
  - `launched` → `withdrawing`, and enqueues `EmployeeSalaryLaunchWithdrawn`;
  - `requested` (finance has not answered yet) → keeps `requested` with `withdrawal_requested_at`; when `ScheduledSalaryRegistered` arrives, the subscriber turns it into `withdrawing` and enqueues the withdrawal; when `ScheduledSalaryRejected` arrives, it becomes `withdrawn`. This handles out-of-order delivery without a withdrawal ever arriving before its payment;
  - `rejected` → `withdrawn` directly.
- `finance`'s `CancelScheduledSalaryUseCase` (`System`): payment already canceled → `ScheduledSalaryCanceled`; payable with settlements → **never canceled** (AC-16), `ScheduledSalaryCancelRefused` with `title_has_settlements`; otherwise cancels as `CancelEmployeePaymentUseCase` does (payment `Canceled`, payable removed) and publishes `ScheduledSalaryCanceled`. `staff` marks the row `withdrawn` or `kept`. The termination month and earlier are untouched.
- `remove` (registered by mistake) withdraws every row the same way. `purge` is refused while any row is `requested`, `launched` or `withdrawing`: 422 `employee_has_salary_launches` ("O funcionário tem salários lançados. Cancele-os ou desligue-o antes.").
- `PartnerPurged`: `staff` deletes the employee's salary terms (nothing more is launched; `finance` would refuse anyway) and keeps the ledger as history, as `finance` keeps titles. `CompanyPurged`: deletes terms and ledger with the rest of the module's data.

If the user answers Q-E2 otherwise: "keep the future payables" → terminate stops launching and withdraws nothing (drop the withdrawal path; the events remain unused); "cancel also the termination month" → the bound becomes `> month(terminated_on) − 1`. If Q-D4 ("Parar de lançar" without terminating) is answered yes → `PATCH` with `salary: null` deletes the terms and withdraws unpaid months after the current one with the same path (additive).

## Decision 7: permissions (Q-D1, decided by the user 2026-11-05)

User decision: registering a `Registrado` or `PJ` employee requires `finance`'s existing **`employee_payment:read`** ("ver pagamentos de funcionários"); without it a manager registers only kinds without a fixed salary (today only `Diarista`, design `900ed82c`). No new permission is introduced.

| Action | Needs (owner passes all) |
|---|---|
| register a `Diarista` | `employee:create` (unchanged) |
| register a `Registrado` or `PJ` (terms required, AC-18) | `employee:create` + `employee_payment:read` + `employee_payment:create` |
| set or change the terms on `update` (incl. AC-26 existing employees) | `employee:update` + `employee_payment:read` + `employee_payment:create` |
| see `salary`, `pay_day`, `salary_category_*`, `salary_starts_month`; preview; `GET /employees/{id}/salary-launches` | `employee:read` (or the usecase's own) + `employee_payment:read` |
| terminate, remove (which withdraw launches) | unchanged (`employee:update`, `employee:delete`): stopping payables must not be blocked by a finance permission; `finance` runs the cancellation as `System` |

- **Why `employee_payment:create` for writes:** setting terms makes the system register `EmployeePayment`s and their payables month after month, the exact effect of `finance`'s `register`, which needs `employee_payment:create`. Allowing it with `:read` alone would let a reader create payables indirectly. `:update` doesn't exist in `finance` (payments aren't updated), and `:delete` is cancellation. If the user meant `:read` alone to be enough, only the two write rows change (drop `:create`). Maestro to confirm with the user.
- **API rule:** `kind` `registered`/`contractor` without `employee_payment:read` or `employee_payment:create` answers 403 `forbidden`; with them, the terms are required (422 `invalid` on the missing field, AC-18). A `PATCH` with any salary field without them answers 403. Responses carry the salary fields as `null` to a caller without `employee_payment:read`.
- **Convention exception (accepted here):** `staff` checks permissions it doesn't export (`actor.require("employee_payment:read")`). The strings are `finance`'s; `staff` declares them as constants with a test that they are in `finance::PERMISSIONS` through `app`'s catalog test (S4), so a rename breaks the build. No module crate depends on `finance`.
- **Audit:** the `read_permission` of `staff.employee.salary_set` and `.salary_launch` is `employee_payment:read`.
- Note for the user: whoever has `title:read` already sees each salary as a payable with the employee as payee (decision of #37, "nothing hidden from them"); `employee_payment:read` protects the employee record, the schedule and the audit values, not the payables.

## Decision 8: preview of the first due dates (Q-D2: yes)

`GET /employees/salary-preview` computes, without saving, what `SalarySchedule` would launch now: months, due dates, overdue. Pure, no amount needed. Owner, `employee:create` or `employee:update`. The form calls it on kind, pay day or admission change (debounced). This keeps the holiday rule only in the backend (the design's requirement).

## Decision 9: data model and migration outline (additive only; Database Architect review)

> **Erratum 1 applies** (2026-11-05, DBA review): the SQL below is superseded by the migration outline in Erratum 1 (E1-M3, L1, L2, L6, L8). Implement from the erratum.

`staff` (new migration):

```sql
SET LOCAL lock_timeout = '5s';
ALTER TABLE staff.employees DROP CONSTRAINT employees_kind_check;   -- name as generated; widening only
ALTER TABLE staff.employees ADD CONSTRAINT employees_kind_check
  CHECK (kind IN ('registered', 'day_laborer', 'contractor'));

CREATE TABLE staff.employee_salaries (            -- 1:1 group, exists only with a salary
  employee_id   UUID PRIMARY KEY REFERENCES staff.employees (id),
  company_id    UUID NOT NULL,
  amount        BIGINT NOT NULL CHECK (amount > 0 AND amount <= 10000000000000),
  due_rule      TEXT NOT NULL CHECK (due_rule IN ('fifth_business_day', 'fixed_day')),
  pay_day       SMALLINT CHECK (pay_day BETWEEN 1 AND 28),
  category_id   UUID NOT NULL,                     -- finance category, checked through the port
  starts_month  DATE NOT NULL CHECK (starts_month = date_trunc('month', starts_month)::date),
  updated_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT employee_salaries_pay_day_check CHECK ((due_rule = 'fixed_day') = (pay_day IS NOT NULL))
);

CREATE TABLE staff.salary_launches (
  id                      UUID PRIMARY KEY,         -- the launch_id sent to finance
  company_id              UUID NOT NULL,
  employee_id             UUID NOT NULL REFERENCES staff.employees (id),
  reference_month         DATE NOT NULL CHECK (reference_month = date_trunc('month', reference_month)::date),
  amount                  BIGINT NOT NULL CHECK (amount > 0),
  due_on                  DATE NOT NULL,
  category_id             UUID NOT NULL,
  status                  TEXT NOT NULL CHECK (status IN ('requested', 'launched', 'rejected', 'withdrawing', 'withdrawn', 'kept')),
  rejection_code          TEXT,
  employee_payment_id     UUID,
  title_id                UUID,
  attempts                INT NOT NULL DEFAULT 1,
  last_requested_at       TIMESTAMPTZ NOT NULL,
  withdrawal_requested_at TIMESTAMPTZ,
  version                 BIGINT NOT NULL CHECK (version > 0),
  created_at              TIMESTAMPTZ NOT NULL,
  CONSTRAINT salary_launches_rejection_check CHECK ((status = 'rejected') = (rejection_code IS NOT NULL)),
  CONSTRAINT salary_launches_payment_check CHECK (status NOT IN ('launched', 'withdrawing', 'kept') OR employee_payment_id IS NOT NULL)
);
CREATE UNIQUE INDEX salary_launches_month_key
  ON staff.salary_launches (company_id, employee_id, reference_month) WHERE status <> 'withdrawn';
CREATE INDEX salary_launches_retry_idx ON staff.salary_launches (company_id, status) WHERE status IN ('requested', 'rejected');
```

`finance` (new migration):

```sql
SET LOCAL lock_timeout = '5s';
ALTER TABLE finance.employee_payments
  ADD COLUMN origin TEXT NOT NULL DEFAULT 'manual' CHECK (origin IN ('manual', 'scheduled_salary')),
  ADD COLUMN origin_id UUID;
ALTER TABLE finance.employee_payments ADD CONSTRAINT employee_payments_origin_check
  CHECK ((origin = 'manual') = (origin_id IS NULL));   -- every existing row is manual with NULL: holds; DO-block proof per production-data.md
CREATE UNIQUE INDEX employee_payments_origin_key
  ON finance.employee_payments (company_id, origin_id) WHERE origin_id IS NOT NULL;
```

- Existing rows: no `employee_salaries` row (nothing launched, AC-26), `origin = manual`. No data is moved or reinterpreted. The new `CHECK`s only constrain new columns/tables; the Database Architect confirms that `employee_payments_origin_check` needs no approval (it narrows nothing: all rows are `manual`/`NULL`), with the DO block proving it.
- `finance.employee_payments` is small; no `CONCURRENTLY` needed (DBA confirms).
- Salary change bumps `staff.employees.version` (the terms are part of the aggregate); the ledger has its own `version`.

## Decision 10: events (new, in `shared_kernel`, catalog updated)

| Event | Publisher → consumer | Payload |
|---|---|---|
| `EmployeeSalaryLaunchRequested` | `staff` → `finance` | `company_id`, `launch_id`, `partner_id`, `reference_month` (date, 1st of month), `amount` (cents), `due_on`, `category_id` |
| `EmployeeSalaryLaunchWithdrawn` | `staff` → `finance` | `company_id`, `launch_id`, `reason` (`terminated` or `removed`) |
| `ScheduledSalaryRegistered` | `finance` → `staff` | `company_id`, `launch_id`, `employee_payment_id`, `title_id` |
| `ScheduledSalaryRejected` | `finance` → `staff` | `company_id`, `launch_id`, `code` (`partner_not_employee`, `not_found`, `category_kind_mismatch`, `invalid`) |
| `ScheduledSalaryCanceled` | `finance` → `staff` | `company_id`, `launch_id` |
| `ScheduledSalaryCancelRefused` | `finance` → `staff` | `company_id`, `launch_id`, `code` (`title_has_settlements`) |

- Not `SENSITIVE` (no secret, no single-recipient data); payloads hold an amount and ids only, never a name; logs never include payloads anyway. Payloads only grow (production-data rule).
- `EmployeeTerminated` (employees slice 2) is independent: Q-E2 acts at `terminate` time, not at the effect day.

## Decision 11: audit and LGPD

- Salary terms are personal data (pay of an identifiable person). They are **not** put in `staff.employee.register`/`.update` records (whose `/job_title` and `/notes` stay readable with the audit permission). A separate record `staff.employee.salary_set` (entity `employee`, before/after of `{amount, due_rule, pay_day, category_id}`), with `personal_fields` `["/amount", "/pay_day"]`, `read_permission("employee_payment:read")`, the partner in `subject_ids`, is written in the same transaction whenever terms are set or changed.
- `staff.employee.salary_launch` (on `ScheduledSalaryRegistered`): employee, month, `launch_id`, `employee_payment_id`, `title_id`, amount; `/amount` personal, `read_permission("employee_payment:read")`, partner in `subject_ids` (AC-27). `staff.employee.salary_launch_cancel` on the withdrawal outcome (`withdrawn` or `kept`). The job's run record carries counts only.
- `finance` records `finance.employee_payment.register` / `.cancel` with actor `System` as today (amount unmarked, unchanged finance rule).
- The salary is kept out of the frontend form draft (design 1.2). In the assistant's `read` and `partners_titles` scopes, `/employees*` and `/employee-payments*` stay unreachable (the existing catalog test must keep passing with the new routes). In the `full` scope, salary writes are refused by the gate of Erratum 3, and employee reads show the salary (E3-I1).
- Export: `funcionarios/funcionarios.csv` gains (appended) `salario`, `dia_do_pagamento`, `categoria_do_salario_id`, kind `PJ`; new `funcionarios/salarios_lancados.csv` (launch id, employee id, month `mm/aaaa`, amount, due date, category id, status in words, payment id, title id, created at); `financeiro/pagamentos_a_funcionarios.csv` gains `lancado_automaticamente` (`Sim`/`Não`) and `lancamento_id` (AC-17).

## Decision 12: company isolation and concurrency

> **Erratum 1 applies** (2026-11-05, DBA review): the ledger lock order and version rules are E1-M1.

- Every staff query filters by `actor.company_id()`; the job iterates companies and runs each employee with `Actor::system(request_id, company_id)`. Every event carries `company_id`; subscribers build `Actor::system` with it and look up by `(company_id, launch_id)`. `finance` checks the partner and the category **in that company** (the category's own `company_id`, not only the FK), so a malformed event can never create a payable in another company. Staff's port calls pass the actor's `company_id`.
- Job vs manual edit: the launcher, inside its transaction, locks the employee row (`SELECT ... FOR UPDATE`, as punches already do), reads the terms and the ledger, and inserts with `ON CONFLICT DO NOTHING`. `register`/`update`/`terminate` write the employee with the version check (which takes the same row lock) and insert their launches the same way in the same transaction. Whoever comes second sees the first one's rows and terms; a month inserted by the job just before a salary change keeps the old amount, which is exactly Q-E3. The job does not bump the employee's version, so a manager's `PATCH` with the version he read is not refused because the job ran.
- Ledger status changes by subscribers use the row's `version`; a conflict fails the event and the outbox redelivers.

## Decision 13: ports

- `staff` declares `FinanceDirectory` (`application/ports/finance_directory.rs`):
  - `categories(company_id, ids)` → `id`, `name`, `kind` (validates `salary_category_id`: missing → 422 `invalid`; `income` → 422 `category_kind_mismatch`). `app` implements it with the existing `finance::find_categories`.
  - `salary_payments(company_id, launch_ids)` → per launch: `employee_payment_id`, `payment_status`, `title_id`, `title_status`, `open_amount`, `title_next_due_on`, `title_overdue`. `app` implements it with the new public query `finance::find_scheduled_salary_payments(pool, company_id, launch_ids)`.
- Reads only; one call per list.

## API contract (OpenAPI sketch)

All money in cents; months `yyyy-mm`; dates `yyyy-mm-dd`; Brasília dates. Only the delta is shown.

```yaml
components:
  schemas:
    EmploymentKind:
      type: string
      enum: [registered, day_laborer, contractor]        # contractor = "PJ"
    SalaryDueRule:
      type: string
      enum: [fifth_business_day, fixed_day]
    EmployeeSalaryFields:                                 # added to Employee (response)
      type: object
      properties:
        salary:               { type: integer, format: int64, nullable: true }   # null: not set, or caller lacks employee_payment:read
        pay_day:              { type: integer, minimum: 1, maximum: 28, nullable: true }  # PJ only
        salary_due_rule:      { $ref: SalaryDueRule, nullable: true }
        salary_category_id:   { type: string, format: uuid, nullable: true }
        salary_category_name: { type: string, nullable: true }
        salary_starts_month:  { type: string, example: "2026-11", nullable: true }
    LaunchedMonth:                                        # in register/update/terminate answers
      type: object
      properties:
        reference_month: { type: string, example: "2026-11" }
        due_on:          { type: string, format: date }
        status:          { $ref: SalaryLaunchStatus }
    SalaryLaunchStatus:
      type: string
      enum: [pending, launched, failed, canceling, canceled, kept]
      # pending = requested (or requested with withdrawal pending), failed = rejected,
      # canceling = withdrawing, canceled = withdrawn, kept = cancel refused (paid)
    SalaryLaunch:
      type: object
      properties:
        id:                  { type: string, format: uuid }
        reference_month:     { type: string, example: "2026-11" }
        amount:              { type: integer, format: int64 }
        due_on:              { type: string, format: date }
        status:              { $ref: SalaryLaunchStatus }
        failure_code:        { type: string, nullable: true }   # partner_not_employee | not_found | category_kind_mismatch | invalid
        failure_message:     { type: string, nullable: true }   # pt-BR, e.g. "A categoria do salário foi removida. Escolha outra no cadastro do funcionário."
        cancel_reason:       { type: string, enum: [terminated, removed], nullable: true }
        employee_payment_id: { type: string, format: uuid, nullable: true }
        payment_status:      { type: string, enum: [registered, canceled], nullable: true }  # canceled by a clerk shows here
        title_id:            { type: string, format: uuid, nullable: true }
        title_status:        { type: string, nullable: true }   # as finance titles: open | partial | settled
        open_amount:         { type: integer, format: int64, nullable: true }
        title_next_due_on:   { type: string, format: date, nullable: true }
        title_overdue:       { type: boolean, nullable: true }
        created_at:          { type: string, format: date-time }

paths:
  /employees:
    post:   # register; adds to the body:
      requestBody:
        properties:
          kind:               { $ref: EmploymentKind }
          salary:             { type: integer, format: int64 }          # required for registered/contractor (AC-18); > 0, <= R$ 100 bi
          pay_day:            { type: integer, minimum: 1, maximum: 28 } # PJ with salary: required; others: refused
          salary_category_id: { type: string, format: uuid }            # required with salary
      responses:
        "201":
          data: Employee + EmployeeSalaryFields + { launched_months: [LaunchedMonth] }   # usually current + next, status pending
        "403": forbidden            # kind registered/contractor or salary fields without employee_payment:read + employee_payment:create
        "422":
          - invalid (salary): "Informe um valor maior que zero." | Diarista: "Diarista é pago por dia trabalhado."
          - invalid (pay_day): "Escolha o dia do pagamento, de 1 a 28." | Registrado: "O Registrado recebe no 5º dia útil do mês." | Diarista: "Diarista é pago por dia trabalhado."
          - invalid (salary_category_id): "Escolha a categoria."   # missing with salary, or not found
          - category_kind_mismatch: "Escolha uma categoria de despesa."
          - invalid (<missing group field>): when only part of the group is sent ("Informe o salário." etc.)
    get:    # list: kind filter accepts contractor
  /employees/{id}:
    patch:
      requestBody:   # optional, only changed fields; kind still refused (400)
        properties:
          salary:             { type: integer, format: int64 }   # null → 422 invalid "Para parar de lançar, desligue o funcionário." (Q-D4 decided: no "Parar de lançar")
          pay_day:            { type: integer, minimum: 1, maximum: 28 }
          salary_category_id: { type: string, format: uuid }
          version:            { type: integer }
      responses:
        "200": Employee + EmployeeSalaryFields + { launched_months: [LaunchedMonth] }   # rows created by this change (first terms, or termination undone)
        "403": salary fields without employee_payment:read + employee_payment:create
        "409": conflict (version)
        "422": as register; setting terms on a terminated employee: invalid (salary) "Funcionário desligado: nenhum mês novo é lançado."
  /employees/{id}/terminate:
    post:
      responses:
        "200": Employee + { canceled_months: ["2026-12"] }   # months whose withdrawal started (status canceling/canceled)
  /employees/salary-preview:
    get:    # owner, or (employee:create or employee:update) + employee_payment:read; nothing saved
      parameters:
        - kind:        { $ref: EmploymentKind, required: true }       # day_laborer → { months: [] }
        - pay_day:     { type: integer, minimum: 1, maximum: 28 }     # required for contractor
        - admitted_on: { type: string, format: date, required: true }
        - employee_id: { type: string, format: uuid }                 # edit page: excludes months already launched, keeps its starts_month
      responses:
        "200":
          data:
            today: "2026-11-05"
            months:
              - { reference_month: "2026-11", due_on: "2026-11-07", overdue: false }
              - { reference_month: "2026-12", due_on: "2026-12-05", overdue: false }
        "422": invalid (pay_day | kind | admitted_on)
  /employees/{id}/salary-launches:
    get:    # owner, or employee:read + employee_payment:read; 404 for another company's employee
      parameters:
        - page, per_page   # standard pagination; default order: reference_month DESC
      responses:
        "200": { data: [SalaryLaunch], meta: { pagination } }
        "403": forbidden
  /employee-payments:
    get:
      parameters:
        - origin: { type: string, enum: [manual, scheduled_salary] }   # new filter (AC-14 warning, AC-15 mark)
      responses:
        "200": items gain { origin: manual | scheduled_salary }        # "Lançado automaticamente"
    # POST unchanged: a manual Salário for a launched month is allowed (AC-14)
  /employee-payments/{id}/cancel:
    post:   # unchanged: a clerk may cancel a launched payment (AC-24); the system never relaunches it
```

## Slice plan and file ownership (contract-first, parallel)

| Wave | Slice | Owner (suggested) | Owns | Depends on |
|---|---|---|---|---|
| 0 | S0 shared kernel: `calendar` + tests (AC-19 dates, March 2025), the six events, `docs/events.md` catalog, `docs/calendar.md` | Backend Developer (Integration) | `backend/crates/shared_kernel/` | this ADR |
| 1 | S1 staff: `Contractor` kind; `employee_salaries`, `salary_launches` migrations; `SalarySchedule`; register/update/terminate/remove/purge changes; preview and launches routes; `FinanceDirectory` port + fake; subscribers for the four `ScheduledSalary*` events; job entry `staff::launch_salaries(pool, request_id)`; audit; `PartnerPurged`/`CompanyPurged`; export; permissions; docs (`CLAUDE.md`, `docs/employees.md`, `docs/integration.md`) | Backend Developer A (top tier: concurrency, money) | `backend/crates/staff/` | S0 (may start against local copies of the event structs, swapped at S0 merge) |
| 1 | S2 finance: `origin`/`origin_id` migration; `RegisterScheduledSalaryUseCase`, `CancelScheduledSalaryUseCase` and their subscribers; `find_scheduled_salary_payments`; `origin` field/filter on the list; export columns; docs (`employee-payments.md`, `integration.md`) | Backend Developer B | `backend/crates/finance/` | S0 |
| 1 | S3 frontend: kind PJ, step 3, edit section, preview alert, "Salário lançado" section, finance list mark and AC-14 warning, all against this contract with MSW | Frontend Developer | `frontend/src/features/staff/`, `frontend/src/app/(app)/funcionarios/`, the employee-payments files of `frontend/src/features/finance/` and `frontend/src/app/(app)/financeiro/pagamentos-a-funcionarios/` (Maestro confirms no other writer there) | this ADR |
| 2 | S4 integration: adapters (`staff::FinanceDirectory`), subscriber registration, the job in `app` (00:05 Brasília + startup), permissions catalog, `app/docs/jobs.md` and `port-adapters.md`, `openapi.json`; then frontend `schema.ts` regenerate | Backend Developer (Integration), then Frontend Developer (Integration) | `backend/app/`, `backend/Cargo.*`, `backend/openapi.json`, `frontend/src/lib/api/schema.ts` | S1, S2 |

Gates: QA [Backend] on S1 and S2; Code Reviewer on all; QA [Security] (personal data, new permissions, generated payables, company isolation in subscribers); Database Architect (both migrations); QA [Frontend] on S3; QA [Integration & E2E]: register Registrado on 04/11/2026 → two payables in Contas a pagar with 07/11 and 05/12; register on 20/11 → November overdue; terminate 30/11 → December canceled, a settled December kept; job on 01/12 → January appears once.

## Defaults built and what changes if the user answers otherwise

| Question | Built default | If answered otherwise |
|---|---|---|
| Q-E1 PJ day on Sunday/holiday | kept as is | shift to next business day: one call to `calendar` in `due_on(M)`; preview follows |
| Q-E2 termination | stop; withdraw unpaid months after the termination month | see Decision 6 |
| Q-E3 salary change (**replaced on 2026-11-13, #74 P3:** a raise has a start reference month and also changes the launched months from it on that have no settlement; every mention of Q-E3 in this ADR reads so) | only months not yet launched | "also open launched months": `update` withdraws unpaid future launches and relaunches them (withdraw + new rows; `finance` keeps total fixed) |
| Q-E4 category | one category on the employee, required with salary | per-month category: no schema change needed (the ledger stores it); a default per company: `finance` setting + port |
| Q-E5 holidays | federal list + Sexta-feira Santa, computed | Decision 5 |
| Q-E6 PJ day 1–28 | 1–28 | "last day of month": `due_rule = last_day` (new enum value, additive) |
| Q-E7 existing employees | manager sets salary; nothing automatic | nothing else changes |
| Q-D1 permissions | **decided 2026-11-05**: `employee_payment:read` (+ `:create` for writes, to confirm), Decision 7 | — |
| Q-D4 stop without terminating | **decided 2026-11-05**: not offered; only termination stops launches (`salary: null` → 422) | later: accept `null` and withdraw (Decision 6) |
| Q-P1 duplicate month warning | warning only | none in the backend |
| Admission in a future month | first launched month = admission month, due date as the rule says, even before admission | prorating or starting the month after: change in `SalarySchedule` only |

## Questions for the user

- **U-1 (Q-D1): answered 2026-11-05** (Decision 7). Open point for Maestro: confirm that writing the terms also needs `employee_payment:create` (recommended) and not `:read` alone.
- **U-2, before release (implementation proceeds with the default):** the salary due on 07/11 is the salary of **November** (as AC-19 says, built) or of **October** (the month worked, as the manual "Pagamento a funcionário" rule and CLT do)? With "month worked", the description becomes "Salário 10/2026", the reports count it in October, and a new hire would get his first payable in the month after admission; the window of the two open months shifts accordingly.

## Erratum 1 (2026-11-05): Database Architect conditions

Review of `f6ce8bba`: approved with conditions (0 high, 3 medium, 8 low, 6 info). Each item below replaces the text it names; S1 and S2 implement from here.

### E1-M1: ledger concurrency (replaces the ledger part of Decision 12)

1. **Every write to a `staff.salary_launches` row bumps `version`** (`SET version = version + 1`), whoever writes it: register, update, terminate, remove, the job (retries), and the four subscribers. An insert starts at `version = 1`.
2. **One lock order for everyone: the employee row, then the ledger rows, then decide.**
   - Staff usecases that change existing ledger rows (terminate, an update that moves or clears `terminated_on`, remove, the job's retries of `rejected` and stuck `requested` rows) lock the employee row first (`lock_employee`, `FOR UPDATE`, as today), then read the employee's ledger rows with `SELECT ... FOR UPDATE`, and decide from that locked state. They write those rows **without** an optimistic version check (they hold the lock), so a racing subscriber never makes the user's request fail with 409 or 500. The employee's own `version` check for `PATCH` stays as today.
   - The four `ScheduledSalary*` subscribers take the same order: lock the employee row (found through the launch's `employee_id`, filtered by the event's `company_id`), then the ledger row `FOR UPDATE`, then apply the transition from the locked state. They also keep the version predicate on the `UPDATE`; an `UPDATE` that affects 0 rows **returns `Err`** (the outbox redelivers), never "0 rows and success". A launch row that no longer exists (deleted by a purge, E1-M2) is the only case acknowledged with no write.
   - The job, for new months, locks the employee row and inserts (E1-L3). The job may use `FOR NO KEY UPDATE` on the employee row (it doesn't change the key and doesn't block punch inserts' `KEY SHARE`); the usecases keep `FOR UPDATE`. Both take the same row first, so there is no deadlock.
3. Consequence for the race terminate vs `ScheduledSalaryRegistered` on a `requested` December: whoever locks the employee row first wins; if terminate wins, the subscriber then sees `withdrawal_requested_at` and turns the row into `withdrawing` and enqueues the withdrawal; if the subscriber wins, terminate sees `launched` and turns it into `withdrawing`. December is withdrawn either way.
4. **Required test (QA [Backend], S1, DB test with two connections):** `terminate_racing_scheduled_salary_registered_still_withdraws`: connection A opens a transaction, locks the employee and terminates on 30/11 (holding the lock); connection B runs the `ScheduledSalaryRegistered` subscriber for December's `requested` row and must block; A commits; B completes; assert December is `withdrawing` with one `EmployeeSalaryLaunchWithdrawn` in the outbox, `version` grew by 2, and no 409/500 on A. The mirror case (B commits first, then A) gives the same final state.

### E1-M2: purge (replaces the purge bullet of Decision 6) — PO to confirm

- **Delete order.** `EmployeeRepository::purge` deletes, in one transaction and filtered by `company_id`: `salary_launches`, then `employee_salaries`, then the existing rows (`time_sheet_closings`, …), then `employees`. The company purge (`company_data_repository.rs`) adds `salary_launches` and `employee_salaries` to its fixed list **before** `employees`. The purge audit counts the deleted launch rows. DB tests seed salary rows in both paths.
- **Rule (option a, remove before purge).** Purge is allowed only when every ledger row of the employee is `withdrawn`, `kept`, or `rejected`; otherwise 422 `employee_has_salary_launches`, message **"Remova o funcionário antes: isso cancela os salários lançados ainda não pagos."** (replaces "Cancele-os ou desligue-o antes", which was wrong: termination keeps the termination month and earlier `launched`). `remove` already withdraws every row (ending `withdrawn` or `kept`), so the path is always remove → (seconds later) purge.
- **What purge does with `kept` and `withdrawn` rows:** deletes them with the employee; `finance` keeps its payments and payables (settled ones are accounting history, as titles are kept on `PartnerPurged`). A `ScheduledSalary*` answer arriving after the purge finds no row and is acknowledged (E1-M1).
- **Behaviour change the user sees (PO to confirm):** today `purge` works on an employee that was not removed first ("same rule as remove; also works on a removed employee"). With this rule, an employee **with a salary** that has live launches must be removed first, and removing cancels his unpaid launched months, the termination month and earlier included. Employees without a salary purge exactly as today. Alternative for the PO (b): allow purge with `launched` rows, deleting the ledger and leaving the payables open in finance; the data side supports both.

### E1-M3: the ledger key is the due month (replaces the key of Decision 2 and the "reference_month" note of Decision 3)

- `staff.salary_launches` gains **`due_month DATE NOT NULL`** (the schedule's month `M`, first of month) and the partial unique index is on `(company_id, employee_id, due_month) WHERE status <> 'withdrawn'`. The window and idempotency rules of Decision 3 use `due_month`.
- `reference_month` stays on the row as the value sent to finance, computed by the single function `reference_month_for(due_month)`: today the identity (AC-19, `due 07/11 = November's salary`). If U-2 is answered "month worked", only that function changes (to `due_month − 1 month`); no key, no data migration.
- **No CHECK ties `due_on` or `due_month` to `reference_month`.** A CHECK `due_month = date_trunc('month', due_on)` is kept (that holds under both answers for the 5th business day and the PJ day, both inside `M`).

### E1-L1 … L8

- **L1:** add `CREATE INDEX salary_launches_employee_idx ON staff.salary_launches (company_id, employee_id, due_month DESC);` for `GET /employees/{id}/salary-launches` (ordered by `due_month DESC`), the export, the purges and the job's per-employee read.
- **L2:** add `CREATE INDEX employee_salaries_company_idx ON staff.employee_salaries (company_id);`. The job's companies: `SELECT DISTINCT company_id FROM staff.employee_salaries`; per company: `employee_salaries s JOIN staff.employees e ON e.id = s.employee_id AND e.company_id = s.company_id WHERE s.company_id = $1 AND e.deleted_at IS NULL AND (e.terminated_on IS NULL OR e.terminated_on >= $current_month_start)`.
- **L3:** inserts are `INSERT ... ON CONFLICT (company_id, employee_id, due_month) WHERE status <> 'withdrawn' DO NOTHING RETURNING id` (never a bare `DO NOTHING`). Status values are SQL literals (`status <> 'withdrawn'`, `status IN ('requested', 'rejected')`), never bind parameters, so generic plans still use the partial indexes.
- **L4 (adopted):** the daily job also re-enqueues `EmployeeSalaryLaunchRequested` for rows `requested` with `last_requested_at < now() - interval '1 day'` (same `launch_id`, `attempts + 1`, `last_requested_at = now()`, `withdrawal_requested_at` untouched); finance is idempotent on `(company_id, origin_id)`. Decision 4's retry row covers both `rejected` and stuck `requested`.
- **L5 (decided: not adopted):** keep the plain `REFERENCES staff.employees (id)`, as every staff table. A composite FK needs a new unique index `(company_id, id)` on `staff.employees`, which `production-data.md` treats as a unique index over existing rows (user approval), for a guarantee every write path already gives (the employee is locked by `(id, company_id)` first). QA [Security] verifies isolation with tests (an event whose `company_id` differs from the launch's company is acknowledged with no write and no payable). Revisit only if QA [Security] requires a DB-level guarantee.
- **L6:** add `CONSTRAINT salary_launches_title_check CHECK ((employee_payment_id IS NULL) = (title_id IS NULL))`; relax the rejection check to `CONSTRAINT salary_launches_rejection_check CHECK (status <> 'rejected' OR rejection_code IS NOT NULL)` so the last code is kept when a row is retried or withdrawn (the API shows `failure_code` only while `status = rejected`); no CHECK on `withdrawal_requested_at`.
- **L7 (release note for DevOps):** once a PJ exists, old staff code can't decode `kind = 'contractor'`: roll forward only; deploy with a single replica (no old pod serving during the rollout) before anyone registers a PJ. The pre-deploy and post-deploy read-only checklists are in the DBA report and go into the release task.
- **L8:** the finance key is stated once, in SQL form (`WHERE origin_id IS NOT NULL`); the finance columns are added in one `ALTER TABLE` with named CHECKs; the staff inline CHECKs are named.

### Migration outline (replaces the SQL of Decision 9)

Files: `backend/crates/staff/migrations/20261105xxxxxx_add_employee_salaries.{up,down}.sql` and `backend/crates/finance/migrations/20261105xxxxxx_add_employee_payment_origin.{up,down}.sql`, stamps later than each crate's latest file; no order dependency between them.

```sql
-- staff up
SET LOCAL lock_timeout = '5s';
ALTER TABLE staff.employees DROP CONSTRAINT employees_kind_check;
ALTER TABLE staff.employees ADD CONSTRAINT employees_kind_check
  CHECK (kind IN ('registered', 'day_laborer', 'contractor'));

CREATE TABLE staff.employee_salaries (
  employee_id  UUID PRIMARY KEY REFERENCES staff.employees (id),
  company_id   UUID NOT NULL,
  amount       BIGINT NOT NULL,
  due_rule     TEXT NOT NULL,
  pay_day      SMALLINT,
  category_id  UUID NOT NULL,
  starts_month DATE NOT NULL,
  updated_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT employee_salaries_amount_check CHECK (amount > 0 AND amount <= 10000000000000),
  CONSTRAINT employee_salaries_due_rule_check CHECK (due_rule IN ('fifth_business_day', 'fixed_day')),
  CONSTRAINT employee_salaries_pay_day_range_check CHECK (pay_day BETWEEN 1 AND 28),
  CONSTRAINT employee_salaries_pay_day_check CHECK ((due_rule = 'fixed_day') = (pay_day IS NOT NULL)),
  CONSTRAINT employee_salaries_starts_month_check CHECK (starts_month = date_trunc('month', starts_month)::date)
);
CREATE INDEX employee_salaries_company_idx ON staff.employee_salaries (company_id);

CREATE TABLE staff.salary_launches (
  id                      UUID PRIMARY KEY,
  company_id              UUID NOT NULL,
  employee_id             UUID NOT NULL REFERENCES staff.employees (id),
  due_month               DATE NOT NULL,
  reference_month         DATE NOT NULL,
  amount                  BIGINT NOT NULL,
  due_on                  DATE NOT NULL,
  category_id             UUID NOT NULL,
  status                  TEXT NOT NULL,
  rejection_code          TEXT,
  employee_payment_id     UUID,
  title_id                UUID,
  attempts                INT NOT NULL DEFAULT 1,
  last_requested_at       TIMESTAMPTZ NOT NULL,
  withdrawal_requested_at TIMESTAMPTZ,
  version                 BIGINT NOT NULL,
  created_at              TIMESTAMPTZ NOT NULL,
  CONSTRAINT salary_launches_due_month_check CHECK (due_month = date_trunc('month', due_on)::date),
  CONSTRAINT salary_launches_reference_month_check CHECK (reference_month = date_trunc('month', reference_month)::date),
  CONSTRAINT salary_launches_amount_check CHECK (amount > 0),
  CONSTRAINT salary_launches_status_check CHECK (status IN ('requested', 'launched', 'rejected', 'withdrawing', 'withdrawn', 'kept')),
  CONSTRAINT salary_launches_version_check CHECK (version > 0),
  CONSTRAINT salary_launches_rejection_check CHECK (status <> 'rejected' OR rejection_code IS NOT NULL),
  CONSTRAINT salary_launches_payment_check CHECK (status NOT IN ('launched', 'withdrawing', 'kept') OR employee_payment_id IS NOT NULL),
  CONSTRAINT salary_launches_title_check CHECK ((employee_payment_id IS NULL) = (title_id IS NULL))
);
CREATE UNIQUE INDEX salary_launches_month_key
  ON staff.salary_launches (company_id, employee_id, due_month) WHERE status <> 'withdrawn';
CREATE INDEX salary_launches_retry_idx
  ON staff.salary_launches (company_id, status) WHERE status IN ('requested', 'rejected');
CREATE INDEX salary_launches_employee_idx
  ON staff.salary_launches (company_id, employee_id, due_month DESC);

-- finance up
SET LOCAL lock_timeout = '5s';
ALTER TABLE finance.employee_payments
  ADD COLUMN origin TEXT NOT NULL DEFAULT 'manual',
  ADD COLUMN origin_id UUID,
  ADD CONSTRAINT employee_payments_origin_kind_check CHECK (origin IN ('manual', 'scheduled_salary')),
  ADD CONSTRAINT employee_payments_origin_check CHECK ((origin = 'manual') = (origin_id IS NULL));
CREATE UNIQUE INDEX employee_payments_origin_key
  ON finance.employee_payments (company_id, origin_id) WHERE origin_id IS NOT NULL;
```

- `employee_payments_origin_check` needs no user approval (it constrains only columns created in the same statement); the DO-block proof is optional. Plain (not `CONCURRENTLY`) unique index while `finance.employee_payments` has fewer than 200k rows (pre-deploy checklist item 3); above that, a `-- no-transaction` migration of its own.
- Down files (dev only) as in the DBA report: staff drops the two tables, then `LOCK TABLE staff.employees IN SHARE ROW EXCLUSIVE MODE`, a DO block that raises if any `kind = 'contractor'`, then restores the two-value CHECK; finance drops the index, the two constraints and the two columns. Up/down/up in each crate's DB tests.
- API: `SalaryLaunch` gains `due_month` (`yyyy-mm`); `GET /employees/{id}/salary-launches` orders by `due_month DESC`; `reference_month` stays in the response (the payment's month).

## Erratum 2 (2026-11-05): rulings on S2 delta 1 (`build/be-salary-s2` `1c8172cb`)

### E2-1: no `payment_canceled` code; a request for an existing payment always answers `ScheduledSalaryRegistered`

- Decision 2 already says it: a request whose payment exists answers `ScheduledSalaryRegistered` again with the existing ids. That holds **whatever the payment's status**, canceled by a clerk included. `finance` drops `payment_canceled`: from `scheduled_salary.rs`, `docs/employee-payments.md` and `docs/integration.md`. The Decision 10 code list stays as it is, and `shared_kernel/docs/events.md` doesn't change.
- Why not a reject code: with `payment_canceled`, `staff` would mark a `requested` row `rejected`. The job would then retry it every day and be refused every day, and the page would show a generic failure for a month the clerk canceled on purpose. Answering `Registered` instead, `staff` marks the row `launched` with the ids. The read port then shows `payment_status: canceled` (with `title_status: null`, since the payable was removed, I5), and the screen shows "Cancelado". The month keeps its key, so the system never launches it again (Decision 2, AC-16).
- If the row is already `withdrawing`, `withdrawn` or `kept` when this answer arrives, `staff` applies its existing E1-M1 transitions and writes nothing new. S1 needs no change beyond accepting `Registered` on a `requested` row whose payment turns out canceled, which it already does.

### E2-2: the salary amount is personal in every employee-payment audit record (option c, without touching `shared_kernel`)

- **Finding:** the audit model already supports numeric personal fields. `audit` replaces a marked value whole, "text, number, boolean, list, or object", both when anonymizing and when showing `"[restricted]"` (see Anonymization and Protected values in `crates/audit/CLAUDE.md`). `ActionPerformed.personal_fields` is a list of JSON pointers with no type rule. Only `finance`'s test helper `assert_typed_text_is_personal` (`application/usecases/fixtures.rs`) demands that each marked path hold a string. S1 marks `/amount` and `/pay_day`, both numbers, on `staff.employee.salary_set`, which shows this works end to end. So options (a) and (b) aren't needed, and there is no `shared_kernel` change.
- **Ruling:** `finance.employee_payment.register` and `.cancel` mark `/amount` as personal, next to `/notes`, and set `read_permission("employee_payment:read")`. This covers every path that writes those records: manual register, manual cancel, the scheduled register, and the scheduled cancel (withdrawal). The same goes for any other record whose before/after carries the payment's `amount`, such as the `scheduled_salary_launch` entity records. Without `read_permission`, `audit` hides nothing from a reader with `change_record:read`, so both marks are required.
- **Test helper:** relax `assert_typed_text_is_personal` so that a marked path must resolve to a non-null value (string or number) in before or after, instead of a string only. Add an assertion per employee-payment record that `/amount` is marked and that `read_permission` is `employee_payment:read`.
- **Not covered:** the payable's own records (`finance.title.*`, settlements, transactions) keep their amount unmarked. This follows #37: a member with `title:read` sees the payable anyway (the note in Decision 7, which Maestro is surfacing to the user). Audit records written before this change stay as they are: rules change forward, and a backfill would be a data change needing the user's decision.
- **Owner:** S2 (`backend/crates/finance/`), in its next delta. S1 only confirms that its `salary_set`, `salary_launch` and `salary_launch_cancel` records use `read_permission("employee_payment:read")`, as the Q-D1 amendment says.

### E2-3: no finance tombstone; the order is an invariant of `staff`, with tests there

- The order Withdrawn-before-Requested can't be produced:
  1. `staff` enqueues `EmployeeSalaryLaunchWithdrawn` only from a row that is `launched`, i.e. after it applied `ScheduledSalaryRegistered`. A `requested` row only gets `withdrawal_requested_at` (Decision 6, E1-M1).
  2. `finance` publishes `Registered` in the same transaction that consumed the `Requested` event and recorded its inbox entry. So by the time a Withdrawn exists, the payment exists.
  3. Every later copy of a `Requested` finds that payment and answers `Registered` (E2-1), never a new payment. A copy can be an outbox redelivery, which the inbox drops, or an L4 re-send, which uses a new event id and only happens while the row is `requested`.
- `finance`'s current behaviour for a Withdrawn with no payment stays: it answers `ScheduledSalaryCanceled` and writes nothing. It is defensive only. Its test `a_withdrawal_before_its_request_does_not_stop_the_later_request` stays as documentation of the boundary.
- **Invariant, now part of the contract:** "`staff` never enqueues `EmployeeSalaryLaunchWithdrawn` for a launch whose `ScheduledSalaryRegistered` it hasn't applied." Any future change that withdraws a `requested` row directly (for example Q-D4's "Parar de lançar", or a new withdrawal reason) must keep that invariant or add the tombstone. The tombstone would be `finance.scheduled_salary_withdrawals (company_id, launch_id)`, written by Withdrawn when no payment exists and checked by Requested, with a migration and UnitOfWork plumbing.
- **Tests on the staff side (S1, QA [Backend]):**
  - `withdrawing_a_requested_launch_enqueues_no_withdrawal_until_registered`: terminate and remove on a `requested` row enqueue no `EmployeeSalaryLaunchWithdrawn`. After `ScheduledSalaryRegistered` is applied, exactly one is enqueued.
  - `rejected_launch_withdraws_without_an_event`: a `rejected` row goes to `withdrawn` with no event.
  - `stuck_requested_resend_never_follows_a_withdrawal`: the L4 re-send selects only rows that are `requested`. A row with `withdrawal_requested_at` is re-sent as `Requested`, never as `Withdrawn`.

## Erratum 3 (2026-11-05): the assistant and salaries (S4 security review M-1, L-1, I-1; Maestro's ruling: option a)

- **Correction:** this ADR said at two points (Context, Decision 11) that `/employees*` is unreachable for the assistant. That holds only for the `read` and `partners_titles` scopes. In the `full` scope, `staff_employee_get`/`_list` are `full_read`, and `staff_employee_register`, `_update`, `_terminate` and `_remove` are `write`. Both places are now reworded.
- **The gap (M-1):** with Decision 9's terms, a `full` assistant could register or update an employee with a salary, or terminate or remove one who has a salary. It would reach the same recurring payables and cancellations as `finance_employee_payment_register` and `_cancel`, which stay `closed`. The preview it confirms is a generic employee preview that doesn't show that effect.
- **Ruling (option a):**
  - The assistant gate (`app/src/assistant_gate.rs`, S4) refuses, before any preview is issued, every staff write that either:
    1. carries `salary`, `pay_day` or `salary_category_id` in its body (register or update), even with `null`; or
    2. targets an employee who has salary terms (update, terminate, remove). The gate learns this through a staff public query (`staff::find_employee_salary_flags(company_id, ids)`, or a field of an existing query), never by reading the table.
  - The refusal reuses the gate's existing "not available to the assistant" answer, in pt-BR: "Salário de funcionário não pode ser lançado nem alterado pelo assistente. Use a tela Funcionários."
  - *Amendment (2026-12-10, #111 AC-8c, user decision P-016):* every `staff_*` and `finance_employee_payment_*` operation, reads included, is now refused to the assistant in every scope, with "Dados de funcionários, ponto e folha de pagamento ficam fora do assistente: ele não lê nem altera. Use as telas do sistema." (text by the user, 2026-12-12); the salary rule above and the next bullet stand as history while AC-8c holds.
  - Every other staff write is unchanged: a Diarista, or a Registrado or PJ registered without a salary by a member allowed to do so.
- **L-1 closed by the same gate:** a preview is never issued for a body with salary fields. So a member without `employee_payment:create` can no longer get a preview that fails with 403 at execution, and the 2026-10-28 F3 rule ("no preview for a write the member lacks") holds.
- **E3-I1 (documented):** in the `full` scope, `staff_employee_get` and `_list` return `salary`, `pay_day`, `salary_due_rule`, `salary_category_*`, `salary_starts_month` and the launched or canceled months. The API returns them only to a member with `employee_payment:read` (Decision 7). This is consistent with `finance_employee_payment_get`, `_list` and `_summary`, which are already `full_read`. It goes in the release note and in the assistant documentation (`docs/deploy/mcp.md`, S4).
- **Tests (S4 and QA [Security]):** the gate refuses, with no preview and no write:
  - a register with `salary`;
  - an update with only `pay_day`;
  - an update with `salary_category_id: null`;
  - a terminate and a remove of an employee with terms.
  The gate allows a Diarista register and a terminate of an employee without terms. A catalog test keeps `staff_employee_salary_preview` and `_salary_launches` `closed`.
- **Until when:** this holds until a later ADR reclassifies these writes as `write_s` with an enricher that shows the salary effect (amount, months, payables created or canceled) in the preview. That change needs the user's decision.

## Erratum 4 (2026-11-05): user answers 1a, 2a, 3a

Source: `docs/delivery/decisions.md`, "User decisions (2026-11-05, "1a, 2a, 3a"), #74 follow-up questions". In this section, C is the current due month (Brasília's today), and `reference_month_for` is the single function of E1-M3.

### E4-1 (1a): first salary on an employee already working

**Rule.** When salary terms are set for the first time on an employee whose `admitted_on` is before the first day of C, `staff` decides whether the payable due in C is launched. This covers AC-26 and Q-E7 (existing employees), and a register with an earlier admission date.
- It asks `finance` whether the employee's partner has a `Registered` (not canceled) payment of kind `Salary` for `reference_month_for(C)`. Payments of any origin count, manual ones included.
- **None:** `starts_month = C`. The payable due in C is launched: under AC-19 it is due on the 5th business day of C, or on the PJ day of C. It is the salary the user calls "the previous month's".
- **One exists:** `starts_month = C + 1`. Launches start with the next due month, which is the user's "current month's salary". Superseded by E5-5: C + 1 and C + 2 are launched at once, keeping two open months (Q1).
- The job is unchanged: it already starts at `max(starts_month, month(admitted_on))` (Decision 3). Only the value stored in `starts_month` at the first set depends on the answer.

**Not affected.**
- An employee admitted in C (a new hire) follows Decision 3 as before: C is launched with no check, as in AC-19.
- Months after C are never checked. A manual payment for one of them is the AC-14 case.

**For Maestro to confirm.**
- *Which kinds count.* The user said "no employee payment"; I read that as kind `Salário`, so an Adiantamento (vale) or a Diária of that month doesn't block the launch. If the user meant any kind, it is one filter (`kinds`) in the port call.
- *U-2.* The user's wording, "the previous month's salary, due on this month's 5th business day", reads like the "month worked" answer to U-2. The build still keeps AC-19 (identity). The check uses `reference_month_for(C)`, so it stays right if U-2 flips.

**Port (S2 + S4).**
- `staff::FinanceDirectory` gains `salary_payment_months(company_id, partner_ids: &[Uuid], months: &[NaiveDate]) -> Result<HashSet<(Uuid, NaiveDate)>, UseCaseError>`. It returns the (partner, reference month) pairs that have a `Registered` `Salary` payment of any origin.
- `finance` adds the public query `find_salary_payment_months(pool, company_id, partner_ids, months)`. It is read-only, filters by `company_id`, and is served by `employee_payments_employee_month_idx`. Canceled payments are excluded.
- `app` implements the port with that query (S4, `PartyPartnerDirectory`'s neighbour `FinanceSalaryDirectory`, or the existing staff `FinanceDirectory` adapter).

**Where staff calls it (S1).**
- Superseded by E5-4: the port is read before the usecase's transaction; the employee's version check guards concurrent staff changes.
- The read doesn't lock finance rows. A manual payment committed after the read is the accepted race of AC-14 below. There is no cross-schema lock and no deadlock risk, because the port only reads.
- The preview (`GET /employees/salary-preview`) applies the same check. It gains an optional `partner_id` parameter, used on register, so the form shows "11/2026 já pago manualmente: os lançamentos começam em 12/2026" (copy by the designer). With `employee_id`, the partner is the employee's.

**A manual payment created after the launch.** Nothing is automatic, and the system never cancels a payment (AC-16).
- The manual form warns "Já existe um salário lançado para 11/2026." (AC-14, from `GET /employee-payments?employee_id=&origin=scheduled_salary`).
- The clerk cancels whichever of the two is the duplicate.
- Q-E7 (existing employees: the manager sets the salary) stays as built.

**Slices.**
- S1 (staff): the first-set decision, the `starts_month` value, and the preview parameter, with tests for none, one manual, one canceled manual (counts as none), a Diária only (counts as none), and a new hire admitted in C (no call).
- S2 (finance): `find_salary_payment_months` and its tests (company isolation, canceled excluded).
- S4 (app): the adapter, plus `openapi.json` for the preview parameter.

### E4-2 (2a): the termination month is launched in full

This is the current behaviour, now recorded as decided: no proration, as in Decision 3, E1 and Q-E2.

**Correction to the decision's wording.** The decision says "the manager adjusts the amount of that last payable if needed", but the payable's total is fixed (`title_total_fixed`, employee-pay AC-7, AC-24). Adjusting therefore means:
1. canceling the unpaid launched payment (AC-6);
2. recording a manual payment with the right amount (`Salário` or `Rescisão`, the month as reference).

Its due date can still be changed directly. The PO notes this in employees.md. No code change.

### E4-3 (3a): mark `/amount` personal on the existing employee-payment audit records

**Owner and placement.**
- The owner is the `audit` crate: `audit.change_records` belongs to `audit`, and no other crate may write it.
- A data migration `backend/crates/audit/migrations/20261105xxxxxx_mark_employee_payment_amount_personal.{up,down}.sql`, with a stamp later than audit's latest file.
- Slice: S4-audit, owned by the backend integration developer. The Database Architect reviews it before merge.
- This is the user's explicit decision 3a, so `production-data.md`'s rule that rules change only forward is waived for these records only.

**Scope.** Rows of `audit.change_records` (a partitioned table) with `entity = 'employee_payment'` and `action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')`. Their `before`/`after` hold the amount at the top-level key `amount`, so the JSON path is `/amount`. Records from manual payments, from the assistant, and from S2's scheduled path are all included; S2's own records already carry the mark, so the migration skips them. Titles, settlements and transactions are not included (E2-2).

**Up, idempotent.**

```sql
SET LOCAL lock_timeout = '5s';
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM audit.change_records
             WHERE entity = 'employee_payment' AND read_permission IS NOT NULL
               AND read_permission <> 'employee_payment:read') THEN
    RAISE EXCEPTION 'employee_payment change records with another read_permission';
  END IF;
END $$;
UPDATE audit.change_records
   SET personal_fields = array_append(personal_fields, '/amount'),
       read_permission = 'employee_payment:read'
 WHERE entity = 'employee_payment'
   AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
   AND NOT ('/amount' = ANY (personal_fields));
UPDATE audit.change_records
   SET before = CASE WHEN before ? 'amount' AND before -> 'amount' <> 'null'::jsonb
                     THEN jsonb_set(before, '{amount}', '"[anonymized]"') ELSE before END,
       after  = CASE WHEN after ? 'amount' AND after -> 'amount' <> 'null'::jsonb
                     THEN jsonb_set(after, '{amount}', '"[anonymized]"') ELSE after END
 WHERE entity = 'employee_payment'
   AND anonymized_at IS NOT NULL
   AND (before -> 'amount' IS DISTINCT FROM '"[anonymized]"'::jsonb
        OR after -> 'amount' IS DISTINCT FROM '"[anonymized]"'::jsonb)
   AND ((before ? 'amount' AND before -> 'amount' <> 'null'::jsonb AND before -> 'amount' <> '"[anonymized]"'::jsonb)
        OR (after ? 'amount' AND after -> 'amount' <> 'null'::jsonb AND after -> 'amount' <> '"[anonymized]"'::jsonb));
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM audit.change_records
             WHERE entity = 'employee_payment'
               AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
               AND (NOT ('/amount' = ANY (personal_fields)) OR read_permission IS DISTINCT FROM 'employee_payment:read')) THEN
    RAISE EXCEPTION 'employee_payment change records left unmarked';
  END IF;
END $$;
```

**What each step does.**
- The first update marks the amount, appending the path only where it is absent, and sets the read permission. It is idempotent.
- The second update applies the anonymization that `PartnerPurged` would have applied had the amount been marked then. It touches only records already anonymized (`anonymized_at` set: the employee's partner was purged). The rule is the audit's own: `null` stays `null`, any other value becomes `"[anonymized]"`. Running it again changes nothing.
- Nothing else in the records changes: no ids, actors, dates or other fields.

**For the Database Architect.**
- *Size and locks.* The rows are few (employee payments only). The update reaches them through `change_records_entity_idx (entity, entity_id)` on each partition, as a row-level `UPDATE` under `lock_timeout`, so no batching is expected. The DBA confirms against the pre-deploy count: `SELECT count(*) FROM audit.change_records WHERE entity = 'employee_payment';`.
- *Down file (dev only).* It removes `/amount` from `personal_fields` with `array_remove` and sets `read_permission` back to `NULL` on those rows. It can't restore anonymized amounts; production rolls forward.

**Records in flight at deploy.**
- `ActionPerformed` events written by the old code and still in the outbox would land unmarked after the migration has run.
- The deploy is single-replica (L7), and the dispatcher drains in seconds. DevOps checks before the deploy that no `ActionPerformed` for `employee_payment` is pending: `SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed' AND failed_at IS NULL AND payload -> 'payload' ->> 'entity' = 'employee_payment';` must return 0. The DBA confirms the JSON path of the stored envelope.
- After the deploy, the second `DO` block's query, run read-only, must return no rows. If any appear, the same up SQL ships again as a new migration; it is idempotent.

**Tests (S4-audit).**
- Up/down/up in audit's DB tests, seeded with:
  - a manual register record;
  - a cancel record;
  - a record already marked (unchanged);
  - an anonymized record (amount becomes `"[anonymized]"`);
  - a non-employee-payment record (unchanged).
- Running the up twice yields the same rows.

## Erratum 5 (2026-11-05): review of the audit migration (`build/be-audit-salary-amount` `1e7eeff3`) and two S1 rulings

The Architect agrees with all three deviations of the audit migration. They replace the matching parts of E4-3.

### E5-1: anonymize by purged subject, not by `anonymized_at` (agreed)

- E4-3's predicate was wrong. `UserPurged` sets `anonymized_at` on every record whose **actor** is the purged user, and leaves `before`/`after` as they are. Under E4-3, a payment recorded by a clerk who was later purged would have had its amount anonymized, and that can't be undone.
- The rule now: a record's `/amount` is anonymized only when its `subject_ids` hold a `replacement_id` from `audit.purged_subjects`. That is the id both purge paths write in place of the purged subject, so it is exactly the audit's own condition for anonymizing `personal_fields`. An employee-payment record has only the employee's partner as subject (finance's Audit rule).
- Suggestion, not a condition: restrict the subquery to `kind = 'partner'`. The result is the same today (a user or company replacement never appears in these records' `subject_ids`), and it states the intent.
- Required test, present: `by_purged_actor` leaves the amount clear but marked.
- The migration's other robustness changes are accepted as written:
  - the pre-check also aborts on an unexpected shape;
  - the post-check also proves no clear amount is left on purged-subject records;
  - the mark update also sets `read_permission` on a row already holding `/amount`;
  - the `jsonb_typeof` form of "has a clear amount".

### E5-2: the migration takes the purges' advisory lock (agreed)

- `SELECT pg_advisory_xact_lock(<PURGES_LOCK>)` before the checks. The constant is the one in `audit/src/infra/database/mod.rs`, and a test pins it.
- This serializes the migration with any anonymization still running. Without it, an old pod's `PartnerPurged` batch could read a record before the mark and write it back after the migration's update: a lost update of `personal_fields`, or a clear amount left behind.
- `lock_timeout = '5s'` applies to advisory locks as well, so a long purge makes the migration fail and the app restart. It is not blocked indefinitely. DevOps reruns the deploy after the purge ends.

### E5-3: the outbox pre-check counts failed rows too (agreed)

- Failed `ActionPerformed` rows aren't sensitive, so `requeue-failed` can replay them after the migration, and they would land unmarked.
- DevOps check #1 at deploy time: `pending` **and** `failed` must both be 0 for `ActionPerformed` events whose `payload -> 'payload' ->> 'entity' = 'employee_payment'`. This replaces E4-3's query, which counted pending only.
- If failed rows exist, DevOps neither requeues nor deletes them on its own; it reports them to Maestro. After the deploy, the requeued records can be marked by rerunning the same idempotent SQL in a new migration.
- The dev's other read-only checks (size, pre-check) go into the release task.

### E5-4: S1 reads the finance port before the transaction (CR D2-L1; amends E4-1, "Where staff calls it")

- S1 calls `FinanceDirectory.salary_payment_months` before opening the usecase's transaction, not after `lock_employee`. That is correct:
  - The port only reads, from another schema, and takes no lock, so holding the staff row lock while reading adds nothing against a concurrent manual payment. That race is the accepted AC-14 case either way.
  - A concurrent staff change to the same employee (a second first-set, a termination) is caught by the employee's `version` check (409 `conflict`), or by `salary_launches_month_key`, so the decision can't be applied twice.
- The job doesn't call the port: it only uses the stored `starts_month`.

### E5-5: a skipped month still leaves two open months (D2-I2; amends E4-1 and Decision 3)

- When the payable due in C is skipped, the code launches C + 1 and C + 2 at once. Ruling: this follows the user's Q1, "always two open months", so it is the intended behaviour.
- Decision 3's window end is restated as `window_end = max(current, starts_month) + 1 month`.
- The month turn into C + 1 then launches nothing (C + 2 already exists), and the next turn launches C + 3. The employee always has two open months.
- The preview shows the same months.

## Amendment (user, 2026-12-29): the advance comes off the automatic salary

`finance` takes the registered advances of the reference month off the payment and the payable of the scheduled salary, and keeps the gross apart. `staff` doesn't change: its events carry the gross, `ScheduledSalaryAmountChanged` answers the gross asked, and `find_salary_payments_since` returns it. Rules in [finance employee payments](../../backend/crates/finance/docs/employee-payments.md).

## Amendment (user, 2026-12-29): stop and resume the launches

Replaces Q-D4. `staff` keeps the stopped reference months in `staff.salary_stops`; every launch decision skips them, and a stop withdraws the launched ones with no payment through `EmployeeSalaryLaunchWithdrawn`, whose `reason` gains `stopped`. Rules in [staff salary](../../backend/crates/staff/docs/salary.md).

## Consequences

- No cross-module write path is added; the rule "ports only read" holds. The cost is eventual consistency of seconds and a small status machine in `staff`.
- `finance` stays "record what is given"; it learns only an `origin`.
- Two calendars exist until the follow-up moves `finance`'s to `shared_kernel`; the holiday sets differ on purpose (legal vs banking).
- Follow-ups: move `add_business_days` to `calendar`; `EmployeeTerminated` (employees slice 2) unaffected.
