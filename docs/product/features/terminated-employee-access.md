# Remove a terminated employee's access (acesso do funcionário desligado)

**Status:** specified (the rules decided 2026-11-26; Q-1 to Q-3 decided 2026-12-24, all as recommended; no open question) · **Backlog:** #88, **high priority** (access control) · **Modules:** `staff` (publishes `EmployeeTerminated` from `terminate` and from the daily job; `termination_published_at`), `party` (the subscriber, `remove_employee_access`, `MemberRemoved`), `shared_kernel` (`EmployeeTerminated`, `MemberRemoved`), `app` (runs the job), `audit`; subscribers of `MemberRemoved`: `dashboard` (#80), the uploads (#81); frontend: the termination dialog and the employee's page · **Company kinds:** `Farm`, `GrainMerchant` (as `staff`)

Slice 2 of the access in the employees' feature ([employees](employees.md) AC-10), decided with #34 and not built: today a terminated employee keeps the membership and the access (QA [Security] finding; user, 2026-11-26).

Rules: [staff, Terminating](../../../backend/crates/staff/docs/employees.md#terminating), [staff, Employee](../../../backend/crates/staff/docs/employees.md#employee) (current employee, rehire, no overlap), [staff, Events](../../../backend/crates/staff/docs/integration.md#events), [staff, Jobs](../../../backend/crates/staff/docs/integration.md#jobs), [party, Member usecases](../../../backend/crates/party/docs/companies-and-members.md#member-1) (`remove_employee_access`), [party, Events](../../../backend/crates/party/docs/integration.md#events), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog), ADR 0030 D8 (`MemberRemoved`; [0030-custom-dashboard](../../adr/0030-custom-dashboard.md), being rebuilt on `agent/w190`), [custom-dashboard](custom-dashboard.md) AC-22, [chunked-upload](chunked-upload.md) AC-19.

## Problem

A manager terminates José, but José's account stays a member of the company: he can still open it on his phone, read what his permissions allow and, with the assistant or an old screen, write. In slice 1 the termination dialog offers to remove the access at once, but only to a manager who may remove members, and only if he remembers; a termination dated in the future can't be handled at the right moment at all. The access must end by itself when the termination takes effect.

| Who | Has the problem |
|---|---|
| Owner, manager (gestor) | has to remember to remove the access of each person who leaves, on the right day |
| The company (security, LGPD) | a person who no longer works there keeps reading the company's data |
| Former employee | none: he loses only this company's access; his account, his other companies, and his records stay |

## Decisions (user)

| # | Decision | When |
|---|---|---|
| — | The termination takes effect **the day after `terminated_on`** (Brasília); then `staff` publishes `EmployeeTerminated`: at once from `terminate` when that day has already come, otherwise from the daily job, once per termination | #34 slice 2; confirmed 2026-11-26 |
| — | `party` ends **only that company's membership** of the linked user, **never an owner's** | same |
| — | **Undoing the termination doesn't give the access back**: the manager adds the member again | same |
| — | **A user added back as a member after `terminated_on` keeps the membership**: a general rule, on every publication, not only the release's | 2026-11-26 |
| — | Each membership ended publishes **one `MemberRemoved` in the same transaction** (ADR 0030 D8): the member's dashboard is deleted and their upload sessions are cancelled | 2026-11-26 |
| Q-1 (release) | (c) **At the release, every termination already in effect is published**, except users added back after their `terminated_on` (the rule above). Rejected: (a) removing them all; (b) only terminations from the release on | 2026-11-26 |
| Q-2 (owner) | (a) **The termination screen warns the manager when the linked user is an owner**, who keeps the access. Rejected: (b) staying silent | 2026-11-26 |
| Q-2 (rehired) | A person who left and has another record of the company with the same account, not removed, admitted after the last day or still active, **keeps the access, even when that record is another partner's** (left as an employee, came back as a PJ); the employee's page says "Ele foi admitido de novo e continua com o acesso." | 2026-12-24 |

The Q-1 (c) decision is the user's approval to end, at the release, the memberships of the former employees it covers (a soft removal, `deleted_at`; nothing is deleted).

## Slices

| Slice | Delivers | Status |
|---|---|---|
| S1 | Backend end to end: `termination_published_at`, the publication from `terminate` and from the daily job (the release's first run included), `party`'s subscriber and `remove_employee_access` with `MemberRemoved`, audit (AC-1 to AC-16) | ready (Q-1 to Q-3 decided 2026-12-24); on `MemberRemoved` (ADR 0030 S1-K, S1-P) |
| S2 | Screens: the termination dialog loses slice 1's step 2 and gains the access line and the owner warning; the employee's page loses "Remover o acesso" (AC-17 to AC-19) | after S1; designer first |

S1 alone already closes the security finding (the access ends on the right day); S2 removes the manual step that S1 makes redundant. S1 must not ship without S2 following, or the dialog keeps offering a removal the system now does by itself (harmless: removing an already removed member answers its usual result).

## User stories

- **US-1** As an owner or manager, I want a terminated employee's access to end by itself the day after his last day of work, so that I don't have to remember to remove it.
- **US-2** As an owner or manager, I want to be warned when the person I terminate is an owner of the company, so that I know he keeps the access and decide what to do.
- **US-3** As an owner or manager, I want to give the access back by adding the person again as a member, and have that kept, so that a termination entered by mistake, or a former employee who still helps, is not cut again by the system.
- **US-4** As the company, I want every access removal recorded with who and when, so that an audit shows why a person lost the access.
- **US-5** As a person who is a member of several companies, I want only the company that terminated me to remove my access, so that my other companies keep working.

## Acceptance criteria

Example: the cerealista "Cerealista Boa Safra"; owner Carla; manager Ana (`employee:update`); José, Registrado, with his account linked and a `Restricted` member; today is 26/11/2026 unless an AC says otherwise.

### When the access ends (S1)

- **AC-1** Given Ana terminates José on 10/10/2026 with `terminated_on` 30/09/2026 (the effect day, 01/10, already came), when `terminate` saves, then `staff` publishes `EmployeeTerminated` (`company_id`, `employee_id`, `user_id` = José's account, `terminated_on` 30/09/2026) in the same transaction, sets `termination_published_at`, and José's membership in "Cerealista Boa Safra" is ended; his next request in that company is refused as for any non-member ([staff, Terminating](../../../backend/crates/staff/docs/employees.md#terminating), [party, `remove_employee_access`](../../../backend/crates/party/docs/companies-and-members.md#member-1)).
- **AC-2** Given Ana terminates José on 26/11/2026 with `terminated_on` 30/11/2026, then nothing is published on 26/11 and José keeps the access, punches and sees his tasks until the end of 30/11 (Brasília); on 01/12/2026 the daily job publishes `EmployeeTerminated` once and the membership is ended [the job's time of day: the Architect's; the salary launcher runs at 00:05 Brasília] ([staff, Jobs](../../../backend/crates/staff/docs/integration.md#jobs), [staff, Employee](../../../backend/crates/staff/docs/employees.md#employee): current employee).
- **AC-3** Given `terminated_on` is today (26/11/2026), then `terminate` publishes nothing: the effect day is 27/11, and the job publishes it then.
- **AC-4** The effect day is computed in Brasília: `terminated_on` 30/11 takes effect at 00:00 of 01/12 in Brasília (03:00 UTC), never at 00:00 UTC; a job run at 01:00 UTC of 01/12 (22:00 of 30/11 in Brasília) publishes nothing for it.
- **AC-5** Every path that sets a `terminated_on` already in effect publishes at once: the termination screen, the API, and the assistant (MCP) where its gate allows `terminate` ([staff, integration](../../../backend/crates/staff/docs/integration.md#public-queries), `find_employee_salary_flags`).

### Whose access ends (S1)

- **AC-6** **Multi-company.** Given José is also a member of the farm "Fazenda Santa Rita" (another company, where he is no employee), when his termination in "Cerealista Boa Safra" takes effect, then only that membership ends; he keeps "Fazenda Santa Rita", his account, his login and his sessions for it; `MemberRemoved` carries only the cerealista's `company_id`.
- **AC-7** **Owner.** Given the linked account is Carla's (an owner of the company), when her employee record's termination takes effect, then her membership is kept (an owner is never removed), no `MemberRemoved` is published, no `party.member.remove` is recorded, and only the inbox entry is written; the rule `last_owner` is never reached.
- **AC-8** **No access.** Given an employee with no linked account (`user_id` empty), or whose account is no longer a member of the company (removed by hand, or the user removed their account), then the event is published with that `user_id` (or none) and `party` writes only the inbox entry; nothing else changes.
- **AC-9** **Added back after `terminated_on`.** Given José terminated on 30/09/2026 and Ana adds him again as a member on 05/10/2026, when the event is handled (by the job on 01/10 with José removed in between, at the release's first run, or late), then the membership created on 05/10 is kept, with only the inbox entry. "After `terminated_on`" means a membership created on a Brasília date later than `terminated_on` (on or after the effect day); a membership created on 30/09 itself is ended, because 30/09 is still his last day of work (PO's reading of the rule; see Notes).
- **AC-10** **The release.** Given at #88's release the company has former employees whose terminations took effect before it (e.g. Pedro, terminated 15/03/2026, still a member since March; Lucas, terminated 20/04/2026 and added back as a member on 02/05/2026), when the job runs for the first time, then it publishes `EmployeeTerminated` for every one of them, except those held by a later record with the same account (Q-2); Pedro's membership is ended and Lucas's is kept (AC-9) (decision Q-1 (c); [staff, Terminating](../../../backend/crates/staff/docs/employees.md#terminating)). [Whether removed employee records are included: Q-3; a rehire with the same account: Q-2.]

### Undo, late and repeated events (S1)

- **AC-11** **Undoing the termination.** Given José's termination took effect and his membership was ended, when Ana undoes the termination (`update` with `terminated_on: null`), then José gets no access back: the manager adds him again as a member (`party`'s member `register`), and that new membership is kept (AC-9). The screen of the undo says so (AC-18). [What the undo does to `termination_published_at`, and a later termination of the same record: Q-1.]
- **AC-12** **Undo before the effect.** Given José terminated with `terminated_on` 30/11/2026 and Ana undoes it on 28/11, then nothing is ever published for that termination and José keeps the access.
- **AC-13** **Late event.** Given the event is handled late (the outbox or `party` was down, or the effect came during a restart), then the outcome is the same as on time: the membership ended is the one that existed on or before `terminated_on`; a membership added back after it is kept (AC-9); `MemberRemoved.removed_at` is the time the membership is actually ended. Given the termination was undone between the publication and the handling, the membership is still ended (the undo never gives the access back).
- **AC-14** **Idempotency.** Each termination is published once: a job run on a day it has already run, two runs at the same time, or `terminate` and the job at the same moment, publish one `EmployeeTerminated` (under the employee's lock, through `termination_published_at`); the same event handled twice by `party` (the inbox) ends the membership once and publishes one `MemberRemoved`; a membership already ended publishes none (ADR 0030 D8: only the transition from active to ended).

### `MemberRemoved` and its effects (S1)

- **AC-15** Each membership ended by `remove_employee_access` publishes exactly one `MemberRemoved { company_id, user_id, removed_at }` in the same transaction as the membership's `deleted_at` (`removed_at` = that `deleted_at`); then José's dashboard in that company is deleted ([custom-dashboard](custom-dashboard.md) AC-22) and his unfinished uploads in it are cancelled ([chunked-upload](chunked-upload.md) AC-19), as when a manager removes a member; if he is added back, he starts with an empty dashboard (custom-dashboard AC-3).

### Audit (S1)

- **AC-16** Each membership ended records `party.member.remove` by `System`, as the member `remove` does, with the company and José's user in its subjects; each run of the daily job records one `ActionPerformed` with its counts (terminations published among them); the termination itself keeps `staff.employee.terminate` by the manager. The kept memberships (owner, added back, not a member) write no change record, only the inbox entry ([party, `remove_employee_access`](../../../backend/crates/party/docs/companies-and-members.md#member-1), [staff, Jobs](../../../backend/crates/staff/docs/integration.md#jobs), [staff, Audit](../../../backend/crates/staff/docs/integration.md#audit)).

### Screens (S2)

- **AC-17** **Owner warning** (decision Q-2 (a)). Given Ana opens "Desligar" for an employee whose linked account is an owner of the company, then before she confirms the dialog shows the warning (texts approved by the user, 2026-12-24):
  > "{nome} está entre os donos da companhia e continua com o acesso depois do desligamento. O sistema nunca remove o acesso de um dono."

  and after the termination is saved the toast is "Funcionário desligado. {nome} continua com o acesso, porque está entre os donos da companhia." The warning shows whatever Ana's permissions are (she may not read the members' list) [how the screen knows the account is an owner: the Architect's, e.g. a flag in the employee's answer] ([staff, Terminating](../../../backend/crates/staff/docs/employees.md#terminating)).
- **AC-18** **The access line** (texts approved by the user, 2026-12-24). Given the linked account is a member and no owner, then the dialog says, under the date: "O acesso de {nome} à companhia termina em {dd/mm/aaaa}, no dia seguinte ao último dia de trabalho." (the effect day, recomputed as the date changes); and the undo's confirmation says: "Desfazer o desligamento não devolve o acesso. Para {nome} voltar a usar o sistema, adicione-o de novo como membro." when his access was already removed. Slice 1's step 2 ("Remover o acesso de {nome} à companhia?") and the page's "Remover o acesso" button go away ([employee-terminate-dialog](../../../frontend/docs/design/screens/staff/employee-terminate-dialog.md), Acceptance criteria covered).
- **AC-19** Given a terminated employee whose account is still a member after the effect day (an owner, or added back after `terminated_on`), then the employee's page keeps the line "Ele foi desligado e ainda tem acesso à companhia." ([employee](../../../frontend/docs/design/screens/staff/employee.md)); for an owner it adds "Ele é dono da companhia." [layout: the designer's].

## Out of scope

- A notice to the former employee or to the owners when the access ends (not asked; `MemberAdded`'s notice has no removal counterpart).
- Cutting the access before the effect day from the termination (e.g. a dismissal for cause on the last day): the manager removes the member in Membros, as today.
- Ending the person's account, sessions in other companies, or the integration keys of the company; purging the partner or the employee record.
- Removing an owner, or demoting one to `Restricted`.
- The reference photo's deletion by the same daily job (face check, [staff, face check](../../../backend/crates/staff/docs/face-check.md)), which is another slice.
- Giving the access back automatically on an undo (decided: never).

## Decided questions (user, 2026-12-24)

**Q-1 (a), Q-2 (a), Q-3 (a)**, as recommended in each. The rejected options stay below for the record.

- **Q-1. A termination changed or undone after it was published.** The docs say "once per termination" and `termination_published_at`, but not what happens when, after the publication, the manager undoes the termination (the screen's only way to change a date: undo, then terminate again) or `terminate` sets a new date. Example: José terminated 30/09 by mistake (he leaves on 31/10), published on 01/10, membership ended; Ana undoes it and adds him back on 02/10, then terminates him with 31/10. With the mark kept, nothing is published on 01/11 and **José keeps the access after he really left** (the gap #88 closes).
  - (a) **Every change of `terminated_on` (undo or a new date) clears `termination_published_at`**; the new date publishes again when it takes effect (at once if already in effect). The membership added back on 02/10 was created before the new `terminated_on` 31/10, so it is ended on 01/11. Cost: a date moved by one day after the effect (the night shift's Saída) publishes again, which ends a membership added back between the two dates; rare.
  - (b) Only the undo clears the mark; a date changed without undo keeps it. Same safety for the screen (which always undoes), but the API's direct change keeps the gap.
  - (c) Never publish again for that record; the manager handles the access by hand. Keeps the gap.
  - **Recommendation: (a)**: the rule "the access ends the day after the last day of work" holds for the date in force, whatever its history, and the "added back after `terminated_on`" rule still protects a real return.
- **Q-2. A rehire with the same account.** A rehire is a new employee record for the same person, admitted after the previous `terminated_on` ([staff, Employee](../../../backend/crates/staff/docs/employees.md#employee), Rehire). If the manager registers it before the old termination takes effect (or, at the release, the person was rehired while slice 1 kept his membership), the old record's event ends the membership that the new record, current or about to start, needs: the employee stops punching until he is added again.
  - (a) **The old termination keeps the access when the same account is linked to a later employee record of the same person in the company, not removed**: `staff` publishes the event without `user_id` (or `party` keeps it) [mechanism: the Architect's]. Cost: one more check. [Mechanism, 2026-12-24, after the security review of S1: while that later record exists, the old termination is neither published nor marked; if the later record is removed or unlinked, the next daily run publishes the old one; if it is itself terminated, its own event ends the access.]
  - (b) Publish as for anyone; the manager adds the member again (the membership is then kept, AC-9). Cost: a current employee loses the access for a while, at the release possibly without anyone noticing until he can't punch.
  - **Recommendation: (a)**: the access follows the person's current employment, and a rehire is exactly the case where nobody expects the system to cut him.
- **Q-3. Removed employee records at the release.** `remove` is for an employee registered by mistake (no punches); such a record may still have a `terminated_on`. Should the job publish for it?
  - (a) **No: a removed record publishes nothing** (it was a mistake, so its termination is too); the manager handles that account in Membros. Cost: a person registered by mistake who still is a member keeps the access, as today.
  - (b) Yes, as any termination in effect. Cost: may cut an account whose employee record was a typo while the person really works there under another record (Q-2 covers the record linked to the same account only).
  - **Recommendation: (a)**.

## Notes for the team

- **Dependency:** `MemberRemoved` (kernel S1-K, `party` S1-P of ADR 0030 D8) must exist first; `party`'s `docs/integration.md` doesn't list it yet among the published events. If #88 S1 goes first, it builds that event as D8 says (one per membership ended, same transaction, only on active to ended), and #80/#81 subscribe later; `remove_employee_access` must end the membership through the same `Company` save as the member `remove` (ADR 0030 D8, "Binding on future paths").
- **"After `terminated_on`"** (AC-9) compares the member's `created_at`, converted to its Brasília date, with `terminated_on`; this is the PO's reading of a date against a time; the user may correct it.
- **Production data:** the migration only adds `staff.employees.termination_published_at` (nullable). The release ends memberships softly, as decided in Q-1 (c); state that approval in the backend task.
- **The owner warning** needs the screen to know the linked account is an owner even for a manager without `member:read` (AC-17); today the employee's answer has `user_is_member` only.
- Next owners: `ux-ui-designer` (the dialog and the page, S2) now; `backend-dev`/`backend-qa` (S1); `security-qa` (access control).
