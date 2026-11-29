# Delivery board

Current state only. Finished slices leave this board once they appear in a [delivery log](log/) entry. Decisions are in [decisions.md](decisions.md). The history of status rows up to 2026-11-25 is in git (`git log -p -- docs/delivery/board.md`).

Status: specified · in progress · implemented · QA verified · reviewed · integrated · deployed · business accepted.

Lineage: production deploys from `build/first-round` (EasyPanel, confirmed 2026-11-26). Wave integration branch: `port/cameras-service-contracts` (on `build/first-round`; nothing deployed). Sessions restarted empty at 2026-11-26 00:10 and again ~11:52; work stopped at 05:24. From 12:50 the Maestri bridge is down, so the streams run as the Maestro's subagents (account 1) in the same worktrees. The session dropped again ~00:50 on 2026-11-27; resumed 01:45 with fresh subagents: #84 S1-A (c84a, finishing uncommitted work), FunRural delta (whf1), #85 S1-A QA re-check and Code Reviewer re-check of S1-A/S1-G, PO module rules (agent/po-rules), PO archived-questions comparison (read-only), designer #80/#81 (ux80, ux81) and #87 (ux87).

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #84 S1-W weighing, S1-K finance refactor | — | integrated in port branch (73046e4f) | — | — | — |
| #84 S1-F finance (service contracts) | — | QA verified, reviewed, QA [Security] approved at 018ce40a (finance 2187 green) | agent/s84f 018ce40a | integrates only with #84 S1-A (app adapter, openapi); doc sync of the 5 000-link bound running (ADR 0034, module doc) | #84 S1-A |
| #84 S1-A app | — | implemented (ADR 0034 Delta 12, U-3 flag, approved moisture text, MCP short moisture line) | agent/c84a 78239ea8: QA Backend approved ab6b92c3 (app 992 + 1 load flake mr_ac11, mcp 382), QA [Security] approved ab6b92c3 (0 findings), Code Reviewer approved 78239ea8 (docs/comment delta) | — | integrating into agent/int84 (DevOps, with S1-F, #85 S1-A, S1-I, Funrural K+F1) |
| #84 S1-C receiving capacity (AC-6a) | — | specified (ADR 0034 D14) | — | code slot | backend-dev |
| #85 S0 docs, S1-U auth | — | S1-U integrated; S0 in agent/c85po (merged into c85a) | agent/c85po 1c855283 | — | with S1-A |
| #85 S1-A app (+ #84, Funrural competence, via agent/int84) | — | all gates approved on agent/int84: Code Reviewer, QA [Security], QA Frontend; QA Backend APPROVED cd164b70 (1.99.1; finance 2313, mcp 388, app 1065 + mr_ac11 load flake fixed on main by cif1; migration chain from main seeded: fill 11/11, origin check widened, downs revert; added flag-combination and waiver x competence tests); Code Reviewer APPROVED test delta cd164b70 (2 minor notes) | origin/agent/int84 5bb8856b (origin/main 8d9d9f6b merged, no conflicts; local full backend run on 1.99.1 green: 11 108 passed, 0 failed, 3 ignored, 3h33m, load 6–19; fmt, check, clippy clean) | cif2 merge into main (waits on the user) | merge main (with cif2) into int84, local full Vitest run CI=true, then merge into main and build/first-round; drop scratch DB `chain` and the int84 Postgres container |
| #85 S1-I deploy | — | Code Reviewer + QA [Security] approved at b6c48989; tip 0087f765 is the docs-only wording fix of their info finding (docs/deploy/media.md, 2 lines) | agent/c85i 0087f765 | — | integrating into agent/int84 after c85a (B-06 confirmed: tip docs-only) |
| #85 S1-F web, UX | — | specified (ADR 0033) | — | UX status to confirm | after S1-A/S1-I |
| #85 S1-G licence gate | — | integrated in port branch (d8cdc9a0): Code Reviewer approved fada2a33, QA [Security] lows closed, script tests 87/87 | port d8cdc9a0 | watch the first push run after it reaches build/first-round | — |
| Funrural withholding competence (ADR 0028, rebuilt) slices K + F1 | — | QA verified, reviewed, QA [Security] approved at 24d994df (H-1, L-1 query, L-2, Q-8 all or nothing in every mode, unpaid-month held_installments; finance 2163 green) | agent/whf1 24d994df | — | integrating into agent/int84 after #84; L-1 query handed to the user |
| Chunked upload (ADR 0029) and custom dashboard (ADR 0030), rebuilt | ux-ui-designer | ADRs and specs approved by the user (2026-11-26 night); designs reconciled and decisions recorded (agent/ux80 4d82e355, agent/ux81 c67fa1b6) | agent/w190, agent/w198, agent/ux80, agent/ux81 | screen texts on the review page (artifact JUL3xTKVT8F32g67xp2jZT); formula depth (Architect) | backend after texts |
| Printable forms #87 (template builder) | ux-ui-designer | spec v5 and ADR 0035 approved by the user (2026-11-26 night); design reconciled, Q-D1..Q-D7 decided (agent/ux87 95241a4f) | agent/fa-po, agent/fa-arch, agent/ux87 | screen texts on the review page; Q-D7 name rule to record in spec/ADR | DBA slice 1, backend slice 2 |
| Switch `main` to `build/first-round` (G3) | Maestro | done 2026-11-26: origin/main = ed520ad6 (force-with-lease; backup/main-antes-troca, archive branch and tag hold 0240a25f) | origin/main ed520ad6 | — | user: default branch and force-push protection on GitHub |

