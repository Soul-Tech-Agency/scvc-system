# Delivery board

Current state only. Finished slices leave this board once they appear in a [delivery log](log/) entry. Decisions are in [decisions.md](decisions.md). The history of status rows up to 2026-11-25 is in git (`git log -p -- docs/delivery/board.md`).

Status: specified · in progress · implemented · QA verified · reviewed · integrated · deployed · business accepted.

Lineage: production deploys from `build/first-round` (EasyPanel, confirmed 2026-11-26). Wave integration branch: `port/cameras-service-contracts` (on `build/first-round`; nothing deployed). Sessions restarted empty at 2026-11-26 00:10 and again ~11:52; work stopped at 05:24. From 12:50 the Maestri bridge is down, so the streams run as the Maestro's subagents (account 1) in the same worktrees. The session dropped again ~00:50 on 2026-11-27; resumed 01:45 with fresh subagents: #84 S1-A (c84a, finishing uncommitted work), FunRural delta (whf1), #85 S1-A QA re-check and Code Reviewer re-check of S1-A/S1-G, PO module rules (agent/po-rules), PO archived-questions comparison (read-only), designer #80/#81 (ux80, ux81) and #87 (ux87).

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #84 S1-W weighing, S1-K finance refactor | — | integrated in port branch (73046e4f) | — | — | — |
| #84 S1-F finance (service contracts) | — | QA verified, reviewed, QA [Security] approved at 018ce40a (finance 2187 green) | agent/s84f 018ce40a | integrates only with #84 S1-A (app adapter, openapi); doc sync of the 5 000-link bound running (ADR 0034, module doc) | #84 S1-A |
| #84 S1-A app | backend-dev (subagent) | resumed with ADR 0034 Delta 12 (ce7fe799): preview full_read + PREVIEW_ONLY, mcp pt-BR previews, TicketErrorBody optional ticket_id, upload limits in middleware | agent/c84a d9659d25 | — | QA Backend, Code Reviewer, QA [Security]; then integrate S1-F + S1-A |
| #84 S1-C receiving capacity (AC-6a) | — | specified (ADR 0034 D14) | — | code slot | backend-dev |
| #85 S0 docs, S1-U auth | — | S1-U integrated; S0 in agent/c85po (merged into c85a) | agent/c85po 1c855283 | — | with S1-A |
| #85 S1-A app | — | QA verified, reviewed, QA [Security] approved (22c1b2d8); review delta implemented 180fedc7 (app 411 + mcp 360 targeted green); QA [Security] re-check approved; Code Reviewer re-check running | agent/c85a 180fedc7 | QA targeted re-check after load < 18 | integrate with S1-I |
| #85 S1-I deploy | — | Code Reviewer + QA [Security] approved at b6c48989 (all findings closed); last checklist wording fix (443 limit items) in progress | agent/c85i b6c48989 | ADR D2 line 89 -I vs script -A wording (info) | integrate with #85 S1-A after its QA re-check |
| #85 S1-F web, UX | — | specified (ADR 0033) | — | UX status to confirm | after S1-A/S1-I |
| #85 S1-G licence gate | — | integrated in port branch (d8cdc9a0): Code Reviewer approved fada2a33, QA [Security] lows closed, script tests 87/87 | port d8cdc9a0 | watch the first push run after it reaches build/first-round | — |
| Funrural withholding competence (ADR 0028, rebuilt) slices K + F1 | backend-dev (subagent) | `<= 0` delta 94fdc83f approved by QA and Code Reviewer; QA [Security] H-1 (Reverted withholding moved months) fixed 0e533193 (89 competence tests green with DB); re-checks running (QA [Security], Code Reviewer, QA) | agent/whf1 0e533193 | user: L-2 (does a Reverted amount keep a paid month "not empty"?), L-1 (read-only production check: months whose payable differs from max(W, S)); ADR 0028 delta to record (Reverted keeps its month) | integrate after #84 S1-F |
| Chunked upload (ADR 0029) and custom dashboard (ADR 0030), rebuilt | ux-ui-designer | ADRs and specs approved by the user (2026-11-26 night); designs reconciled and decisions recorded (agent/ux80 4d82e355, agent/ux81 c67fa1b6) | agent/w190, agent/w198, agent/ux80, agent/ux81 | screen texts on the review page (artifact JUL3xTKVT8F32g67xp2jZT); formula depth (Architect) | backend after texts |
| Printable forms #87 (template builder) | ux-ui-designer | spec v5 and ADR 0035 approved by the user (2026-11-26 night); design reconciled, Q-D1..Q-D7 decided (agent/ux87 95241a4f) | agent/fa-po, agent/fa-arch, agent/ux87 | screen texts on the review page; Q-D7 name rule to record in spec/ADR | DBA slice 1, backend slice 2 |
| Switch `main` to `build/first-round` (G3) | Maestro | done 2026-11-26: origin/main = ed520ad6 (force-with-lease; backup/main-antes-troca, archive branch and tag hold 0240a25f) | origin/main ed520ad6 | — | user: default branch and force-push protection on GitHub |

