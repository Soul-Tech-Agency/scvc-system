# 2026-11-03 — Filters look, wave B

- **Scope:** lote 1a (finance lists on the 6.26 filter bar; phone sheet), filter follow-ups (link chips in the FilterChips row without a value, period in the phone sheet draft for tasks, tickets and purchase requests, focus after removing the last chip per d127458), the filter rules doc (patterns-filters.md "Rules of behavior that the code must keep") and the shared FilterBar `canApply` (invoices document filter refuses "Aplicar" while the CPF/CNPJ is incomplete; the capture-phase intercept is gone).
- **Revision:** build/first-round @ 26c2f76 (merge of build/int-filters-b; checks on 7805d44 = d91a9fb + first-round a08103c); delivery record commit c3b8730. Frontend and docs only, no backend or migration.
- **Gates:** lote 1a 9704b9e, follow-ups 1610576, canApply 32d7058: Code Reviewer and QA Frontend APPROVED on those revisions (canApply: Lupa, Retícula). Merge resolution d91a9fb (follow-ups vs lote 4 in audit change records and fiscal invoices; Vitral): Code Reviewer Lince APPROVED, QA Frontend Retícula APPROVED (vitest 3283, Playwright 150+, axe, 360 px), design Moldura APPROVED the focus targets. Integration checks (Trilho) on 7805d44: typecheck, lint, conventions 7/7, vitest 4195, build, Playwright 113 passed / 1 skipped by design. QA [Security] not required.
- **Known limitations:** link chips sit last in the chips row while patterns-filters.md says first (Low, follow-up); the confirm-mode popover of canApply has no production user yet (unit-tested only).
- **Accepted risks:** none.
- **Follow-ups:** link chips first in the row; vitest for the product codes 'sem-estoque' auto-select.
- **Deploy:** web only (EasyPanel), by the user. Can go together with the #70 deploy (api, mcp, web).
