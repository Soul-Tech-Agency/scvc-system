# #35 tasks frontend (slices 1-2)

- **Scope:** areas and sectors, tasks (list, form, page, status dialogs, my tasks, month summary), observations (list, form, page). Spec: [tasks-and-routines](../../product/features/tasks-and-routines.md).
- **Revision:** d476a7a on `build/first-round`.
- **Gates:** frontend QA first Changes Required (6 major, 16 minor), recheck approved; 140 tests, axe on every page and dialog; lint and typecheck clean. e2e not run. Code Reviewer and QA [Security] not run (frontend only; backend had its reviews).
- **Known limitations:** not in the navigation yet (shared); saving an inspection observation goes to its page until the inspection round ships (provisional); "Abrir tarefa" may not scroll on a cold load.
- **Follow-ups:** frontend Integration (navigation, permission labels); restore the inspection return path and the daily report link when those routes ship.
