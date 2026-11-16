# 2026-11-16 — Hotfix: any product of a partner may go negative

**Scope:** a partner's balance of any product may go negative; the stock shows a notice instead of refusing the ticket; refused tickets are flagged to be re-sent once. Spec `docs/product/features/negative-producer-balance.md` (AC-4a, AC-18 to AC-21, AC-20a); ADR 0013 Amendment 1 and A1 A2 delta 1; design `frontend/docs/design/screens/inventory/negative-balance.md`, `stock-balances.md`.

**Revision:** build/hotfix-negative-any-product @ 48de0db7 (base build/first-round a3b35297 + S1 7430b511, S1b 72383fb6, S2 d8cf493d, S3 05fd5702, S4 0a694d4c, design spec eb12b32a, QA tests 053ca370, 443543d4, 84b24d7c, b849f365).

## Gate verdicts

| Gate | By | Verdict |
|---|---|---|
| Code Review, backend | Lente | Approved (read-only) |
| Code Review, frontend | Peneira | Approved (read-only); 2 low non-blocking notes |
| Architecture | Prancheta | Conformant |
| Database | Alicerce | Approved with deploy conditions |
| QA Backend | Calibre | Approved |
| Migration gate | Esteio | Approved for b4540dbe (backend unchanged after it), scope S1b against first-round |
| QA Frontend | Compasso (S2, S3), Retícula (S4) | Approved |
| Design | Paleta | Approved (by diff) |
| QA Security | Ferrolho | Approved (static, read-only): 0 critical, 0 high, 0 medium, 0 low, 5 informational, none open |

## Integration checks

- On b4540dbe: workspace cargo test 10329 passed / 0 failed; app build and next build pass.
- On 48de0db7: typecheck, eslint, vitest of inventory and weighing pass; Playwright of the changed specs 68 / 68 on 4 projects.
- Full Playwright on b4540dbe: desktop 1976 / 1 failed, desktop-dark 1946 / 4, tablet 1940 / 9, mobile 1923 / 2. One real failure (inventory-session:77, the spec's mock, fixed in 05fd5702 and green on 48de0db7); the others passed on calm reruns of their files (host-load flakes outside the hotfix).

## Known limitations

- The full Playwright was not repeated on 48de0db7.
- Real-backend specs: 10 failures read by the Maestro as not from the hotfix (eight 429 on sign-up; two failing the same way on the base a3b35297); not confirmed by an agent.
- The migration gate does not cover production scale-app-v0.1.0 to the hotfix with a seed (the gate's seed does not fit the production schema; known since first-round). Order checks show no out-of-order arrival.
- Average cost after the reversal of an exit that crossed zero is not symmetric (DBA note, accepted in ADR 0013 A2.3; no consumer reads it today).

## Accepted risks

- The user authorized push and deploy on 2026-11-16 with the limitations above listed in the report (see decisions.md).

## Deploy conditions (DBA)

Backup or PITR point before the deploy; after it, the count of refused-for-lack-of-balance tickets before and after the repost job, and zero rows with negative quantity and non-zero value in the stock balances.

## Follow-ups

- H4: the grain purchase form's missing confirmation (pre-existing; user decision open).
- A production-base seed for the migration gate (owner: DBA or QA Backend).
- Code review notes F1-N1 and F2-N1 (low).
- Trena's e2e fix 64b2c170 for the 429 on sign-up lives on the rel-9 line.

## Publication

Push and deploy status: see board.md until completed; this entry is updated by the Maestro when the deploy is confirmed.
