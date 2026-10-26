# Frontend Integration: navigation, permission labels, print, schema

- **Scope:** menu entries for tasks, staff, employee pay, harvest position and drying; permission labels for 13 resources; employee link on the typed API; print hides the shell; schema.ts regenerated (drying, procurement, finance).
- **Revision:** the commit after 23bee5d named "Put the new screens in the menu…" on `build/first-round`; it also makes 83bbb43 (drying screens) typecheck.
- **Gates:** frontend QA approved (1 minor: purchase_request/quote/purchase_approval hint lines, deferred to the procurement screens). Full vitest 6156 passed, 2 pre-existing fiscal failures. e2e not run.
- **Provisional:** with Hoje not built, the home redirect lands on Minhas tarefas.
