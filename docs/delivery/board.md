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
| Design docs: purchase-requests.md direct link vs the redirect to /pedidos; settings description on a farm; procurement purchase-requests.md status is comma-separated; settings.md 50 sócios and the farm description; drying shifts.md reading_count; reading-form.md 200 and popper 'Hora' on the phone; staff employee-access-dialog.md time_punch:update | — | not started | — | — | Product Designer |
| Permission label for receiving_capacity (after Integration E merges) | — | idea | — | Integration E | frontend Integration |
| Flaky test: weighing ticket-correction-states.test.tsx:638 ('Salvando…') under load | — | idea | — | — | frontend weighing |
| #32 close a harvest (backend, slices 1-2) | — | reviewed (QA + security approved; 2 info hardened in 879cfa0, QA in Integration F) | `build/harvest-close` @ 879cfa0 | — | Integration F after #33 merges; security looks at the adapters |
| #33 file storage (shared infra, backend) + procurement schema names | QA [Backend] Sonda | QA + security approved; hardening b4fc694 + 397af7c under QA | `build/file-storage` @ 397af7c | — | backend QA, security |
| #40 procurement frontend follow-ups: remove the zod 'shortcut' after the backend schema fix + schema.ts regen; permission hints committed in 9988af8 | — | waiting | — | Forja's schema fix | frontend |
| #35 tasks slice 3 (attachments) carry-over from #33 security: cap the stream at the limit, 61 MB body limit, auth before reading, SHA-256 while streaming | — | idea | — | — | backend tasks slice 3 + security |
| Finance frontend minor: 44 px links on the receiving capacity panel's account table (max-md:min-h-11); announce the risk going away | — | ready | — | — | frontend finance |
| Shared frontend minor: SectionNav icon color on the non-current tab; OptionCombobox server search | — | idea | — | — | frontend Integration |
| Permission label harvest_closing 'Fechamento de safra' (finance) | — | idea | — | #32 merge | frontend Integration |
