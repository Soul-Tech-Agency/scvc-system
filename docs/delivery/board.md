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
| #35 tasks slice 3 (attachments) carry-over from #33 security: cap the stream at the limit, 61 MB body limit, auth before reading, SHA-256 while streaming | — | idea | — | — | backend tasks slice 3 + security |
| Shared frontend minor: SectionNav icon color on the non-current tab; OptionCombobox server search | — | idea | — | — | frontend Integration |
| Permission label harvest_closing 'Fechamento de safra' (finance) | — | idea | — | #32 merge | frontend Integration |
| Flaky: one unidentified vitest failure under full-suite load (besides the 2 fiscal) | — | idea | — | — | frontend QA with a full run at low load |
| Code review of every night delivery | — | done: every Changes Required item fixed and QA-approved | build/first-round | — | — |
| e2e of every night delivery | — | done: every area passes (real-backend specs not run; procurement approval/quote/choice flows vitest only) | build/first-round | — | — |
| PO: #46 reopen (24 h expiry + owner retakes CPF by WhatsApp), national holidays in payment terms, sócios names L-2, #39 planting soft delete, money cap R$ 100 bi | Product Owner Safra | in progress | — | — | devs |
| #45 scale resend by event id | — | waiting for the user | — | can the scale automation send an event_id? | PO spec |
| Review W4 moisture switch (second click lost; filtered list stale) | — | ready | — | — | frontend weighing |
| Review #35 attachments M1 (MEDIUM): 16 KB/s floor vs 10 min timeout lets slow 60 MB videos be cut; a dropped upload leaves an open S3 multipart / .partial / object without row (abort-on-drop guard in both puts, consistent floor or timeout, S3 lifecycle rule doc); M2: removal deletes objects before marking removed, a half-done removal fails every company export (mark first, or export skips missing files); L1 purge note; L2 preview message mentions WebP | — | ready | — | terminal slot | backend tasks + Integration (S3/local put) |
| Review #32 Q1/Q2 for PO: a refused ticket corrected after the closing changes the repost; the sobra enters the stock at cost 0 while finance values it at the price | — | waiting | — | — | Product Owner |
| #46 slice 2: CPF claim by WhatsApp (index on document only for confirmed users — approved) | — | ready after review fixes | — | user rule: e2e + review fixes first | backend party/auth, security |
| Money cap R$ 100 bi on every typed money input | — | ready after review fixes | — | — | backend every module + Integration |
| Drop legacy weighing.tickets.final_weight_kg (approved) | — | ready after review fixes | — | — | backend weighing |
| Frontend text alignment with the updated specs (settings 'Sócio (nome não disponível)', 50 cap, farm description, holidays text, MoneyInput cap, sign-up claim error under the channel, harvest-closing partial names the product with >1) | — | ready after review fixes | — | — | frontend finance/party/procurement |
| Fiscal: a 422 on a field not rendered on a note with XML (e.g. 'number') shows no message at all | — | idea (QA observation, unverified) | — | — | frontend fiscal |
| Frontend: tasks media message 'Envie em JPG, PNG ou WEBP.' (src/lib/media.ts:18, media.test.ts:133, screens/tasks/attachments.md:80,112) | — | ready | — | — | frontend Integration |
| #35 attachments: upload floor per kind (photo 16 KB/s, video 128 KB/s) | — | ready (after the current merge) | — | — | backend tasks |
| Real-backend e2e specs: no documented way to start the backend for them | — | idea | — | — | SRE/DevOps doc |
| #57 MCP S2 OAuth authorization server (auth + party enablement) | QA [Backend] Prumo + QA [Security] Guarita | implemented (auth 552, party 980) | `build/mcp-s2` @ dd02ecd7 | — | QA, security |
| #57 MCP S4 audit 'via assistente' | — | QA verified (255 tests) | `build/mcp-s4` @ b0d1ac1f | — | merge in the MCP integration with S2/S3/S6 (openapi + schema.ts) |
| #57 MCP S6+S9 mcp binary, read tools, employee data deny-list | QA [Security] Atalaia (+ QA recheck) | fixes in 11da2574, b165a293 | `build/mcp-s6` @ b165a293 | — | QA, security |
| #57 MCP S5 frontend: consent, connections, owner enablement (screens designed) | — | waiting for S2 (API) | — | S2 | frontend-dev auth/party |
| #57 MCP S10: deploy guide for the user (the user publishes manually) | — | after slice 1 | — | — | DevOps doc |
| procurement PersonFilter offers only the first 20 names (fetchPersonNames("")); switch to server search once OptionCombobox accepts onSearch | — | idea | — | — | frontend procurement + shared |
| Docs: audit/CLAUDE.md is ~16 KB, over the 8 KB index limit (split into topic files) | — | idea | — | — | PO |
| #57 MCP S3 add-on: internal endpoint for the MCP with employee partners' ids/names/documents (removed included; MCP secret; not counted in limits); party query with removed partners | — | ready with S3 | — | S2 | backend Integration + party |
| Finance 2b holidays + 2c sócios names + #32 migration rename + review notes (sums, sócios lock, products 422) | QA [Backend] Sonda (+ security) | implemented (finance 1138) | `build/finance-2bc` @ bd9ff518 | — | QA, security (permissions) |
| #39 farming: merge first-round + planting purge soft delete + removed plantings in find_plantings | — | QA verified (a9db5f5e) | `build/farming` @ a9db5f5e | — | QA, then Integration (farming wiring) |
| #39 farming Integration (after the finance 2b/2c branch merges; add to fields-and-plantings.md that purged plantios keep the field in use): app wiring (routes, repos, FinanceDirectory, HarvestCatalog, CompanyPurged, data_export lavoura/), finance PlantingDirectory with removed (404 on validation, name kept), openapi.json | — | after #39 QA | — | — | backend Integration + finance, then security |
| #57 MCP S3 integration (app): wire auth assistant router + AssistantCompanyDirectory adapter; middleware: skip Bearer auth on POST /oauth/introspect, introspect rate limit (600/min per IP, 6000 global), sca_ Bearer only with X-Mcp-Secret + aud check, membership check (revoke when missing), Actor = member ∩ scope, never owner, with_assistant_connection; employee lookup endpoint for the MCP; limits per member and company; config vars; merge S2/S4/S6; openapi + schema.ts | — | after S2/S6 QA | — | — | backend Integration, security |