| Module rules 2026-11-27 | Product Owner | written (agent/po-rules 0b9f8743): auth SEC-04/R-01, platform admin, name review, inventory ids, notification, fiscal; specs #98 fee table, #99 FIFO by safra; backlog #89-#105; pre-first-client proposal | agent/po-rules 0b9f8743 | 13 new questions (fee table, FIFO, alerts, texts) and the pre-first-client list wait on the user | user answers |
| #89 SEC-04 constant-time login | — | QA verified at a630b6c3; parked for Phase 2 (user DEV-1, with #88) | agent/b89 a630b6c3 | two questions to the user (below) | Phase 2 |
| Funrural guide due date (#26 slice 5, tracker 3.1.a–c) | FROZEN (WIP limit, 2026-11-28) | specified (DD-1..DD-11 decided); screen spec 5b designed (b8532564); backend 5a/5c/5d implemented (finance 2184, notification 286, shared_kernel 607 green; additive migration; read-only query for DD-4) | agent/fdue ee022643 | — | QA [Security] approved (4 info), Code Reviewer approved (2 low: kept-counter vs doc, tax-row lock on month creation); QA Backend running; then the lows + I-4 delta, frontend 5b; read-only list for existing months to the user (DEV-4) |
| System dossier | Maestro | delivered (agent/dossier 21bf45bb, docs/review/system-dossier) | agent/dossier | — | — |
| Phase 1 1.F-12 Vitest flakes on main CI | — | QA verified (QA Frontend APPROVED attach fix), reviewed (Code Reviewer APPROVED cc77e76c..9f3ed0fd, 3 minor), local full Vitest CI=true 4 workers 7899/7899 green in 5345 s, load 9–17 | agent/cif2 9f3ed0fd | "pode aplicar" for cif2 (the 2026-11-28 approval named cif1 and int84) | merge into main and build/first-round; follow-ups: QA's 8 missing attach tests, XML preview network/5xx as retryable (reviewer minor 1, pre-existing), designer: button label with nothing pending and announcement total |

## Open with the user

Single list (user directive R-2). Directive compliance: [directive-tracker.md](directive-tracker.md). The answers of the 2026-11-27 morning are in [decisions.md](decisions.md).

**Deviations from the directive** (tracker, Deviations table): DEV-8 accepted with conditions (CI merged while red). None open.

**GitHub Actions billing (2026-11-29)**: no CI job starts. The user will look at it later and said to go on without it; local full runs on 1.99.1 are the proof meanwhile (decisions.md).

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
- L-1: the read-only query (agent/whf1 bfccfe82) is under review by Code Reviewer and QA [Security] before it is handed to the user.
- AC-20 before/after (the R$ 197,21 case under L-2): being produced, then shown to the user.

**#89 (Phase 2, parked at agent/b89 a630b6c3)**
- The two logged-in endpoints keep different answers for "contact mismatch / no code" and "wrong code (attempt counted)": this only concerns the caller's own pending code. Acceptable?
- A possible account-existence leak may sit in party's contact-change request (the new contact's uniqueness check), outside #89. Add a Phase 2 item to analyse it?

**PO follow-ups (agent/po-rules 63c10c2b, Phase 0 answers written into the module docs)**
- #98 Q-F8: only one of moisture/impurity measured: (a) the whole receipt waits "sem taxa definida" (recommended) or (b) lock the measured scale only.
- #98 Q-F9: a withdrawal consuming a receipt "sem taxa definida": (a) stays Pending until every consumed receipt has a rate (recommended) or (b) priced at once with 0 for that part.
- #98 AC-5 warning text (veto?): "A safra {safra} está em andamento e não tem tabela de taxa. Os recebimentos ficam sem taxa definida até a tabela ser cadastrada."
- P-106: only HEIC changes; the rest of the row (MB limits, AVIF/M4A refused, 61 MB tasks body) stands? (recommended: yes)
- P-016 vs the 2026-10-28 full-access decision: employees' data and the time clock: never sent to the assistant (P-016, consent texts A and C) or sent under full access (decision 2026-10-28, consent text B)? Settle with the P-023 consent text.
- P-023: the current LGPD consent texts (member read-only, member full access, owner enable dialog) are in the PO report; approve or change.
- P-085: the farming doc already caps a load at 100 t; the 60 t confirmation is added below it. Keep the 100 t cap? Same limit for scale tickets?
- NO rows #110, #112, #114, #117, #120 and #104: refusal texts and details settle in their specs (PO, later).
- Maestro: the finance service-contracts doc says "fora de 0% a 100%"; align it with "está fora de 0 a 100%". ADRs 0004, 0005, 0007 (revoked note), 0010, 0025, 0033, 0034, design screens and scale-app docs still carry provisional markers for rows now decided (Architect, designer).

**Production and external**
- No production access for agents. (`\dn` answered 2026-11-27: 17 schemas, no upload/dashboard/monitoring; see decisions.md.)
- Accountant: A1–A5 (Funrural SENAR/CNPJ cases, warehouse notes, inter-company transfer note, NFS-e, sale a fixar note); payroll revenue codes and 13th advance code; fiscal per-profile tax values.
- Scale-app facts from the scale computer: the user collects them.
- Screen texts (#80, #81, #87): review page https://claude.ai/artifact/JUL3xTKVT8F32g67xp2jZT
- GitHub: branch protection is unavailable on the plan (HTTP 403).
