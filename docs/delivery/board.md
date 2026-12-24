# Delivery board

Current state only. Finished slices leave this board once they appear in a [delivery log](log/) entry. Decisions are in [decisions.md](decisions.md). The history of status rows up to 2026-11-25 is in git (`git log -p -- docs/delivery/board.md`).

Status: specified · in progress · implemented · QA verified · reviewed · integrated · deployed · business accepted.

Lineage: production deploys from `build/first-round` (EasyPanel, confirmed 2026-11-26). Production runs 3c31c945 (PR #14 int-1213, confirmed by the user 2026-12-20); build/first-round = main a7648bcf (PR #38, full §10 matrix on 48032a06, moved 2026-12-20) holds #15–#38 not yet deployed; deploy is the user's. Wave integration branch: `port/cameras-service-contracts` (on `build/first-round`; nothing deployed). Sessions restarted empty at 2026-11-26 00:10 and again ~11:52; work stopped at 05:24. From 12:50 the Maestri bridge is down, so the streams run as the Maestro's subagents (account 1) in the same worktrees. The session dropped again ~00:50 on 2026-11-27; resumed 01:45 with fresh subagents: #84 S1-A (c84a, finishing uncommitted work), FunRural delta (whf1), #85 S1-A QA re-check and Code Reviewer re-check of S1-A/S1-G, PO module rules (agent/po-rules), PO archived-questions comparison (read-only), designer #80/#81 (ux80, ux81) and #87 (ux87).

## Paused 2026-12-24 (user: "vou parar um pouco") — resume here

Production: `build/first-round` = main 786f489ec (PR #49, #129 deploy 2 + Sicredi hotfix PR #46); the redeploy is the user's. Agents were told to commit WIP, push and stop; containers and target dirs are removed by each agent.

| Slice | Status | Branch / head | Next step on resume |
|---|---|---|---|
| #87 1-I backend (printable forms: issuer own-only, issued_by_name, file_size, from/to) | backend-qa, Code Reviewer, QA [Security] APPROVED b57d52a70 (QA tests agent/forms-int-qa 41198070e); merged with main 566c6b524, advisories accepted by the user 2026-12-24 (deny.toml/audit.toml, plus chrono/chrono-tz sync), openapi regenerated | agent/forms-int 30f0960d3 | finish the backend full validation (workspace tests, migration gate vs 786f489ec, audit/license) after merging main again (PR #51 docs only) |
| #87 1-F frontend (screens) | Code Reviewer and QA [Security] APPROVED d9f2d5f27; frontend-qa green so far on d9f2d5f27 (lint, typecheck, build, forms e2e 67 passed, forms-qa3 11 tests); I-3 + CR lows/nits fixed | agent/fe-forms e96092f75; QA agent/fe-forms-qa2 253ec7593 | frontend-qa checks the delta d9f2d5f27..e96092f75 and gives the verdict; then frontend merges agent/forms-int and regenerates schema.ts |
| #87 release | waiting on the two rows above | — | full §10 verification with e2e on one merged revision; user approves the AC-71 golden PDF/PNG; PR, merge, `build/first-round`, user redeploy; delivery log |
| #80 custom dashboard S1 | ADR 0030 Delta 4 merged (PR #51): drift check done, formula depth resolved (12 leaves, depth 12), no user decision | main | after #87 merges (user: "depois disso"): wave 1 = S1-D dashboard crate, S1-Q finance, S1-Q inventory, S1-FE module (4 writers); wave 2 S1-K + S1-P after forms-int merges; wave 3 S1-A; wave 4 FE integration (plan in ADR 0030 D12) |
| Docs follow-ups | open | — | 0045 fragment `removed` "always false"; errors-and-http.md `ErrorDetail.differences` widened from u16; printable_forms index.md:215 "ticks Ver" leftover; data_export LEIA-ME `formularios`; issue.md picker needs `partner:read`; #87 binary size delta |

For the user on resume: approve the AC-71 golden PDF/PNG of #87; the #87 review lists (24 h PDF cache) and the earlier #129 rulings listed in decisions.md under "for the user's review".

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #84 S1-C receiving capacity (AC-6a) | — | specified (ADR 0034 D14) | — | code slot | backend-dev |
| #85 S0 docs, S1-U auth | — | S1-U integrated; S0 in agent/c85po (merged into c85a) | agent/c85po 1c855283 | — | with S1-A |
| #85 slice 2 recordings design (ADR 0036) | Software Architect arch85 (account 2) | APPROVED by Code Reviewer and QA [Security] (76e8835e, minors folded at 5323b2d1); PO docs done (agent/w312 9d39cd4a); Database Architect APPROVED b55ff4ff (7 items folded: DDL, removed cameras, idempotency, unconfigured storage, indexes, migration, audit); design complete | agent/arch85 b55ff4ff | code slot; user: lawyer OK before turning upload on | backend slice 2 when a code slot frees |
| #85 S1-G licence gate | — | integrated in port branch (d8cdc9a0): Code Reviewer approved fada2a33, QA [Security] lows closed, script tests 87/87 | port d8cdc9a0 | watch the first push run after it reaches build/first-round | — |
| Chunked upload (ADR 0029) and custom dashboard (ADR 0030), rebuilt | — (PO potx approved secondary texts 2026-12-01, report agent/potx 670a5ace; designers applied: agent/ux80 3c4f877b with the user's main texts, agent/ux81 b18e0521); design complete | ADRs and specs approved by the user (2026-11-26 night); designs reconciled and decisions recorded (agent/ux80 4d82e355, agent/ux81 c67fa1b6) | agent/w190, agent/w198, agent/ux80, agent/ux81 | code slot; formula depth (Architect) | backend when a code slot frees |
| Printable forms #87 (template builder) | — (texts approved: secondary by PO, main by the user, agent/ux87 5ef2bfa1; Q-D7 recorded: spec agent/fa-po b870c9de, ADR 0035 agent/fa-arch 00483004) | spec v5 and ADR 0035 approved by the user (2026-11-26 night); design reconciled, Q-D1..Q-D7 decided (agent/ux87 95241a4f) | agent/fa-po, agent/fa-arch, agent/ux87 | code slot | DBA slice 1, backend slice 2 |
| Switch `main` to `build/first-round` (G3) | Maestro | done 2026-11-26: origin/main = ed520ad6 (force-with-lease; backup/main-antes-troca, archive branch and tag hold 0240a25f) | origin/main ed520ad6 | — | user: default branch and force-push protection on GitHub |

| Module rules 2026-11-27 | Product Owner | written (agent/po-rules 0b9f8743): auth SEC-04/R-01, platform admin, name review, inventory ids, notification, fiscal; specs #98 fee table, #99 FIFO by safra; backlog #89-#105; pre-first-client proposal | agent/po-rules 0b9f8743 | 13 new questions (fee table, FIFO, alerts, texts) and the pre-first-client list wait on the user | user answers |
| #89 SEC-04 constant-time login | — | QA verified at a630b6c3; parked for Phase 2 (user DEV-1, with #88) | agent/b89 a630b6c3 | two questions to the user (below) | Phase 2 |
| Phase 1 e2e follow-up (1.F-13) | frontend-dev (session scvc-system-20, agent/e2e13), user OK 2026-12-02 09:45 | found 2026-11-30: e2e failing on main too (shared-accounts-delta contrast, finance-commerce-*, finance-brokerage, contract-buyers-qa:99 Escape race, popover-closing race in brokerage world :291 and qa-h4; lists.spec:607 tablet 44 px check fails at 43.99997 by sub-pixel) | — | WIP slot | test-only fix branch after fdue |
| System dossier | Maestro | delivered (agent/dossier 21bf45bb, docs/review/system-dossier) | agent/dossier | — | — |

## Active wave (resumed 2026-12-10, America/Sao_Paulo)

Work resumed 2026-12-10 after the 2026-12-03 pause; All Win stopped, its build slots lent to scvc. Agents run as the Maestro's subagents (account 1), each in its own worktree. Cap (user 12-10): 4 code writers, 2 compiling. Open questions for the user: [questions-2026-12-10.md](questions-2026-12-10.md).

| Slice | Owner | Status | Branch | Blockers | Next step |
|---|---|---|---|---|---|
| URGENT scale import stopped (tickets 1148–1156 missing since 12-03) | Maestro | integrated: PR #5 merged ccb3a3d4, tag scale-app-v0.1.1 (QA + Code Reviewer APPROVED a32a05d1) | main | release blocked: GitHub Actions refuses jobs (billing) | user: fix billing and dispatch the release, or backend workaround; then install 0.1.1 at the scale PC |
| LGPD hotfix + #111/AC-8c employee filter in every scope | backend-dev (lgpd111) | APPROVED f02fa585 (backend-qa, Code Reviewer, QA [Security], 3 rounds); integration verification running | agent/lgpd111 cc86a4e5 | e2e waits for B1's run | PR to main; user: F-5 payroll totals, AC-3 wording, deploy |
| Scale B1 integration | backend-dev (int-scale-b1) | full verification: e2e running | agent/int-scale-b1 19b8e011 | — | PR to main with verification table |
| #123 sócio withdrawals fee-free | — | release gate GREEN 03435729; Code Reviewer APPROVED the test fix | PR #6 | — | user OK to merge, then deploy |
| Dependency advisories, frontend (pdfjs-dist 6, shadcn, …; 32 → 0) | frontend-dev (deps-fe) | QA [Security] APPROVED a827cc49 | PR #7 | full e2e not run (PDF specs only) | user OK to merge |
| Dependency advisories, Rust (19 RustSec incl. lettre SMTP injection) | backend-dev (deps-rs) | QA [Security] APPROVED 79928e63; workspace tests 11314 pass | PR #8 | frontend checks/e2e not run (no frontend change) | user OK to merge; follow-ups: scale-app lockfile advisories, chrono unmaintained |
| #126 encontro de contas | product-owner (po-offset) | specified 1f4f29ab (AC-1..27; Q-16..18 open) | agent/po-offset | — | Architect + DBA ADR (with #71 and sócio account), designer; code after #123 in production |
| #128 Conta corrente de sócio | product-owner (po-socio) | specified abd7b20e (AC-1..24, Q-1..15, P-1/P-2, A-1..A-3) | agent/po-socio | accountant (NF on corn to a sócio; Dr. Marco history) | user answers |
| #127 Inventory matches reality (+ #124 questions compiled) | product-owner (po-inventory) | specified 8a1490df (AC-1..35, Q-1..27) | agent/po-inventory | scale import fix before any data fix | user answers |
| #129 Bank reconciliation and period close | product-owner (po-close) | specified 4362f2a8 (AC-1..34, Q-1..20) | agent/po-close | — | user answers |
| #85 slice 2 recordings | — | moved to the end of the queue (user 12-10) | agent/arch85 | — | — |

## Wave 2026-12-11/12 (ticket split #121 part 2 / #130, #128 S0)

Account 1 hit its weekly limit 2026-12-11 ~19:40 (America/Sao_Paulo); its subagents stopped mid-task. Resumed the same evening by the Maestro on account 2 with fresh subagents; uncommitted work was kept and finished. The user is away and asked not to wait for answers: items needing a user decision are held, not built.

| Slice | Status | Branch @ revision | Gates | Blockers | Next step |
|---|---|---|---|---|---|
| I-0 shared kernel (ADR 0041 §6c) | reviewed | agent/i0-shared 88658f0d | Code Reviewer APPROVED | — | integration |
| B2 sale allocations drive contract figures (ADR 0037 Delta 7) | QA verified, reviewed | agent/b2-finance 6e9a6dd3 | backend-qa, Code Reviewer + DBA, QA [Security] APPROVED | FK approved by the user 12-13 | integration with B3 |
| B3 receivables and commissions per allocation | QA verified, reviewed | agent/b3-finance 0b661315 | backend-qa APPROVED; Code Reviewer + DBA APPROVED except H1; QA [Security] APPROVED | R2 approved by the user 12-13 (option S, §13.1 and §13.2 option 1); not written; needs ADR 0042 M1-schema first, nowhere yet; ~6½–7½ days | after the pause: R2 in ADR 0037 §10.10/§14.6 steps (M1-schema, title reversal, commissions, removal paths, (S) links, docs), each its own ≤1-day branch on top of B4 once B4 review closes; PO: §12.6, §12.1 |
| FX1 fiscal note basis per part | QA verified, reviewed | agent/fx1-fiscal 0461380d | backend-qa, Code Reviewer APPROVED | — | integration |
| W-1/W-2 weighing purchase-ticket queries | QA verified, reviewed | agent/w2-weighing eb22c2a5 | backend-qa, Code Reviewer APPROVED | — | integration |
| IN-1 inventory movement harvests | QA verified, reviewed | agent/in1-inventory d8ea0635 | backend-qa, Code Reviewer APPROVED | — | integration |
| Ticket split frontend | QA verified, reviewed | agent/fe-split 656382b0 | frontend-qa, Code Reviewer APPROVED | backend B4/P1 not approved | integration with the batch; adjust to B4 mismatches (suggestion excludes own allocations; always resend remainder price) |
| B4 sale split writes (PUT allocations, suggestion, unallocated filter) | QA verified, reviewed | agent/b4-finance a8d5c0bb (+ QA tests agent/b4qa 013d6a42) | backend-qa APPROVED (finance 2652 pass); Code Reviewer + DBA APPROVED; QA [Security] APPROVED a8d5c0bb (0 C/H/M/L, 2 info: company_id in check_titles_cover_settlements, removed_title_ids in PATCH audit; M-1 closed) | no migration; R2 still held; split texts still proposed (PO/user) | P1 / B6 integration (regenerate openapi.json; fold the 2 info) |
| #134 e2e races + mobile laudo focus fix | QA verified | agent/e2e-f13 a36d654b | frontend-qa APPROVED | — | in batch int-1213 |
| #111 LGPD round F-5/AC-3 + L-1 | QA verified, reviewed | agent/lgpd111 c34b7621 | QA [Security] + Code Reviewer APPROVED d71c633c (0 C/H/M/L); I-3 strict month end folded c34b7621 | — | in batch int-1213 |
| Batch int-1213 (PRs #11, #9, #13, #12, #134) | integration (backend-dev, restarted 12-13 11:45 after the session dropped; merges at b12f9fc2, earlier run left no results) | agent/int-1213 | full local verification running again | — | one PR to main with results; user merges |
| Scale B2 automatic reversal (weighing side) | QA verified, reviewed | agent/scale-b2 f783ec73 (on int-scale-b1; includes po-scale 700c4608, QA tests 7846e0d0) | backend-qa APPROVED (weighing 796 pass); Code Reviewer + DBA APPROVED (migration 20261213120000 APPROVED); QA [Security] GO (L-1 deferred to integration) | shared: link provider (agent/scale-links), app adapter + jobs, events to shared_kernel, notification subscribers, assistant-operations `closed`, openapi/schema; optional FOR NO KEY UPDATE on the scale lock | shared integration task; user to confirm the linked_after_reversal repost (Maestro decision) |
| Scale link provider queries (finance, fiscal) | QA verified, reviewed | agent/scale-links 943bbb04 | backend-qa APPROVED (finance 24, fiscal 6); Code Reviewer APPROVED; QA [Security] GO 943bbb04 (0 findings) | — | scale shared integration (app adapter) after batch int-1213 and B3 |
| Scale deletion screens + B2 switch (frontend weighing) | QA verified, reviewed | agent/fe-scale 247a2341 | Code Reviewer APPROVED; frontend-qa APPROVED 247a2341 (548 tests); B3 screens wait for the B3 contract | shell banner + menu entry + schema.ts (shared) | integration |
| Scale B3 changed tickets, transport, redo pairing (weighing) | QA verified, reviewed | agent/scale-b3 97978aaf (+ QA tests agent/qa-scale-b3 72967415) | backend-qa APPROVED (weighing 877+1); Code Reviewer + DBA APPROVED 97978aaf; QA [Security] APPROVED 97978aaf (0 findings) | shared: TicketStockPosted.harvest_id, HarvestCatalog::harvest_at, POST /tickets per-key limit, assistant-operations (3 lines), openapi | scale shared integration |
| Scale B3 screens (frontend weighing) | QA verified, reviewed | agent/fe-scale-b3 cb593320 (includes backend 97978aaf contract) | frontend-qa APPROVED cb593320 (589 tests, axe); Code Reviewer APPROVED cb593320 | shell banner + menu + schema.ts (shared) | designer adds secondary texts to specs; scale shared integration |
| #87 slice 3a company logo (party) | partial, parked | agent/p87-logo e8a476b9 (migration company_logos additive, read side, export, purge row, docs) | not gated yet | needs ADR 0035 slice 2 integration first: shared_kernel LOGO_POLICY/storage, party deps (multipart, bytes), app wiring, limiter, assistant-operations | plan slice 2 integration (Typst deps, heavy) with the user; then finish 3a and gate |
| Scale spec texts (PO, user 12-13 decisions) | done | agent/po-scale 700c4608 (on scale-b2) | — | — | goes with the scale shared integration |
| #128 S0 Posição do sócio (backend + frontend) | integrated in PR #13, ready | agent/int-s0 5c4788de | backend-qa, frontend-qa, Code Reviewer, QA [Security] APPROVED; full local verification on 6b05c41f (e2e: S0 menu test fixed and rerun on 5c4788de; other failures pre-existing or load-only) | proposed texts await PO/user | user merge, then deploy |

Open with the user from this wave: R2 approval (B3); FK approval (B2); the "Venda" titles filter also listing allocation receivables (Maestro decision, reversible); proposed texts (integration-key refusal for shareholder_account, title_has_shareholder_mark, position overflow, export label "Alocação de venda"); double-counting risk when bills already represented by a manual receivable are also marked "Pago em nome do sócio"; whether a title-purge screen is wanted; PRs #11/#12/#13 merge; B4: unallocated filter excluding producer sales, redistribution of freed fixation quantity, suggestion permission (contract:read), commission of unsettled shares on a kept reversal, warning before a price PATCH ends allocations. Server: `heavy` not installed; shared sqlx-cli lacks the sqlx-toml feature needed by the migration gate.

## Tracks and step times (policy [docs/ops/delivery-and-resources.md](../ops/delivery-and-resources.md), 2026-11-30)

Times in America/Sao_Paulo; "—" not reached. Steps: request · spec · implementation · review · fixes · integration · suite · GO.

| Item | Track | Why | Request | Spec | Impl | Review | Fixes | Integration | Suite | GO |
|---|---|---|---|---|---|---|---|---|---|---|
| #121 sale allocated across several contracts (user 12-01) | Full | money, receivables, commissions, migrations | 12-01 | 12-01 →20:50 spec (alpo) + ADR 0037 3eedecfe, DBA/CR/Security APPROVED, on main 76c9399c; Q-9, Q-10, QP-1..QP-6 decided by the user 2026-12-01 17:40 (spec sale-allocations.md, Decisions) | S0-D design on main d0379203; B1 integrated 0ed01a59 (QA, CR, Security, DBA APPROVED 9e683664; delta 89aae76a APPROVED DBA+CR); follow-ups in log/2026-12-02-121-b1-sale-allocations-r1.md. R1 ships alone (ADR 0037 §3). Next: B2 after the waiver S3-F1/F2 frees finance | — | — | — | — | — |
| ADR 0038 contracts 015/006 reclassification + partner-contract settlement title (user 12-01) | Full | production data change (approved 12-01 18:20), titles | 12-01 | 12-01 →18:40 ADR 0038 1be600fd APPROVED (DBA, CR, Security), on main | — | — | — | — | — | — |
| #84 release B (S4-F: drop the 2 old waiver columns, approved) | Full | migration | 12-03 | release A deployed 2026-12-03 ([log](log/2026-12-03-84-release-a.md)); release B after 1-2 days of A running clean, the user says when | S4-F after release A is deployed | — | — | — | — | — |
| #123 partner withdrawals fee-free (user 12-01) | Full | money | 12-01 | spec ready (answers Q-1..Q-6, Q-26..Q-28 on main 85e70e5d) | ADR 0039 + Delta (reverted excluded) on main; UX-123 design approved and on main (CR APPROVED 7216d00f); S1-F APPROVED (backend-qa 3df49a8d, CR, Security, DBA 7d455232); S1-A APPROVED 840bd3f9 (+ mcp doc 1f1d4223); S1-FE APPROVED (frontend-qa 59db1f43, CR 68984495); release gate gate123 running (account 1) | — | — | — | — | — |
| #124 partner establishments (user 12-02 ~22:30) | Full | money, fiscal, migration (partner merge needs the user's OK) | 12-02 22:40 | PO po124 (spec, account 2) and Software Architect arch124 (ADR 0040: inventory of fiscal-data reads, schema, migration plan; account 3) in parallel | nothing implemented until the user answers and approves the plan | — | — | — | — | — |
| Scale tickets deleted/changed at the scale (user 12-03, reverses 10-29 alert-only) | Full | stock, money links, production data | 12-03 10:35 | design approved with 4 adjustments (decisions 12-03); spec agent/po-scale faaa8abf (AC-58..90, ticket-correction AC-16..30, user answers folded); ADR 0008 Delta 1 R1..R3 (de619c09) + 0006 D16/D17 R1 (driver lost in the scale app) + read-only queries S-1..S-3 agent/arch-scale 94963759 (QA [Security] APPROVED 94963759); October build branches build/scale-r1-backend 4dadaea5, build/scale-r3-frontend a00a22ae to port; consolidated questions to the user; user collects scale exports A..I and the Tickets column list | design approved and all questions answered (decisions 12-03); docs on main 80d1edab. B1 implemented agent/scale-b1 fd71871b (+ held-revert guard), gates running: backend-qa, Code Reviewer, QA [Security], Database Architect; screens approved and on main 35638882; next B2 links+auto-reversal+cap+notifications, B3 changes/transport/redo pairing, B4 reconciliation route, then app 0.2.0; nothing reversed in production without the user's OK | — | — | — | — | — |
| Dependency advisories on main (pdfjs-dist high; fast-uri via @hookform/resolvers>ajv 2 moderate 2 low; Rust 12-03: lettre 0.11.23 RUSTSEC-2026-0560..0565 incl. SMTP injection/STARTTLS, libsqlite3-sys, rmcp, url, zip; chrono/chrono-tz unmaintained, pin-project-lite yanked) | Fast | dependency bump | 12-01 (Security on cami), 12-03 (Security on scale-b1) | — | — | — | — | — | — | — |
| #85 slice 2 recordings (ADR 0036) | Full | secrets, migration, international transfer | 11-30 | done 18:5x (DBA approved) | — (code slot) | — | — | — | — | — |
| #84 S1-C receiving capacity | Full | likely migration (in doubt: Full) | — | ADR 0034 D14 | — | — | — | — | — | — |
| Chunked upload (0029), custom dashboard (0030) | Full | migrations, external input | — | ADRs approved, texts pending | — | — | — | — | — | — |
| #87 printable forms | Full | migration (DBA slice 1) | — | spec v5, ADR 0035 | — | — | — | — | — | — |
| 1.F-13 e2e races | Fast | tests only | 11-30 | — | 12-02 09:45 → d2028a4e (agent/e2e13); product defect found: mobile quality-items sheet steals focus after "Adicionar N itens" (finance, not fixed); `heavy` not installed | review 12-02 (frontend-qa) | — | — | — | — | — |
| #89 SEC-04 (parked) | Full | authentication | — | — | done | QA verified | — | — | — | — |
| Module rules (PO, waiting answers) | Fast | docs only | 11-27 | — | — | — | — | — | — | — |

## Open with the user

Single list (user directive R-2). Directive compliance: [directive-tracker.md](directive-tracker.md). The answers of the 2026-11-27 morning are in [decisions.md](decisions.md).

**Deviations from the directive** (tracker, Deviations table): DEV-8 accepted with conditions (CI merged while red). None open.

**GitHub Actions (2026-11-30)**: the user will not pay; Phase 1 closed with local full runs on 1.99.1 as the proof (decisions.md). The Deploy button refuses until GitHub runs go green; deploy stays manual in Easypanel.

**Phase 0**
- Answered 2026-11-27 (decisions.md, "Phase 0 review answers"): PO questions, branch proposals, the 121 provisional rows (11 NO rows are now tracker items 4.9..4.19).
- Approvals recorded: 0.1, 0.4, A-3, U-5, U-6 "aprovado" 2026-11-27 (Brasília), answer "Ok para tudo". Later: 0.3.
- 4.11 and 4.19 moved into Phase 2 as 2.9 and 2.10 (user, 2026-11-27).

**CI (Phase 1)**
- PRODUCTION_REF set to ed520ad6 (2026-11-27). Production's `deploy/docker-compose.override.yml` is not in the repository: the user sends its content (secrets redacted).
- Optional: a schema-only pg_dump of production would let the migration gate catch drift between production and its migrations.
- CI once per commit, docs-only pushes ignored (tracker 1.6): integrated into build/first-round e40844bd and main 2026-11-27, approved by Code Reviewer and QA [Security]; watch the first runs.
- The user handles: Actions "Workflow permissions" read-only, allowed actions, Dependabot. EasyPanel auto-deploy stays OFF.

**Funrural (ADR 0028)**
- L-1: the read-only query is on main (backend/crates/finance/docs/queries/l1-payable-vs-withheld.sql; reviewed by Code Reviewer and QA [Security] with whf1 24d994df). The user runs it on production before deploying the Funrural competence (now on main and build/first-round) and sends the report; writes nothing.
- AC-20 before/after (the R$ 197,21 case under L-2): being produced, then shown to the user.

**November items (#89, #98 Q-F8/Q-F9/AC-5, P-106, P-085, P-016/P-023):** all answered 2026-12-03 and written into the docs (PO recheck 2026-12-15, agent/po-inventory 60d27524); #89 (b) is backlog #125. ADR 0008 lines 525/532 still call Q-F8/Q-F9 open (Architect to update).

**PO follow-ups**
- Maestro: the finance service-contracts doc says "fora de 0% a 100%"; align it with "está fora de 0 a 100%". ADRs 0004, 0005, 0007 (revoked note), 0010, 0025, 0033, 0034, design screens and scale-app docs still carry provisional markers for rows now decided (Architect, designer).

**Production and external**
- No production access for agents. (`\dn` answered 2026-11-27: 17 schemas, no upload/dashboard/monitoring; see decisions.md.)
- Accountant: A1–A5 (Funrural SENAR/CNPJ cases, warehouse notes, inter-company transfer note, NFS-e, sale a fixar note); payroll revenue codes and 13th advance code; fiscal per-profile tax values.
- Scale-app facts from the scale computer: the user collects them.
- Screen texts (#80, #81, #87): review page https://claude.ai/artifact/JUL3xTKVT8F32g67xp2jZT
- GitHub: branch protection is unavailable on the plan (HTTP 403).

## Wave 2026-12-14/15 (current state; supersedes the rows above where they overlap)

Production: build/first-round = main 3c31c945 (PR #14 merged 2026-12-14: scale B1, #111 LGPD, #128 S0, e2e fixes); redeployed (user confirmed 2026-12-15). Scale app 0.1.1 is the official signed GitHub release (run 48776882136); manual install on the scale PC to be confirmed. Questions: [questions-2026-12-15.md](questions-2026-12-15.md) (all answered 2026-12-15; G-18 = entry; Soja 2026/27 start = first inbound producer soybean ticket).

| Slice | Status | Branch @ revision | Gates | Next step |
|---|---|---|---|---|
| Scale B2/B3 backend integration | QA verified, reviewed | agent/int-scale cd6b4585 | Security GO; CR+DBA APPROVED; backend-qa APPROVED (a80d7b4c) | full verification + PR on agent/rel-scale (with screens) |
| Scale screens frontend integration (+ fe-lists e2e tolerance) | QA verified, reviewed | agent/int-scale-fe 9b5895dd | frontend-qa, CR APPROVED; lint/typecheck/vitest/build green | full verification + PR on agent/rel-scale; designer to confirm hidden menu text comma |
| #84 S1-C receiving capacity | QA verified, reviewed | agent/s1c 0d04243c | backend-qa, CR, Security APPROVED | next integration batch (openapi regen) |
| I-K8 negative partner balances (any category) | QA verified, reviewed | agent/ik8 df3774f1 | backend-qa, CR APPROVED | next integration batch (StockDirectory port + app adapter) |
| e2e 44 px tolerance + runbook | reviewed | agent/fe-lists 8574afa6 | frontend-qa APPROVED | merged into int-scale-fe |
| Contract reconciliation spec (#137–#139) | specified | agent/po-alloc dc8ca074 | — | U-6b (user) |
| ADR 0047 (#128 sócio account) + screens | approved (DBA+CR, Security; R6 contract) — screens agent/ux-socio 769c0ee9 | agent/arch-socio 74d021a0 | user Q-25..Q-28 (sócio), D-A4, D-A16 | D-UX next; S0-F/S1 wait #123 in production |
| #139 3-A1 partner documents (schema + backfill) | QA verified, reviewed (backend-qa, CR+DBA, Security APPROVED) | agent/p3a1 a165556a | 3-A2 Security APPROVED 12-16 (closes F-1); merged in int-1216; release gates: EasyPanel zero-downtime OFF for this deploy (no old/new overlap), prod pre-check SQL e17330f3; release only together with 3-A2-party (Security F-1: no write path keeps the copies in sync until 3-A2) | pre-check SQL agent/checks-1215 e17330f3 for the user; ADR 0044 IE 1–14 amendment pending. 3-A2 brief must carry: re-sync migration for drift (CR M1/Sec F-1), unit_name sort collation (L3), data export documentos_fiscais.csv (Sec F-2), unit_name in personal_fields (Sec F-3) | 3-A2-party agent/p3a1 4dc0171c: backend-qa APPROVED (party 1367 pass), CR+DBA APPROVED → QA verified, reviewed; ready for integration with 3-A1 (no-overlap deploy; 4 ops closed; openapi regen; app export test list).
| ADR 0043 (part money sources, assistant split) + ADR 0044 (partner documents) | approved | agent/arch-alloc 828c298e | DBA, CR, Security APPROVED (2 rounds) | slices per §9 after B2 on main; 1-G2 waits U-6b |
| #140 Não cobrar spec / ADR 0042 amendment | approved; amendment rev 4 + A13 (Q-4 (não cobrar): N1e after ADR 0048 E3b) DBA+Security APPROVED, notes folded 0b8ccc6c; K-14 open | agent/po-waive fbd62366; agent/arch-alloc 0b8ccc6c | DBA, CR, Security APPROVED | build N1a→N1b1→N1b2→N1c; N1d after R2 1-0c1 |
| #140 N1a (offset migrations, guard, purpose) | reviewed, fixes pending | agent/n1a e738aece (on B2 + main) | Security APPROVED (L-1); CR+DBA APPROVED WITH CHANGES (collation-independent CHECK, guard completeness); backend-qa running | fixes after backend-qa |
| #140 N1b1 (preview/register/reverse, HMAC token) | reviewed (CR, Security APPROVED on 440b8c62); backend-qa re-check running | agent/n1b1 440b8c62 | integration: HKDF key, mount behind company-kind gate, hmac/subtle crates, assistant ops, openapi | N1b2 after QA |
| #140 screens | APPROVED: N1a/N1b1/N1c screens agent/fe-waive 14eaffda (frontend-qa 241 tests, CR) | agent/fe-waive | ships with backend N1-I; schema.ts regen at frontend integration | frontend integration after int-n1 |
| #129 period close: spec / ADR 0045 / screens | approved; OFX only (CSV/AC-30 withdrawn 12-15); August OFX in the private inbox | agent/po-close 55d8637e; agent/arch-close 380a015f; agent/ux-close 6d2f4fe0 | DBA, CR, Security APPROVED (2 rounds) | docs rebased on main: agent/docs-close; ADR 0045 rev 5 5dad4719 (contract gaps closed); screens built agent/fe-close 592b6bc2: frontend-qa (1 minor) + CR (M1-M4, m1-m12) → fix round queued after N1c screens; user Q-36 (fech.) open (finance/CLAUDE.md 8.2 KB, routes-and-permissions.md); S1-A1 (OFX parser) after N1b1 frees finance; fuller OFX + CSV from the user |
| #127 inventory reality: spec / ADR 0046 / screens | approved; spec rev 6 (G-18 = entry; S6/S7 off hold; Q-33 (estoque) open); ADR 0046 rev 12 (S6/S7, user answers, K-14, DF-9) d03138df: DBA, CR, Security APPROVED; R9-Q1..Q6, Q-25 (estoque), K-14 answered 12-15; only P-1 conditional open | agent/po-inventory 2a188ecf; agent/arch-inventory c5808703; agent/ux-inventory 1dfcf9c9 | DBA, CR, Security APPROVED (2 rounds) | G1 first (M-I0 indexes approved 2026-12-15); G2 after R1 + residue config; S6/S7 hold (G-18) |
| #128 sócio account | specified | agent/po-socio f7d0b18f | — | Architect ADR (S0–S4); conversion waits P-1 (sócio) accountant + simulation |
| #126 encontro de contas | specified | agent/po-offset 4cf2ef5c | — | Architect ADR (with #128/#131) |
| Read-only checks: S1 conversion, ticket 1096 owner, logistics partner soybean | written | agent/checks-1215 6f22066e | QA [Security] running | user runs them |
| Ticket 1096 correction (Fazenda seed sale to P3: receivable to the Fazenda, stock out of the Fazenda's seed, P3 balance restored; reverse and repost) | QA [Security] APPROVED; user's "Remover" decision folded (reason in description, Fazenda first, purge forbidden) | agent/fix-1096 54c0ce19 — DROPPED by the user (12-15 night: "pode ignorar"); nothing applied | — | security lessons applied with the 3 packages → QA [Security] → user answers (A/B, Cerealista receivable, case C, category, due dates, scale program) → user runs preview |
| Scale B2/B3 + screens release PR | in progress (full local verification) | agent/rel-scale 9b5895dd | all module gates APPROVED | integration agent runs the full verification and opens the PR (no merge) |
| #140 N1a..N1c-F backend | APPROVED: N1b2 5105e686, N1c 42b03b91, N1c-F 58425ce9 (backend-qa, CR, Security; finance 2853 pass) | agent/n1b2 | withheld-tax refusal 8f05bce9 APPROVED (CR, backend-qa: finance 2854 pass, 1 date-expired test fixed in int-n1); N1-I in progress (agent/int-n1) (HKDF key, router mount, assistant ops, openapi/schema) | screens N1c (ux-waive 1abcc4b3) to build |
| #127 M-I0 indexes (R2-Q8) | QA verified, reviewed (573 inventory tests) | agent/g1-inventory 5b781c8c + agent/qa-mi0 6d9ae15a | backend-qa, DBA, CR APPROVED | next integration batch after QA; release note: check pg_stat_activity for idle-in-transaction before deploy, and carry the half-built-index recovery steps |
| #127 G1 | APPROVED: agent/g1 02d95a9f (backend-qa 660 tests on 781b4f03 + qa-g1 e6552f19; CR, DBA, Security) | agent/g1 on int-1216 | merge note: qa-g1 list.rs conflicts with g1 renamed test (keep g1 + QA non-grain test); RELEASE with G3 (finance adapters) or explicit temporary adapter | next: G2 (charge) / G3 (finance) |
| #132 Ticket manual (user 12-15) | specified + designed; ADR 0049 rev 3 approved (DBA, Security) | spec agent/po-manual-ticket 1ae288aa; ADR agent/arch-manual a50659d5; screens agent/ux-manual 52137dfc | user Q-14 (S1a), Q-16 (S2), Q-17..Q-20 (manual), duplicate-warning details; S1a waits for int-scale + rel-scale on main | S1-mod b3ecdb93 QA+CR approved; S1a built agent/s1a 35a5f7b9: Security APPROVED (release only with S1b + S1-I: owner-granted, key prefix, router mount, 60/min limit, assistant classes, test 26); backend-qa APPROVED (agent/qa-s1a a6fde73f), CR+DBA APPROVED; S1b in progress (must ship with S1a); frontend S1 agent/fe-manual 709366ee frontend-qa + CR APPROVED (M2 placement deviation until StepForm slot) (backend-dev, agent/s1a on rel-scale) (inventory+party queries) and S1a (weighing) |
| Security round 2: checks-1215, fix-owner-dest, dryrun-alloc | APPROVED WITH CHANGES (0 critical/high/medium, 5 low, 4 info) | checks-1215 0b77821c; fix-owner-dest facb7023; dryrun-alloc fba4f7b8 | QA [Security] round 2 | QA [Security] APPROVED all four (rounds 3-4, 0 open): checks-1215 0787b2f3, fix-owner-dest f8034563, dryrun-alloc 4bf27468, fix-1096 90f2f1a0 | handed to the user to run on their own machine |
| #126 encontro de contas ADR 0048 (with #128/#131) | written | agent/arch-offset e91d86c9 (rev 6, user answers Q-19..Q-24; rev 5 rev 4 added the screens' API gaps); spec agent/po-offset 904760b9; screens agent/ux-offset 2db90d16 | DBA, CR, Security APPROVED (rev 5 folds round-3 text/plan items); E3d optional pending Q-20/Q-23/Q-24 (encontro) | user answered Q-1..Q-3 (encontro) 2026-12-15; open: Q-19..Q-24 (encontro), Q-4 (não cobrar); E0-UX screens written (agent/ux-offset 2db90d16; proposed texts to approve; API gaps → ADR rev 4); E6-W waits for the scale batch on main (RevertScaleRemovalUseCase), E6-I for inventory free (M-I0); slices E0-UX..E8; finance slices after N1a/N1b1 on main and #123 in production; E6-W/E6-I can start earlier |
| #127 spec rev 5: Q-28 (estoque) rule, ticket 1096 facts, P3 seed (only item, confirmed) | written | agent/po-inventory 60d27524 | — | Q-32 (estoque) to the user |
| Allocation dry run from the user's sheet (deliverable 6) | in progress | agent/dryrun-alloc | — | QA [Security], then user runs |
| Earlier read-only checks: waive-s0, title-partner, negative balances | approved | agent/waive-s0 5960161d, agent/ik8 | QA [Security] APPROVED | user ran equivalents through the assistant (2026-12-15) |

## Follow-ups registered 2026-12-16
| Item | Status | Next |
|---|---|---|
| #140 N1d broker's commission on a Não cobrar | to specify/build after N1 | backend after N1-I |
| Expense report print (expense-report-print.md) with the "Perdoado pelo credor" block | to design | ux-ui-designer, then frontend |
| Contas list search box (T-4 (não cobrar)) | later | PO/designer |
| 18 RustSec advisories | CLOSED: the triage ran on a stale checkout (ccb3a3d4). main/production 3c31c945 already has 79928e63 (lettre, rmcp, serde_json 1.0.157, zip, url, sqlx); cargo audit on main: 0 vulnerabilities (only chrono/chrono-tz unmaintained warnings) | none |

## Ready for the user (2026-12-16 night)
| Item | Status | Next |
|---|---|---|
| PR #16 Scale B2/B3 and scale screens (agent/rel-scale e92acba1) | full local verification in the PR body; e2e per PR #15 rule; 19 load-only failures pass alone; gate 0 blocking (vs ed520ad6; int-1216, which contains this branch, also passed vs 3c31c945) | user "pode mergear", then int-1216 PR |
| PR #15 ops rule (docs-only) | open | user merge |
| int-1216 frontend typecheck | FIXED 45225127 (partner mocks; lint/typecheck/8486 tests/build green; CR APPROVED) | int-1216 ready for its PR after #16 merges (needs e2e per PR #15 rule) |
| PRODUCTION_REF repo variable is ed520ad6, production is 3c31c945 | stale | user/DevOps update it |
| #126 E6-W (weighing guard) agent/e6w 0546a0bd | APPROVED: CR, backend-qa (qa-e6w e7206d7d; QA confirmed the purchase-payable gap was real at 22bbba95, closed by the encontro link) | E-I: FinanceEncontroDirectory to weighing::router and resolve_scale_removals job; openapi/schema.ts `encontro` link kind; review screen label "Encontro de contas" (designer); doc line on `encontro` link in scale-removals.md |
| #132 S1a+S1b+Q-20 agent/s1a 4e42ef5c | CR+DBA, Security APPROVED; backend-qa final verdict pending | S1-I (shared_kernel perms, auth text, router args closed_harvests + manual_ticket_router, search_ids adapters, rate limit, assistant ops, openapi) |
| #126 encontro screens agent/fe-offset 2a0123a1 | APPROVED: CR + frontend-qa (153 tests) | waits for backend #126 E-series and proposed-text approval; shared: sidebar, schema.ts, documents "Contrato" |
| #140 N1-I agent/int-n1 3ca09f8c | full verification green (12279 tests, gate OK, audit 0); CR + Security APPROVED (lows folded into int-s1); ADR 0042 questions (preview not exposed as MCP tool; AUTH_CODE_SECRET for HKDF) with Architect | after int-1216; then frontend integration with fe-waive |
| #132 S1-I agent/int-s1 b0df57d7 (on int-n1) | backend green (12407 tests; gate OK; audit 0); CR + Security APPROVED (coverage test follow-up); frontend typecheck red → fixed in agent/int-fe-final | int-fe-final, then one PR chain |
| #140 N1-M (assistant preview as MCP tool) | specified ADR 0042 A15.1 | Owns: mcp, ½ d, QA [Security] + CR; after N1 ships |

## Wave 2026-12-19 (Maestro, account 3; user asleep, "manter o máximo de carga")

`build/first-round` = main b5699ef3 (full e2e matrix GREEN, [log](log/2026-12-19-e2e-matrix-main-b5699ef3.md)); the deploy is the user's. Disk ~83-85%, so the backend tasks share `CARGO_TARGET_DIR=/home/dev/projects/scvc-system.wt/.target-1219`.

| Slice | Owner | Status | Branch | Next step |
|---|---|---|---|---|
| #140 N1-M + NF-e C1/C2 (backend, screens, spec) | — | integrated: PR #27, main 99d7379e ([log](log/2026-12-19-int-1219-n1m-nfe-c2.md)); user: AC-35 A/B, AC-41 wording, AC-38 texts | — | deploy is the user's |
| #129 S1-A finance: migrations D4, OFX parser, upload | backend-dev | fixed 5aa476a7; CR + DBA APPROVED (nit NFC after hidden-char strip, and cargo fuzz run → S1-B); Security APPROVED; backend-qa APPROVED (3114 pass) → S1-A APPROVED 5aa476a7 | agent/ofx129 | backend-qa, Code Reviewer, DBA, QA [Security] (external input) |
| #129 S1-B finance: reconcile, reconciliation read, match/undo, D6.2 | backend-dev | APPROVED fa1a63a1 (backend-qa 3226 pass, CR+DBA, Security) | agent/s1b129 | S1 integration |
| #129 S1-C1 finance: period lock, triggers, writer catalog, refusal tests | backend-dev (top tier) | round 1: QA APPROVED (524f5854), Security APPROVED (3 info), DBA APPROVED, CR M1+m1-m4; dev fixing + user decisions 2 and 3 (ADR 0045 R9 in progress, agent/adr0045-r9); dev owns the shared_kernel PeriodClosed change for this round | agent/s1c129 | backend-qa, CR, DBA, QA [Security] |
| #129 S2-A1 finance: close the company month (writers of month_closes; activates the R9 locks) | backend-dev (top tier) | next finance slice after S1-C2 and S1-E (user 2026-12-19) | — | backend-qa, CR, DBA, QA [Security] |
| ADR 0045 Revisions 6 and 7 (S1-A alignment; S1-B contract answers, fragment 0.3.0) | Architect | merged PR #26 and PR #28 | — | R7.6 screen specs merged PR #29; frontend follow-up: transfer link via counterpart_account_id, singular suggestion, reopened Fechar, balance data:null toast; texts proposed |
| #129 S1-K kernel period_lock, events, refused list | backend-dev (Integration) | APPROVED 37de1998 (incl. `account_name` on AccountPeriodReopened) | agent/s1k129 | S1 integration |
| #145 company negative grain | — | held: S1 releases only with the closing (S2/S5), which waits on Q-8..Q-14 (negco) | agent/s1-negco, s2-negco, fe-negco-*, mcp-negco | user answers |
| Follow-up (Fast, docs) | — | real-backend e2e must run with `--workers=1` and a pause (auth limiter 20/min per IP); note in docs/ops/server-setup.md | — | with the next docs PR |
| Housekeeping | — | 383 worktrees under scvc-system.wt; remove the integrated ones (`agent rm`) | — | DevOps, after this wave |
| #129 S1-N reopen notice (notification) | backend-dev | APPROVED c76fb1c9 (texts proposed, WhatsApp template needs Meta approval) | agent/s1n129 | S1 integration |
| Docs PR #25 (docs-close, arch-alloc) | Maestro | merged 2026-12-19, main 5febc585 | — | — |
| #129 period-close screens fix round (finance frontend) | frontend-dev | APPROVED 51011cd6 (m6 partial count + period_closed 422 alert on settlements, intercompany estorno, title form; no link on intercompany refusals; frontend-qa + CR APPROVED; follow-up: title form uses the refetched title when the R9.5 locks land; m7 needs shared @tanstack/react-virtual) | agent/fe-close | S1 integration with backend; shared: @tanstack/react-virtual, sidebar "Fechamento", schema.ts swap after S1-I |

Security carry-overs for #129 (QA [Security], 2026-12-19):
- I1-a, owner-only grant and key refusal for `bank_statement:`: already on agent/s1k129 (37de1998).
- I1-b, S1-I: mount statements_router behind COMPANY_KINDS with the route body limit; the upload goes in `timeout::is_file_upload` and `upload_limit`; a real OwnerCount adapter.
- I2, S1-C1/S1-E: every delete of account_period_closes calls `authorize_purge` in the same transaction; the retention job uses the D3 bypass and audits with no memo.

## Wave 2026-12-19 evening (user away, "continue trabalhando")

| Slice | Owner | Status | Branch | Gates |
|---|---|---|---|---|
| #129 S1-C1 period lock (round 3: company key bounds the opening locks; L1) | backend-dev a60e56e | QA verified, reviewed 2676783f: backend-qa APPROVED (finance 3335), CR+DBA APPROVED, QA [Security] APPROVED (0 findings); ADR 0045 R10 on main (PR #34); S2-A1 binding condition R10.2 | agent/s1c129 | goes with S1-I integration |
| #129 S1-C2 finance: close settings, account close and reopen, account read additions | backend-dev (top tier) | QA verified, reviewed 34669489: backend-qa APPROVED (round 3), CR+DBA APPROVED, QA [Security] APPROVED; no migration; Pending item 3 (removing an account with live closes) for the user | agent/s1c2129 | goes with S1-I |
| #129 S1-E finance: statements export (CSVs, paged OFX files), retention usecase | backend-dev (top tier) | QA verified + reviewed bff66638 (round 2: page-1 id snapshot per company, REPEATABLE READ pages, contention ends run with more_left, lock-then-count purge): backend-qa APPROVED (finance 3439), CR+DBA APPROVED, QA [Security] APPROVED (F1 fixed); no migration; no bypass per R2.4; CSV labels proposed; S1-I binding: one export per company at a time, all pages in the same files() loop; next: merged into S1-I | agent/s1e129 | — |
| #129 S1-I backend integration (kernel PeriodClosed/CloseRefused, without_hidden, statements router, OwnerCount, retention job, export source, assistant ops, openapi) | backend-dev (Integration) | QA verified + reviewed 7fd3600f: backend-qa APPROVED d4190b25 (migration gate vs 3c31c945 pass), CR+DBA APPROVED (owner-count LOW fixed c94bb849), QA [Security] APPROVED; rulings in ADR 0045 R13 (PR #39); full backend §10 verification running on 7fd3600f | agent/s1i129 | — |
| #129 S1-I frontend part 1 (Fechamento menu, react-virtual m7) | frontend-dev (Integration) | part 1 APPROVED 030df749; part 2 in progress (merge s1i129, schema.ts, screens on the real contract, 422 details) | agent/fe-int129 (from fe-close) | part 2: schema.ts swap after backend S1-I openapi |
| #145 S2b+S2c inventory: netted repost, capped cover entry (ADR 0052 A5, A7) | backend-dev (top tier) | QA verified + reviewed a5e29274 (Security N1 re-check APPROVED); no migration; shared changes for integration: adapter cover_surplus_ticket/cover_line (needs S2a), subscribers signature, openapi | agent/s2b-negco | backend-qa, Security+CR |
| #145 screen specs (closing choice, "Lançar entrada", Saldos sacks over kg, farm texts) | ux-ui-designer | done c7c60bf2 (cover dialog 3 kg decimals, Maestro) | agent/ux-negco2 | — |
| #145 inventory screens on MSW (Saldos sacas/kg, N1-N16, N19/N20, cover-entry dialog, not mounted yet) | frontend-dev | QA verified + reviewed 8d0ca204; shared changes for integration: schema.ts `covers_closing_id`, move CoverEntryDialog to components/shared for the finance closing page | agent/fe-negco | frontend-qa APPROVED, CR APPROVED |
| #145 docs: spec (agent/po-negco2 c085f105, Q-16 (a), AC-23 decided), ADR 0052 Amendment 1 (agent/arch-negco2 70b5210e); fix Q-15 numbering mismatch between ADR and spec at merge | PO, Architect | done, to merge with the #145 release | — | — |

## Wave 2026-12-21 night (user asleep; "não dependa de mim")

| Slice | Owner | Status | Branch | Next step |
|---|---|---|---|---|
| #129 S2-A1 finance: month reads (commit A, ships with S1 in deploy 1) then month close/reopen (commit B, deploy 2) | backend-dev (top tier) | in progress | agent/s2a1129 (from s1i129 7fd3600f) | backend-qa, CR+DBA, Security; then Integration (mount, openapi) |
| #129 S1-I frontend part 2 | frontend-dev (Integration) | CR+Security APPROVED b918c2a3 (L1: validate month from 422 details); frontend-qa in progress | agent/fe-int129 | after QA: L1 + I2 + hide "Fechar mês"/"Reabrir mês" + month reads on the real contract |
| #129 deploy 1 verification | — | full §10 on cc36ca07+main: backend 13442 pass, gates vs 3c31c945 and a7648bcf pass, vitest 9053, build OK, e2e 7243 pass; 1 real failure (shell-navigation expects no "Fechamento", stale) + 38 load flakes passed alone | — | integrated: PR #45 (147c39f9), build/first-round moved; waiting on the user's deploy |
| #87 v6 document templates with variables | PO → Architect + designer | spec merged PR #40 (M-1..M-24 for the user's review); ADR 0035 amendment and screen specs in progress | agent/arch-forms, agent/ux-forms | backend-dev + frontend-dev slice 1 |

### For the user when back (2026-12-21)

- **#87 advisory ignores (risk acceptance, user only):** RUSTSEC-2026-0194 and 0195 (quick-xml 0.38 DoS, reached only through Typst's embedded CSL styles); 0206 and 0192 (rustybuzz and ttf-parser unmaintained, shaping user text with the 4 embedded fonts); unmaintained bincode, yaml-rust, unsafe-libyaml and paste. Security recommends accepting, with three conditions: a program-safety test, a review at each Typst update, and a dated record. Branch agent/forms-k; nothing merges to main before the user decides.
- **#87 review list:** spec "Para revisão do usuário" (M-1..M-26), designer DD-1..DD-16, ADR A2.15 [Arch-21] texts, the key refusal text "Chaves de integração não acessam modelos nem documentos para impressão.".
- **#129 rulings for review:** S2-A1 Q1 to Q5 (months-list start, accounts listed, "Fechar mês" with zero required accounts, removed-but-required accounts, marks moved to S2-A3); S1-I R13; staged deploy.
- #87 notes for later steps: M2b stores `document_definition_json(&parsed)`, never raw client JSON, with a test (CR L3 on M1a); ADR A2.3 adds "repeated free-field label = incompleteness" and A2.4/D5 adds `printable_forms.inbox` (Maestro rulings, doc follow-up); M1a CR+DBA APPROVED 7e1b6e7d (inbox commit pending re-check).
- #87 M2c brief must include: re-resolve `date.*` and `document.number` after the counter with `issued_at` in Brasília (CR L3 on M1b), with a test; an issue over the budget or past the 10th break answers `document_too_long` with no compile and no number taken; store `document_definition_json(&parsed)` only (CR L3 on M1a). M1a deltas and M1b APPROVED by CR (bf43cf8a, lows folding in).
- #87 ADR follow-ups (Architect, docs-only, batch later): A2.7 blank weight 12; A2.9 versions = M or R or I; D13 adds `printable_forms.template.draft.start`; fragment: archive and reactivate return the template in `{data}`; M1b ruling: search_text holds the partner document only when the version prints it; extra texts from M1a/M2b for review. Status: M2a GO (b0f36cbe), M2b approved with M1 fix in progress, M2c in progress.
- #87 for the user's review list: issued PDFs carry `Cache-Control: private, max-age=86400` (ADR D12, personal data in the browser cache for 24 h); M2c C1/L1 fixes in progress; M2b APPROVED 741b88c4.
- #87 backend module APPROVED by CR+Security and backend-qa: M1a 0ab3e3ff (QA 97e9376b), M1b ce0cb384 (QA 1d3d2984), M2a b0f36cbe (QA b1cd7ea3), M2b 741b88c4 (QA 59fef6ab), M2c 715710e6 (QA a594ea78), M2d 8ce8cfe2 (QA fc9a9af2; 517 tests). Known limit accepted (Maestro): overlapping exports of one company share the page snapshot, the same binding as finance R12.5 (one export per company, job under advisory lock); QA's ignored test documents it. Next: 1-Q (finance/party/fiscal print queries, dev a256a41), then 1-I app integration and 1-F2.
- #129 deploy 1: all gates APPROVED. Backend agent/s1i129 911410c4 (fmt, clippy, finance filter 724, app 1127). Frontend agent/fe-int129 cc36ca07 (dev: 9,053 tests, build) + QA test-only 35f69ea8 (frontend-qa APPROVED round 3; CR+Security APPROVED cc36ca07). Full §10 verification with e2e --workers=4 running on cc36ca07+origin/main; vitest rerun on 35f69ea8 before the PR. #129 S2-A1 commit B (deploy 2): Security + CR+DBA APPROVED 4924265b with lows in progress; backend-qa running.
- #87 1-F screens APPROVED: agent/fe-forms 8d0343ba (frontend-qa APPROVED; CR+Security APPROVED 7986e2fa; ProseMirror packages approved). Next: 1-F2 after 1-I (menu, schema.ts swap, PagesPreview/usePdfFile to shared, CSP frame-src blob:, eslint img exemption, paper token, M-26 hint, "Imprimir contrato" on the contract screen, "Mostrar mais", "Modelo:" chip, 403 hint).
- #129 deploy 2: integration (agent/s2a1-int) blocked by a test conflict (statement_http_tests.rs: commit B and its QA tests were cut before 4efd569b). backend-qa building one head on agent/s2a1b-qa (B + B tests + 4efd569b); then integration resumes (CloseRefused.open_accounts, assistant ops, openapi).
- #87 1-I backend integration: agent/forms-int 3f6e40f0, workspace green (13,433 tests, gate vs 3c31c945, deny, audit, license). Gates running: backend-qa (agent/forms-int-qa), CR, Security. 1-F2 frontend integration started on agent/fe-forms. Follow-ups: data_export docs list `formularios` (LEIA-ME), ADR text + fragment operationIds, binary size delta.
