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
| Frontend deps: pnpm override fast-uri>=3.1.9 (security INFO-1, unreachable) | — | idea | — | — | frontend Integration |
| Frontend tech debt: move local copies of actions-menu, text-link, list-parts, radio-field into components/shared | — | idea | — | — | frontend Integration |
| Follow-up: explicit table roles under max-sm on the harvest position (Safari/VoiceOver), and a 360 px e2e case | — | idea | — | — | frontend finance / e2e |
| Design doc: employee-access-dialog.md needs time_punch:update for linking actions | — | not started | — | — | Product Designer |
| Follow-up: nobody consumes PurchaseApprovalRequested/Decided (notification) and finance doesn't publish PurchaseRequestExpenseChanged | — | idea | — | — | #40 slice 2 |
| Follow-up: employee payment response with the settlement date ('pago a {nome} em {data}') | — | idea | — | — | backend finance |
| Follow-up: title page origin notice for employee payments (title.md) | — | idea | — | — | frontend finance |
| Design docs: receiving-capacity.md 'risk ended' text; purchase-requests.md direct link vs the redirect to /pedidos; settings description on a farm; procurement purchase-requests.md status is comma-separated; settings.md 50 sócios and the farm description; drying shifts.md reading_count; reading-form.md 200 and popper 'Hora' on the phone; staff employee-access-dialog.md time_punch:update | — | not started | — | — | Product Designer |
| Permission label for receiving_capacity (after Integration E merges) | — | idea | — | Integration E | frontend Integration |
| Flaky test: weighing ticket-correction-states.test.tsx:638 ('Salvando…') under load | — | idea | — | — | frontend weighing |
| #32 close a harvest (frontend) | Frontend Developer Pincel | QA: 1 major, 2 minor (fixing) | main checkout, uncommitted | — | frontend QA, commit |
| #35 tasks slice 3 (attachments) carry-over from #33 security: cap the stream at the limit, 61 MB body limit, auth before reading, SHA-256 while streaming | — | idea | — | — | backend tasks slice 3 + security |
| Shared frontend minor: SectionNav icon color on the non-current tab; OptionCombobox server search | — | idea | — | — | frontend Integration |
| Permission label harvest_closing 'Fechamento de safra' (finance) | — | idea | — | #32 merge | frontend Integration |
| Flaky: one unidentified vitest failure under full-suite load (besides the 2 fiscal) | — | idea | — | — | frontend QA with a full run at low load |
| Code review of every night delivery (weighing, fiscal first) | Code Reviewer Crivo | in progress | build/first-round 5e90f3f | — | findings to their devs |
| e2e of every night delivery (weighing, fiscal first) | QA [Integration & E2E] Trilha | in progress | build/first-round | — | failures to their devs |
| Fiscal: 2 flaky tests fixed for real | Frontend Developer Fiscal | in progress | main checkout | — | frontend QA |
| PO: #46 reopen (24 h expiry + owner retakes CPF by WhatsApp), national holidays in payment terms, sócios names L-2, #39 planting soft delete, money cap R$ 100 bi | Product Owner Safra | in progress | — | — | devs |
| #45 scale resend by event id | — | waiting for the user | — | can the scale automation send an event_id? | PO spec |
