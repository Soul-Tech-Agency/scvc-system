# Release note: scheduled salary and PJ employees (ADR 0015, #74)

Affects: `staff` and `finance` migrations (`20261105120000_add_employee_salaries`, `20261105120000_add_employee_payment_origin`), the `app` wiring, the OpenAPI contract and the web client.

## Rollout rules

- **Roll forward only.** The `staff` down migration is for development: it refuses to run once a `PJ` (`contractor`) employee exists, and nothing restores the salary rows. If the release is bad, fix forward.
- **Single replica during the rollout, before anyone registers a PJ.** An old build that reads a `contractor` employee cannot parse that kind, and the new events (`EmployeeSalaryLaunchRequested`, `EmployeeSalaryLaunchWithdrawn`, `ScheduledSalary*`) have subscribers only in the new build, so an old build does not process them. Run one `api` replica until the new build is the only one running, then scale back. Only then announce PJ to users.
- The finance migration adds columns with defaults (`origin = 'manual'`) and a partial unique index; the staff migration adds two tables and widens one CHECK. Both take short locks (`lock_timeout` 5 s); apply in quiet hours anyway.

## What starts running

- `salary_launch` job at 00:05 America/Sao_Paulo and `salary_launch_startup` once, one minute after startup, each under its own advisory lock (`backend/app/docs/jobs.md`). Idempotent: a month is launched once.
- Nobody is launched until an employee has a salary: existing employees get nothing until a salary is set (AC-26); nothing is backfilled.

## Checks

- Before: DBA pre-deploy checklist of ADR 0015 (Erratum 1); confirm one `api` replica.
- After: `staff.salary_launches` has no `requested` rows older than a day (`SELECT status, count(*) FROM staff.salary_launches GROUP BY 1`); the outbox has no failed `EmployeeSalaryLaunch*` or `ScheduledSalary*` rows; the first 00:05 run logged `salary launches` with `failed = 0`.
- Assistant (MCP): `/employees*` and `/employee-payments*` stay unreachable in the `read` and `partners_titles` scopes; the two new operations are `closed` in `backend/assistant-operations.txt`. In the `full` scope the assistant gate refuses, before any preview, a register or update that carries `salary`, `pay_day` or `salary_category_id` (even null) and any update, terminate or remove of an employee who has salary terms (ADR 0015, Erratum 3).
- Assistant, `full` scope (I-1): `staff_employee_get` and `_list` show the salary, pay day, category, months launched and canceled to a member who has `employee_payment:read`.


## Audit data migration: employee-payment amount marked personal (`build/be-audit-salary-amount`)

Migration `20261105190000_mark_employee_payment_amount_personal` (audit) marks `/amount` as a personal field, with `read_permission = 'employee_payment:read'`, on every `finance.employee_payment.register` and `.cancel` change record, and anonymizes the amount of records whose subject was already purged. It is a production data change on an append-only table. DBA verdict: approved with conditions (`inbox/reports/dba-review-audit-salary-amount.md`).

### Rules

- **Ships only with S2's finance change** (`build/be-salary-s2`, which marks `/amount` natively on manual register and cancel), merged after it or together with it, and only in the single-replica / Recreate deploy (M1). Never this migration alone on top of first-round finance: records written by old code after the migration would land unmarked and the amount would be visible to audit readers without `employee_payment:read`.
- **Never revert it in production; roll forward only (L3).** `sqlx migrate revert` removes the mark from all register/cancel records, S2's native ones included. The down file is for development.
- **A backup or PITR point from before the deploy must exist.** The anonymize step cannot be undone, by design.
- **Do not edit the migration file after it is applied** (sqlx checksum). If Q1 finds an unmarked row, ship the same up SQL again as a new migration (it is idempotent).

### Pre-deploy checks (production, read only)

P1 and P3 must show zero pending and zero failed events. If any failed event is found, report it to Maestro: do not requeue it and do not delete it. P2 total must be at most 100000 rows (otherwise stop and go back to the Database Architect for a batched variant); record the counts in the delivery log. P4 must return 0 and 0 (otherwise the migration aborts). P5 is optional: free space on the WAL volume should exceed about 20 KB per P2 row.

