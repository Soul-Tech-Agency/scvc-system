# ADR 0021: Employees without login as task responsibles (`tasks` person references)

**Status:** proposed, draft (2026-11-07, Software Architect), not built. It is built on the PO's recommendation **(a)** of Q-1 to Q-4, which the user has not answered yet. Each dependent part is marked **[Q-n]**.
**Deltas:** Delta 1 (2026-11-07), DBA E0 review: **approved with conditions C1 to C4** (`inbox/reports/alicerce-adr0021-e0.md`). The conditions are binding on E2/E4. The QA [Security] review comes later as another delta.
**Spec:** `docs/product/features/tasks-employees.md` on `build/po-tasks-employees` @ a142a3d9 (AC-1 to AC-15, backlog #77). AC-12 is this ADR's.
**Changes:** #35 decision 2 and `backend/crates/tasks/CLAUDE.md` Pending 1, which the `tasks` owner updates after acceptance.
**Topic docs (rules linked, not copied):** `backend/crates/tasks/docs/tasks.md`, `routines.md`, `areas-and-sectors.md`, `integration.md`; `backend/crates/staff/docs/employees.md`, `integration.md`.

## Context

Today every responsible is a **member**. `tasks.task_responsibles`, `routine_responsibles`, `routine_run_responsibles` and `sector_caretakers` store a `user_id`. `MemberDirectory` gives names and whether the person is still a member. The user wants to pick employees **without login** too (spec, "The request").

Facts from the code (`build/first-round` @ a22c9210):

1. **An employee** (`staff.employees`, #34) is an employment record:
   - `partner_id` is a `party` partner of type `Employee`, and it **never changes**;
   - `user_id` is optional: the linked account, set, changed or cleared by a manager;
   - `admitted_on`, `terminated_on`, and soft removal.
   - A **rehire** is a new record for the **same partner**, and the old record stays.
   - At most one record per partner is open (not terminated), and one per linked account.
2. So **the person is the partner**:
   - the employee record changes on rehire;
   - the account comes and goes with the link;
   - the partner stays.
3. **A member who is not an employee** (the owner, an office clerk) has a user and no employee partner.
4. **Who exposes staff data.** `staff` exposes `find_employee_partner_ids(company_id)` to `app` for the MCP's employee filter. It has no read of current employees for another module.
5. **The MCP privacy filter** (`backend/mcp/src/privacy.rs`) blocks, for scopes other than `full`, any answer that carries an employee's id, name or document ("A resposta foi bloqueada por conter um dado sigiloso.").

## Decision 1: how a responsible is identified (AC-12)

**A responsible is a person reference, `{ kind, id }`:**
- `kind = "employee"`: `id` is the employee's **partner id**. This is stable through a login linked or removed (AC-8), a termination (AC-7) and a rehire (#34).
- `kind = "member"`: `id` is the **user id** of a member who is **not** an employee.

**Canonical form on write.** A member user id whose account is linked to an employee record of the company (not removed; the most recent one) is stored as that employee's **partner**. So:
- João (employee with login) is stored once, as `employee`;
- picking "João" from the member list or the employee list gives the same reference;
- two references to the same person in one request collapse silently, keeping the first position, as repeated ids do today.

**Read normalization (no data migration).** Existing rows keep their user ids. On read, `tasks` maps each `member` reference whose user is linked to an employee to that partner, through the port in Decision 3. So:
- a task, a list and the summary show one person once (AC-8);
- a member who later becomes an employee is not counted twice;
- the next write of the task (any `PATCH` of its responsibles) stores the canonical form.

**Rejected:**
- **`employee_id`:** a rehire creates a new record, so the same person would become two (AC-12).
- **`user_id` for everyone:** an employee without login has no user.
- **The partner for everyone:** a member who is not an employee has no partner, and creating partners for members is out of scope.
- **Rewriting existing rows to partners in a migration:** that needs `staff` data inside a `tasks` migration, which crosses modules. Read normalization gives the same answers.

## Decision 2: storage

The change applies to `tasks.task_responsibles` (slice 1). It applies to `tasks.routine_responsibles`, `tasks.routine_run_responsibles` and `tasks.sector_caretakers` in slice 2 [Q-4].

- `user_id UUID NULL` (today `NOT NULL`), plus a new `partner_id UUID NULL`.
- `CHECK (num_nonnulls(user_id, partner_id) = 1)`.
- The primary key `(…, user_id)` is replaced by two partial unique indexes:
  - `(parent_id, user_id) WHERE user_id IS NOT NULL`;
  - `(parent_id, partner_id) WHERE partner_id IS NOT NULL`.
- A partial index `(partner_id) WHERE partner_id IS NOT NULL` sits next to the existing one on `user_id`, which stays (Minhas tarefas, the filters) [Delta 1].
- `position` is unchanged.
- No surrogate key: the partial uniques stay (DBA, Delta 1). Rows are reached only through the parent and are deleted and reinserted per parent, so nothing references a row by id. A plain unique with NULLs would not work, because NULLs are distinct.
- **Migration:** additive. Existing rows are unchanged. The order and the down migration are fixed by Delta 1 (C1, C3).

## Decision 3: the port to `staff` and names

`tasks` gains a port `EmployeeDirectory`. `app` implements it over a new `staff` query plus `party` names:

| Method | Returns |
|---|---|
| `current(company_id, today)` | the current employees: not removed, `admitted_on ≤ today`, `terminated_on` empty or `≥ today` (`staff`'s definition). Each one has `partner_id`, `user_id: Option`, and `name` (`None` when purged) |
| `people(company_id, partner_ids, today)` | for each partner: `name: Option`, `current: bool`, `terminated: bool` (has records, none current), and `user_id: Option` (the account linked to its **current** record) |
| `partners_of_users(company_id, user_ids)` | for each user linked to an employee record not removed, its partner (the most recent record) |

- **`staff`'s side:** one exported query, `find_employee_people(company_id, partner_ids | all, today)`, returns the rows above from `staff.employees`. Owner: the `staff` owner. `party` names come from the existing `find_partners`.
- **`access`** of an employee is "his current record's `user_id` is a member of the company now" (`MemberDirectory.members`). A terminated employee whose membership `party` removed (`EmployeeTerminated`) has no access.

## Decision 4: the picker read (AC-2)

`GET /tasks/people` → `{ data: [ { kind, id, name, access } ] }`, ordered by name, searchable with `q`.
- It holds the members now, minus those linked to an employee, plus every **current** employee, as `kind = "employee"` with `access` true or false.
- An employee with login shows **once** (AC-2).
- **Who:** the owner, `task:create` or `task:update`. In slice 2, also `routine:create`/`routine:update` and the sector permission that sets caretakers [Q-4]. No `member:read` or `employee:read` is needed.
- **Only `kind`, `id`, `name` and `access`.** No CPF, phone, function or dates. A test pins the key set.
- The screen shows "sem acesso" when `access` is false.
- It replaces `GET /member-names` as the source of this picker. `GET /member-names` stays for the other screens.

## Decision 5: the API shape (versioned addition)

- **Input.** `POST /tasks` and `PATCH /tasks/{id}` take `responsibles: [ { kind, id } ]` (1 to 10, as today).
  - `responsible_ids` (user ids) is still accepted, as `member` references canonicalized by Decision 1. Sending both answers 422 `invalid` on `responsibles`.
  - This keeps the current frontend and the assistant's tools working until they move.
- **Output.** Each responsible is `{ kind, id, user_id, name, member, access, status }`:
  - `user_id` is the member's id, or the employee's linked account (`null` without one). The existing `user_id`/`name`/`member` fields keep their meaning for members.
  - `status` is `"active"`, `"terminated"` ("desligado", AC-7) or `"removed"` (a member who left; "Funcionário removido" when the partner is purged, AC-9).
- **Filters.** `GET /tasks` takes `responsible_kind` + `responsible_id`. `responsible_id` alone stays a user id, and then also matches the employee that user is linked to.
  - `former_responsible=true` also lists tasks with an employee responsible who is no longer current (AC-7).
- **Errors.**
  - A `member` reference that is not a member now, or an `employee` reference that is not a current employee, answers 422 `invalid` on `responsibles`: "Escolha um membro ou um funcionário atual da companhia." (AC-3, replacing #35 AC-2's text).
  - An `id` of another company is refused the same way and reveals nothing.

## Decision 6: rules that read the reference (AC-5 to AC-9) [Q-1][Q-2]

- **"Is the caller a responsible?"** (status changes, get, observations; #35 AC-7) is true when the task holds the caller's user as a `member` reference, **or** an `employee` reference whose **current** record is linked to the caller's user (`people(…).user_id = caller`).
  - So Luiz moves his task the day his account is linked (AC-8), and stops when it is unlinked or his termination takes effect.
  - Pedro and Luiz without login move nothing. Ana with `task:update`, or the owner, moves it [Q-1 (a)].
  - Under Q-1 (b), the requester would be added here.
- **Minhas tarefas** (`GET /tasks/mine`) is the tasks holding `(member, caller)`, or `(employee, P)` where P's current record is linked to the caller. That is one `partners_of_users` lookup per request.
- **The month's summary [Q-2 (a)].** There is one line per **person**: `employee` references group by partner, and `member` references normalize through `partners_of_users`. Employees without login have their own line, by name. A task with three responsibles still counts once in each line and once in the total.
  - Under Q-2 (b), lines for employees without access would be left out.
- **Terminated (AC-7):** the name shows with "(desligado)" (`status`). The person keeps the tasks and the summary line, and cannot be named in a new task (AC-3).
- **Purged partner (AC-9):** `name: null`, shown as "Funcionário removido". `tasks` does not consume `PartnerPurged`; the reference stays as history, as a purged member's does today.
- **"Quem pediu"** stays a member (spec).
- **Messages [Q-3 (a)]:** none. `DailyReportReady.responsible_names` just includes employees' names.

## Decision 7: export, purge, audit

- **Export (AC-10).** `tarefas/responsaveis.csv` gains `kind` (`membro` / `funcionário`) and `partner id`, next to `user id`, which is empty for an employee reference. It is joinable with `companhia/membros.csv` and `funcionarios/`. `contents-and-format.md` is updated by `data_export`'s owner.
- **Company purge:** unchanged. The rows go with their tasks, and `CompanyPurged` is already consumed.
- **Audit:** `tasks.task.*` records hold the references `{ kind, id }`. There are no new personal fields: names are not stored.

## Decision 8: the assistant (AC-11), user question Q-5

- The use cases are the same, so the assistant registers and reads tasks with employee responsibles under the same rules (AC-2, AC-3), with names only.
- **Conflict with the MCP privacy filter** (fact 5). For connections whose scope is not `full`, any answer that names an employee (id or name) is **blocked**. With this ADR, a task with an employee responsible becomes unreadable for those scopes, and `GET /tasks/people` too. A `full` scope follows the member (user decision 2026-10-28) and reads them.

> **Q-5. O Claude conectado com acesso "somente consultar" esconde tudo o que cita funcionário (é a regra de privacidade dos funcionários). Com funcionários como responsáveis, as tarefas deles ficam invisíveis para esse acesso. O que fazemos?**
> - **(a) Manter a regra:** nessas conexões, as tarefas que têm um funcionário como responsável não aparecem; com acesso total aparecem. **Recomendo esta**: não abre exceção na proteção dos dados de funcionários.
> - (b) Abrir uma exceção só para o **nome** do funcionário nas tarefas (sem CPF, telefone ou função), para essas conexões também verem as tarefas.

- Under (b), the MCP filter gains a named exception for `tasks` answers, with its own QA [Security] review.

## Validation expectations

- **Identity:**
  - picking João from either list stores one `employee` reference;
  - a legacy `member` row for a user later linked to an employee shows once and counts once in the summary;
  - a rehire keeps the same reference;
  - linking an account puts the task in that user's Minhas tarefas and lets them move its status, and unlinking takes both away (AC-8);
  - the canonicalization on `PATCH` is tested.
- **AC-3:** a terminated, removed or other-company employee is refused with the new message; a current one is accepted.
- **AC-5 [Q-1]:** a task whose only responsibles have no login is moved only by the owner or `task:update`.
- **AC-6 [Q-2]:** summary lines per person.
- **AC-7 / AC-9:** `status` values; `former_responsible`.
- **Picker:** the exact key set; an employee with login appears once; the permissions.
- **Compatibility:** `responsible_ids` still works; sending both fields is refused.
- **Export:** the new columns; the purge with a second company.
- **Assistant:** under Q-5 (a), a non-`full` scope gets the privacy block on a task with an employee, and a `full` scope reads it.
- **Slice 2 [Q-4]:** caretakers, a finding's default responsibles skipping those who left (AC-14), and routine runs in nobody's Hoje until a login (AC-15).

## Slices

| Slice | Content | Owner | After |
|---|---|---|---|
| **E0** | DBA review of Decision 2 (**done**: approved with C1 to C4, Delta 1) | Database Architect | this ADR |
| **E1** | `staff` query `find_employee_people` | `staff` owner | E0 not needed |
| **E2** | `tasks` slice 1: storage for tasks, the port and its `app` adapter (shared file), the picker, rules, summary, export, API shape. Migration number from the DBA when E2 starts (after ADR 0019's 20261108100000+); DBA reviews the migration | `tasks` backend dev | E0, E1; Q-1 to Q-3 |
| **E3** | frontend picker and marks | frontend (Designer for "sem acesso" / "desligado") | API sketch (MSW now) |
| **E4** | slice 2: caretakers, findings, routines. DBA reviews its migration first (Delta 1, N3) | `tasks` backend dev + frontend | E2; Q-4 |

## Open questions

- **Q-1 to Q-4 (user):** built on (a).
- **Q-5 (user, new):** the MCP privacy filter (Decision 8). Recommended (a).
- ~~**DBA (E0):** the partial uniques versus a surrogate key; the index on `partner_id`.~~ Answered in Delta 1.

## Delta 1 (2026-11-07): DBA E0 review, approved with conditions

**Source:** Database Architect, `inbox/reports/alicerce-adr0021-e0.md`, on this ADR @ e537cf1f and the DDL at a22c9210 (`20261017230000_create_tasks_tables.up.sql`).
**Status:** accepted into the ADR. Decisions 1 and 3 to 8 are unchanged. Decision 2 is amended above.

**DBA answers:**
- Keep the two partial uniques. No surrogate key.
- Add a partial index on `partner_id`. Keep the existing `user_id` index.

### C1. Migration order (one migration, one transaction)

Postgres forces `NOT NULL` on primary key columns, so the key must go before `DROP NOT NULL`. There must never be a moment without a uniqueness guarantee. For `task_responsibles`, in this order:

1. `ADD COLUMN partner_id UUID NULL`.
2. `CREATE UNIQUE INDEX … (task_id, user_id) WHERE user_id IS NOT NULL`.
3. `CREATE UNIQUE INDEX … (task_id, partner_id) WHERE partner_id IS NOT NULL`.
4. `CREATE INDEX … (partner_id) WHERE partner_id IS NOT NULL`.
5. `DROP CONSTRAINT` the primary key.
6. `ALTER COLUMN user_id DROP NOT NULL`.
7. `ADD CONSTRAINT … CHECK (num_nonnulls(user_id, partner_id) = 1)`. Existing rows satisfy it. It is validated at once because the tables are small. `NOT VALID` + `VALIDATE` is allowed.

Steps 2 and 3 come before step 5. Slice 2 tables follow the same order with their own parent column.

### C2. Code that assumes `user_id NOT NULL` changes in the same wave (E2)

The DBA listed these places at a22c9210:
- `unit_of_work.rs:120`: the insert writes `partner_id`.
- `task_repository.rs:16`: `ARRAY(SELECT r.user_id …)` would return NULL elements into `Vec<Uuid>` and break the decode. Read `(kind, id)` pairs instead.
- `task_repository.rs:40`, `:44`, `:241`, `:251`: the filters follow Decisions 5 and 6.
- `export/mod.rs:218`: the new columns (Decision 7).
- `events/mod.rs:149`: the count.

Every row decode accepts a NULL `user_id`. No `ON CONFLICT` on the old key exists today. The E2 dev searches again at their base, because the line numbers may have moved.

### C3. The down migration is lossy: forward-fix only

- The down migration deletes the rows with a `partner_id`, or refuses to run if any exist, before it restores `NOT NULL` and the key. It states this in a comment.
- Once the first employee reference is written in production, a fault is corrected with a new forward migration. The down migration is never run in production.
- DevOps's publish guide for E2 says this.

### C4. Company isolation of `partner_id`

- The responsible tables have no `company_id`. Isolation comes from the parent (task, routine, run, sector), which is company scoped.
- `partner_id` refers to `party`/`staff` across modules, with **no foreign key**. That is correct for the bounded contexts. Note N1: there is no FK on `user_id` either, and a purged partner stays as history (Decision 6, AC-9).
- So every write of an `employee` reference is checked through `EmployeeDirectory.current(company_id, today)` (Decision 3), which keeps Decision 5's errors. The id from the request is never trusted.
- **Required test (E2, and E4 for each table):** a partner of company B, sent on company A, is refused with 422 `invalid` and the AC-3 message, and nothing is stored.

### Notes (not conditions)

- **N2.** Read normalization without a data migration is agreed (Decision 1). The summary groups in app code with one `partners_of_users` lookup per request. Revisit only if the summary is measured to be slow.
- **N3 (slice 2).** `routine_run_responsibles` is the largest table (one set of rows per run). Before E4, count its rows. If it is large, build its `partner_id` index in a separate migration that runs outside a transaction. The DBA reviews the slice 2 migration before E4.

### Validation added

- The migration applies on a copy with existing rows. The constraints are checked: two `user_id` rows for one task fail, two `partner_id` rows for one task fail, a row with both or neither fails.
- The down migration refuses to run, or deletes, as C3 says, and this is tested.
- The C4 test with another company.
- Repository decode with an employee-only task, which has no `user_id`.
