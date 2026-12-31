# staff: employees

An employee is a person who works for the company: registered (CLT), PJ (a contractor paid through his company, who may have a CNPJ), or a diarista, a day laborer paid per day worked. His personal data (name, CPF, phone, address, payment accounts) lives in `party`, as a partner of type `Employee`; this module keeps his employment: kind, function, admission, termination, and the account he logs in with on his phone. The access itself is a `party` member (see Member in `crates/party/docs/companies-and-members.md`): the employee signs up on his phone (an e-mail is optional), and a manager adds him as a member and links the account here.

## Entities

### Employee

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| partner_id | `Uuid` | a partner of the company, not removed, with the type `Employee` (`PartnerDirectory`); without the type, `DomainError::Rule` with code `partner_not_employee`; never changes |
| kind | `EmploymentKind` | required: `Registered`, `Contractor` (PJ) or `DayLaborer`; never changes (see Diaristas) |
| salary | `Option<SalaryTerms>` | required for `Registered` and `Contractor` on register, refused for `DayLaborer`; optional on employees registered before it existed (AC-26); see `docs/salary.md` |
| user_id | `Option<Uuid>` | the linked account; when set by a request, the user must be a member of the company then (`MembershipDirectory`; `DomainError::Rule` with code `not_a_member`), except in the release of the time clock, whose account becomes a member right after (`docs/time-clock-invitation.md`); `None` for an employee without access; setting, changing, or clearing it (in `register` or `update`) also needs `time_punch:update`, because the linked account acts as the employee himself on his punches: without it, 403 `forbidden`, even for the caller's own account |
| job_title | `String` | required (Função, e.g., "Operador de secador"); see Text fields in `CLAUDE.md` |
| admitted_on | `NaiveDate` | required (for a diarista, the first day he worked, shown as "Início"); not after the date of his first valid punch |
| terminated_on | `Option<NaiveDate>` | his last day of work (for a diarista, shown as "Fim"); not before `admitted_on` nor before the date of his last valid punch (`DomainError::Invalid` on `terminated_on`) |
| notes | `Option<String>` | see Text fields in `CLAUDE.md` |
| expected_to_punch | `Option<bool>` | whether he appears on the day view on a day without a punch, so his absence shows (FOL F16, user 2026-12-29: chosen per person); `None`, the default of everyone, follows the kind: only `Registered` appears; it never hides who punched. Hours, salary, payroll, the closing and the notices never read it |
| cost_center_id | `Option<Uuid>` | his sector (FOL F14, user 2026-12-29): the payroll cost center where his employer cost goes when no division of his was recorded. A new one must exist in the company, not removed (`CostCenterDirectory`; 404 `not_found`); the current one is never checked again. `None`, the default of everyone, sends the cost to Administrativo, marked for review. It is no salary data: `employee:create`/`:update` set it and `employee:read` sees it. It is a current value: payroll copies it to each month when the month's first run is recorded (a vacation run counts), so a change is for the months without a recorded run; a month that has one is changed in payroll's division. Changing the kind keeps it, except to `day_laborer`, whose form has no sector |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