```sql
-- P1. Employee-payment change events in flight or failed: both must be 0 (E5-3).
SELECT count(*) FILTER (WHERE failed_at IS NULL)     AS pending,
       count(*) FILTER (WHERE failed_at IS NOT NULL) AS failed
FROM outbox.events
WHERE event_type = 'ActionPerformed'
  AND payload -> 'payload' ->> 'entity' = 'employee_payment';

-- P2. Size gate: total register/cancel rows must be <= 100000 (else stop, back to the DBA).
SELECT action,
       count(*) AS records,
       count(*) FILTER (WHERE NOT ('/amount' = ANY (personal_fields))
                          OR read_permission IS NULL) AS to_mark,
       count(*) FILTER (WHERE subject_ids && ARRAY(SELECT replacement_id FROM audit.purged_subjects
                                                   WHERE replacement_id IS NOT NULL)) AS purged_subject,
       count(DISTINCT tableoid) AS partitions
FROM audit.change_records
WHERE entity = 'employee_payment'
GROUP BY action ORDER BY action;

-- P3. No purge running or pending (L2): all pending counts must be 0.
SELECT event_type,
       count(*) FILTER (WHERE failed_at IS NULL)     AS pending,
       count(*) FILTER (WHERE failed_at IS NOT NULL) AS failed
FROM outbox.events
WHERE event_type IN ('PartnerPurged', 'UserPurged', 'CompanyPurged')
GROUP BY event_type;

-- P4. The migration's pre-check, read only: must return 0 and 0 (else the migration aborts).
SELECT count(*) FILTER (WHERE read_permission IS NOT NULL
                          AND read_permission <> 'employee_payment:read') AS other_permission,
       count(*) FILTER (WHERE action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel')
                          AND ((before IS NOT NULL AND NOT before ? 'amount')
                               OR (after IS NOT NULL AND NOT after ? 'amount')
                               OR NOT (personal_fields <@ ARRAY['/notes', '/amount']))) AS unexpected_shape
FROM audit.change_records
WHERE entity = 'employee_payment';

-- P5. WAL headroom (optional): free disk on the WAL volume must exceed ~20 KB x P2 total.
SELECT pg_size_pretty(sum(size)) AS wal_now FROM pg_ls_waldir();
```

### Deploy

- Startup applies the migration in one transaction under the purge advisory lock and `lock_timeout` 5 s. If a purge is running, the migration fails after 5 s and the single replica restarts in a loop until the purge ends (L2); wait for the purge to finish and restart. Nothing was changed by the failed attempt (rolled back, retried cleanly).
- Expect well under a few seconds at about 12k rows; WAL roughly 10-20 KB per updated row.

### Post-deploy check (Q1)

Run right after the deploy, again after any `requeue-failed` of `ActionPerformed`, and once more about 24 h later (L4). Both columns must be `0`.

```sql
SELECT count(*) FILTER (WHERE NOT ('/amount' = ANY (personal_fields))
                          OR read_permission IS DISTINCT FROM 'employee_payment:read') AS unmarked,
       count(*) FILTER (WHERE subject_ids && ARRAY(SELECT replacement_id FROM audit.purged_subjects
                                                   WHERE replacement_id IS NOT NULL)
                          AND ((COALESCE(jsonb_typeof(before -> 'amount'), 'null') <> 'null'
                                AND before -> 'amount' <> '"[anonymized]"'::jsonb)
                               OR (COALESCE(jsonb_typeof(after -> 'amount'), 'null') <> 'null'
                                   AND after -> 'amount' <> '"[anonymized]"'::jsonb))) AS clear_after_purge
FROM audit.change_records
WHERE entity = 'employee_payment'
  AND action IN ('finance.employee_payment.register', 'finance.employee_payment.cancel');
```

Also confirm the migration row: `SELECT version, success FROM audit._sqlx_migrations WHERE version = 20261105190000;` (adjust the table name if the release uses another migrator table).

Optional after the deploy: `VACUUM (ANALYZE) audit.change_records;` (maintenance only; autovacuum also cleans the dead tuples).
