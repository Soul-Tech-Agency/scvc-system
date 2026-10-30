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
| Shared frontend minor: optional focus ref on PageHeader (ticket-page uses querySelector, Lince ok); SectionNav icon color on the non-current tab; OptionCombobox server search | — | idea | — | — | frontend Integration |
| Flaky: one unidentified vitest failure under full-suite load (besides the 2 fiscal) | — | idea | — | — | frontend QA with a full run at low load |
| PO: #46 reopen (24 h expiry + owner retakes CPF by WhatsApp), #39 planting soft delete (holidays, sócios L-2 and money cap done) | — | to verify | — | — | devs |
| Review #32 Q1/Q2 for PO: a refused ticket corrected after the closing changes the repost; the sobra enters the stock at cost 0 while finance values it at the price | — | waiting | — | — | Product Owner |
| Fiscal: a 422 on a field not rendered on a note with XML (e.g. 'number') shows no message at all | — | idea (QA observation, unverified) | — | — | frontend fiscal |
| procurement PersonFilter offers only the first 20 names (fetchPersonNames("")); switch to server search once OptionCombobox accepts onSearch | — | idea | — | — | frontend procurement + shared |
| Docs: audit/CLAUDE.md is ~16 KB, over the 8 KB index limit (split into topic files) | — | idea | — | — | PO |
| Backend: a workspace-wide check that every routed GET is in the OpenAPI spec (security info, defense in depth) | — | idea | — | — | backend Integration |
| #58 slice 1 (frontend): hide the grain merchant's screens on a farm | — | integrated | build/first-round (4a0665d) | — | delivery log entry |
| #58 slice 2 (frontend): the farm's read-only harvest position | — | ready (#39 slice 4 backend integrated) | — | — | frontend finance |


| Idea: a way out for a field application stuck in Requested (malformed stock answer) | PO | idea | — | — | farming |


| Follow-up: consent page scheme-checks redirect_to before leaving (security L-1, defense in depth) | frontend auth | idea | — | — | auth |

| Flaky e2e: finance-commerce-keyboard.spec.ts:76 price dialog on desktop-dark under full-suite load (3/3 alone) | frontend QA finance | idea | — | — | finance |



| Flaky e2e: shell-navigation 'switches from a grain merchant to a farm' asserts a not-found page that shows only for a moment (account-shell.tsx:143) | frontend QA | idea | — | — | shell |

| Follow-up: barter views N+1 on GET /contracts lists (finance barter.rs:48-58, 128-174) | backend finance | idea | — | — | finance |




| Firewood (Lenha) bought by the metro (m³ or tonne): spend per saca outside drying, firewood tickets at the scale, #49 out | Bússola @ Dev6 | Architect Prancheta proposed (no ADR; inbox/reports/prancheta-firewood.md); user chose the scale alias mark no_stock and authorized the read-only production query; sweep rules accepted, no ticket link; user chose C (no stock product; remove the production Lenha product after the query shows zero); 2026-10-30 user decided Q-7 per purchase, Q-9 (b1) pre-filled payable after #40 slice 2, Q-8 A report R$/saca, Q-10 issue date; PO updating spec and listing ready slices; next: DBA query, backend weighing no_stock, #40 slice 2 | — | — | Architect on firewood tickets at the scale and the kg products |
| Follow-up: DELETE /settlements on a payment answers account_name null (Labels::default in remove usecase, pre-existing) | backend finance | idea | — | — | finance |


| Flaky backend test: app dispatcher::tests::delivers_events_in_the_order_they_were_published (failed once under load) | backend QA app | idea | — | — | app |

| Follow-up: move PlantingDialog to components/shared so finance's planting picker offers 'Adicionar plantio' | frontend Integration | idea | — | — | farming, finance |


| #39 slice 4 backend: harvest records, yields, cost per saca, harvest comparison | — | integrated | build/first-round (34ae20a) | — | delivery log entry |

| Follow-up: planting-dialog.tsx:360 Skeleton <div> inside DialogDescription <p> (invalid nesting warning) | frontend farming | idea | — | — | farming |

| #46 slices 4-6 backend (unproven phone, other uses of unproven e-mail/phone) | — | integrated | build/first-round (86e887c) | — | delivery log entry |


