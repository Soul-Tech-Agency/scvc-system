# 2026-11-03 — Filters look, wave A

- **Scope:** 6.26 filter bar on lotes 0 (base, search width, tasks), 2 (weighing, inventory, procurement; tickets table no longer scrolls sideways at 1024-1100 px), 3 (observations, farming), 1b (contracts list with the #68 signed-copy filter and the contract-number search in the bar), 4 (fiscal, staff, party, audit; invoices document filter), the pre-existing finance e2e fixes (cf91a01) and design spec 6.26 (build/design-filters-626b). Spec: frontend/docs/design/system/patterns-filters.md, filters-rollout.md.
- **Revision:** build/first-round @ 95e0f2f (build/int-filters-a @ bbb40c4: wave A 7639db2 + first-round 4d00771 with firewood). Frontend only, no backend or migration.
- **Gates:** each lote: Code Reviewer and QA Frontend APPROVED on its revision (see board history); design Moldura approved lote 0 and the 6.26 spec. Integration fix 7639db2 (inline comments removed): Code Reviewer Lince APPROVED. Merge resolution bbb40c4 (product codes 'Vínculo': one control with the 4 firewood options inside the filter bar): Code Reviewer Lince APPROVED, QA Frontend Retícula APPROVED (Playwright 227 + 17 new, vitest 112, axe, 360 px). Integration checks (Trilho): conventions, typecheck, lint, vitest 2881/0 on 7639db2, build; rerun on bbb40c4. QA [Security] not required (no auth, input parsing or dependency change).
- **Known limitations:** wide e2e runs show load-related timeouts that pass in isolation; filters on the product codes screen show no chip for 'Vínculo' by the pattern rule.
- **Accepted risks:** none.
- **Follow-ups:** vitest for the 'sem-estoque' auto-select; wave B (lote 1a, follow-ups, rules doc, FilterBar canApply) right after.
- **Deploy:** web only (EasyPanel), by the user.
