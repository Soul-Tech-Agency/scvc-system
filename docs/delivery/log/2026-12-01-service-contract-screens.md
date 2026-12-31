# 2026-12-01 Service-contract screens (#84 frontend)

- Scope: spec [service-contracts](../../product/features/service-contracts.md): the frontend of service contracts (cleaning and drying of a client's grain) on the approved #84 backend (ADR 0034): contract list, form and detail, per-client prices, linked tickets, statements (medições) billed as receivables, "Isenta até", "Reabrir contrato", the suggestions' discard dialog, navigation entry for `GrainMerchant`; shared changes in `FormActions` and `navigation.ts`.
- Revision: agent/sc84 9d1930f0 (main merged), merged as 45b5d98e.
- Gates: QA Frontend APPROVED 708bbebc (e2e 72/72 on a production build) and the conventions fix 964cb65f; Code Reviewer APPROVED (final delta, 1 nit fixed at 302c88f8); QA [Security] APPROVED 598d82dd (0 findings).
- Full runs on 9d1930f0 (local, `nice -n 10`, limits of the 2026-11-30 policy): Vitest 8 041/8 041 green. Playwright 8 031 passed, 427 skipped, 22 failed: 19 also fail on main (1.F-13); finance-trade:248 and lists:607 desktop-dark pass alone (load from the All West hotfix suite at the same time); lists:607 tablet fails alone by sub-pixel (43.99997 < 44 px) in a component this delivery does not touch, added to 1.F-13.
- Known limitations: none beyond 1.F-13.
- Accepted risks: none.
- Release preconditions: the Prado Cereais list (AC-28) is loaded only on a separate "pode aplicar" from the user.
- Follow-ups: 1.F-13 e2e test fixes (Fast track); D17 camera permissions backend takes the freed code slot.
- Approval: user, 2026-12-01 ("GO").