| Module rules 2026-11-27 | Product Owner | written (agent/po-rules 0b9f8743): auth SEC-04/R-01, platform admin, name review, inventory ids, notification, fiscal; specs #98 fee table, #99 FIFO by safra; backlog #89-#105; pre-first-client proposal | agent/po-rules 0b9f8743 | 13 new questions (fee table, FIFO, alerts, texts) and the pre-first-client list wait on the user | user answers |
| #89 SEC-04 constant-time login | backend-dev (subagent) | in progress | agent/b89 | — | QA, Code Reviewer, QA [Security] |
| System dossier | Maestro | delivered (agent/dossier 21bf45bb, docs/review/system-dossier) | agent/dossier | — | — |

## Open with the user

Single list (user directive R-2). Directive compliance: [directive-tracker.md](directive-tracker.md).

**Deviations from the directive** (tracker, Deviations table): DEV-1 resolved (#89 in Phase 2), DEV-2/DEV-6 accepted, DEV-3 accepted on condition U-3, DEV-4 accepted (U-4), DEV-5 resolved (DONE-DOC), DEV-7 accepted (confirmed docs-only). None open.

**Phase 0**
- DONE-DOC approvals (record "aprovado" here with the Brasília date): 0.1 canonical decisions.md (no conflicting entries were found: the list is empty); A-3 directive precedence record; later 0.3 and 0.4.
- Approvals recorded: none yet.
- PROVISÓRIA review: [provisional-review.md](provisional-review.md), 121 rows for yes/no.
- Branch inventory: [branch-inventory.md](branch-inventory.md): approve the 40 drops; #62 slice 3 branches never integrated (build/scale-r1-backend, build/scale-r3-design, build/scale-r3-frontend): keep, merge or drop?; reset the local main checkout to origin/main?

**GR-2 scan**
- The only local-only content is your `inbox/specs/ficha-aplicacao/` (request.md, SCVC logo, 2 reference PDFs) in the server's main checkout: commit it to the (private) repository so it is on origin?
- Dashboard #27 slice A1/A2 exists only on the archived lineage: port it later, or leave it?

**CI (Phase 1)**
- DEV-8: the full suite is not green on build/first-round itself (tracker Merge log). May agent/ci (only .github/ and docs) be merged so CI starts running, red until the pre-existing failures are fixed? Proposed fixes, as Phase 1 work: make the 2 load-dependent backend tests robust; frontend-qa to triage the 3 frontend failures (the PIX-key draft test looks like a real defect); run vitest with fewer workers on the shared server.
- A leftover test process (PID 518493, `cargo +1.99.1 test --workspace --locked --no-fail-fast` in the ci worktree) is waiting in the build queue with no database behind it. The agent that started it was refused permission to kill it, so the Maestro did not kill it either: kill it yourself (`kill 518493`), or say so.
- Which commit runs in production today? It becomes the repository variable PRODUCTION_REF (migration-gate base), updated after each deploy.
- Optional: a schema-only pg_dump of production would let the migration gate catch drift between production and its migrations.
- Rust toolchain: CI and the production image use 1.99.1, agents build with 1.100. Keep 1.99.1 (agents run fmt/clippy with +1.99.1), or move Dockerfile and CI to 1.100 together?
- Every push runs the full suites, including docs-only pushes, and build/first-round and main pushed with the same commit run twice. Add `paths-ignore: docs/**` and/or group runs by commit? (Today nothing is skipped, as the directive asks.)
- GitHub settings only you can change: Actions "Workflow permissions" read-only; allow only selected actions; Dependabot for github-actions and docker; confirm EasyPanel has no auto-deploy-on-push webhook.

**Dependencies (found by QA [Security] on 2026-11-27)**
- `cargo audit` on the backend reports 10 advisories already in production code (lettre 0.11.23: RUSTSEC-2026-0560..0565; libsqlite3-sys 0.37.0: 0459; rmcp 3.7.0: 0462; url 2.5.8: 0592; zip 9.0.3: 0548) and 2 unmaintained (chrono, chrono-tz). lettre (e-mail) and rmcp (assistant) are on live paths. Add a dependency-update item to Phase 2 (security)? Not changed without your word, since it is outside the directive's list.

**#84 service contracts**
- Assistant/screen text for a ticket whose moisture can't be read (ADR 0034 Delta 13 (b), agent/adr0034 5b61d583): "Não foi possível ler a umidade deste ticket: há mais de um desconto marcado como umidade ou o valor passa de 100%. Corrija na balança para cobrar a secagem." It doesn't name a negative value (also refused, your decision). Change "passa de 100%" to "está fora de 0 a 100%"?

**#89 constant-time login (Phase 2, parked)**
- A refused login now waits at least 1 second (a wrong code too). Is 1 s acceptable?
- Should /auth/contact-changes and /auth/company-purge-confirmations get the same treatment? (They need a login.)

**Funrural (ADR 0028)**
- L-1: the read-only query is written (agent/whf1 bfccfe82, `backend/crates/finance/docs/queries/l1-payable-vs-withheld.sql`: one `BEGIN READ ONLY … ROLLBACK`, no writes); under review by Code Reviewer and QA [Security] before it is handed to you to run.
- L-2 is built (agent/whf1 c3a68408). It raises three questions:
  1. Spec AC-20 (your reference flow with real data) expects a forced apply to give "total retido de 09/2026 = R$ 25.679,94, pago a mais R$ 197,21" with nothing held. Under L-2 those purchases stay held and 10/2026 does not reach R$ 18.766,60. Restate AC-20, the user story with "pago a mais" and D-11? Does slice 4c still need a "pago a mais" display?
  2. Which purchases are held: today every leaver of a protected month is held. Example: paid 600 of 1000, leavers of 300, 200 and 100: all three are held, although moving 300 + 100 (net 600) would be allowed. Keep "hold all leavers", or hold a minimal subset (needs an order you choose, e.g. oldest first or largest first)?
  3. Label: a purchase held because its month fell below what was paid shows `held_leaving_settled` even if a later hold would have left that month at 0. Acceptable?

**Product Owner questions (agent/po-rules)**
- Price rule: is the prefilled fixação price lousa + contract premium? Do sale-contract fixações follow the rule?
- Safra correction permission (Q-H5): new permission or the existing ticket correction one?
- #99: Q-H1 (sem safra first or last), Q-H3 (own stock and the sobra técnica repost).
- #98 fee table: Q-F1 to Q-F7.
- #101 refused-ticket alert details; #102 company-zip details; #104 plate without UF.
- Texts and names to veto: partner-purge error text, "Margem bruta" help text, permission codes `price:negotiate`, `drying_fee_table:update`, `drying_fee_override:update`.
- Pre-first-client priority list (proposal).

**Production and external**
- Production: the user runs `\dn` and pastes the output (no `upload`/`dashboard` schema expected). No production access for agents.
- Accountant: A1–A5 (Funrural SENAR/CNPJ cases, warehouse notes, inter-company transfer note, NFS-e, sale a fixar note); payroll revenue codes and 13th advance code; fiscal per-profile tax values.
- Scale-app facts from the scale computer: the user collects them.
- Screen texts (#80, #81, #87): review page https://claude.ai/artifact/JUL3xTKVT8F32g67xp2jZT
- GitHub: branch protection is unavailable on the plan (HTTP 403).
