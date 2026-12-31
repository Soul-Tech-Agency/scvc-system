# ADR 0021: Employees without login as task responsibles (`tasks` person references)

**Status:** **accepted** (2026-11-07), slice 1 in build. Erratum 2 (2026-11-08) gives the E4 contract. The user answered **(a)** to Q-1 to Q-5 ("todas a", 2026-11-07). Deltas 1 to 3 are part of the decision. Q-n marks show which answer a part comes from.
**Deltas:** Delta 1 (2026-11-07), DBA E0 review: **approved with conditions C1 to C4** (`inbox/reports/alicerce-adr0021-e0.md`). The conditions are binding on E2/E4. Delta 2 (2026-11-07): QA [Security] review **changes required** (M1, M2, L1 to L4; `inbox/reports/lince-adr0021-security.md`) and the #77 design questions D-1 to D-5 (`build/design-tasks-employees` @ dc9fc592). Where Delta 2 amends a decision, the decision says so and Delta 2 holds the detail. Delta 3 (2026-11-07): QA [Security] recheck **approved** Delta 2 (0 High, 0 Medium, 2 Low, 1 Info; `inbox/reports/lince-adr0021-delta2-recheck.md`). Its Lows and D-1's conditions are E2 conditions. The user's answers (a) to Q-1 to Q-5 accepted the ADR on 2026-11-07.
**Spec:** `docs/product/features/tasks-employees.md` on `build/po-tasks-employees` @ a142a3d9 (AC-1 to AC-15, backlog #77). AC-12 is this ADR's.
**Changes:** #35 decision 2 and `backend/crates/tasks/CLAUDE.md` Pending 1, which the `tasks` owner updates after acceptance. `backend/crates/staff/docs/employees.md` (the `user_id` rule: linking also grants task responsible rights; Delta 2, L1), which the `staff` owner updates.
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
5. **The MCP privacy filter** (`backend/mcp/src/privacy.rs`), for scopes other than `full`, **redacts** employee data. It does not block it [Delta 2, M1]. It drops array items whose `id` is an employee partner id, keys whose value is an employee id, and keys ending in `name`/`_by` whose value is an employee name (with their `<prefix>_*` siblings). It answers "Este registro não está disponível para o assistente." only when the top-level `data.id` is an employee. "A resposta foi bloqueada…" is only for secret-shaped values.

## Decision 1: how a responsible is identified (AC-12)

**A responsible is a person reference, `{ kind, id }`:**
- `kind = "employee"`: `id` is the employee's **partner id**. This is stable through a login linked or removed (AC-8), a termination (AC-7) and a rehire (#34).
- `kind = "member"`: `id` is the **user id** of a member who is **not** an employee.

**Canonical form on write.** A member user id whose account is linked to the **current** employee record of the company (Decision 3's definition, the same one Decision 6 uses) is stored as that employee's **partner** [Delta 2, M2]. A member with no current employee record stays a `member` reference. So:
- João (employee with login) is stored once, as `employee`;
- picking "João" from the member list or the employee list gives the same reference;
- two references to the same person in one request collapse silently, keeping the first position, as repeated ids do today.

**Read normalization (no data migration).** Existing rows keep their user ids. On read, `tasks` maps each `member` reference whose user is linked to a **current** employee record to that partner, through the port in Decision 3. So:
- a task, a list and the summary show one person once (AC-8);
- a member who later becomes an employee is not counted twice;
- the next write of the task (any `PATCH` of its responsibles) stores the canonical form.

**Rejected:**
- **`employee_id`:** a rehire creates a new record, so the same person would become two (AC-12).
- **`user_id` for everyone:** an employee without login has no user.
- **The partner for everyone:** a member who is not an employee has no partner, and creating partners for members is out of scope.
- **Rewriting existing rows to partners in a migration:** that needs `staff` data inside a `tasks` migration, which crosses modules. Read normalization gives the same answers.

## Decision 2: storage

The change applies to `tasks.task_responsibles` (slice 1). It applies to `tasks.routine_responsibles`, `tasks.routine_run_responsibles` and `tasks.sector_caretakers` in slice 2 [Q-4 (a)].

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
| `partners_of_users(company_id, user_ids, today)` | for each user linked to the **current** record of an employee of `company_id`, its partner [Delta 2, M2]. Users linked to a record of another company are not returned |

- **`staff`'s side:** one exported query, `find_employee_people(company_id, partner_ids | all, today)`, returns the rows above from `staff.employees`. Owner: the `staff` owner. `party` names come from the existing `find_partners`.
- **`access`** of an employee is "his current record's `user_id` is a member of the company now" (`MemberDirectory.members`). A terminated employee whose membership `party` removed (`EmployeeTerminated`) has no access.

## Decision 4: the picker read (AC-2)

`GET /tasks/people` → `{ data: [ { kind, id, name, access } ] }`, ordered by name, searchable with `search` [Delta 2, L3].
- It holds the members now, minus those linked to an employee, plus every **current** employee, as `kind = "employee"` with `access` true or false.
- An employee with login shows **once** (AC-2).
- **Who:** any member of the company, as `GET /member-names`. An integration key gets 403 [Delta 2, D-1]. No `member:read` or `employee:read` is needed.
- **Only `kind`, `id`, `name` and `access`.** No CPF, phone, function or dates. A test pins the key set.
- The screen shows "sem acesso" when `access` is false.
- It replaces `GET /member-names` as the source of this picker. `GET /member-names` stays for the other screens.

## Decision 5: the API shape (versioned addition)

- **Input.** `POST /tasks` and `PATCH /tasks/{id}` take `responsibles: [ { kind, id } ]` (1 to 10, as today).
  - `responsible_ids` (user ids) is still accepted, as `member` references canonicalized by Decision 1. Sending both answers 422 `invalid` on `responsibles`.
  - This keeps the current frontend and the assistant's tools working until they move.
- **Output.** Each responsible is `{ kind, id, user_id, name, member, access, status }`:
  - `user_id` is the member's id, and **always `null` for an `employee` reference** [Delta 2, L2]. The existing `user_id`/`name`/`member` fields keep their meaning for members.
  - The task gains `caller_is_responsible: bool` for the screen's "is me" need.
  - `status` is `"active"`, `"terminated"` ("desligado", AC-7) or `"removed"` (a member who left; "Funcionário removido" when the partner is purged, AC-9).
- **Filters.** `GET /tasks` takes `responsible_kind` + `responsible_id`. `responsible_id` alone stays a user id, and then also matches the employee that user is linked to.
  - `former_responsible=true` also lists tasks with an employee responsible who is no longer current (AC-7).
- **Errors.**
  - A `member` reference that is not a member now, or an `employee` reference that is not a current employee, answers 422 `invalid` on `responsibles`: "Escolha um membro ou um funcionário atual da companhia." (AC-3, replacing #35 AC-2's text).
  - An `id` of another company is refused the same way and reveals nothing.

## Decision 6: rules that read the reference (AC-5 to AC-9) [Q-1 (a), Q-2 (a)]

- **"Is the caller a responsible?"** (status changes, get, observations; #35 AC-7) is true when the task holds the caller's user as a `member` reference, **or** an `employee` reference whose **current** record is linked to the caller's user (`people(…).user_id = caller`).
  - So Luiz moves his task the day his account is linked (AC-8), and stops when it is unlinked or his termination takes effect.
  - Pedro and Luiz without login move nothing. Ana with `task:update`, or the owner, moves it [Q-1 (a)].
- **Minhas tarefas** (`GET /tasks/mine`) is the tasks holding `(member, caller)`, or `(employee, P)` where P's current record is linked to the caller. That is one `partners_of_users` lookup per request.
- **The month's summary [Q-2 (a)].** There is one line per **person**: `employee` references group by partner, and `member` references normalize through `partners_of_users`. Employees without login have their own line, by name. A task with three responsibles still counts once in each line and once in the total.
- **Terminated (AC-7):** the name shows with "(desligado)" (`status`). The person keeps the tasks and the summary line, and cannot be named in a new task (AC-3).
- **Purged partner (AC-9):** `name: null`, shown as "Funcionário removido". `tasks` does not consume `PartnerPurged`; the reference stays as history, as a purged member's does today.
- **"Quem pediu"** stays a member (spec).
- **Messages [Q-3 (a)]:** none. `DailyReportReady.responsible_names` just includes employees' names.

## Decision 7: export, purge, audit

- **Export (AC-10).** `tarefas/responsaveis.csv` gains `kind` (`membro` / `funcionário`) and `partner id`, next to `user id`, which is empty for an employee reference. It is joinable with `companhia/membros.csv` and `funcionarios/`. `contents-and-format.md` is updated by `data_export`'s owner.
- **Company purge:** unchanged. The rows go with their tasks, and `CompanyPurged` is already consumed.
- **Audit:** `tasks.task.*` records hold the references `{ kind, id }`. There are no new personal fields: names are not stored.

## Decision 8: the assistant (AC-11), user question Q-5 [amended by Delta 2, M1]

- The use cases are the same, so the assistant registers and reads tasks with employee responsibles under the same rules (AC-2, AC-3), with names only.
- **Conflict with the MCP privacy filter** (fact 5, corrected). For connections whose scope is not `full`, the filter today would **silently drop** an employee responsible from the task (an empty list when he is the only one), from `GET /tasks/people`, and from the summary lines, while the totals still count him. That misleads the assistant. A `full` scope follows the member (user decision 2026-10-28) and reads them.
- **Decision:** silent removal is rejected. Under Q-5 (a), chosen by the user, the filter replaces each employee responsible with a placeholder that has no id and no name. The detail is in Delta 2, M1.

> **Q-5, answered (a) by the user on 2026-11-07** (text rewritten in Delta 2; the PO keeps the spec's wording). **O Claude conectado com acesso "somente consultar" não pode ver dados de funcionários. Com funcionários como responsáveis, o que ele vê numa tarefa assim?**
> - **(a) Manter a regra:** a tarefa aparece, mas o funcionário aparece como "funcionário (oculto)", sem nome. No resumo do mês, a linha dele também fica sem nome. Com acesso total, aparece o nome. **Recomendo esta**: não abre exceção na proteção dos dados de funcionários.
> - (b) Abrir uma exceção só para o **nome** do funcionário nas tarefas (sem CPF, telefone ou função).


## Validation expectations

- **Identity:**
  - picking João from either list stores one `employee` reference;
  - a legacy `member` row for a user later linked to an employee shows once and counts once in the summary;
  - a rehire keeps the same reference;
  - linking an account puts the task in that user's Minhas tarefas and lets them move its status, and unlinking takes both away (AC-8);
  - the canonicalization on `PATCH` is tested.
- **AC-3:** a terminated, removed or other-company employee is refused with the new message; a current one is accepted.
- **AC-5 [Q-1 (a)]:** a task whose only responsibles have no login is moved only by the owner or `task:update`.
- **AC-6 [Q-2 (a)]:** summary lines per person.
- **AC-7 / AC-9:** `status` values; `former_responsible`.
- **Picker:** the exact key set; an employee with login appears once; the permissions.
- **Compatibility:** `responsible_ids` still works; sending both fields is refused.
- **Export:** the new columns; the purge with a second company.
- **Assistant:** under Q-5 (a), the Delta 2 M1 tests on `privacy.rs`; a `full` scope reads the name. *Amendment (2026-12-10, #111 AC-8c, user decision P-016):* no scope reads it ([AC-8c](../product/features/mcp-assistant.md)).
- **Slice 2 [Q-4 (a)]:** caretakers, a finding's default responsibles skipping those who left (AC-14), and routine runs in nobody's Hoje until a login (AC-15).

## Slices

| Slice | Content | Owner | After |
|---|---|---|---|
| **E0** | DBA review of Decision 2 (**done**: approved with C1 to C4, Delta 1) | Database Architect | this ADR |
| **E1** | `staff` query `find_employee_people` | Bigorna @ Dev6 (`staff`) | E0 not needed |
| **E2** | `tasks` slice 1: storage for tasks, the port and its `app` adapter (shared file), the picker, rules, summary, export, API shape. Migration number from the DBA when E2 starts (after ADR 0019's 20261108100000+); DBA reviews the migration | Cinzel @ Dev7 (`tasks` backend) | E0 (done), E1 |
| **E3** | frontend picker and marks (design `build/design-tasks-employees` @ dc9fc592) | Caixilho @ Dev7 (frontend) | this ADR's API (MSW until E2) |
| **E4** | slice 2: caretakers, findings, routines (contract: Erratum 2; routines not built, see its Open items). DBA reviews its migration first (Delta 1, N3) | `tasks` backend dev + frontend (to assign) | E2 |

## Open questions

- None open for the user. Q-1 to Q-5 were answered (a) on 2026-11-07.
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

## Delta 2 (2026-11-07): QA [Security] review and #77 design questions

**Sources:**
- QA [Security], `inbox/reports/lince-adr0021-security.md`, on this ADR @ 35059852: changes required (0 High, 2 Medium, 4 Low, 2 Info). It was checked against code at a22c9210.
- #77 design, `frontend/docs/design/screens/tasks/employee-responsibles.md` on `build/design-tasks-employees` @ dc9fc592: questions D-1 to D-5.

**Status:** approved by QA [Security] (Delta 3), accepted with the ADR. Decisions 1, 3, 4, 5 and 8 and fact 5 are amended above.

### M1. The MCP filter redacts; it does not block (fact 5, Decision 8, Q-5)

**Fact (checked in `privacy.rs` at a22c9210).** `apply` redacts, as fact 5 now says. With Decision 5's shape, an `employee` responsible has `id` = partner id. So a non-`full` scope would silently lose him from `responsibles`, from `GET /tasks/people` and from summary lines keyed by partner, while the totals still count him.

**Options:**
- Silent redaction (today's behavior, no code). **Rejected:** the assistant gets a false set of responsibles and summary lines that do not add up. It could say "task 12 has no responsible".
- **(a') A placeholder without id or name. Chosen for Q-5 (a).** It shows no employee data, and the answer stays true.
- Omitting the whole task. **Rejected:** that hides members' work and information that is not personal.

**Behavior under Q-5 (a).** It applies to connections whose scope is not `full`, in `privacy.rs` before the generic `redact`, for the `tasks` operations whose bodies carry responsibles. These are the task get, list and mine operations, the summary, and an observation's `opened_task`. The E2 dev lists the exact operation ids from the generated OpenAPI.
- Each responsible with `kind = "employee"` becomes `{ "kind": "employee", "hidden": true }`. `id`, `user_id`, `name`, `member`, `access` and `status` are removed. Its position in the list stays.
- Each summary line with `kind = "employee"` becomes `{ "kind": "employee", "hidden": true }` plus its counts. Lines are not merged, so the totals still add up.
- `GET /tasks/people`: `employee` items are removed. A read-only connection does not write, so it does not need the picker.
- A request whose arguments carry an employee id or name (for example `responsible_kind=employee&responsible_id=<partner>`) is handled by the existing `mentioned_in` rule. Nothing is new there.
- A `full` scope is unchanged (`apply_full`). *Amendment (2026-12-10, #111 AC-8c, user decision P-016):* it hides employees as the others do ([AC-8c](../product/features/mcp-assistant.md)).

**Tests (in `backend/mcp`, testable without a database):**
1. A task get body with responsibles `[member Ana, employee Pedro]`, under a non-`full` scope: Ana is unchanged, Pedro becomes exactly `{kind:"employee", hidden:true}`, and the serialized body does not contain his partner id or his name.
2. A task list body where the only responsible is an employee: the list has one placeholder, not an empty list.
3. A summary body: the employee line keeps its counts without id or name, and the sum of the lines equals what it was before filtering.
4. `GET /tasks/people`: employee items are removed and members stay.
5. The same bodies under `full`: unchanged.

**Q-5 for the user.** The text above replaces the old one. The Product Owner rewrites the spec's Q-5 from the corrected fact. Under (a), the screen of a read-only connection is the assistant's answer: the task is visible, and the employee shows as "funcionário (oculto)".

### M2. Canonicalize only through the current record

Decision 1, Decision 3 (`partners_of_users`) and Decision 6 now use one definition: **the account linked to the partner's current record**.
- A member whose most recent employee record is terminated, removed or not yet admitted stays a `member` reference, both on write and on read. Examples: the owner with a terminated record, an ex-employee added again as an office clerk, a hire with `admitted_on` in the future.
- When that hire's admission date arrives, read normalization maps his legacy `member` rows to the partner. Nothing is rewritten.
- **Accepted consequence:** a reference written as `employee P` while P was current stays `P` after his termination. It shows "(desligado)" and no longer gives responsible rights (Decision 6), even if the same person is still a member. That is the record of what was assigned. A new pick of that person as a member creates a `member` reference.
- **Tests:** the owner with a terminated record stays `member` and keeps get, status and Minhas tarefas; an ex-employee added again as a clerk is `member`; a future admission is `member` until `admitted_on`, then it normalizes.

### L1. Linking an account grants task responsible rights

Linking an employee's account (which needs `employee:update` + `time_punch:update` and is audited) now also lets that user see and move the employee's tasks, and puts them in Minhas tarefas (Decision 6). Unlinking takes that away. The `staff` owner adds this to the `user_id` rule in `staff/docs/employees.md` (see Changes).

### L2. No linked `user_id` for an employee reference

- In every `tasks` output (task, list, mine, summary, `opened_task`), `user_id` is `null` for `kind = "employee"`. `access` covers the screen's need.
- The task gains `caller_is_responsible: bool` (Decision 6's rule for the caller). The screen uses it instead of comparing user ids.
- A test pins the key set of a responsible: `{ kind, id, user_id, name, member, access, status }`.

### L3. Picker search parameter

`GET /tasks/people` takes `search`, normalized as in `GET /member-names` (`list_names`). The audit records `search` as `"[anonymized]"`, as in every route. An integration key gets 403. A test checks the audit value.

### L4. Read-side isolation tests (E2)

These are added to C4's write test:
1. A user who is a member of company A and linked to an employee of company B stays `member` in A (`partners_of_users` filters by `company_id`).
2. `GET /tasks/people` on A lists no employee of B.
3. `GET /tasks?responsible_kind=employee&responsible_id=<partner of B>` on A returns an empty list, the same answer as for an unknown id.

### Info

- **I1:** the picker shows current employees' names and `access`. This is spec AC-2, and it is accepted with the pinned key set `{ kind, id, name, access }`. D-1 widens who reads it.
- **I2:** the export's `partner id` adds no new exposure. No change.

### D-1. Who reads `GET /tasks/people`

- **Answer:** any member of the company, as `GET /member-names`. An integration key gets 403. Decision 4 is amended.
- **Why:** the responsible of a task or a run can register a finding with an action (`observation:create`, or a responsible). `task:read` filters by responsible. In slice 2, routines and sectors use the picker too. So in practice anyone can need it, and a list of permissions would follow every caller of the picker. The data is the same as `/member-names` plus the current employees' names and `access`. There is no CPF, phone, function, date or account id.
- **QA [Security] point for the recheck:** this widens I1 from task writers to every member. The design's fallback to `MemberCombobox` on 403 is no longer needed after E2. Until E2, it stays in the MSW phase.

### D-2. Summary rows

- **Answer:** yes. Each line of the summary's per-responsible part carries the person as `{ kind, id, name, status, access }` plus its counts.
- During compatibility, `user_id` and `member` stay for `member` lines. `user_id` is `null` for `employee` lines (L2). There is one line per person (Decision 6, Q-2).

### D-3. A `PATCH` that keeps a terminated employee

- **Answer: accepted.** This is today's rule for a member who left (`update.rs`, "keeps a responsible who left but never adds one"). AC-3 checks only **added** references.
- "Added" is computed against the stored references **after read normalization**. So a legacy `member` U that is now shown as `employee P` and sent back as `{employee, P}` counts as kept, not added. A test covers that case.
- A purged partner kept as `{employee, P}` is accepted the same way. The rule "at least one responsible" is unchanged. The screen's rule that a current person must remain is the screen's own.

### D-4. An employee whose only record was removed

- **Answer:** `status = "terminated"`, the same mark "(desligado)". No new label is needed.
- **Rule:** for an `employee` reference, `status` is `"active"` when the partner has a current record. It is `"removed"` when the partner is purged (`name: null`, "Funcionário removido", AC-9). In every other case it is `"terminated"`: terminated, records removed, or no current record.
- Decision 3's `people().terminated` means "not current and not purged". The `staff` query E1 returns the rows needed for that, removed records included.

### D-5. A finding's action in `POST /observations` (and `PATCH`)

- **Answer:** the same shape. `action.responsibles: [ { kind, id } ]`, 1 to 10. `action.responsible_ids` is still accepted as `member` references. Sending both answers 422 `invalid` on `action.responsibles`.
- The validation is the same as `POST /tasks`: every reference is added, so AC-3 applies, with C4's check through `EmployeeDirectory.current`.
- The default when it is not sent (the sector's caretakers, skipping those who left) is slice 2 (AC-14, [Q-4]).

### Validation added

- The M1 tests 1 to 5 in `backend/mcp`.
- The M2 tests.
- The L2 key set and `caller_is_responsible`.
- The L3 audit value.
- The L4 tests 1 to 3.
- D-3: a kept terminated employee is accepted, a kept normalized legacy member is accepted, and an added terminated employee is refused.
- D-4: a removed-only record gives `terminated`.
- D-5: `action.responsibles`, `action.responsible_ids`, and both sent.

## Delta 3 (2026-11-07): QA [Security] recheck, conditions for E2

**Source:** QA [Security], `inbox/reports/lince-adr0021-delta2-recheck.md`, on this ADR @ 5a1735d8.
**Verdict:** approved (design): 0 High, 0 Medium, 2 Low, 1 Info. D-1 is acceptable under conditions.
**Status:** accepted with the ADR (user answers 2026-11-07). The conditions below bind E2, and E4 for the slice 2 bodies.

### N-L1. Hidden summary lines go last

- **Problem:** summary lines are ordered by name. A placeholder line between "Ana" and "Cassio" would reveal the range of the hidden employee's initial.
- **E2 condition:** after the M1 transform, `privacy.rs` moves every `{kind:"employee", hidden:true}` summary line to the **end**. Their relative order is stable and is taken from the counts (open, then total, descending), never from the name.
- **Test:** M1 test 3 also asserts that the hidden lines come after every visible line. Its fixture has the employee's name between two members' names, and the test checks that the order of the hidden lines does not follow their names.

### N-L2. The transform is not driven by an allowlist of operations

- **Problem:** if the placeholder transform ran only for listed operation ids, a missed or future operation would fall back to silent removal. Examples: the observations list with `opened_task`, and slice 2 routines, runs and caretakers.
- **E2 condition:** this replaces the "exact operation ids" sentence of Delta 2, M1. In any body of a `tasks_*` or `observation*` operation, under a non-`full` scope, `privacy.rs` replaces **every object with `kind == "employee"`**, at any depth, with the placeholder. A summary line keeps its counts. This happens before the generic `redact`.
- **One exception, by operation:** `GET /tasks/people` removes employee items instead (Delta 2, M1).
- **Test:** a body of a `tasks_*` operation that is not one of the task get, list, mine or summary operations is covered. The fixture is an observation list item with `opened_task.responsibles` that contains an employee, and the employee comes out as the placeholder.

### I-1 (expected in tests, no change)

- A member with a former, non-current employee record stays `member` (M2).
- But the MCP's employee set holds everyone who was ever an employee. So, under a non-`full` scope, the generic `redact` drops that member's `name` and keeps his `user_id`.
- This existing behavior is conservative. E2 tests expect it and do not "fix" it.

### D-1 conditions (they stay tested in E2)

`GET /tasks/people`, readable by any member, is accepted only with all of these:
1. The key set is pinned to exactly `{ kind, id, name, access }`.
2. Only **current** employees are listed. Terminated, removed and other-company employees are excluded.
3. An integration key gets 403.
4. The audit records `search` as `"[anonymized]"`.
5. Under a non-`full` MCP scope, employee items are removed.

Accepted residual: `access` tells any member whether an employee has a login. That is low sensitivity.

### Assignment

- E1 (`staff` query `find_employee_people`): Bigorna @ Dev6.
- E2 (`tasks` slice 1): Cinzel @ Dev7.
- E3 (frontend): Caixilho @ Dev7.

## Erratum 1 (2026-11-07): `opened_task` carries `caller_is_responsible` (changes Decision 5 and Delta 2, L2)

**Question.** E3 (frontend) raised it. Decision 5 and L2 add `caller_is_responsible` to "the task", which leaves out an observation's `opened_task`. Without the field, the screen compared `user_id`s, which is wrong for an employee with a linked account, because `user_id` is `null` for an `employee` reference (L2).

**Ruling: include it.** E2 already computes it: `Labels::caller_is_responsible`, with the caller set in the observation reads.
- **Where.** `opened_task` gains `caller_is_responsible: bool`, which is always present. That covers every body that embeds `OpenedTaskData`: the observation get and list, the observation `POST`/`PATCH` answers, and the daily report.
- **Semantics.** It is the same as the task's field, which is Decision 6's rule for the caller (`Actor::user_id()`).
  - **Member:** `true` when the task holds a `member` reference to the caller's user.
  - **Employee with a linked account:** `true` when the task holds an `employee` reference whose **current** record is linked to the caller's user (`partners_of_users`, Delta 2, M2). Unlinking or a termination without a current record makes it `false`.
  - A caller who is both is counted once. The value is still `true`.
  - **Integration key or system** (`user_id() = None`): always `false`.
  - **Assistant:** the caller is the connected member's user, so the value is computed for that user. The MCP filter (Delta 2, M1; Delta 3, N-L2) leaves the field alone, because it describes only the caller. Under a non-`full` scope, the employee entries become placeholders and the boolean stays.
- **Frontend.** It reads `caller_is_responsible` only. It never compares `user_id`, and it has no fallback. The field is required in the OpenAPI schema (`required = true`).
- **Test (E2).** An observation get with an `opened_task` whose responsible is an employee linked to the caller gives `true`. An unlinked employee gives `false`. An integration-key read gives `false`. The L2 key-set test covers the responsible only and is unchanged.

## Erratum 2 (2026-11-08): the E4 contract (slice 2: caretakers, a finding's default responsibles, routines and runs)

**Question.** Caixilho (E3 slice 2, frontend) asked for the slice 2 bodies. Decision 2 names the slice 2 tables and the Slices table names E4, but no decision gives the input or output of caretakers, routine responsibles or run responsibles. Caixilho proposed `caretakers: [{ kind, id }]`, the same shape as a task's `responsibles`. **Ruling: accepted, and the same shape applies everywhere in slice 2.**

**Facts checked** (`build/be-tasks-employees` @ a5f0a17a, `build/fe-tasks-employees`):
- Sectors are built. `RegisterSectorBody.caretaker_ids: Vec<Uuid>` and `UpdateSectorBody.caretaker_ids: Option<Vec<Uuid>>`. The answer is `caretakers: [PersonData { user_id, name, member }]`. The table is `tasks.sector_caretakers`, with primary key `(sector_id, user_id)`.
- A finding's default responsibles (`observation/mod.rs`) are the sector's caretakers that `MemberDirectory.members` still returns.
- **Routines and runs are not built.** `docs/routines.md` describes them, but no migration creates `tasks.routines`, `routine_responsibles` or `routine_run_responsibles`. There is no use case, no route, no job and no screen. `RecordOf::restore("routine_run", …)` is refused. Delta 1 N3 ("count `routine_run_responsibles`") therefore has no table to count.
- `privacy.rs` already transforms every `tasks_*` operation (N-L2). The sector operations are `tasks_sector_*`, so they are covered with no new code.

### E2.1 The person reference in slice 2

Every slice 2 person is Decision 1's reference, `{ kind: "member" | "employee", id }`, with:
- the canonical form on write (Decision 1, Delta 2 M2);
- read normalization;
- the "added versus kept" rule (Delta 2 D-3);
- the AC-3 check through `EmployeeDirectory.current` (Delta 1 C4).

Every output item is exactly `ResponsibleData`: `{ kind, id, user_id, name, member, access, status }`. `user_id` is `null` for `employee` (L2). There is no new type and no new name: the frontend reuses the task types.

### E2.2 Sectors: caretakers (AC-13)

**`POST /sectors`** (`tasks_sector_register`). Who: unchanged (owner or `sector:create`).
- It takes `caretakers: [ { kind, id } ]`, 0 to 3, optional (absent = `[]`).
- `caretaker_ids: [uuid]` is still accepted as `member` references until the frontend moves.
- Sending both answers 422 `invalid` on `caretakers`, "Envie os responsáveis em um só campo." (E2's `BOTH_SENT`)
- Repeats, after canonicalization, collapse silently and keep the first position (as today).

**`PATCH /sectors/{id}`** (`tasks_sector_update`). Who: unchanged (owner or `sector:update`).
- It takes `caretakers` or `caretaker_ids`. Absent = unchanged, and `[]` clears.
- The "both" and repeat rules are the same as `POST`.
- **Kept versus added (D-3):** a caretaker already on the sector (after read normalization) is kept even if they left or were terminated. Only added references are checked.

**Errors** (the `field` is `caretakers`, or `caretaker_ids` when the request used it):

| When | Status / code | Message |
|---|---|---|
| more than 3 after collapsing | 422 `invalid` | Escolha no máximo 3 responsáveis pelo setor. (unchanged) |
| an added `member` that is not a member now, an added `employee` that is not current, or an id of another company (reveals nothing) | 422 `invalid` | Escolha um membro ou um funcionário atual da companhia. (AC-3) |
| unknown `kind`, a non-uuid `id`, or an extra key | 400 `bad_request` (`deny_unknown_fields`, as `PersonRefBody`) | — |

The other sector errors (`sector_name_in_use`, the area, the frequency, `version` 409) are unchanged.

**Output.** `tasks_sector_register`, `_get`, `_list` and `_update` answer `caretakers: [ResponsibleData]`, in stored order after normalization (one person once).
- **Versioned change:** `user_id` becomes nullable, and `kind`, `id`, `access` and `status` are added.
- The areas screen's caretaker column reads `name` plus `status`/`access`, as the task marks do: "(desligado)", "sem acesso", "Funcionário removido".

**Picker.** Use `GET /tasks/people` (Decision 4, D-1). No sector-specific read.

### E2.3 A finding's default responsibles (AC-14)

The input is unchanged (D-5). `POST`/`PATCH /observations` take `action.responsibles` or `action.responsible_ids`.

When neither is sent, the task's responsibles are the sector's caretakers after read normalization, in order, keeping only those whose `status` is `"active"`:
- a `member` reference whose user is still a member;
- an `employee` reference whose partner has a current record, **with or without login**.

The task then follows AC-5: an employee without login does not move it.
- If none is left: 422 `invalid` on `action.responsibles`, "Escolha pelo menos um responsável." The field was `action.responsible_ids` before. The frontend shows this error on the action's responsible picker.
- The stored references are the canonical ones. A legacy member caretaker now linked to a current employee is stored as `employee`.
- **Who:** unchanged (observations.md: the right to record the observation is enough, and `task:create` is not needed).

### E2.4 Routines and runs (AC-15): contract fixed, build blocked on scope

This is the contract the routine API must have **when routines are built**. Until then the frontend may build against MSW only. Who builds routines (the #35 routines slice: backend use cases, routes, the `CreateRoutineRunsUseCase` job and screens) is **a scope decision for the Maestro/PO**, not part of this erratum. It is listed under Open items.

**Routes** (`docs/routines.md`, unchanged except for persons). The operation ids are `tasks_routine_*` and `tasks_routine_run_*`, so they stay under the N-L2 `tasks_` prefix.

**`POST /routines`** (owner or `routine:create`) and **`PATCH /routines/{id}`** (owner or `routine:update`):
- They take `responsibles: [ { kind, id } ]`, 1 to 10. On `PATCH`, absent = unchanged.
- **There is no `responsible_ids`.** The route is new, so there is nothing to keep compatible. An unknown key is 400.
- Errors on `responsibles`, 422 `invalid`:
  - "Escolha pelo menos um responsável." (0 after collapsing);
  - "Escolha no máximo 10 responsáveis.";
  - AC-3's message for an added reference that is not current, or one from another company.
- Kept versus added follows D-3, as for tasks.

**Routine output:** `responsibles: [ResponsibleData]`. A routine has no `caller_is_responsible`, because reading it needs `routine:read`.

**How runs are made:**
- A run copies the routine's **stored** references when the run is made, normalized or not. A terminated employee kept on the routine stays on the new runs and shows "(desligado)".
- The run's `responsibles` are read-normalized like a task's.

**Run output** (`GET /routine-runs`, `/routine-runs/mine`, `/routine-runs/{id}`, and the conclude answer):
- `responsibles: [ResponsibleData]`, plus `caller_is_responsible: bool`. The field is required, with Erratum 1's semantics; it is `false` for an integration key or the system.
- `concluded_by` stays a **user** `{ user_id, name, member }`, as "Quem pediu" does. Only a logged-in member concludes.

**Who** (Decision 6, applied to runs):
- **Run get and conclude:** owner, `routine:read` (get) or `routine:update` (conclude), or `caller_is_responsible`. That means a `member` reference to the caller, or an `employee` reference whose current record is linked to the caller.
- **Hoje** (`GET /routine-runs/mine`): today's runs that hold `(member, caller)`, or `(employee, P)` where P's current record is linked to the caller. That is one `partners_of_users` lookup.
  - So a run whose only responsibles have no login is in nobody's Hoje, and only the owner or `routine:update` concludes it (AC-15).
  - Linking an account brings the runs in. Unlinking takes them out (AC-8).

**Filters.** `GET /routines` and `GET /routine-runs` take `responsible_kind` + `responsible_id`, as `GET /tasks` does (Decision 5):
- `responsible_id` alone is a user id that also matches the employee linked to that user;
- an id of another company gives an empty list (L4.3).

**Day report.** A run not done is "Não feita", with the responsibles' names, employees included (Decision 6, Messages). Under a non-`full` MCP scope, each employee becomes the N-L2 placeholder.

**Storage.** The routine tables do not exist yet, so they are **created** in the Decision 2 shape. There is no conversion and C1's order is not needed:
- `user_id UUID NULL`, `partner_id UUID NULL`;
- `CHECK (num_nonnulls(user_id, partner_id) = 1)`;
- the two partial uniques, on `(routine_id, …)` and `(run_id, …)`;
- partial indexes on `partner_id`, and an index on `user_id` (Hoje).

N3 is satisfied trivially: the table is empty when it is created, so the indexes go in the same create migration. The DBA reviews that migration before it is merged (Delta 1, N3). C3 does not apply, because the down migration drops new tables.

### E2.5 Storage, audit, export and assistant for sectors

- **Migration (`sector_caretakers`).** One migration, one transaction, in Delta 1 C1's order with `sector_id`. The down migration follows C3. Its number comes from the DBA when E4 starts, after 20261108200000. The DBA reviews it before E4 (N3).
  - C2 applies: every read of `sector_caretakers.user_id` (sector repository, observation default, export, events, the daily report) reads `(kind, id)` pairs.
- **Audit:** `tasks.sector.register`/`update` record `caretakers` as `[{ kind, id }]`, with no names (Decision 7).
- **Export:** the `responsaveis.csv` rows for Setor, Rotina and Execução da rotina get Decision 7's `kind` and `partner id` columns.
- **Assistant:** there is no new code. N-L2 already covers `tasks_sector_*`.

### Tests (E4 backend), in addition to Validation expectations

1. **Sector:**
   - `caretakers` with a member, an employee without login, and an employee with login sent as a member: stored as 3 canonical references, and the answer has the pinned key set;
   - `caretaker_ids` still works;
   - sending both is 422;
   - a 4th caretaker is 422;
   - a terminated or removed employee is 422 when added and accepted when kept;
   - **C4:** a partner of company B on company A is 422 with the AC-3 message, and nothing is stored.
2. **Finding default (AC-14):**
   - caretakers `[member who left, employee terminated, employee without login, member]` give a task with `[employee without login, member]`, in that order;
   - all left gives 422 on `action.responsibles`;
   - a legacy member caretaker linked to a current employee is stored as `employee`.
3. **MCP:** a `tasks_sector_get` body with an employee caretaker under a non-`full` scope gives the placeholder (N-L2).
4. **Migration:** C1's constraint checks on `sector_caretakers`, and C3's down test.
5. **Routines, when built:**
   - C4 for `routine_responsibles`;
   - AC-15 Hoje: a run of an employee without login is in nobody's `mine`; after linking it is in the user's `mine`, and after unlinking it is gone;
   - a responsible with login concludes, and one without login cannot;
   - `concluded_by` is the user;
   - the run's `caller_is_responsible` for member, linked employee and integration key;
   - the `responsible_kind` filters.

### Frontend (E3 slice 2)

- **Sector form:**
  - send `caretakers: [{ kind, id }]` from the people picker, never `caretaker_ids`;
  - show the 422 on `caretakers` (a legacy field name in an error maps to the same control);
  - keep a caretaker who has left only when they were already on the sector.
- **Areas list:** the caretaker column reads `name` and the marks from `ResponsibleData`.
- **Observation action:** when responsibles are not sent, show the default 422 on the action's responsible control.
- **Routines and runs:** MSW only, with this shape, until the routine backend exists.
  - Hoje and the run's actions read `caller_is_responsible` only, and never compare `user_id` (Erratum 1).

### Open items

- **Scope (Maestro/PO):** routines and runs are documented in `docs/routines.md` but not built. AC-15 cannot be delivered until someone builds the routine backend (tables, use cases, routes, job), with this contract from the start, plus its screens. Until a scope decision says otherwise, E4 = sectors + the finding default.
- **DBA:** the migration number for `sector_caretakers`.
