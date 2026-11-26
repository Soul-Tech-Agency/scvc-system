# Delivery board

Current state only. Finished slices leave this board once they appear in a [delivery log](log/) entry. Decisions are in [decisions.md](decisions.md). The history of status rows up to 2026-11-25 is in git (`git log -p -- docs/delivery/board.md`).

Status: specified · in progress · implemented · QA verified · reviewed · integrated · deployed · business accepted.

Lineage: production deploys from `build/first-round` (EasyPanel, confirmed 2026-11-26). Wave integration branch: `port/cameras-service-contracts` (on `build/first-round`; nothing deployed). Sessions restarted empty at 2026-11-26 00:10 and again ~11:52; work stopped at 05:24. From 12:50 the Maestri bridge is down, so the streams run as the Maestro's subagents (account 1) in the same worktrees.

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #84 S1-W weighing, S1-K finance refactor | — | integrated in port branch (73046e4f) | — | — | — |
| #84 S1-F finance (service contracts) | — | QA verified, reviewed, QA [Security] approved at 018ce40a (finance 2187 green) | agent/s84f 018ce40a | integrates only with #84 S1-A (app adapter, openapi); doc sync of the 5 000-link bound running (ADR 0034, module doc) | #84 S1-A |
| #84 S1-A app | backend-dev (subagent) | in progress (base: port + S1-F 80d4b2f2) | agent/c84a | not editing app middleware/config/jobs (#85 S1-A delta) | QA Backend, Code Reviewer, QA [Security]; then integrate S1-F + S1-A |
| #84 S1-C receiving capacity (AC-6a) | — | specified (ADR 0034 D14) | — | code slot | backend-dev |
| #85 S0 docs, S1-U auth | — | S1-U integrated; S0 in agent/c85po (merged into c85a) | agent/c85po 1c855283 | — | with S1-A |
| #85 S1-A app | backend-dev (delta) | QA verified (22c1b2d8, +7 tests), reviewed, QA [Security] approved; delta in progress: weak-secret check, networks/public URL validation, catch_panic on internal stack, stream-watch log volume, doc nits | agent/c85a 22c1b2d8 | — | delta → QA + Security re-check → integrate with S1-I |
| #85 S1-I deploy | — | implemented f7f087bc; Code Reviewer approved (1 medium: mediamtx may not start after reboot, 9997 bind; lows: docs); QA [Security] approved (1 medium: no per-source limit on 443; 4 low); Architect decided (ADR 0033 697aa3aa: Caddy rate_limit module 120/min per address, IPv4 only on 80/443, ip_nonlocal_bind + reboot check, DOCKER-USER unit, container hardening; no backend change); delta in progress | agent/c85i f7f087bc | — | Architect decisions → one delta → re-check → integrate with #85 S1-A |
| #85 S1-F web, UX | — | specified (ADR 0033) | — | UX status to confirm | after S1-A/S1-I |
| #85 S1-G licence gate | DevOps (subagent) | implemented ac7036d7, RED on current tree: backend Rust pass; scale-app Rust fails (5 MPL-2.0 crates); frontend and scale UI Node fail (MPL/LGPL + MIT-0, Python-2.0, CC-BY-4.0, BlueOak-1.0.0, CC0-1.0, OFL-1.1). No GPL/AGPL/SSPL. deny.toml widening (ADR D14) refused by the permission classifier | agent/c85g ac7036d7 | user: deny.toml edit + licence allow-list decisions; do NOT integrate while red (deploy checklist step would block every deploy) | user decisions → deny.toml → Code Reviewer, QA [Security] |
| Funrural withholding competence (ADR 0028, rebuilt) slices K + F1 | backend-dev (subagent, was Backend Dev G) | fix implemented 3a8a971f (guard repeats until stable; migrations renumbered to 20261126100000–100300, after s84f); Code Reviewer approved (2 low: `<= 0` empty check hardening, minimality test gap; user question: hold all leavers of an emptied paid month vs minimal subset); QA re-check running | agent/whf1 3a8a971f | integrate after #84 S1-F (migration order) | QA re-check, Code Reviewer, QA [Security] |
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