- **Current employee:** not removed, `admitted_on` on or before today, and `terminated_on` empty or today or later (Brasília's today). Only a current employee punches (`docs/time-clock.md`), and the account linked to him is "the employee himself" (see `CLAUDE.md`).
- **Status** (computed, shown on the screens): `Active` ("Ativo") while `terminated_on` is empty or today or later; `Terminated` ("Desligado em dd/mm/aaaa") after.
- **Uniqueness**, among employees not removed and without `terminated_on`: one per partner (`DomainError::Rule` with code `employee_exists`) and one per linked account (`employee_account_in_use`).
- **Rehire:** a new employee for the same partner, once the previous one has `terminated_on`; its `admitted_on` must be after that date (`DomainError::Invalid` on `admitted_on`, "A admissão deve ser depois do último desligamento desta pessoa."). The old record stays.
- **No overlap:** the periods of one partner's employees not removed (from `admitted_on` to `terminated_on`, open when it is empty) never overlap. A `register`, `terminate`, or `update` that would make two of them overlap answers 422 `invalid`.
  - On `admitted_on`, with the rehire's message. Examples: an admission moved back into an earlier record's period, or a register for a partner whose terminated record ends on or after the new admission.
  - On `terminated_on`, "O desligamento não pode passar da admissão do vínculo seguinte desta pessoa.". Examples: a termination moved past the next record's admission, or a termination undone (`terminated_on: null`) while a later record exists.
  - A register while the partner has a record without `terminated_on` still answers `employee_exists`.
- **A closed month keeps its sheet:** an admission, a termination (set, moved or undone) or a change of kind that would change what a closed month shows is refused (`month_closed`), and so is removing him with a closed month; see `docs/expected-hours.md`.
- A removed member keeps his link: it gives nothing, because the access is the membership. A removed or purged partner leaves the employee with `partner_name` `null`.
- **The link also makes him a task responsible** (ADR 0021, Delta 2 L1): the account linked to a partner's **current** employee record sees and moves the tasks that have that employee as a responsible, and has them in Minhas tarefas (`tasks`, through `find_employee_people` in `docs/integration.md`). Unlinking, a termination that has passed, or a removal takes that away. A link on a terminated, removed, or not yet admitted record gives nothing.

### Diaristas

Decided by the user: there are diaristas (day laborers), and they may punch the clock too. They follow the same rules as registered employees, field for field:

- The same record. A diarista is a partner of type `Funcionário` (with CPF and phone, as every partner), with a function (e.g., "Serviços gerais", "Colheita") and a start date. Nothing is required of a registered employee that a diarista lacks, and nothing extra is asked of him.
- **Not terminated per day.** A diarista stays `Active` between the days he works. He is terminated only when he won't come back, the same way, with the same effects on his access (see Terminating).
- **The kind of a record never changes; the person changes kind with a new record.** See Changing the kind.
- **The time clock is optional.** A diarista with an account punches like anyone (`docs/time-clock.md`): his sheet's days with punches are his days worked. One without an account isn't in the time clock: his days are on his pay (`Diária`, with the number of days, in `crates/finance/docs/employee-payments.md`).

### Value objects

- `EmploymentKind`: `Registered` ("Registrado"), `Contractor` ("PJ") or `DayLaborer` ("Diarista"). Stored as `registered` / `contractor` / `day_laborer`. Old code can't read `contractor`: roll forward only, single replica during the rollout (ADR 0015, E1-L7).
- `SalaryTerms`, `SalaryDueRule`: see `docs/salary.md`.

## Terminating

- `terminate` sets `terminated_on` (or changes it). Undoing a termination entered by mistake is `update` with `terminated_on: null`, allowed while the uniqueness and the no-overlap rule above still hold.
- A Saída after `terminated_on` (a night shift ending the morning after the last day) is neither punched nor added: the manager first moves `terminated_on` to that day, then adds the punch (`docs/time-clock.md`).
- Once the termination takes effect, the former employee loses "Meu ponto" and his own sheets (`not_an_employee`); the managers keep them.
- **Access (user, 2026-11-26):** the access ends by itself. The termination takes effect the day after `terminated_on` (Brasília). Then `staff` publishes `EmployeeTerminated` (`company_id`, `employee_id`, `user_id`, `terminated_on`): at once, from `terminate`, when that day has already come; otherwise from the daily job (see Jobs in `docs/integration.md`), once per termination. `party` removes the linked user's membership, never an owner's (see `remove_employee_access` in `crates/party/docs/companies-and-members.md`). Undoing the termination afterwards doesn't give the access back. The screens only say what will happen: they offer no removal.
- **The date in force decides (user, 2026-12-24):** every change of `terminated_on` (undone or a new date) clears `termination_published_at`, so the new date publishes again when it takes effect, even if the access was already ended once (rejected: only the undo clears it; never publishing again).
- **Rehired with the same account (user, 2026-12-24):** a termination doesn't end the access while the same account is linked to another employee record of the company, not removed and not ended (no `terminated_on`, or one that is today or later; an admission still to come counts) (rejected: publishing as for anyone). The other record may be of another partner, for example the person's own CNPJ (PJ), and may start on the last day or before it, because the no-overlap rule is per partner. `user_rehired` in the employee answers says so, and the page shows "Ele foi admitido de novo e continua com o acesso.".
- **A removed employee record publishes nothing (user, 2026-12-24):** it was a mistake; the manager handles that account in Membros (rejected: publishing it).
- **Terminations already in effect at #88's release (user, 2026-11-26):** the job's first run publishes `EmployeeTerminated` for every termination already in effect; `party` keeps the membership of a user added back as a member after `terminated_on` (rejected: removing them all; publishing only terminations from the release on).
- **Owner linked (user, 2026-11-26):** when the linked user is an owner of the company, the termination screen warns the manager that this person keeps the access (an owner is never removed); the text goes in #88's spec (rejected: staying silent).
- The reference photo of the face check is deleted when the termination takes effect (see `docs/face-check.md`).
- **While the rehire exists, the old termination waits:** `staff` neither marks nor publishes it. When the other record is removed, unlinked, or ends, the old termination is due, and the next daily run publishes it; an ended record never holds another one's termination. `staff` looks for the other record when it publishes, not when `party` handles the event. A rehire saved between the two (normally seconds) isn't seen, and the access ends; the manager adds the person back as a member.
- **An account linked after the publication:** linking an account to a record whose termination was already published publishes nothing, so its access stays; the manager removes it in Membros, or changes `terminated_on`, which publishes again. The employee's page shows the access that is left.
- **The access ends right after the answer, not in it:** `party` handles `EmployeeTerminated` asynchronously, so the answer of `terminate` (or `update`) can still say `user_is_member: true` when the termination is already in effect; a read some seconds later says `false`.

## Changing the kind

`change_kind` (FOL F11, FOL-01, user 2026-12-29) moves a person between `Registered`, `Contractor` and `DayLaborer`, in any direction. In one transaction the current record ends the day before `starts_on` and a new one opens on it, with the same partner, account, function, remarks and day-view choice, and the salary fields the new kind needs.

- The punches, sheets, launched months and payments stay with the record they were made in.
- The access isn't interrupted: the new record exists before the termination could be published.
- `starts_on` is after the first day in the current kind and after the last valid punch; the refusal names the day.
- **Who has a salary changes only on the 1st of the current month or of a later one**, so no month has two salaries of the same person. The months already launched from `starts_on` on are withdrawn and launched again by the new record. One with any payment refuses the change.
- A new salary follows the register's rules: the first month is proportional, and a month past its due date is asked about.
- What was typed for a withdrawn month alone (lines, an edited amount) goes with it; the repeating lines are the person's, so they stay.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `employee:create` | see Employee; `kind` required (the screen proposes `Registrado`); `user_id` optional, and needs `time_punch:update` too; a `Registrado` or `PJ` also needs `employee_payment:read` + `employee_payment:create` and the salary (`docs/salary.md`) |
| get / list | owner or `employee:read` | `list` filters: `status` (`active`, the default, `terminated`, or `all`), `kind`, and `partner_id`; ordered by `admitted_on DESC, id DESC` |
| get_own | the employee himself | `GetOwnEmployeeUseCase`: the current employee linked to the caller in the active company; `notes`, which the manager wrote about him, is `null` without `employee:read`; `not_admitted_yet` when there is none and the caller's next record has a later `admitted_on`; 404 `not_found` otherwise |
| update | owner or `employee:update` | not `kind` (an unknown field, 400 `bad_request`); `job_title`, `admitted_on`, `notes`, `expected_to_punch` (`null` follows the kind again), `cost_center_id` (`null` leaves no sector), `user_id` (link another account, or `null` to unlink; a change needs `time_punch:update` too), and `terminated_on: null` (undo a termination); see Employee |
| terminate | owner or `employee:update` | `TerminateEmployeeUseCase`: sets `terminated_on`; see Terminating; withdraws the salary months after the one that pays the termination month |
| change_kind | owner or `employee:update` + `employee:create` | `ChangeEmployeeKindUseCase`; a new `Registrado` or `PJ` also needs `employee_payment:read` + `employee_payment:create`; see Changing the kind |
| remove | owner or `employee:delete` | only while he has no punch and no closed month (`DomainError::Rule` with code `employee_has_records`); for an employee registered by mistake; one who left is terminated, not removed; withdraws every unpaid salary month |
| purge | owner only | only while he has no punch, as `remove`, but a closed month doesn't hold it; also works on a removed employee; refused while a salary month is pending, launched or being canceled (`employee_has_salary_launches`: remove him first) |
| salary preview, salary launches | see `docs/salary.md` | |

## Routes

The standard routes (`/employees`), plus `GET /employees/me` (`get_own`) and `POST /employees/{id}/terminate` (with `terminated_on`), and `POST /employees/{id}/change-kind` (201, the new record).

- Responses embed `partner_name` and `partner_document` (`PartnerDirectory`, the CPF as stored), `status`, and, for a linked account, `user_phone`, `user_is_member`, `user_is_owner` (`false` when no longer a member), and `user_member_since` (`MembershipDirectory`; the Brasília day the current membership began, the one `party` compares with `terminated_on` before ending the access; `null` when not a member), and `user_rehired` (see Terminating), all without `member:read`, so the page shows "Acesso pelo celular (14) 99999-9999" or that the account is no longer a member.
- In the answers of `register`, `update`, `terminate`, `remove`, and `purge`, `partner_document` and `user_phone` are `null` unless the caller has `employee:read` (the same rule as the sheet's documents in `docs/time-clock.md`); the other fields stay.
- `PATCH /employees/{id}` takes an optional `version`, the one the client read; a different one answers 409 `conflict`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `partner_not_employee` | 422 | Marque esta pessoa como Funcionário no cadastro de parceiros. | `register` with a partner without the type `Employee` |
| `employee_exists` | 409 | Esta pessoa já é funcionário ativo desta companhia. | `register`, or undoing a termination, while the partner has another employee without `terminated_on` |
| `employee_account_in_use` | 409 | Esta conta já está ligada a outro funcionário. | linking an account linked to another employee without `terminated_on` |
| `not_admitted_yet` | 422 | Seu ponto começa em {dd/mm/yyyy}. | `get_own` by an employee whose admission is still to come |
| `not_a_member` | 422 | Esta conta não é membro da companhia. | linking an account that isn't a member of the company |
| `employee_already_ended` | 422 | Este funcionário já tem data de desligamento. Desfaça o desligamento para mudar o tipo. | `change_kind` of a record with `terminated_on` |
| `invalid` (`starts_on`) | 422 | names the day or the month | `change_kind` with a date outside the rules of Changing the kind |
| `employee_has_records` | 422 | O funcionário já tem marcações de ponto. Use Desligar. | `remove` or `purge` of an employee with punches |
| `employee_has_records` | 422 | O ponto de {mm/aaaa} deste funcionário está fechado. Use Desligar, ou peça ao dono para reabrir o mês. | `remove` of an employee with a closed month; every one, as in "08/2026 e 09/2026", with "reabrir os meses" |
| `month_closed` | 422 | O ponto de {mm/aaaa} já está fechado, e esta alteração mudaria o que ele mostra. Se ela está certa, peça ao dono para reabrir o mês. | `update`, `terminate` or `change_kind` with a date that would change a closed month; every one, as above. It doesn't suggest another date, because a false one would be typed |
| `employee_has_salary_launches` | 422 | Remova o funcionário antes: isso cancela os salários lançados ainda não pagos. | `purge` while a salary month is `requested`, `launched` or `withdrawing` |
| `category_kind_mismatch` | 422 | Escolha uma categoria de despesa. | a salary category of kind `income` |
| `invalid` (`salary`, `pay_day`, `salary_category_id`) | 422 | see `docs/salary.md` | the salary fields |
| `invalid` (`terminated_on`) | 422 | O desligamento não pode ser antes da admissão nem da última marcação de ponto. | `terminate` or `update` with a date before the admission |
| `invalid` (`terminated_on`) | 422 | Há marcação de ponto em {dd/mm/yyyy}, depois do último dia ({dd/mm/yyyy}). … | any change of a record with a punch that counts after its last day; the message names the punch and says to disregard it or move the dismissal. `docs/ops/staff-punches-after-last-day.sql` counts the old ones |
| `invalid` (`terminated_on`) | 422 | O desligamento não pode passar da admissão do vínculo seguinte desta pessoa. | `terminate` or `update` that would overlap the partner's next record (see No overlap in Employee) |
| `invalid` (`admitted_on`) | 422 | A admissão não pode ser depois da primeira marcação de ponto. | `update` with such a date |
| `invalid` (`admitted_on`) | 422 | A admissão deve ser depois do último desligamento desta pessoa. | `register`: any overlap with the partner's records; `update`: an earlier record (see Rehire and No overlap in Employee) |

A partner of another company or removed, or a user id that is no account, answers 404 `not_found`.

## Audit

`staff.employee.register`, `.update`, `.terminate`, `.change_kind` (on the ended record, with `new_employee_id` and `new_kind`; the new one has its own `.register`), `.remove`, and `.purge`, with `/job_title` and `/notes` as personal fields, and the partner and the linked user (before and after, when it changes) in `subject_ids`. They never carry the salary: it has its own records (`staff.employee.salary_set`, `.salary_launch`, `.salary_launch_cancel`, see `docs/salary.md`).

## Tables

| Table | Description |
|---|---|
| `staff.employee_salaries` | the salary terms, one row per salaried employee (`employee_id` primary key); the terms are part of the employee's aggregate (his `version`) |
| `staff.salary_launches` | the salary ledger, see `docs/salary.md` |
| `staff.employees` | employees; with `version`; partial unique indexes on `(company_id, partner_id)` and on `(company_id, user_id)` among the rows with `deleted_at` and `terminated_on` `NULL` (`user_id` not `NULL` for the second); `user_id`, `terminated_on`, `termination_published_at` (when `EmployeeTerminated` was published for the date in force), `notes`, `expected_to_punch`, `cost_center_id`, and `deleted_at` are the nullable columns; a partial index on `(company_id, cost_center_id)` for the sector in use |
