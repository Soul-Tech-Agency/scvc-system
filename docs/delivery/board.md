# Delivery board

Current state only. Branch `build/first-round` (pushed at 6d408a0 on 2026-10-25).

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| Follow-up: per-key rate limit on POST /tickets (security SEC-1, low) | — | idea | — | — | backlog row via PO |
| Follow-up: integration key permission text 'criar e atualizar tickets pelo reenvio' (SEC-2) | — | idea | — | — | PO/designer |
| Follow-up: party query for names of members who left (tasks label) | — | idea | — | — | backend-dev party after #46 |
| #38 drying slice 1: cost per saca (backend) | — | reviewed (backend QA + security approved, 2 info) | `build/drying` @ 77b5acd | merges with slice 2 (same branch) | security review (read-only on 77b5acd) |
| #38 drying slice 2: the drying log (backend) | QA [Backend] Sonda | implemented (drying 115 tests) | `build/drying` @ e4ae3e5 | — | backend QA, security, then Integration D (app wiring of drying + farming) |
| Fiscal frontend: 2 failing tests (invoice-page-states pre-existing; issue-flow flaky under load) | — | not started | — | — | frontend-dev fiscal |
| Follow-up: no CatchPanic layer in app (a panic drops the connection with no answer) | — | idea | — | — | backend Integration + security |
| #39 fields/talhões (backend, slice 1) | — | reviewed (QA + security approved; L2 fixed b600923, QA approved) | `build/farming` @ 311612b | merge waits for the user's approval of a constraint drop | backend QA, security; slice 2 needs shared_kernel events |
| Shared kernel: farming application events (FieldApplicationStock*) for #39 slice 2 | — | not started | — | — | backend Integration |
| App integration checks for farming (security I1 Farm-only gate, I2 adapters by company_id; removed finance expense vs planting purge) | — | not started | — | user's DB approval | backend Integration |
| #34/#36 staff frontend (slice 1) | Frontend Developer Pincel | in progress | main checkout | — | frontend QA |
| #35 tasks frontend (slices 1-2) | Frontend Developer Vitral | in progress | main checkout | — | frontend QA |
| Frontend deps: pnpm override fast-uri>=3.1.9 (security INFO-1, unreachable) | — | idea | — | — | frontend Integration |
| #26 purchase tax withholding (backend) | Backend Developer Malha | in progress | `build/withholding` | — | backend QA |
