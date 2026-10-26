# #34 and #36 slice 1 staff frontend

- **Scope:** employees (list, form, page, access, terminate, remove), the time clock slice 1 (punch, my time, the day view, adjustments, the monthly sheet, closing and reopening, print). Specs: [employees](../../product/features/employees.md), [time-clock](../../product/features/time-clock.md).
- **Revision:** 05f04d1 on `build/first-round`.
- **Gates:** frontend QA first Changes Required (1 major, 4 minor), recheck approved; 59 tests with axe; lint and typecheck clean. e2e not run. QA [Security] not run on this frontend change (the backend's linking rule and CPF hiding were checked by the frontend QA).
- **Known limitations:** not in the navigation yet (shared); print uses a local style until the shell hides its chrome; the "Minhas tarefas de hoje" link is hidden until the tasks "Hoje" screen ships.
- **Follow-ups:** frontend Integration (navigation, employee-link typed api, permission labels, print:hidden); designer: time_punch:update in employee-access-dialog.md.
