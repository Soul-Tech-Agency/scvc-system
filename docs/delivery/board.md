# Delivery board

Current state only. Finished slices leave this board once they appear in a [delivery log](log/) entry. Decisions are in [decisions.md](decisions.md). The history of status rows up to 2026-11-25 is in git (`git log -p -- docs/delivery/board.md`).

Status: specified · in progress · implemented · QA verified · reviewed · integrated · deployed · business accepted.

Lineage: production deploys from `build/first-round` (EasyPanel, confirmed 2026-11-26). Wave integration branch: `port/cameras-service-contracts` (on `build/first-round`; nothing deployed). Sessions restarted empty at 2026-11-26 00:10; all streams re-briefed from their own branches.

| Slice | Owner | Status | Revision | Blockers | Next step |
|---|---|---|---|---|---|
| #84 S1-W weighing, S1-K finance refactor | — | integrated in port branch (73046e4f) | — | — | — |
| #84 S1-F finance (service contracts) | Backend Dev F | in progress (2 commits + uncommitted work) | agent/s84f 129e53cd | — | QA Backend, Code Reviewer, QA [Security]; then #84 S1-A and S1-C |
| #84 S1-A app, S1-C receiving capacity | — | specified (ADR 0034) | — | S1-F approved | backend-dev |
| #85 S0 docs, S1-U auth | — | S1-U integrated; S0 in agent/c85po (merged into c85a) | agent/c85po 1c855283 | — | with S1-A |
| #85 S1-M monitoring | Backend Dev A (fixes) | implemented; review fixes 750f1bee, c231c565 under re-check | agent/c85m c231c565 | — | QA Backend 2, Code Reviewer, QA [Security] re-check |
| #85 S1-A app | Backend Dev A | in progress (finishing) | agent/c85a 60f2dfc6 | — | QA Backend 2, Code Reviewer, QA [Security] |
| #85 S1-I deploy, S1-F web, UX | — | specified (ADR 0033) | — | S1-A; UX status to confirm | backend-dev C after S1-A |
| #85 S1-G license gate | DevOps | specified | — | user approval of the gate files (`.github/`, `deny.toml`) | user |
| Funrural withholding competence (ADR 0028, rebuilt) slices K + F1 | Backend Dev E (fixes) | implemented | agent/whf1 99b7fb3b (contains agent/whk fe71af2e, spec/ADR agent/wh-po) | — | QA Backend, Code Reviewer, QA [Security] |
| Chunked upload (ADR 0029) and custom dashboard (ADR 0030), rebuilt | Product Owner SCVC (w198), Software Architect SCVC (w190) | in progress (specs and ADRs from decisions.md) | agent/w198, agent/w190 | — | reviews, user questions |
| Switch `main` to `build/first-round` (G3) | user | authorized (G3 after G4) | origin/main 0240a25f → ed520ad6 | the Maestro's session cannot force-push | user runs the command |

## Open with the user

- Run the `main` switch (command given in the chat), then set `main` as default branch with force-push protection.
- #85 S1-G: approve the license-gate files.
- Older open items (rules review B1–B4, D; accountant C1–C7; FunRural Q1–Q15; tax calculator T1–T9) stay as recorded in their specs.
