# Delivery board

Current state only. Branch `build/first-round` (pushed at 59f0e01 on 2026-10-27). Since 2026-10-27 afternoon the team runs on the Linux server: main checkout /srv/www/scvc-sistemas/repo, worktrees in /srv/www/scvc-sistemas/wt/.

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| Follow-up: per-key rate limit on POST /tickets (security SEC-1, low) | — | idea | — | — | backlog row via PO |
| Follow-up: integration key permission text 'criar e atualizar tickets pelo reenvio' (SEC-2) | — | idea | — | — | PO/designer |
| Follow-up: party query for names of members who left (tasks label) | — | idea | — | — | backend-dev party after #46 |
| Follow-up: no CatchPanic layer in app (a panic drops the connection with no answer) | — | idea | — | — | backend Integration + security |
| App integration checks for farming (security I1 Farm-only gate, I2 adapters by company_id; removed finance expense vs planting purge) | — | not started | — | user's DB approval | backend Integration |
| Frontend deps: pnpm override fast-uri>=3.1.9 (security INFO-1, unreachable) | — | idea | — | — | frontend Integration |
| Frontend tech debt: move local copies of list-parts and radio-field into components/shared (actions-menu, text-link done 410d464) | — | idea | — | — | frontend Integration |
| Follow-up: explicit table roles under max-sm on the harvest position (Safari/VoiceOver), and a 360 px e2e case | — | idea | — | — | frontend finance / e2e |
| Design doc: employee-access-dialog.md needs time_punch:update for linking actions | — | not started | — | — | Product Designer |
| Follow-up: nobody consumes PurchaseApprovalRequested/Decided (notification) and finance doesn't publish PurchaseRequestExpenseChanged | — | idea | — | — | #40 slice 2 |
| Follow-up: employee payment response with the settlement date ('pago a {nome} em {data}') | — | idea | — | — | backend finance |
| Follow-up: title page origin notice for employee payments (title.md) | — | idea | — | — | frontend finance |
| Design docs: receiving-capacity.md 'risk ended' text; purchase-requests.md direct link vs the redirect to /pedidos; settings description on a farm; procurement purchase-requests.md status is comma-separated; settings.md 50 sócios and the farm description; drying shifts.md reading_count; reading-form.md 200 and popper 'Hora' on the phone; staff employee-access-dialog.md time_punch:update; farming harvest-record-form.md: 404 alert placement, the cerealista destination picker texts; finance contract-form.md:360 a farm's step 1 'starts at Comprador' vs the number field first (reword or confirm); tasks attachments.md:80,112 'Envie em JPG, PNG ou WEBP.' (the code already says so); finance contract-barter.md: a 404 shows the API message (no barter-specific text, the API has no entity on 404) | — | not started | — | — | Product Designer |
| #35 tasks slice 3 (attachments) carry-over from #33 security: cap the stream at the limit, 61 MB body limit, auth before reading, SHA-256 while streaming | — | idea | — | — | backend tasks slice 3 + security |
| Shared frontend minor: SectionNav icon color on the non-current tab; OptionCombobox server search | — | idea | — | — | frontend Integration |
| Flaky: one unidentified vitest failure under full-suite load (besides the 2 fiscal) | — | idea | — | — | frontend QA with a full run at low load |
| PO: #46 reopen (24 h expiry + owner retakes CPF by WhatsApp), #39 planting soft delete (holidays, sócios L-2 and money cap done) | — | to verify | — | — | devs |
| Review #32 Q1/Q2 for PO: a refused ticket corrected after the closing changes the repost; the sobra enters the stock at cost 0 while finance values it at the price | — | waiting | — | — | Product Owner |
| Fiscal: a 422 on a field not rendered on a note with XML (e.g. 'number') shows no message at all | — | idea (QA observation, unverified) | — | — | frontend fiscal |
| procurement PersonFilter offers only the first 20 names (fetchPersonNames("")); switch to server search once OptionCombobox accepts onSearch | — | idea | — | — | frontend procurement + shared |
| Docs: audit/CLAUDE.md is ~16 KB, over the 8 KB index limit (split into topic files) | — | idea | — | — | PO |
| Backend: a workspace-wide check that every routed GET is in the OpenAPI spec (security info, defense in depth) | — | idea | — | — | backend Integration |
| #58 slice 1 (frontend): hide the grain merchant's screens on a farm | DevOps Trilho (integration) | reviewed: QA and Code Reviewer approved 4a0665d | `build/farm-screens` @ 4a0665d | — | merge after #46 |
| #58 slice 2 (frontend): the farm's read-only harvest position | — | ready once #39 slice 4 is integrated | — | — | frontend finance |


| Idea: a way out for a field application stuck in Requested (malformed stock answer) | PO | idea | — | — | farming |


| Follow-up: consent page scheme-checks redirect_to before leaving (security L-1, defense in depth) | frontend auth | idea | — | — | auth |

| Flaky e2e: finance-commerce-keyboard.spec.ts:76 price dialog on desktop-dark under full-suite load (3/3 alone) | frontend QA finance | idea | — | — | finance |



| Flaky e2e: shell-navigation 'switches from a grain merchant to a farm' asserts a not-found page that shows only for a moment (account-shell.tsx:143) | frontend QA | idea | — | — | shell |

| Follow-up: barter views N+1 on GET /contracts lists (finance barter.rs:48-58, 128-174) | backend finance | idea | — | — | finance |




| Follow-up: DELETE /settlements on a payment answers account_name null (Labels::default in remove usecase, pre-existing) | backend finance | idea | — | — | finance |


