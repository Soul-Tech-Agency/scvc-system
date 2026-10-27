# Delivery board

Current state only. Branch `build/first-round` (pushed at 1470ec2 on 2026-10-27). Since 2026-10-27 afternoon the team runs on the Linux server: main checkout /srv/www/scvc-sistemas/repo, worktrees in /srv/www/scvc-sistemas/wt/.

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| Follow-up: per-key rate limit on POST /tickets (security SEC-1, low) | — | idea | — | — | backlog row via PO |
| Follow-up: integration key permission text 'criar e atualizar tickets pelo reenvio' (SEC-2) | — | idea | — | — | PO/designer |
| Follow-up: party query for names of members who left (tasks label) | — | idea | — | — | backend-dev party after #46 |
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
| Design docs: receiving-capacity.md 'risk ended' text; purchase-requests.md direct link vs the redirect to /pedidos; settings description on a farm; procurement purchase-requests.md status is comma-separated; settings.md 50 sócios and the farm description; drying shifts.md reading_count; reading-form.md 200 and popper 'Hora' on the phone; staff employee-access-dialog.md time_punch:update; finance contract-barter.md: a 404 shows the API message (no barter-specific text, the API has no entity on 404) | — | not started | — | — | Product Designer |
| Permission label for receiving_capacity (after Integration E merges) | — | idea | — | Integration E | frontend Integration |
| #35 tasks slice 3 (attachments) carry-over from #33 security: cap the stream at the limit, 61 MB body limit, auth before reading, SHA-256 while streaming | — | idea | — | — | backend tasks slice 3 + security |
| Shared frontend minor: SectionNav icon color on the non-current tab; OptionCombobox server search | — | idea | — | — | frontend Integration |
| Permission label harvest_closing 'Fechamento de safra' (finance) | — | idea | — | #32 merge | frontend Integration |
| Flaky: one unidentified vitest failure under full-suite load (besides the 2 fiscal) | — | idea | — | — | frontend QA with a full run at low load |
| Code review of every night delivery | — | done: every Changes Required item fixed and QA-approved | build/first-round | — | — |
| e2e of every night delivery | — | done: every area passes (real-backend specs not run; procurement approval/quote/choice flows vitest only) | build/first-round | — | — |
| PO: #46 reopen (24 h expiry + owner retakes CPF by WhatsApp), national holidays in payment terms, sócios names L-2, #39 planting soft delete, money cap R$ 100 bi | Product Owner Safra | in progress | — | — | devs |
| Review #35 attachments M1 (MEDIUM): 16 KB/s floor vs 10 min timeout lets slow 60 MB videos be cut; a dropped upload leaves an open S3 multipart / .partial / object without row (abort-on-drop guard in both puts, consistent floor or timeout, S3 lifecycle rule doc); M2: removal deletes objects before marking removed, a half-done removal fails every company export (mark first, or export skips missing files); L1 purge note; L2 preview message mentions WebP | — | ready | — | terminal slot | backend tasks + Integration (S3/local put) |
| Review #32 Q1/Q2 for PO: a refused ticket corrected after the closing changes the repost; the sobra enters the stock at cost 0 while finance values it at the price | — | waiting | — | — | Product Owner |
| Money cap R$ 100 bi on every typed money input | — | ready after review fixes | — | — | backend every module + Integration |
| Drop legacy weighing.tickets.final_weight_kg (user approved) | Backend Developer Tara | in progress | `build/drop-final-weight-kg` | — | QA |
| Frontend text alignment with the updated specs (settings 'Sócio (nome não disponível)', 50 cap, farm description, holidays text, MoneyInput cap, sign-up claim error under the channel, harvest-closing partial names the product with >1) | — | ready after review fixes | — | — | frontend finance/party/procurement |
| Fiscal: a 422 on a field not rendered on a note with XML (e.g. 'number') shows no message at all | — | idea (QA observation, unverified) | — | — | frontend fiscal |
| Frontend: tasks media message 'Envie em JPG, PNG ou WEBP.' (src/lib/media.ts:18, media.test.ts:133, screens/tasks/attachments.md:80,112) | — | ready | — | — | frontend Integration |
| #35 attachments: upload floor per kind (photo 16 KB/s, video 128 KB/s) | — | ready (after the current merge) | — | — | backend tasks |
| Real-backend e2e specs: no documented way to start the backend for them | — | idea | — | — | SRE/DevOps doc |
| #57 MCP S5 frontend: consent, connections, owner enablement (+ schema.ts regen) | Frontend Developer Vitral | in progress | main checkout | — | frontend QA, e2e; then tell the user to publish |
| #57 MCP S10: deploy guide for the user (the user publishes manually) | — | after slice 1 | — | — | DevOps doc |
| procurement PersonFilter offers only the first 20 names (fetchPersonNames("")); switch to server search once OptionCombobox accepts onSearch | — | idea | — | — | frontend procurement + shared |
| Docs: audit/CLAUDE.md is ~16 KB, over the 8 KB index limit (split into topic files) | — | idea | — | — | PO |
| #39 slice 3 finance: planting_id on titles/transactions, PlantingDirectory (removed -> 404, name kept), find_planting_expenses; align finance integration.md; replace the empty FinancePlantingExpenses adapter | — | ready (spec exists) | — | — | backend finance + Integration |
| Backend: a workspace-wide check that every routed GET is in the OpenAPI spec (security info, defense in depth) | — | idea | — | — | backend Integration |
| #58 slice 1 (frontend): hide the grain merchant's screens on a farm | — | waiting for the user: production query result | — | docs/ops/farm-grain-merchant-records.sql run on production | frontend Integration |
| #58 slice 2 (frontend): the farm's read-only harvest position | — | blocked | — | #39 slice 4 (harvest records + GET /farming/reports/harvest) | frontend finance |


