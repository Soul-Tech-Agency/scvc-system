# staff: integration

## Concurrency

- `Employee` and `TimePunch` have a `version` (see Concurrency in `backend/docs/database.md`).
- Adding, changing, or disregarding a punch, and closing or reopening a month, lock the employee's row (`FOR UPDATE`) first, so a closing never races an adjustment of the same month. An own punch locks it too, so two taps at once are written one after the other.
- The order of a punch and a closing (see A closed month never changes in `docs/time-clock.md`) is decided under that lock. An own punch takes its time after reading the closed months, and re-checks them under the lock: a month closed meanwhile answers 409 `conflict`, and the employee punches again. A closing re-checks under the lock that no punch was recorded at or after its time: if one was, it answers 409 `conflict`, and the manager closes again.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `find(company_id, ids)`: the `name`, `document`, and `types` of the partners that exist and aren't removed | `party::find_partners` and `party::find_partner_details` |
| `MembershipDirectory` | `is_member(company_id, user_id)`; `phones(company_id, user_ids)`: each linked account's phone, for the members among them; `user_names(user_ids)`: the names of the users who adjusted, closed, or reopened (users not removed, members or not) | `party::find_membership`, `party::find_member_contacts`, and `party::find_user_contacts` |
| `CompanyDirectory` | `find(company_id)`: the company's `name` and `document`, for the sheet's header | `party::find_companies` |

Internal, not implemented by `app`: the `Clock` trait (`application/ports/clock.rs`), the server's time of an own punch. The router builds its system implementation (`infra/clock.rs`); tests use a fixed one.

## Gateways

Second slice only (`docs/face-check.md`): the shared `FileStorage` (`crates/shared_kernel/docs/file-storage.md`, feature `storage`) and `FaceVerification`.

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company(company_id)` | The company's files for its data export, in `funcionarios/`. `funcionarios.csv`: id, partner id, kind (`Registrado` or `Diarista`), function, admission, termination, linked user id, notes, created at, removed at; the name and CPF are in `companhia/parceiros.csv`, joined by the partner id. `marcacoes_de_ponto.csv`: id, employee id, date and time with seconds, origin (`Funcionário` or `Gestor`), disregarded (`Sim`/`Não`), created at; with the second slice, the check's status, cause, and review. `ajustes_de_ponto.csv`: id, punch id, kind (`Inclusão`, `Alteração`, `Desconsiderada`), before, after, reason, user id, at. `meses_fechados.csv`: id, employee id, month (`mm/aaaa`), signed on, closed by, closed at, reopened at, reopened by, reason. With the second slice, `consentimentos.csv`: id, employee id, given on, recorded by, revoked on. Never a photo. Removed employees are included with the date they were removed. The format is that of `crates/data_export/docs/contents-and-format.md`, read in one `REPEATABLE READ` transaction; it reads a removed company. Only stored data, no computed hours | `data_export`, through its `CompanyDataSource` port |
| `find_employee_partner_ids(company_id)` | the partner ids of every employee record of the company, terminated and removed ones included | `app`, for the MCP server's employee filter (`GET /assistant/employees`) |
| `find_employee_people(company_id, partners, today)` | `partners` is `All` or `Only(ids)`. One `EmployeePerson` per partner with an employee record in the company, removed and terminated ones included, ordered by partner id: `partner_id`, `current` (a current record on `today`, see Employee in `docs/employees.md`), and `user_id`, the account linked to that current record (`None` without a current record, whatever older or future records hold). Ids of another company or without a record are left out. Never the name, CPF, phone, function, or dates (ADR 0021, Decision 3 and Delta 2 M2) | `app`, for `tasks`' `EmployeeDirectory` (ADR 0021): current employees, people by partner, and partners of users. The caller validates every `employee` reference through it, never trusting an id from a request |

## Events

**Publishes** (second slice of the employees' feature)

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `EmployeeTerminated` | when a termination takes effect (see Terminating in `docs/employees.md`) | `company_id`, `employee_id`, `user_id: Option<Uuid>`, `terminated_on` | `party` (removes the membership, never an owner's) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyPurged` | `party` | deletes all of the company's employees, punches, adjustments, closings, and, with the second slice, consents and photos (`delete_prefix("staff/<company_id>/")` first, then the rows; the data went to its export first, photos excepted); one `ActionPerformed` (`staff.company_purged`) with counts |
| `PartnerPurged` | `party` | for each employee of that partner: clears `job_title` (to an empty text) and `notes`, keeps the dates, punches, and closings (labor records are usually kept for years); with the second slice, deletes his reference photo and pending photos; one `ActionPerformed` (`staff.partner_purged`) with counts |

## Jobs

A daily job (`System`, run by `app`), with the second slices: publishes `EmployeeTerminated` for each termination whose effect day came and wasn't published yet (`staff.employees` gains `termination_published_at`, nullable); deletes the reference photos of employees whose termination took effect; turns the `PendingReview` checks older than 30 days into `Unreviewed` and deletes their photos; retries the deletions that failed. Each run records one `ActionPerformed` with counts.

## Audit

Every record carries the employee's partner and linked user in `subject_ids`, so `PartnerPurged` and `UserPurged` anonymize them. Personal fields: `job_title`, `notes`, and every `reason`. Photos never go into a record.

## Tables

| Table | Description |
|---|---|
| `staff.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