| Flaky backend test: app dispatcher::tests::delivers_events_in_the_order_they_were_published (failed once under load) | backend QA app | idea | — | — | app |

| Follow-up: move PlantingDialog to components/shared so finance's planting picker offers 'Adicionar plantio' | frontend Integration | idea | — | — | farming, finance |


| #39 slice 4 backend: harvest records, yields, cost per saca, harvest comparison | DevOps Trilho (after #46 and farm screens) | reviewed d919be0; integration fix 34ae20a approved (unique OpenAPI name + duplicate-schema test) | `build/harvest-records` @ 34ae20a | — | delta, recheck, then merge after the Linux baseline |

| Follow-up: planting-dialog.tsx:360 Skeleton <div> inside DialogDescription <p> (invalid nesting warning) | frontend farming | idea | — | — | farming |

| #46 slices 4-6 backend (unproven phone, other uses of unproven e-mail/phone) | DevOps Trilho (integrating) | reviewed: QA, Code Reviewer, security approved; final 86e887c (QA tests + now(), checked by Maestro) | — | — | party, auth, notification |


| Follow-up: harvested_on (and other date filters) without a lower bound: a year outside Postgres DATE range may answer 500 (security H-1, hypothesis, low) | — | idea | — | — | backend farming + shared_kernel date rule |
| Follow-up: 404 answers carry no entity (shared_kernel http.rs:80), so screens can't say which record vanished (e.g. a barter input purchase) | — | idea | — | — | Software Architect / backend shared_kernel |
| Release checkpoint: Playwright with the real backend + 360 px check for the barter screens (no barter e2e spec yet) | DevOps / QA [Integration & E2E] | idea | — | — | before publishing |
| Follow-up: ~1000 other Utc::now() calls not truncated to µs (only entity constructors covered by tests use shared_kernel::now()); add a backend rule "stored and compared timestamps use shared_kernel::now()" and sweep (Code Reviewer LOW 1 on 6c08d61) | — | idea | — | — | backend Integration |
| Frontend: partner-form-fields/partner-form tests time out in the full run under load (58/58 pass alone, load only; no defect) | — | idea | — | — | run the full suite with --testTimeout=60000 on this server, or a per-file timeout |
| EasyPanel deploy template (Dockerfiles, deploy/docker-compose.yml, docs/deploy/easypanel.md) | QA [Security] Vigia | implemented (ICP-Brasil roots v5-v13 verified through ITI SHA-512; RustFS storage; MinIO removed); images never built here | `build/deploy` @ 0158202 | — | security review, then the user builds on EasyPanel |
| Deploy follow-ups: restricted RustFS key for the API (L-1, right after the first deploy); app DB role without SUPERUSER (L-2); pin base images by digest (L-4); ICP-Brasil root renewal (v5 2029-03-02) | — | idea | — | — | DevOps / SRE |
| #39 slice 4 screens: colheitas on the plantio, productivity, cost per saca on the planting page, harvest comparison report | QA Retícula, Code Reviewer Lupa | implemented | `build/harvest-fe` @ 5bb6613 | — | verdicts |
| Follow-up: #46 screens tests (focus after confirming the phone, axe in profile-unproven-phone and company-purge-unproven); rename UNPROVEN_EMAIL_BADGE | — | idea | — | — | frontend party |
| #57 MCP full access (everything but purges, previews on every write, HR and NF-e included) | DevOps Esteira @ Dev6 (integration) | integrated: every gate approved, integration checks pass | `build/mcp-full` @ eb30aab (local) | — | user go for push and redeploy, then check the Claude connector |
| Follow-up MCP full: GET /assistant-connections could also return revoked ones (revoked_at) so the audit filter labels "revogada em {data}" (designer, optional) | — | idea | — | — | auth backend + frontend audit |
| Follow-up MCP full F3: router tests that a sender without observation:update and a responsible without task:update get a confirmation at registration (QA low) | — | idea | — | — | app |
| Flaky e2e: audit-change-records.spec.ts:96 [tablet] getByText('Sistema').first() matches the hidden brand 'SCVC Sistemas' | frontend QA | idea | — | — | audit |
| Flaky vitest: inventory movement-form-errors.test.tsx:334 under full-suite load (passes alone) | frontend QA | idea | — | — | inventory |
| Design: confirm F5 choices made by Maestro provisionally: badge text without parentheses, change-record detail links only to alteracoes, no short mono connection id, a full-only consent request shows the warning and the explicit button | Product Designer | to verify | — | — | design docs |
| Follow-up MCP full F5: export a useMembers hook from audit/api/actors.ts and use it in assistants.ts and useActorLists (members query duplicated; code review low) | frontend audit | idea | — | — | audit |
| Flaky e2e: auth-assistant.spec.ts:295 (connections owner tab) and :341 (enables after the notice) time out under parallel load on desktop/dark/tablet; pass with --workers=1 | frontend QA | idea | — | — | auth |
| Follow-up MCP full: mcp/src/operations.rs drift-test failure message still names the removed fixtures copy (stale text) | backend mcp | idea | — | — | mcp |
| Follow-ups MCP full: company-link removal preview reads only page 1 of the list; partial index on audit assistant_connection_id if lists grow | — | idea | — | — | mcp, audit |
| Follow-up MCP full: fiscal_partner_tax_profile_update is physical, so every update preview warns 'não poderá ser recuperado'; warn only when the body removes the profile (mcp enricher); check the wording for procurement undo_buy/undo_choice (PO/designer) | — | ready | — | — | mcp (before the MCP full release) |
