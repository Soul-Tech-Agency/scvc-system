# Release note: scheduled salary and PJ employees (ADR 0015, #74)

Affects: `staff` and `finance` migrations (`20261105120000_add_employee_salaries`, `20261105120000_add_employee_payment_origin`), the `app` wiring, the OpenAPI contract and the web client.

## Rollout rules

- **Roll forward only.** The `staff` down migration is for development: it refuses to run once a `PJ` (`contractor`) employee exists, and nothing restores the salary rows. If the release is bad, fix forward.
- **Single replica during the rollout, before anyone registers a PJ.** An old build that reads a `contractor` employee cannot parse that kind, and the new events (`EmployeeSalaryLaunchRequested`, `EmployeeSalaryLaunchWithdrawn`, `ScheduledSalary*`) have subscribers only in the new build, so they would sit unprocessed in the outbox. Run one `api` replica until the new build is the only one running, then scale back. Only then announce PJ to users.
- The finance migration adds columns with defaults (`origin = 'manual'`) and a partial unique index; the staff migration adds two tables and widens one CHECK. Both take short locks (`lock_timeout` 5 s); apply in quiet hours anyway.

## What starts running

- `salary_launch` job at 00:05 America/Sao_Paulo and `salary_launch_startup` once, one minute after startup, each under its own advisory lock (`backend/app/docs/jobs.md`). Idempotent: a month is launched once.
- Nobody is launched until an employee has a salary: existing employees get nothing until a salary is set (AC-26); nothing is backfilled.

## Checks

- Before: DBA pre-deploy checklist of ADR 0015 (Erratum 1); confirm one `api` replica.
- After: `staff.salary_launches` has no `requested` rows older than a day (`SELECT status, count(*) FROM staff.salary_launches GROUP BY 1`); the outbox has no failed `EmployeeSalaryLaunch*` or `ScheduledSalary*` rows; the first 00:05 run logged `salary launches` with `failed = 0`.
- Assistant (MCP): `/employees*` and `/employee-payments*` stay unreachable in the `read` and `partners_titles` scopes; the two new operations are `closed` in `backend/assistant-operations.txt`. In the `full` scope the assistant gate refuses, before any preview, a register or update that carries `salary`, `pay_day` or `salary_category_id` (even null) and any update, terminate or remove of an employee who has salary terms (ADR 0015, Erratum 3).
- Assistant, `full` scope (I-1): `staff_employee_get` and `_list` show the salary, pay day, category, months launched and canceled to a member who has `employee_payment:read`.
