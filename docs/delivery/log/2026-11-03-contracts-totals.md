# 2026-11-03 — #70 Contracts totals and situation

- **Scope:** totals of the contracts list per safra and product (sacas, contracted and to deliver/receive, R$ sale and purchase side by side, situation in sacas only), following every list filter (decision C); closed contracts under "Encerrados" by the Situação filter; home card with open totals; farm sees sale totals without situation; harvest position takes "a entregar/receber" from the same aggregate (decision B). New route GET /finance/reports/contracts-totals and the read operation finance_contracts_totals for the assistant. Spec [contracts-totals](../../product/features/contracts-totals.md) AC-1..AC-17; ADR 0011 + amendment 1 + erratum 3; design frontend/docs/design/screens/finance/contracts-totals.md (22faa50).
- **Revision:** build/first-round @ a08103c (build/int-contracts-totals: spec 3f031c3, ADR c8ad069, design 22faa50, backend c7f18f3, frontend cd71a3d). No migration, no data change.
- **Gates:**
  - Backend 20e9228 (+ QA tests 31080bb, test-only c7f18f3): QA Backend Nível APPROVED (+9 tests; aggregate 50-140 ms at 4k-12k contracts), Code Reviewer Lince APPROVED (3 lows), QA Security Vigia PASS (0 critical/high/medium/low, 2 info).
  - Frontend 6e93ff2 → cd71a3d: Code Reviewer Lince (M1 stale totals after mutations, L1 heading levels), design Moldura (768 px badges, collapsed safra height), QA Frontend Retícula (AC-13 empty states, 3 lows) all CHANGES REQUIRED on 6e93ff2, all APPROVED on cd71a3d (vitest 73, Playwright desktop+dark+360 53, axe 0).
  - Integration checks (Trilho): fmt, clippy --workspace, cargo test --workspace 7990/0, no OpenAPI drift; api:types no drift, typecheck, lint, conventions, vitest 6824, build, Playwright 113.
- **Known limitations:** a harvest or product removed from the catalog but still on a live contract shows an empty name in the totals; performance measured on synthetic data only.
- **Accepted risks:** none.
- **Follow-ups:** a "removed" label instead of the empty name; ADR erratum done (c8ad069).
- **Deploy:** no migration. Redeploy api, mcp and web on EasyPanel (the user).
