# #37 employee pay and #21 slice 1 harvest position (backend)

- **Scope:** [employee-pay](../../product/features/employee-pay.md) AC-1..AC-12 with AC-2a; [harvest-position](../../product/features/harvest-position.md) slice 1. Backend only.
- **Revision:** merge 2ad4eb9 of `build/integration-backend` (da6bb7f: finance 753f835 + the app adapter `PartnerDirectory::types`) into `build/first-round`.
- **Data in production:** finance `20261025120000_add_employee_payments` (new table; `titles_origin_check` widened).
- **Gates:** backend QA approved after 1 major (overflow panic) fixed; checked sums added. QA [Security] approved: 1 low (no upper bound on money amounts, open question to the user), 3 info. Integration C: backend QA approved; workspace 6516 tests passed, OpenAPI consistent, cargo audit clean. Code Reviewer not run.
- **Known limitations:** harvest position closing/owners/totals null until slice 2 and #32; no screens yet.
- **Follow-ups:** money cap decision; harvest position quantity sums with checked arithmetic (info); schema.ts for the frontend.