| Follow-up: harvested_on (and other date filters) without a lower bound: a year outside Postgres DATE range may answer 500 (security H-1, hypothesis, low) | — | idea | — | — | backend farming + shared_kernel date rule |
| Follow-up: 404 answers carry no entity (shared_kernel http.rs:80), so screens can't say which record vanished (e.g. a barter input purchase) | — | idea | — | — | Software Architect / backend shared_kernel |
| Release checkpoint: Playwright with the real backend + 360 px check for the barter screens (no barter e2e spec yet) | DevOps / QA [Integration & E2E] | idea | — | — | before publishing |
| Follow-up: ~1000 other Utc::now() calls not truncated to µs (only entity constructors covered by tests use shared_kernel::now()); add a backend rule "stored and compared timestamps use shared_kernel::now()" and sweep (Code Reviewer LOW 1 on 6c08d61) | — | idea | — | — | backend Integration |
| Frontend: partner-form-fields/partner-form tests time out in the full run under load (58/58 pass alone, load only; no defect) | — | idea | — | — | run the full suite with --testTimeout=60000 on this server, or a per-file timeout |
| EasyPanel deploy template (Dockerfiles, deploy/docker-compose.yml, docs/deploy/easypanel.md) | QA [Security] Vigia @ Dev7 | integrated in build/first-round (0158202); security review in progress | build/first-round | — | verdict, then the user builds on EasyPanel |
| Deploy follow-ups: restricted RustFS key for the API (L-1, right after the first deploy); app DB role without SUPERUSER (L-2); pin base images by digest (L-4); ICP-Brasil root renewal (v5 2029-03-02) | — | idea | — | — | DevOps / SRE |
| #39 slice 4 screens: colheitas on the plantio, productivity, cost per saca on the planting page, harvest comparison report | QA Retícula, Code Reviewer Lupa | implemented | `build/harvest-fe` @ 5bb6613 | — | verdicts |
| Follow-up: #46 screens tests (focus after confirming the phone, axe in profile-unproven-phone and company-purge-unproven); rename UNPROVEN_EMAIL_BADGE | — | idea | — | — | frontend party |
| Follow-up MCP full: GET /assistant-connections could also return revoked ones (revoked_at) so the audit filter labels "revogada em {data}" (designer, optional) | — | idea | — | — | auth backend + frontend audit |
| Follow-up MCP full F3: router tests that a sender without observation:update and a responsible without task:update get a confirmation at registration (QA low) | — | idea | — | — | app |
| Flaky e2e: audit-change-records.spec.ts:96 [tablet] getByText('Sistema').first() matches the hidden brand 'SCVC Sistemas' | frontend QA | idea | — | — | audit |
| Flaky vitest: inventory movement-form-errors.test.tsx:334 under full-suite load (passes alone) | frontend QA | idea | — | — | inventory |
| Design: confirm F5 choices made by Maestro provisionally: badge text without parentheses, change-record detail links only to alteracoes, no short mono connection id, a full-only consent request shows the warning and the explicit button | Product Designer | to verify | — | — | design docs |
| Follow-up MCP full F5: export a useMembers hook from audit/api/actors.ts and use it in assistants.ts and useActorLists (members query duplicated; code review low) | frontend audit | idea | — | — | audit |
| Flaky e2e: auth-assistant.spec.ts:295 (connections owner tab) and :341 (enables after the notice) time out under parallel load on desktop/dark/tablet; pass with --workers=1 | frontend QA | idea | — | — | auth |
| Follow-up MCP full: mcp/src/operations.rs drift-test failure message still names the removed fixtures copy (stale text) | backend mcp | idea | — | — | mcp |
| Follow-up MCP scopes: http.rs tie test parses auth source text (breaks loudly if OFFERED is reformatted); consider an app-level check against the API metadata (QA + review low) | backend mcp | idea | — | — | mcp |
| Docs MCP full: backend/mcp/CLAUDE.md:12 still describes writes for partners_titles only; docs/deploy/mcp.md step 3 still says pick "Somente consultar" (mention "Acesso completo") | backend mcp / PO | ready | — | — | docs |
| MCP multi-company connection (#57 slice 7; ADR 0005, spec on build/mcp-multi) | M1 Âncora, M2 Engaste, M3 Cunha, M4 Traço, M5 Pixel @ Dev6; DevOps Esteira | M1, M2, M3 reviewed (QA, Code Review, Security; DBA for M1); backend integrated on build/mcp-multi 916b76d (workspace 7723/0); M5 9768f79: Code Review CHANGES REQUIRED (2 medium, 2 low, 1 nit), delta brief inbox/brief-pixel-mcp-multi-m5-fe-delta.md for Pixel (blocked: maestri CLI down) | build/mcp-multi + build/mcp-multi-m5-fe | — | M5 gates, merge M5, final checks, user go for push/redeploy (flag ASSISTANT_MULTI_COMPANY off at first) |
| Scale desktop app (#62; ADR 0006 accepted, spec build/scale-app) | D1+D3 Torno, D2 Rebarba, D3a Traço, D4 Esteira, D5 Gabarito @ Dev6 | D1, D2, D3 reviewed (QA, Code Review, Security); CI: Linux green with real SQL Server, Windows installer built, install smoke passes except autostart (fixed 3402ee3, rerun pending) | build/scale-* (pushed for CI only) | scale computer facts and update host (user) | CI rerun, then pilot |
| #62 integration D1+D2+D4 CI into build/scale-app (user authorized 2026-10-29) | Esteira @ Dev6 | integrated on branch; CI green (Linux SQL Server, Windows installer, install/run/uninstall smoke incl. autostart fix) | `build/scale-app` @ e858670 (docs on top: 04b888c) | — | delivery log entry; pilot after slice 3 |
| Contracts coverage as a progress bar; partner CNPJ lookup, several phones, CADPRO; printable contract template (user, 2026-10-29) | Bússola @ Dev6 | discovery | — | — | options to the user |
| Contracts: attach the signed contract (scan/PDF) on the contract (user, 2026-10-30); e-signature parked, user checking with the accountant | Bússola, Prancheta, Traço, Engaste @ Dev6 | specified: slice 6 AC-37..46 (contract-and-partner-improvements.md, backlog #68); waiting user Q-A..Q-E; Architect proposal inbox/reports/prancheta-contract-attachments.md (no ADR; kernel file-storage delta + finance API contract; slices S0 kernel PDF, S1 finance backend, S2 design+frontend on mocks, S3 integration, S4 security); S0 in progress Engaste on build/pdf-kernel; user decided Q-A..Q-E and D-1 (home count added); PO updating spec, Architect writing finance API contract incl. home count, Designer Traço on screens; then S1 backend + S2 frontend in parallel | — | — | PO spec AC on file-storage; then Architect check, backend + frontend |
| Follow-up #62 S3-b (QA Desktop on 076c62d, low): db.rs log_row mixes a NULL Id with an unreadable one (an EXCLUSÃO with an unreadable Id vanishes silently; NULL → skip, Err → SourceError::Query); schema.rs LOG_SERIES_CAP=1000 truncates a longer series silently (error or warning when hit); mssql.rs fixtures lack a NULL Id path, a future-dated row and a cursor still in the future | Rebarba @ Dev6 | in progress | build/scale-s3b-followup (from ccc70c6) | — | with D2b or before the pilot |
| #62 D2b: neutral text for PRESENCE_ROUTE_MISSING (misleads when the scale was removed and nothing is left to import; QA Desktop low on 3c78d86); held tickets (final weight) as their own category "Retidos (peso final)" (AC-32a), tolerance as a setting, "Reenviar envia mesmo assim" (AC-18a), a warning for an entrada waiting for PesoFinalTotal for more than N hours (security INFO-2); the finished predicate lets types 3/4 without weights or code and a NULL TicketType reach the mapping (ISNULL), so they count as Skipped / error (review BAIXA-A/B, security INFO-1); tests for a noisy percentage rounding to 0 and PesoFinalTotal -0.0 (QA) | Torno @ Dev6 (core + UI) | in progress | build/scale-d2b (from ccc70c6); db.rs log_row, schema.rs cap and mssql.rs fixtures owned by Rebarba | D1 integrated, D2 approved | after D2 |
| #62 slice 3: ticket deleted at the scale → alert (spec AC-48..57; ADR 0008) | R1+R2 Cunha, R3 Pixel, S3-a Torno, S3-b Rebarba @ Dev6 | S3-a+S3-b integrated in build/scale-app @ 9c4a703 (CI green). R1+R2 reviewed @ 4dadaea (QA Prumo, Code Reviewer Lupa, QA Security Vigia, DBA Alicerce approved). R3 @ 319484c: QA Lupa Fina and Code Reviewer Lince approved; contract diff vs 4dadaea empty (Pixel); design deltas a00a22a approved by QA Lupa Fina and Code Reviewer Lince; R1+R3 merged clean in build/int-slice3 db493a9, validation running (Esteira) | R1 `build/scale-r1-backend` @ 4dadaea; R3 `build/scale-r3-frontend` @ 319484c | MEDIUM-1 decided (ADR 0008 amendment 8016da3: presence 404/405 = no route, hold 1 h, no pause); Torno applying in S3-a | Torno delta 3c78d86 on build/scale-s3a-core (CI 40985087031 running); Vigia, QA Desktop Gabarito, Code Reviewer Lupa approved 3c78d86; doc fix ccc70c6 (queue.md only), CI 40987812906 green; integrated: build/scale-app @ ccc70c6 (fast-forward), CI 40991565161 green → integrate into build/scale-app; (Cunha: Cunha N1 NOT VALID migration + BAIXA-1 Retry-After if bundled); then integrate R1+R3 Restart 2026-10-30: R1 delta a1934ff (per-route Retry-After BAIXA-1 + migration 100 VALIDATE N1) in gates: QA Security Vigia approved a1934ff (0 crit/high/med/low, 1 info: migration comment on lock scope); DBA Alicerce approved with BAIXA-DB-1 (NOT VALID+VALIDATE in one sqlx transaction gives no lock gain; option (a) chosen: drop it and the comment), fixed by Cunha in ae71689 (SQL only, Postgres-tested); DBA Alicerce approved ae71689 (no findings; .sql identical to 4dadaea); pending QA Prumo and Code Reviewer Lupa on ae71689; int-slice3 must be rebuilt with a1934ff after gates. |
| Remove the drying module (ADR 0007 accepted) | B Plaina, F Pixel, docs Nível @ Dev6 | backend reviewed 33d061e (keeps the tables, now superseded); frontend cc2b3c6: Code Reviewer Lupa asked changes (MEDIUM-1 stored drying keys shown raw on read-only screens and counts; LOW-1 CLAUDE.md; LOW-2 min(1) after filtering), Pixel applying; QA Lupa Fina running on cc2b3c6 | build/remove-drying, build/remove-drying-fe | — | backend 1027747 (crate removed, drop migration in app; diverges from ADR 0007 Decision 1 migrations-only crate): DBA Alicerce approved 1027747 (real Postgres, old DB with data and new DB, idempotent, nothing left; recommends keeping the app migration and amending ADR 0007); ADR 0007 amended rev. 3 d9385d4 (Nível) to the app migration; Slice B a013cb6 (guard tests, openapi no diff, workspace 7512/0 with a DB); QA Security Sentinela approved a013cb6 (0 crit/high/med); Code Reviewer Lince approved a013cb6; QA Backend Prumo approved a013cb6 (Info only; inbox/scale-removal-migration/qa-backend-remove-drying.md); backend gates complete. Before deploy: backup taken and confirmed (ADR Q-6), Code Review, Security and DBA recheck; frontend gates Restart 2026-10-30: frontend delta 4b68ef7 (MEDIUM-1, LOW-1, LOW-2): Code Reviewer Lince approved 4b68ef7 (all resolved, no new findings); pending QA Lupa Fina (eslint, e2e incl. 404 /secagem/*). |
| Follow-ups MCP full: company-link removal preview reads only page 1 of the list; partial index on audit assistant_connection_id if lists grow | — | idea | — | — | mcp, audit |
| Follow-up MCP full: fiscal_partner_tax_profile_update is physical, so every update preview warns 'não poderá ser recuperado'; warn only when the body removes the profile (mcp enricher); check the wording for procurement undo_buy/undo_choice (PO/designer) | — | ready | — | — | mcp (before the MCP full release) |
