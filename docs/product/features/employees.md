# Employees with access on their phones (funcionários)

**Status:** ready · **Modules:** new `staff` (the employee's record); `party` (the person as a partner of the new type `Funcionário`; the access as a member; slice 2: removing the access); `shared_kernel` (`PartnerType::Employee`; slice 2: the event `EmployeeTerminated`); `data_export` (the folder `funcionarios/`); frontend: the employee's screens designed for the phone · **Company kinds:** `Farm`, `GrainMerchant`

Backlog #34, employees 1 of 3. The user's order: this, then tasks and routines (#35, [tasks-and-routines](tasks-and-routines.md)), then the time clock (#36, [time-clock](time-clock.md)). The pay (#37, [employee-pay](employee-pay.md)) uses this feature's partner type. Before it, the shared change [accounts-without-email](accounts-without-email.md).

Rules: [staff](../../../backend/crates/staff/CLAUDE.md) ([The employee himself](../../../backend/crates/staff/CLAUDE.md#the-employee-himself), [permissions](../../../backend/crates/staff/CLAUDE.md#this-modules-permissions)), [staff, employees](../../../backend/crates/staff/docs/employees.md) (Employee, Terminating, Usecases, Routes, Errors, Audit), [staff, integration](../../../backend/crates/staff/docs/integration.md) (ports, export, events, jobs), [party, Partner value objects](../../../backend/crates/party/docs/partners.md#value-objects), [party, Member usecases](../../../backend/crates/party/docs/companies-and-members.md#member-1) (`remove_employee_access`), [shared_kernel, PartnerType](../../../backend/crates/shared_kernel/docs/value-objects.md#the-others), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog), [data_export, Contents](../../../backend/crates/data_export/docs/contents-and-format.md#contents).

## Problem

The cerealista has 3 employees and the farm 3 more (separate companies), plus diaristas (day laborers) when there is work for them. None of them is in the system, and none uses it: the time clock is on paper, tasks are passed by word of mouth, and the farm keeps a daily evaluation of each employee in a spreadsheet. The user wants the employees registered with access to the system on their own phones, as the base for the tasks (#35) and the time clock (#36). Not all of them have an e-mail, but all have WhatsApp.

| Who | Has the problem |
|---|---|
| Owner or manager (gestor) | no list of who works in each company, since when, in which function; can't give an employee a narrow access |
| Employee | has nothing to open on his phone; will need it to punch the clock and see his tasks |

## Decisions

| Topic | Decision | Where |
|---|---|---|
| The person | a partner of the new type `Funcionário` (name, CPF, phone, address, PIX for the pay) | party, Partner; shared_kernel, PartnerType |
| Employment | the new module `staff`: function, admission, termination, notes, the linked account | staff, Employee |
| Account | the employee signs up on his phone, with or without e-mail; a manager adds him as a member and links the account | accounts-without-email; party, Member; staff, Employee |
| Without access | allowed: the account is optional | staff, Employee |
| Kinds | `Registrado` (CLT), `Diarista`, or (backlog #74) `PJ` (paid per day worked); the same fields and rules for both; a diarista stays active between the days he works and is terminated only when he won't come back; a record's kind never changes: "Mudar tipo" ends it and opens another (user, 2026-12-29) (a diarista later registered gets a new record) | staff, Diaristas |
| His own data | read without any permission by the account linked to a current employee | staff, The employee himself |
| Leaving | slice 1: the termination screen offers to remove the member; slice 2: removed automatically when the termination takes effect (never an owner) | staff, Terminating; party, `remove_employee_access` |
| Sectors | owned by `tasks` (#35), with who looks after each; the employee has only his function | tasks |
| A purged former employee | his records stay with the partner's id; the function and notes are cleared; his photos (#36) are deleted | staff, integration (PartnerPurged) |
| The daily evaluation | a feature of its own, after #35, seen by the owners only (or a permission of its own) | new backlog idea |

## Slices

| Slice | Delivers |
|---|---|
| 0 (shared, first) | [accounts-without-email](accounts-without-email.md); `PartnerType::Employee` (`employee`, Funcionário) with the migrations adding it to the `CHECK` on `party.partners.types` and on `weighing`'s `partner_type` columns (widening, additive) |
| 1 | the module `staff`: register, list, change, terminate, and remove employees, link an account, the employee's home on the phone, the audit, the export, the purges |
| 2 | terminating removes the access when it takes effect: `EmployeeTerminated`, the daily job, `party`'s `remove_employee_access` |

## User stories

- As an owner, I want to register each employee with his function and admission date, so that I know who works in each company.
- As an owner, I want to register the diaristas too, apart from the registered employees, so that the day laborers who come in the harvest are known and can punch the clock.
- As an owner, I want to give an employee access with his phone and only the permissions he needs, so that he uses the system without seeing the company's money.
- As an employee without e-mail, I want to sign up and log in with my phone, so that I can use the system.
- As an employee, I want to open the system on my phone and see my own data, so that I have one place for my punches and tasks.
- As an owner, I want a former employee to lose his access when he leaves, so that he can't see the company's data.

## Acceptance criteria

Rules in [staff, employees](../../../backend/crates/staff/docs/employees.md) unless noted.

- **AC-1** Given the new partner type, when a partner is registered with the type `Funcionário`, then it is saved and the partner list filters by it; scale tickets refuse the type as a participant's role, as for `Corretor` ([party, Partner value objects](../../../backend/crates/party/docs/partners.md#value-objects), [weighing, tickets](../../../backend/crates/weighing/docs/tickets.md)).
- **AC-2** Given the partner "José da Silva" of type `Funcionário`, when the manager registers him with function "Operador de secador" and admission 01/03/2024, then he appears in "Funcionários" as `Ativo` ([Employee](../../../backend/crates/staff/docs/employees.md#employee)). The screen's form "Cadastrar funcionário" does it in one step: it creates the partner with the type, or, when a partner with that CPF exists (e.g., a producer), adds the type to him.
- **AC-2a** Given the partner "Antônio" of type `Funcionário`, when the manager registers him as `Diarista`, function "Colheita", start 05/05/2026, then he appears as `Diarista`, `Ativo`, and the list filters by kind; he stays `Ativo` on the days he doesn't come. Changing his kind answers 400; once registered (CLT), he is terminated as a diarista on the day before and registered again as `Registrado` ([Diaristas](../../../backend/crates/staff/docs/employees.md#diaristas)).
- **AC-3** Given a partner without the type `Funcionário`, when the API registers him as an employee, then 422 `partner_not_employee` ("Marque esta pessoa como Funcionário no cadastro de parceiros."); a partner of another company, or removed, answers 404 `not_found` ([Errors](../../../backend/crates/staff/docs/employees.md#errors)).
- **AC-4** Given José active, when a second employee is registered for the same partner, then 409 `employee_exists` ("Esta pessoa já é funcionário ativo desta companhia."); without a function or an admission date, 422 `invalid` on that field.
- **AC-5** Given José signed up on his phone without e-mail, with phone (14) 99999-9999, when the manager taps "Dar acesso", types the phone, and chooses no permission, then José becomes a `Restricted` member without permissions, gets the notice by WhatsApp, his account is linked, and the page shows "Acesso pelo celular (14) 99999-9999". Without a confirmed account, the screen shows party's `user_not_found` ("Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro.") and how to sign up ([accounts-without-email](accounts-without-email.md), [Routes](../../../backend/crates/staff/docs/employees.md#routes)).
- **AC-6** Given a user who isn't a member of the company, when the API links him, then 422 `not_a_member` ("Esta conta não é membro da companhia."); given a user already linked to another active employee of the company, then 409 `employee_account_in_use` ("Esta conta já está ligada a outro funcionário.").
- **AC-7** Given José logged in on a phone 360 px wide, when he opens the system, then he lands on "Início" with his name, function, admission, and company (`GET /employees/me`), with no permission granted; another employee's record answers 404 to him ([The employee himself](../../../backend/crates/staff/CLAUDE.md#the-employee-himself)).
- **AC-8** Given a member without `employee:read`, then he doesn't list or open employees (403); without `employee:create`, `employee:update`, or `employee:delete`, he can't change them; an integration key has no own record ([permissions](../../../backend/crates/staff/CLAUDE.md#this-modules-permissions)).
- **AC-9** Given José active, when the manager taps "Desligar" with the date 30/09/2026, then José shows "Desligado em 30/09/2026" from 01/10, leaves the default filter (`Ativos`), and keeps his records. A date before the admission or before his last punch answers 422 `invalid` on `terminated_on` ("O desligamento não pode ser antes da admissão nem da última marcação de ponto."). Slice 1: the screen then asks "Remover o acesso de José à companhia?" and removes the member when confirmed ([Terminating](../../../backend/crates/staff/docs/employees.md#terminating)).
- **AC-10** (slice 2) Given José terminated on 30/09/2026 with a linked account, then on 01/10 his membership is removed and he can no longer open the company; an owner linked to an employee is never removed; undoing the termination afterwards doesn't give the access back ([party, `remove_employee_access`](../../../backend/crates/party/docs/companies-and-members.md#member-1), [staff, Jobs](../../../backend/crates/staff/docs/integration.md#jobs)).
- **AC-11** Given José terminated, when he is hired again with an admission after 30/09/2026, then a new employee is registered for the same partner and the old record stays; an admission on or before that date answers 422 `invalid` on `admitted_on`.
- **AC-12** Given an employee registered by mistake, when he is removed, then he leaves the lists; once he has punches (#36), remove answers 422 `employee_has_records` ("O funcionário já tem marcações de ponto. Use Desligar.").
- **AC-13** Every change records `staff.employee.register`, `.update`, `.terminate`, `.remove`, and `.purge`, with `/job_title` and `/notes` as personal fields and the partner and the linked user in `subject_ids` ([Audit](../../../backend/crates/staff/docs/employees.md#audit)).
- **AC-14** Given José's partner purged by the owner, then his employee record keeps its dates and punches, its function and notes are cleared, and the screens show his name as absent ([staff, integration](../../../backend/crates/staff/docs/integration.md#events)).
- **AC-15** The company's data export adds `funcionarios/funcionarios.csv` (id, partner id, kind, function, admission, termination, linked user id, notes, created at, removed at; the name and CPF in `companhia/parceiros.csv`); a company purge deletes the module's data ([Public queries](../../../backend/crates/staff/docs/integration.md#public-queries)).
- **AC-16** The module serves `Farm` and `GrainMerchant`.

## PJ kind and the scheduled salary (backlog #74, user 2026-11-04)

Decision: `docs/delivery/decisions.md`, "2026-11-04 — Employees: PJ kind, scheduled salary, optional partner phone". Backend-owned rules ([staff, employees](../../../backend/crates/staff/docs/employees.md)) are updated by the backend developer in the implementation change.

| Topic | Decision |
|---|---|
| Kinds | a third kind, `PJ` (a contractor paid through a company), besides `Registrado` (CLT) and `Diarista`; same fields; a record's kind never changes: "Mudar tipo" ends it and opens another (user, 2026-12-29) |
| Fixed salary | an employee of kind `Registrado` or `PJ` is created with a fixed monthly amount; a `Diarista` has none (paid per day) |
| Q1 Open months | always two open months: on creation the current and the next month are launched as payables; each month turn launches one more, keeping two ahead until termination |
| Q2 Current month already past | if the due date of the current month has already passed at registration, the current month is launched anyway with that due date and shows overdue (not skipped, not prorated). **Replaced by the user on 2026-12-29 (FOL-57):** the form asks, and the default is already paid (AC-20) |
| Q3 Due date | CLT: the 5th business day of the month; PJ: a fixed day of the month set per employee |
| Q4 Business day | counts Monday to Saturday, excluding Sundays and national holidays |
| Payable | each month's payable is a system-generated payable to the employee (keeps the payee, see [payables-without-payee](payables-without-payee.md)), type `Salário`, month of reference, the fixed amount (see [employee-pay](employee-pay.md), AC-13 to AC-17) |

### User stories

- As an owner, I want to register an employee as PJ, so that contractors paid through a company are in the system with their CNPJ.
- As a financial clerk, I want the salary payables of the next two months to appear by themselves, so that I see what is coming and do not type them every month.

### Acceptance criteria

- **AC-17** Given the partner "Marcos Consultoria", type `Funcionário`, when the manager registers him as `PJ`, function "Manutenção", start 01/11/2026, salary R$ 4.000,00, payment day 10, then he appears as `PJ`, `Ativo`, the list filters by kind, and the kind cannot be changed afterwards (400, as for AC-2a). A PJ partner may have a CNPJ as document.
- **AC-18** Given a `Registrado` or `PJ` employee, when he is registered without the fixed salary amount (or with 0 or less), then 422 `invalid` on `salary`; a `PJ` without the payment day, or with a day outside 1 to 28, 422 `invalid` on `pay_day`; a `Diarista` registered with a salary or payment day answers 422 `invalid` on that field ("Diarista é pago por dia trabalhado.").
- **AC-19** **[reference month confirmed by the user 2026-11-05, U-2]** The salary due on the 5th business day of a month refers to the **previous month worked** (CLT, and finance's existing manual rule). Given a `Registrado` employee admitted on 01/03/2026 with salary R$ 2.500,00, registered on 04/11/2026, then payables "Salário 10/2026" and "Salário 11/2026" of R$ 2.500,00 to him are created in the same operation, due on the 5th business day (Monday to Saturday, no Sundays, no national holidays) of the month after their reference: 07/11/2026 for October (Sunday 01/11 and the holiday Monday 02/11 do not count; 03 to 07 are the 1st to 5th) and 05/12/2026 for November. Given a new hire admitted on 03/11/2026 and registered the same day, the first launch refers to the admission month: "Salário 11/2026" due 05/12/2026 (no October payable), and the second is "Salário 12/2026" due on the 5th business day of January 2027. The month of reference is the one shown in the payable's name and in "Pagamentos a funcionários".
- **AC-19a** **[user 2026-12-29, FOL-28]** Given someone admitted on 20/11/2026 with a salary of R$ 3.000,00, then the salary of 11/2026 is launched as R$ 1.100,00 (11 of 30 days), and the form shows the days and the calculation before saving. Admitted on day 1, the full amount. Terminated in the admission month, only the days between the two dates. A payable launched before this rule keeps its amount. Any other termination month stays full (AC-23).
- **AC-20** **[user 2026-12-29, FOL-57; replaces the default of 2026-11-05]** Given the 5th business day of the current month has already passed at registration (e.g., on 20/11/2026, due 07/11/2026 for October) for someone admitted in an earlier month, then the form says, before saving, that October was due on 07/11/2026 and will be treated as already paid.
  - "Já foi pago" (the default): no payable is created for October, no account changes, the next months are launched normally, and the employee's page shows "10/2026: informado como pago".
  - "Ainda não foi pago": October is launched with that due date and shows overdue.
  - The first salary is never saved with the question open: if the form can't check, it says so, offers to try again, and saves nothing; the API refuses a request with no answer (422 `previous_month_unanswered`).
  - Moving the admission of an employee with a salary back over months already past due asks the same.
  - A month not yet due is launched with no question. The answer, who gave it, and when are in the audit; existing payables are untouched.
- **AC-21** Given a `PJ` with payment day 10, then his payables are due on the 10th of each month; a day that is a Sunday or a holiday is kept as is (the member pays when it suits him; no business-day shift) **[confirmed, Q-E1]**.
- **AC-22** **Window rule (user 2026-11-05).** The first launch's due month is the later of the month the salary is set and the admission month + 1; its reference is the due month − 1. An active employee always has two open launches (the first and the next); when a month turn happens (the daily job on the 1st), one more is launched to keep two; a month that already exists is never launched twice (idempotent per employee and reference month).
- **AC-23** Given an employee terminated on 30/11/2026, then the last launch is the one referring to the termination month (November's salary, due in December, kept); launches referring to later months are withdrawn (unpaid ones canceled) and none is launched afterwards **[confirmed, Q-E2]**. The termination month is launched in full, with no proration; the manager may adjust the amount of that last payable (AC-31). Payables of earlier months are kept.
- **AC-24** Given a launched salary payable, then it is editable like any title of this origin: the due date while unpaid; the amount is fixed ([employee-pay](employee-pay.md), AC-7); canceling it follows AC-6 there.
- **AC-25** Given the salary changed from R$ 2.500,00 to R$ 2.700,00 on 10/11/2026 with November as the start (the default is the current month, the latest is the next one), then the launched payables of reference November or later without any settlement change to the new amount, and the later launches use it; earlier months, settled payables and manual payments keep theirs **[user 2026-11-13, #74 P3, replaces Q-E3]**.
- **AC-26** Given an employee registered before this change, then nothing is launched until a salary is set on him ([production data](../../../backend/docs/production-data.md)). When the salary is first set, the previous month (the reference of the first due month, AC-22) is launched only if finance has no employee payment for that employee and reference month; otherwise that month is skipped and the launches start with the next (user 2026-11-05, 1a). A previous month past its due date, with no payment in finance, is asked about as in AC-20.
- **AC-27** Every launch is audited as `staff.employee.salary_launch` (employee, month, payable id) and the launched payables are listed in "Pagamentos a funcionários" as `Salário` ([employee-pay](employee-pay.md)).
- **AC-28** **[confirmed decision, user 2026-11-05, #74 Q-D1]** Registering an employee of kind `Registrado` or `PJ` (which requires the fixed salary, AC-18) needs `employee_payment:read` **and** `employee_payment:create` in addition to the employee-creation permission; the same two permissions are required to set or change an existing employee's salary or payment day (user 2026-11-05; rejected: read only). Given a member with `employee:create` but without `employee_payment:read` or without `employee_payment:create`, when he registers a `Registrado` or `PJ` employee, then 403 and nothing is created (no employee, no payable); when he registers a `Diarista` (no fixed salary), it works as in AC-2. The salary stays confidential: a member without `employee_payment:read` never receives the salary amount, the payment day or the launched `Salário` payables of an employee in any response, including the response to his own registration of a `Diarista`. The check is made on the server and is company-isolated (the permission is read in the company of the request). The form hides or disables the `Registrado` and `PJ` options for such a member with the pt-BR message "Você precisa de permissão para ver pagamentos de funcionários para cadastrar este tipo." (wording subject to the designer). Rejected by the user: salary optional at registration; letting whoever creates see the salary.
- **AC-29** **[confirmed decision, user 2026-11-05, #74]** Given an employee with launched salary months not yet paid, when the owner purges him (or his partner), then the purge is refused (422) with "Remova o funcionário antes: isso cancela os salários lançados ainda não pagos." Given the same employee, when he is removed (AC-12), then his launched, unpaid salary payables are canceled and no further month is launched; payments already registered stay in finance. Purge is allowed only after removal. Rejected by the user: purging with open months.
- **AC-30** **[Maestro ruling 2026-11-05, to be logged by the Maestro]** On an employee with a fixed salary, undoing or moving later a termination, and changing the admission date, need `employee_payment:read` and `employee_payment:create` (as AC-28). Moving the admission date past a month already launched answers 422 `invalid` on `admission_date` and changes nothing.
- **AC-31** **[confirmed, user 2026-11-05, 2a]** Given the last launch (termination month, AC-23), when the manager changes its amount, then it is allowed while unpaid, by a member with `employee_payment:read` and `:create`, and audited; this is the only launched payable whose amount may be edited (it overrides the fixed amount of [employee-pay](employee-pay.md), AC-7, for this case).
- **AC-31a** **[user 2026-12-29, FOL-28, FOL-P6; widens AC-31]** Given any automatic salary month with no settlement, the last one of a terminated employee included, when a member with `employee_payment:read` and `:create` changes its amount with a reason, then the payable changes and the amounts before and after go to the audit. The month is marked as edited, a raise doesn't overwrite it, and the list shows the difference to the salary.
- **AC-31b** **[user 2026-12-29, FOL-30, FOL-33; replaces Q-D4]** Given an employee with a salary, when a member with `employee_payment:read` and `:create` uses "Parar de lançar" with the first month, one month or from it on, and a reason, then the unpaid months shown leave Contas a pagar, a month with any payment stays, and no routine launches a stopped month; the employee stays active, with access and time clock. "Voltar a lançar" asks the first month and never launches the stopped months before it.
- **AC-32** **[confirmed, user 2026-11-05, 3a]** Employee payment records audited before this change have their amount marked as a personal field by a migration at deploy, so it is hidden like the salary (AC-28); no value changes.

### Questions (all answered)

**Closed (user 2026-11-05):** Q-D1, see AC-28 (`employee_payment:read` and `:create`; only a Diarista without them). Q-D4, replaced on 2026-12-29 by AC-31b (it was: no "Parar de lançar", only termination stops launches). U-2, reference month (AC-19). Q-E1 to Q-E7 are confirmed as the defaults below.

- **Q-E1 PJ on Sunday or holiday.** Confirmed: due on the chosen day as is.
- **Q-E2 Termination.** Confirmed: stop launching; cancel unpaid future-month payables (AC-23).
- **Q-E3 Salary change.** Replaced by the user on 2026-11-13 (#74 P3): applies from the start reference month informed in the change (AC-25).
- **Q-E4 Category of the launched payables.** Titles need a category: default, one "Categoria do salário" chosen on the employee (preselected by the last used for the company); required when a salary is set.
- **Q-E5 National holidays.** Confirmed: the fixed list of national holidays by law plus Sexta-feira Santa, kept in code per year; the Software Architect confirms the source.
- **Q-E6 PJ payment day outside 1 to 28.** Confirmed: not allowed (avoids months without day 29 to 31). If the user wants "last day of month", it is a separate option.
- **Q-E7 Existing employees.** Confirmed: the manager sets salary and payment day on each (AC-26); no automatic launch.

### Suggested slices

Design: employee form (kind PJ, salary, payment day, category), the list of launched months in the employee page. Backend (`staff` + `finance`): kind `PJ`, fields (additive), business-day calendar, launcher (creation and daily job, idempotent), `EmployeePayment` creation through `finance`'s port. Frontend: form and screens.

## Out of scope

- The pay ([employee-pay](employee-pay.md)) and a payroll.
- Sectors and who looks after each (#35); the work schedule (jornada) and overtime.
- The employee's documents (CTPS, ASO, contract) and their files.
- Permission presets ("perfil Funcionário"); a native app (the web works on the phone; installing it as an app, a PWA, may come later).
- The daily evaluation of employees: a backlog idea of its own.

## Open questions

None block this feature. For the evaluation's own spec: whether the employee sees his own grades. For the accountant (doesn't block): whether diaristas count towards the 20 workers of CLT art. 74 §2, and whether a diarista who comes regularly is legally an employee ([staff, To confirm](../../../backend/crates/staff/CLAUDE.md#to-confirm-with-the-accountant-or-a-labor-lawyer-doesnt-block)).

## Notes for the team

- **Shared changes, in order:** (1) [accounts-without-email](accounts-without-email.md); (2) `PartnerType::Employee` with its migrations in `party` and `weighing`, in the same integration task as `PartnerType::Supplier` (backlog #40) if both are ready, so each `CHECK` is widened once; (3) wiring `staff` in `app`: the workspace member, migrations, router, permissions catalog, `COMPANY_KINDS`, the adapters of `PartnerDirectory`, `MembershipDirectory`, and `CompanyDirectory`, the `export_company` source, the `CompanyPurged` and `PartnerPurged` subscribers, and the `staff` row in Company kinds in `backend/docs/authorization.md`; (4) slice 2: `EmployeeTerminated` in `shared_kernel`, `party`'s subscriber, and the daily job in `app`.
- The employee's own data is a new pattern: no other module reads data without a permission inside a company ([The employee himself](../../../backend/crates/staff/CLAUDE.md#the-employee-himself)). `tasks` (#35) has the same need ("my tasks"); both find the caller by `actor.user_id()`.
- `frontend/CLAUDE.md` says "desktop first, every screen works at 360 px". The employee's screens (Início, and later Meu ponto, Minhas tarefas) should be designed for the phone first. `ux-ui-designer` decides, and the rule may need an exception.
- Sessions last 30 days and are never extended ([Session](../../../backend/crates/auth/docs/login-and-sessions.md#session)): the employee logs in again with a WhatsApp code each month.
- Additive only: the new schema `staff`, one new partner type.
