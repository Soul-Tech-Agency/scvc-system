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
| #85 S1-G licence gate | DevOps (subagent) | 80ff10cb; QA [Security] approved (2 low: missing lockfile passes silently; Windows-only optional Node deps unchecked); Code Reviewer running | agent/c85g 80ff10cb | user: CODEOWNERS + required status checks in GitHub (I1) | delta → integrate |
| Funrural withholding competence (ADR 0028, rebuilt) slices K + F1 | backend-dev (subagent, was Backend Dev G) | fix implemented 3a8a971f (guard repeats until stable; migrations renumbered to 20261126100000–100300, after s84f); QA approved (438595a0, +4 tests incl. 600-case property), Code Reviewer approved; delta pending: `<= 0` empty check; user question F-8 (hold all leavers vs minimal subset); ADR 0028 export file names | agent/whf1 3a8a971f | integrate after #84 S1-F (migration order) | QA re-check, Code Reviewer, QA [Security] |
| Chunked upload (ADR 0029) and custom dashboard (ADR 0030), rebuilt | Product Owner SCVC (w198), Software Architect SCVC (w190) | specified; ADRs reviewed (Code Reviewer, QA [Security], Database Architect approved at d78fb16f) | agent/w198 8a68a11a, agent/w190 01b84146 | user approval of ADR 0029 and 0030 | ux-ui-designer, then backend |
| Printable forms #87 (template builder) | PO Fichas (fa-po), Architect Fichas (fa-arch) | specified; spec v5 and ADR 0035 rev 7 approved by Code Reviewer, QA [Security], Database Architect | agent/fa-po (spec v5 final), agent/fa-arch b24fe489 | user approval of spec and ADR | ux-ui-designer, DBA slice 1, backend slice 2 |
| Switch `main` to `build/first-round` (G3) | Maestro | done 2026-11-26: origin/main = ed520ad6 (force-with-lease; backup/main-antes-troca, archive branch and tag hold 0240a25f) | origin/main ed520ad6 | — | user: default branch and force-push protection on GitHub |

## Open with the user

- Production: the user runs `\dn` and pastes the output (no `upload`/`dashboard` schema expected). No production access for agents.
- Payroll revenue codes and 13th advance code; fiscal per-profile tax values: waiting on the accountant.
- Fiscal proposals (sale a fixar note, vehicle UF): PO preparing (agent/po-rules).
- Scale-app facts from the scale computer: the user collects them.
- GitHub: `main` is the default branch; branch protection is unavailable on the plan (HTTP 403), so S1-G I1 (CODEOWNERS, required checks) is dropped.
