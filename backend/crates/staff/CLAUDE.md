# Module: staff

The company's employees, registered (CLT), PJ, or diaristas: each one's employment record (kind, function, admission, termination, the fixed salary of a Registrado or PJ and the months it launches) and the account he logs in with, and the time clock: his punches, the manager's adjustments, the monthly sheet he signs, and, in a later slice, the check that each punch is really him.

**Not this module's responsibility:**
- The person's data (name, CPF, phone, address, payment accounts): `party`, as a partner of type `PartnerType::Employee` (Funcionário)
- Login, memberships, and permissions: `auth` and `party` (an employee's access is a member)
- Pay: `finance` (`crates/finance/docs/employee-payments.md`); `staff` only decides which salary months are launched and asks `finance` by event (`docs/salary.md`)
- Sectors, tasks, and routines: the `tasks` module
- Sending messages: `notification`

This file is the module's index: the rules every task here needs are below, and the rest live in the topic files in `docs/`, one subject each. Specs: `docs/product/features/employees.md` and `time-clock.md` (at the repository root).

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/employees.md` | `Employee`, current employees, terminating, linking an account, the usecases, routes, errors, and table | registering, changing, terminating, or removing employees, linking an account, or the employee's own record |
| `docs/salary.md` | The salary terms, which months are launched, the ledger and its statuses, the lock order, purge, permissions, routes, and audit | the salary of a Registrado or PJ, the launched months, the daily launcher, finance's answers |
| `docs/time-clock.md` | The legal frame, `TimePunch`, `TimePunchAdjustment`, pairs and hours, the monthly sheet, `TimeSheetClosing`, the usecases, routes (the answers' shapes, `meta.server_time`), the day view, errors, and tables | punches, adjustments, hours, the sheet, the manager's day view, closing or reopening a month |
| `docs/expected-hours.md` | `WorkSchedule`, `Absence`, what each day expects, the difference and the sheet's totals | the expected hours, an absence, or the difference |
| `docs/time-clock-invitation.md` | `TimeClockInvitation`, the states, inviting, showing the name, releasing, the reference, and the limits | inviting an employee to punch on his phone, or releasing his account |
| `docs/face-check.md` | Second slice, in Pending: consent, the reference photo, the check at each punch, the review, when photos are deleted, the gateway | anything about photos or the face check |
| `docs/integration.md` | Ports, gateways, public queries (`export_company`, `find_employee_partner_ids`, `find_employee_people`), events, the inbox, jobs, concurrency, audit | wiring the module, what other modules read or send, the export, the purges |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Funcionário | `Employee` (the person: a partner of type `PartnerType::Employee`) |
| Registrado (CLT) / PJ (paid through his company) / Diarista (paid per day worked) | `EmploymentKind::Registered` / `Contractor` / `DayLaborer` |
| Salário, Dia do pagamento, Categoria do salário | `SalaryTerms` (`amount`, `SalaryDueRule::FixedDay`, `category_id`) |
| 5º dia útil | `SalaryDueRule::FifthBusinessDay` (Monday to Saturday, no national holidays) |
| Salário lançado (mês) | `SalaryLaunch` (`staff.salary_launches`) |
| Função | `job_title` |
| Admissão / Desligamento (Desligar) | `admitted_on` / `terminated_on` (`terminate`) |
| Ativo / Desligado | computed status: `Active` / `Terminated` |
| Acesso pelo celular (a conta ligada) | `Employee.user_id` |
| Registrar ponto / Marcação | own punch / `TimePunch` |
| Entrada / Saída | a pair's start / end (by order, see Pairs and hours in `docs/time-clock.md`) |
| Marcação incompleta | an open Entrada older than 24 hours |
| Jornada com mais de 12 horas | a pair over 12 hours, marked for the manager to check |
| Ajuste de ponto: incluir, alterar, desconsiderar | `TimePunchAdjustment` (`Add`, `Change`, `Disregard`) |
| Ajustado / Desconsiderado | a punch with an `Add` or `Change` / with a `Disregard` |
| Espelho de ponto (folha mensal) | `TimeSheet` (computed) |
| Mês fechado (folha assinada) / Reabrir | `TimeSheetClosing` / `reopen` |
| Horário previsto / Sem marcação | `WorkSchedule` / `DaySituation::Missing` |
| Férias / Folga / Falta justificada / Falta | `Absence`, by `AbsenceKind` |
| Consentimento | `FaceConsent` |
| Foto de referência | `ReferencePhoto` |
| Conferência facial: Conferido, Conferência pendente, Sem foto | `FaceCheckStatus` |

## Company kinds

`COMPANY_KINDS`: `Farm`, `GrainMerchant`.

## The employee himself

- A logged-in user whose account is linked to a **current** employee of the active company (see Employee in `docs/employees.md`) acts as that employee: he registers his own punch and reads his own record, punches, and sheets without any permission. That is this module's only access without a permission.
- The usecase finds the employee by `actor.user_id()` and `actor.company_id()`, never by an id in the request. An employee asking for another employee's data, by id, gets 404 `not_found` (not 403), so the answer doesn't reveal who else works there. An integration key is never an employee.
- Owners and members with this module's permissions reach every employee, as in any module.

## Text fields

`job_title`, `notes`, and every `reason` are trimmed, and are `invalid` when empty where required, when they hold a control character, or above the platform's technical guard: 200 characters for `job_title`, 10,000 for `notes` and reasons. They are free text, so they are personal data in the audit.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
employee:create  employee:read  employee:update  employee:delete
time_punch:read  time_punch:update
face_check:read  face_check:update
```

- The salary also needs `finance`'s `employee_payment:read` (to see it) and `employee_payment:create` (to set it); see Permissions in `docs/salary.md`, the module's one exception to "modules check only their own permissions".
- `employee:update` also covers terminating, and linking or unlinking an account, which also needs `time_punch:update` (see Employee in `docs/employees.md`). Adding the member itself is `party`'s `member:create`.
- `time_punch:read`: every employee's punches and sheets; `time_punch:update`: adjusting punches, setting work schedules and absences, and closing months; only an owner reopens one. An employee never adjusts a punch, not even his own.
- `face_check:*` belong to the second slice (`docs/face-check.md`): seeing the photos of failed checks and reviewing them, recording consents and reference photos.

## To confirm with the accountant or a labor lawyer (doesn't block)

- **Portaria MTP 671/2021:** the time clock is built as an internal control, with the monthly sheet signed by the employee as the record (the recommendation, kept by the user), not as a REP-P. Whether a company with up to 20 workers may do so is to be confirmed before relying on it in a labor dispute (see Legal frame in `docs/time-clock.md`).
- **Diaristas:** whether they count towards the 20 workers per establishment (in the harvest they may outnumber the registered employees), and whether a diarista who comes regularly is legally an employee. The system records them either way.

## Pending (do not implement until defined)

1. **Face check (second slice):** its rules are decided (`docs/face-check.md`), but it isn't built until file storage is shared (backlog #33) and the user chooses the face-verification provider (cost, liveness, data kept in Brazil, a processor's contract). Deferred by the user on 2026-11-27: no provider is chosen now.
