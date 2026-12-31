# Invitation to the time clock

How a manager brings an employee to punch the clock on his phone: invite, wait for the sign-up, release. The rules come from `docs/product/features/time-clock-invite.md` (at the repository root), AC-9 to AC-18.

## `TimeClockInvitation`

One per employee: `employee_id`, `company_id`, `phone` (E.164), `invited_by`, `invited_at`. Inviting again replaces it. It is valid for 30 days, and every read checks that by itself, without the daily job. The invitation creates no account and no member, sends no message (the manager sends it from his own WhatsApp), and never changes the phone of the register.

It is deleted when the employee is linked to an account, terminated (the last day passed), removed, or purged, when his partner or the company is purged, and by the daily job (`staff::clear_time_clock_invitations`). It is not in the export.

It belongs to the record: after a change of kind (`docs/employees.md`) the new record starts `not_invited`, and someone not linked yet is invited again. Someone already linked keeps the access.

## The state

Inviting always answers `invited`, even when the phone already has an account: the next read says `registered`. The screen reads the state right after inviting.

Computed on each read (`TimeClockAccess`), never stored:

| `state` | When | Other fields |
|---|---|---|
| `not_invited` | no valid invitation, or a terminated employee | |
| `invited` | the invited phone has no confirmed account that proved it | `phone`, `invited_at`, `differs_from_register` |
| `registered` | it has one, not linked yet | `phone`, `invited_at`, `differs_from_register` |
| `ready` | linked to a member | `phone` (the account's), `ready_from` while the admission is in the future |
| `not_a_member` | linked to an account that isn't a member | |

No state carries the account's name or its `user_id`.

**The ninth digit.** A mobile number is stored with it, even when typed without it. The account is found whichever way the person signed up, also for an invitation stored without the ninth digit, before this rule.

**A phone that isn't the register's.** The server compares the invited phone with the partner's main one: `differs_from_register` is `true` when they differ, and `null` when the register has none. A mobile number written without the ninth digit, as in an old register, is the same number. Each read compares again, so the notice follows a register corrected later; the audit keeps the answer of the moment of the invitation, never the number. It refuses nothing: it lets the window that releases the access, and whoever reads the audit, see that a manager invited another phone, maybe his own.

## Usecases and routes

| Usecase | Route | Rule |
|---|---|---|
| `GetTimeClockAccessUseCase` | `GET /employees/{id}/time-clock` | the state |
| `InviteToTimeClockUseCase` | `POST /employees/{id}/time-clock/invitation` | `phone` in the body; 409 `conflict` when linked, terminated, or without a partner (removed or purged); audited as `staff.employee.invite`, with only the last 4 digits of the phone (`phone_ending`, a personal field) and `differs_from_register` |
| `ShowAccountNameUseCase` | `POST /employees/{id}/time-clock/account-name` | the first name (at most 30 characters) and the initials of the surnames (`short_name`), the phone, and a `reference`; audited as `staff.employee.show_account_name`, without the name; the account is in `subject_ids`, which no screen or export shows, so the person can be told who saw his name |
| `ReleaseTimeClockUseCase` | `POST /employees/{id}/time-clock/release` | takes the `reference`; links the account, audited as `staff.employee.update`, and publishes `TimeClockReleased` |

- **Who:** an owner, or a member with `employee:read`, `employee:update`, `time_punch:update`, and `member:create`. An integration key and the assistant get 403, and the assistant has the four operations closed.
- **The reference** stands for the invitation and the account that were shown. It works once, for 10 minutes, for the member who saw the name, on that employee. It is kept in the memory of the process (`ShownAccounts`): after a restart the release answers 409 and the name is shown again.
- **The release** checks, in this order: the reference, the invitation (still valid and the same), the account of the phone (still the same), and that no other employee without a termination date has the account (409 `employee_account_in_use`). Anything else that changed is 409 `conflict`, and nothing is written. The link, the end of the invitation, the audit, and the event are one transaction, under the employee's lock.
- **The membership** is created by `party` when it handles `TimeClockReleased`, some moments after the answer: the release already answers `ready`, and a read right after it can still say `not_a_member`. Someone who is already a member keeps the role and the permissions. When the event arrives, `party` adds nobody if the employee is no longer linked to that account, was terminated or removed, or if a membership of that account in the company ended after the release.
- **An event that fails for good** leaves the employee linked and `not_a_member`. The way out is adding the member by hand ("Dar acesso de novo") or `requeue-failed`.
- **To keep a removed person out for good,** unlink the employee from the account too.
- **Terminated with a last day before the membership began:** the person stays a member, as in Terminating in `docs/employees.md`; the employee's page says so ("Ele foi desligado e ainda tem acesso à companhia.").

## Limits

Port `TimeClockLimits`, implemented by `app` in the memory of the process. Per member they add up all the companies; every limit is counted only after the permission check, and an attempt refused by one limit isn't counted in the others. Above a limit: 429 `too_many_requests`.

| What | Per member | Per company |
|---|---|---|
| Inviting | 40 per hour | 80 per hour |
| Showing the name | 20 per hour and 60 per day | 60 per hour and 120 per day |
| Reading the state | 300 per hour | 900 per hour |
| Releasing | the hourly limit of `POST /members`, shared | |

A completed release gives its name back to the daily limits, once, and never to the hourly ones. When the access is undone (the employee is unlinked, linked to another account, or removed, or the member leaves the company), the name counts again at the moment it was shown. A day is the last 24 hours.

The limits and the references live in one process. Before a second process of the API runs, they move to shared storage.