| Idea: a way out for a field application stuck in Requested (malformed stock answer) | PO | idea | — | — | farming |


| Follow-up: consent page scheme-checks redirect_to before leaving (security L-1, defense in depth) | frontend auth | idea | — | — | auth |

| Flaky e2e: finance-commerce-keyboard.spec.ts:76 price dialog on desktop-dark under full-suite load (3/3 alone) | frontend QA finance | idea | — | — | finance |



| Flaky e2e: shell-navigation 'switches from a grain merchant to a farm' asserts a not-found page that shows only for a moment (account-shell.tsx:143) | frontend QA | idea | — | — | shell |

| Follow-up: barter views N+1 on GET /contracts lists (finance barter.rs:48-58, 128-174) | backend finance | idea | — | — | finance |



| Product name 'SCVC Sistemas': frontend APP_NAME + tests/e2e (frontend Integration); MCP resource_name (backend mcp) | frontend Integration + backend mcp | ready (after the current frontend branches merge, to avoid conflicts) | — | — | frontend lib, mcp |

| Follow-up: DELETE /settlements on a payment answers account_name null (Labels::default in remove usecase, pre-existing) | backend finance | idea | — | — | finance |


| Flaky backend test: app dispatcher::tests::delivers_events_in_the_order_they_were_published (failed once under load) | backend QA app | idea | — | — | app |

| Follow-up: move PlantingDialog to components/shared so finance's planting picker offers 'Adicionar plantio' | frontend Integration | idea | — | — | farming, finance |

| PO: close Q-12 in mcp-assistant.md (user kept 'always allow', 2026-10-27) | PO | ready | — | — | docs |

| #60 slice 1 screens (barter on the contract, offset badge) | DevOps Trilho (integration) | reviewed: QA (vitest level, axe in tests), Code Reviewer and security approved 54c8d79; cbf8d72 adds only whitespace + the QA tests (checked by Maestro, git diff -w) | `build/barter-fe` @ 3ee594f (cbf8d72 + barter.md decisions, docs only) | — | merge after harvest records and money cap |
| #39 slice 4 backend: harvest records, yields, cost per saca, harvest comparison | Backend Developer Cinzel (100 t cap, cost per saca only harvested plantios), PO Sulco (docs), then QA Joeira, Lupa, Vigia recheck | in progress (ccc8232 approved before the user decisions) | `build/harvest-records` @ ccc8232 | — | delta, recheck, then merge after the Linux baseline |
| Money cap R$ 100 bi on every money input | DevOps Trilho (commit Prumo's test), then integration | QA verified on the commit itself (Prumo: no defect, 1 low field-path note; workspace failures identical to the Linux baseline), reviewed, security approved | `build/money-cap` @ 7d963326 | — | verdicts |

| Follow-up: planting-dialog.tsx:360 Skeleton <div> inside DialogDescription <p> (invalid nesting warning) | frontend farming | idea | — | — | farming |

| #46 slices 4-6 (unproven phone, other uses of unproven e-mail/phone): specified 3aa6a9bf, designed 72ac9371 | backend-dev party/auth/notification, then frontend party | ready (after the server move); slice 4 migration needs user approval | — | — | party, auth, notification |

| On the server: rerun frontend step-form-lifecycle.test.tsx and payment-accounts-a11y.test.tsx (3 failures seen in a killed full run under load, likely timeouts) + full vitest and backend workspace on build/first-round | DevOps Trilho | in progress (env setup + baseline) | build/first-round @ 1470ec2 | — | all |

| Linux baseline: clippy on rustc 1.99.1 (result_large_err fiscal/tasks, deprecated fetch_update app dispatcher) and 24 repository test failures (timestamp precision suspected) + mcp logs test | QA Prumo | Code Reviewer approved (2 low), security approved (0 findings); workspace 7469 passed / 0 failed, clippy clean | `build/linux-baseline` @ 6c08d61 | — | verdicts, then merge first |
| Per-worktree Postgres (parallel sqlx::test runs on one PG delete each other's test DBs) | DevOps Trilho | in progress | — | — | update server-setup.md |
| Follow-up: harvested_on (and other date filters) without a lower bound: a year outside Postgres DATE range may answer 500 (security H-1, hypothesis, low) | — | idea | — | — | backend farming + shared_kernel date rule |
| Follow-up: 404 answers carry no entity (shared_kernel http.rs:80), so screens can't say which record vanished (e.g. a barter input purchase) | — | idea | — | — | Software Architect / backend shared_kernel |
| Release checkpoint: Playwright with the real backend + 360 px check for the barter screens (no barter e2e spec yet) | DevOps / QA [Integration & E2E] | idea | — | — | before publishing |
| Follow-up: ~1000 other Utc::now() calls not truncated to µs (only entity constructors covered by tests use shared_kernel::now()); add a backend rule "stored and compared timestamps use shared_kernel::now()" and sweep (Code Reviewer LOW 1 on 6c08d61) | — | idea | — | — | backend Integration |
