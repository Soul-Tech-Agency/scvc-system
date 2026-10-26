# Delivery board

Current state only. Branch `build/first-round` (pushed at 6d408a0 on 2026-10-25; local commits since then are not pushed).

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| Follow-up: per-key rate limit on POST /tickets (security SEC-1, low) | — | idea | — | — | backlog row via PO |
| Follow-up: integration key permission text 'criar e atualizar tickets pelo reenvio' (SEC-2) | — | idea | — | — | PO/designer |
| Follow-up: party query for names of members who left (tasks label) | — | idea | — | — | backend-dev party after #46 |
| #38 drying slices 1-2 (backend) | — | reviewed (QA + security approved, L1 fixed and rechecked) | `build/drying` @ 99d9c5a | finance public queries | Integration D (app wiring) |
| Fiscal frontend: 2 failing tests (invoice-page-states pre-existing; issue-flow flaky under load) | — | not started | — | — | frontend-dev fiscal |
| Follow-up: no CatchPanic layer in app (a panic drops the connection with no answer) | — | idea | — | — | backend Integration + security |
| #39 fields/talhões (backend, slice 1) | — | reviewed (QA + security approved; L2 fixed b600923, QA approved) | `build/farming` @ f19332b | merge waits for the user's approval of a constraint drop | backend QA, security; slice 2 needs shared_kernel events |
| Shared kernel: farming application events (FieldApplicationStock*) for #39 slice 2 | — | not started | — | — | backend Integration |
| App integration checks for farming (security I1 Farm-only gate, I2 adapters by company_id; removed finance expense vs planting purge) | — | not started | — | user's DB approval | backend Integration |
| #34/#36 staff frontend (slice 1) | QA [Frontend] Lente | implemented (49 tests) | main checkout, uncommitted | nav entries are shared | frontend QA, then frontend Integration (nav, employee-link typed api, permission labels, print) |
| Frontend Integration: navigation (tasks + staff), permission labels, employee-link typed api, print:hidden in the shell | — | not started | — | staff frontend QA | frontend-dev Integration |
| Frontend deps: pnpm override fast-uri>=3.1.9 (security INFO-1, unreachable) | — | idea | — | — | frontend Integration |
| finance public queries for drying (find_categories, find_category_expenses, find_settings) | — | QA verified (1051 tests) | `build/finance-queries` @ 8b21bfa | — | backend QA, then Integration D |
| Backend Integration D: drying + finance queries + procurement wired into app | Backend Developer Forja | in progress | `build/integration-d` | — | backend QA, security on adapters, merge |
| Frontend tech debt: move local copies of actions-menu, text-link, list-parts, radio-field into components/shared | — | idea | — | — | frontend Integration |
