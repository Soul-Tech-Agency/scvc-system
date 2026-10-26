# Delivery board

Current state only. Branch `build/first-round` (pushed at 6d408a0 on 2026-10-25; local commits since then are not pushed).

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| Follow-up: per-key rate limit on POST /tickets (security SEC-1, low) | — | idea | — | — | backlog row via PO |
| Follow-up: integration key permission text 'criar e atualizar tickets pelo reenvio' (SEC-2) | — | idea | — | — | PO/designer |
| Follow-up: party query for names of members who left (tasks label) | — | idea | — | — | backend-dev party after #46 |
| Fiscal frontend: 2 failing tests (invoice-page-states pre-existing; issue-flow flaky under load) | — | not started | — | — | frontend-dev fiscal |
| Follow-up: no CatchPanic layer in app (a panic drops the connection with no answer) | — | idea | — | — | backend Integration + security |
| #39 fields/talhões (backend, slice 1) | — | reviewed (QA + security approved; L2 fixed b600923, QA approved) | `build/farming` @ f19332b | merge waits for the user's approval of a constraint drop | backend QA, security; slice 2 needs shared_kernel events |
| Shared kernel: farming application events (FieldApplicationStock*) for #39 slice 2 | — | not started | — | — | backend Integration |
| App integration checks for farming (security I1 Farm-only gate, I2 adapters by company_id; removed finance expense vs planting purge) | — | not started | — | user's DB approval | backend Integration |
| Frontend Integration: navigation (tasks + staff + finance + drying), permission labels, employee-link typed api, print:hidden, schema.ts | QA [Frontend] Lupa | implemented (6022 tests) | main checkout, uncommitted | — | frontend-dev Integration |
| Frontend deps: pnpm override fast-uri>=3.1.9 (security INFO-1, unreachable) | — | idea | — | — | frontend Integration |
| Frontend tech debt: move local copies of actions-menu, text-link, list-parts, radio-field into components/shared | — | idea | — | — | frontend Integration |
| Follow-up: explicit table roles under max-sm on the harvest position (Safari/VoiceOver), and a 360 px e2e case | — | idea | — | — | frontend finance / e2e |
| #21 slice 2 + #31 receiving capacity (backend) — Integration E | DevOps Engate | reviewed (QA + security approved; L-1 cap 408f522 to be QA-checked in E) | `build/integration-e` @ 22ff7d8 | — | integration QA, merge, schema.ts |
| Design doc: employee-access-dialog.md needs time_punch:update for linking actions | — | not started | — | — | Product Designer |
| Follow-up: nobody consumes PurchaseApprovalRequested/Decided (notification) and finance doesn't publish PurchaseRequestExpenseChanged | — | idea | — | — | #40 slice 2 |
| Follow-up: employee payment response with the settlement date ('pago a {nome} em {data}') | — | idea | — | — | backend finance |
| Follow-up: title page origin notice for employee payments (title.md) | — | idea | — | — | frontend finance |
| #38 weighing 'É umidade' mark on discount aliases (frontend) | Frontend Developer Pincel | QA: 2 major, 1 minor (fixing) | main checkout | — | frontend QA |
| Design docs: drying shifts.md reading_count; reading-form.md 200 and popper 'Hora' on the phone; staff employee-access-dialog.md time_punch:update | — | not started | — | — | Product Designer |
| Permission label for receiving_capacity (after Integration E merges) | — | idea | — | Integration E | frontend Integration |
