# Delivery board

Current state only. Finished slices leave this board once they appear in a [delivery log](log/) entry. Decisions are in [decisions.md](decisions.md). The history of status rows up to 2026-11-25 is in git (`git log -p -- docs/delivery/board.md`).

Status: specified · in progress · implemented · QA verified · reviewed · integrated · deployed · business accepted.

Lineage: production deploys from `build/first-round` (EasyPanel, confirmed 2026-11-26). Wave integration branch: `port/cameras-service-contracts` (on `build/first-round`; nothing deployed). Sessions restarted empty at 2026-11-26 00:10 and again ~11:52; work stopped at 05:24. From 12:50 the Maestri bridge is down, so the streams run as the Maestro's subagents (account 1) in the same worktrees.

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #84 S1-W weighing, S1-K finance refactor | — | integrated in port branch (73046e4f) | — | — | — |
| #84 S1-F finance (service contracts) | — | QA verified, reviewed, QA [Security] approved at 018ce40a (finance 2187 green) | agent/s84f 018ce40a | integrates only with #84 S1-A (app adapter, openapi); doc sync of the 5 000-link bound running (ADR 0034, module doc) | #84 S1-A |
| #84 S1-A app | backend-dev (subagent) | partial d9659d25: ticket adapter, GrainMerchant gate, assistant lines, openapi regenerated; 2 tests red (preview class read vs full_read conflict ADR 0034 D9), mcp pt-BR previews and upload limits (middleware) not done | agent/c84a d9659d25 | Architect deciding D9 class, mcp previews owner, TicketErrorBody schema | resume dev with decisions; middleware now free (#85 S1-A delta done) |
| #84 S1-C receiving capacity (AC-6a) | — | specified (ADR 0034 D14) | — | code slot | backend-dev |
| #85 S0 docs, S1-U auth | — | S1-U integrated; S0 in agent/c85po (merged into c85a) | agent/c85po 1c855283 | — | with S1-A |
| #85 S1-A app | — | QA verified, reviewed, QA [Security] approved (22c1b2d8); review delta implemented 180fedc7 (app 411 + mcp 360 targeted green); QA [Security] re-check approved; Code Reviewer re-check running | agent/c85a 180fedc7 | QA targeted re-check after load < 18 | integrate with S1-I |
| #85 S1-I deploy | — | review delta implemented f6aa79c2 (Caddy rate_limit v0.1.0 Apache-2.0 custom build, boot/DOCKER-USER/hardening, log filters, doc order); QA [Security] re-check approved with 1 low (DOCKER-USER rule drops replies: add --ctdir ORIGINAL; ADR D2 too); Code Reviewer re-check running | agent/c85i f6aa79c2 | BuildKit cache left by the Caddy build (no prune allowed) | integrate with S1-A |
| #85 S1-F web, UX | — | specified (ADR 0033) | — | UX status to confirm | after S1-A/S1-I |
| #85 S1-G licence gate | DevOps (subagent) | implemented 80ff10cb; green locally on all 4 projects (MPL/LGPL warnings only; no GPL/AGPL/SSPL; no exceptions); Code Reviewer + QA [Security] running | agent/c85g 80ff10cb | first real Actions run only after integration or a PR; ADR D14 update with Architect | integrate |
| Funrural withholding competence (ADR 0028, rebuilt) slices K + F1 | backend-dev (subagent, was Backend Dev G) | fix implemented 3a8a971f (guard repeats until stable; migrations renumbered to 20261126100000–100300, after s84f); QA approved (438595a0, +4 tests incl. 600-case property), Code Reviewer approved; delta pending: `<= 0` empty check; user question F-8 (hold all leavers vs minimal subset); ADR 0028 export file names | agent/whf1 3a8a971f | integrate after #84 S1-F (migration order) | QA re-check, Code Reviewer, QA [Security] |
| Chunked upload (ADR 0029) and custom dashboard (ADR 0030), rebuilt | Product Owner SCVC (w198), Software Architect SCVC (w190) | specified; ADRs reviewed (Code Reviewer, QA [Security], Database Architect approved at d78fb16f) | agent/w198 8a68a11a, agent/w190 01b84146 | user approval of ADR 0029 and 0030 | ux-ui-designer, then backend |
| Printable forms #87 (template builder) | PO Fichas (fa-po), Architect Fichas (fa-arch) | specified; spec v5 and ADR 0035 rev 7 approved by Code Reviewer, QA [Security], Database Architect | agent/fa-po (spec v5 final), agent/fa-arch b24fe489 | user approval of spec and ADR | ux-ui-designer, DBA slice 1, backend slice 2 |
| Switch `main` to `build/first-round` (G3) | Maestro | done 2026-11-26: origin/main = ed520ad6 (force-with-lease; backup/main-antes-troca, archive branch and tag hold 0240a25f) | origin/main ed520ad6 | — | user: default branch and force-push protection on GitHub |

## Open with the user

- GitHub: set `main` as default branch with force-push protection.
- #87: approve spec v5 and ADR 0035 rev 7.
- #88 (staff termination access): Q-1, Q-2.
- Approve ADR 0029 and ADR 0030.
- Staff termination does not remove access (pre-existing gap): backlog priority?
- Production check: no `upload`/`dashboard` schema ever deployed.
- Older open items (rules review B1–B4, D; accountant C1–C7; FunRural Q1–Q15; tax calculator T1–T9) stay as recorded in their specs.
