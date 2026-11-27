# 2026-11-19 — Withholding competence by NF (slice 4), integrated locally into build/rel-10-int

**Scope:** withholding competence by NF per spec (build/po-withholding-competence @ 49b7a4c3, user decisions of 2026-11-18) and ADR 0028 with amendments A2.7/A2.8 (docs/arch-withholding-competence @ eab760ed). Includes the cumulative leaving guard per month (AC-S5 user reference flow) and the refusal to empty a paid month, even forced (Q2, ADR 0028 A2.8 — logged in decisions.md for user confirmation).
**Revision:** implementation 8bf0d96d, QA tests 939cd5b4; integration head **2089620d** on build/rel-10-int (merges d44222a8 + fmt-only commit on the QA test file).
**Line:** rel-10 (not the production line build/first-round). Local only: not pushed, not deployed.

## Gate verdicts (on 8bf0d96d)
- Code Reviewer (Régua): Approved after delta 4 (H1, H2, M1-M6 closed).
- QA [Backend] (Esteio): Approved; reference flow reaches 09/2026 = R$ 25.679,94 (overpaid R$ 197,21) and 10/2026 = R$ 18.766,60.
- QA [Security] (Ferrolho): Approved; Low/Info findings closed, one optional Info (forced-mode audit flag) open.
- Software Architect (Prancheta): Approved (R-1, R-2 closed).
- Database Architect (Alicerce): Approved (M-1, M-2, L-1, L-2 closed).
- DevOps integration (Trilho): fmt 0, clippy -D warnings 0, cargo test --workspace 10,861 passed / 0 failed, all_unreleased_migrations gate 0, no deploy/ change, no frontend change. Report: inbox/reports/trilho-integrate-withholding.md.

## Known limitations / follow-ups
- Optional Info from security review: audit flag for forced mode (backlog candidate).
- Q2 (paid month never emptied) awaits user confirmation as recorded in decisions.md.
- Push/release of rel-10 requires user authorization.

## Note (2026-11-27): code and ADR 0028 lost, being rebuilt
Dossier finding C4 (docs/review/system-dossier/06-specs-adrs-backlog.md on agent/dossier). The code and ADR 0028 recorded above were never pushed: build/rel-10-int, the revisions 8bf0d96d, 939cd5b4 and 2089620d, and docs/arch-withholding-competence @ eab760ed are not on GitHub, and no ADR 0028 or `competence*.rs` exists on the production lineage. The feature is being rebuilt on `agent/whf1`, and ADR 0028 on `agent/w190-adr0028` (user decisions of 2026-11-25 in decisions.md). The gate verdicts above apply to the lost revisions only, not to the rebuild. The text above is kept unchanged.
