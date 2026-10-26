# Delivery board

Current state only. Branch `build/first-round` (pushed at 6d408a0 on 2026-10-25).

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #34/#36 staff (employees, time clock slice 1) | QA [Security] Vigia | QA verified (F1-F3 approved by backend QA; 341 tests) | `worktree-agent-abaa532def13b8d7c` @ 5613525 | — | security recheck, merge |
| #45 slice 2: a scale resend updates the ticket | Backend Developer Tara | in progress | `build/weighing-resend` from bdd5817 | — | backend QA, then designer for the mark |
| Frontend shared: StepForm page errorSummary | Frontend Developer Pincel | in progress | main checkout | — | frontend QA |
| #46 accounts without e-mail | QA [Backend] Prumo | implemented (party 961, auth 464, notification 239 tests) | `worktree-agent-a3156ea43b0af6963` @ b6259b8 | 4 app tests need the Integration change | backend QA, security review, integration |
| #21 slice 1 + #37 finance backend | — | in progress (paused) | `worktree-agent-aaeda14758660cdaf`, uncommitted | terminal limit | wave 2 |
| #38 drying "Outro horário" design edits + #45 "Corrigido pela balança" mark | Product Designer Traço | in progress | main checkout | — | design docs |
| Staff and tasks app wiring (router, subscribers, adapters, export) | — | not started | — | merges of both modules | backend-dev Integration, then security review (adapters filter by company_id) |
| Dependency advisories (webpki-roots, rustls-webpki, ctutils) | — | not started | — | — | backend-dev Integration: cargo update |
