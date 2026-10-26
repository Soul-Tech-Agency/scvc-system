# Delivery board

Current state only. Branch `build/first-round` (pushed at 6d408a0 on 2026-10-25).

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #45 weighing frontend + StepForm errorSummary + schema.ts | Frontend Developer Pincel | in progress (QA: 2 major, 2 minor) | main checkout, uncommitted | — | fix, frontend QA recheck, commit |
| #21 slice 1 + #37 finance backend | QA [Backend] Prumo | implemented (overflow fixed in eb08a77) | `worktree-agent-aaeda14758660cdaf` @ aba4d87 | app needs the adapter types() | backend QA, then Integration C (adapter + OpenAPI) |
| Follow-up: per-key rate limit on POST /tickets (security SEC-1, low) | — | idea | — | — | backlog row via PO |
| Follow-up: integration key permission text 'criar e atualizar tickets pelo reenvio' (SEC-2) | — | idea | — | — | PO/designer |
| Follow-up: party query for names of members who left (tasks label) | — | idea | — | — | backend-dev party after #46 |
| #38 drying cost and drying log (backend) | Backend Developer Secador | in progress (slice 1) | `build/drying` | — | backend QA |
| Fiscal frontend: 2 failing tests (invoice-page-states pre-existing; issue-flow flaky under load) | — | not started | — | — | frontend-dev fiscal |
| Follow-up: no CatchPanic layer in app (a panic drops the connection with no answer) | — | idea | — | — | backend Integration + security |
| #39 fields/talhões (backend, slice 1) | Backend Developer Talhão | in progress | `build/farming` | — | backend QA |
