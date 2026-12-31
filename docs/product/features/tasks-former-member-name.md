# Tasks keep the name of who left the company (backlog #118)

**Status:** built, not yet verified · **Track:** Full (company isolation, personal data) · **Modules:** `party` (a query), `app` (the port adapter), `mcp` (AC-7); no change in `tasks`' code, the API's contract, or the screens · **Company kinds:** both · **Rules:** [tasks, People](../../../backend/crates/tasks/CLAUDE.md#rules-every-task-here-needs), [port adapters](../../../backend/app/docs/port-adapters.md)

## Problem

When a member leaves, the tasks he did, commented on, or was given stop saying who he was. Decided by the user (2026-11-27, row P-100): they keep showing "{nome} (não é mais membro)".

## What happened before

| Who | The API answered | The screen showed |
|---|---|---|
| Left the company | `name: null`, `member: false` | "—" or "Pessoa sem nome disponível (não é mais membro)" |
| Purged account | the same | the same |
| Never a member of this company | the same | the same |

The module, its fakes, and the screens already followed the rule ([tasks-and-routines](tasks-and-routines.md), AC-8); only the adapter in `app` hid the name, for lack of a query scoped to the company.

## The rule

- The API answers the plain `name` and `member: false`; the screen writes the suffix, as it already does. The name is never stored in `tasks`: it is read from the account, so it is the account's current name.
- "Left" means a membership of **this** company that ended. Someone who left and came back is a current member, without the suffix.

## Acceptance criteria

- **AC-1** Given Bruno did tasks and left the company, then every place that names him answers his name with `member: false`: requester, responsibles and caretakers, steps, comments and the timeline, files, observations and their photos and videos, the month's summary, and the daily report.
- **AC-2** Given Bruno came back, then he is answered with `member: true`.
- **AC-3** Given Bruno purged his account, then his name is `null` as before, and nothing brings it back. The same after the purga do membro of his only membership; if he left, came back, and only the newer membership was purged, the earlier one still names him, with `member: false`.
- **AC-4** Given an id of someone who was never a member of this company, then the name is `null`, even when he left another company.
- **AC-5** Given Bruno left, then he can't be chosen for new work, isn't in the list of people to choose, and has no access.
- **AC-6** No contact (e-mail, phone, document) is read for these names, and nothing new is stored.
- **AC-7** The assistant gets a former member with `name: null` and `member: false`, in reads and in the answers of writes, in every scope: employees' data is never sent to the AI provider ([mcp-assistant](mcp-assistant.md), AC-8c), and who left may have been an employee. The screens show the name.

## Out of scope

- The data export (`tarefas/`): it carries user ids, not names, joined with `companhia/membros.csv`. Unchanged.
- An employee responsible keeps his own marks ("(desligado)", "Funcionário removido", #77).
- Other modules' names of former members.

## Decided

- **Q-1** Someone who deleted his own account (`DELETE /me`), without asking for the purge, has no name on the tasks, as everywhere for a removed account (2026-12-27).
