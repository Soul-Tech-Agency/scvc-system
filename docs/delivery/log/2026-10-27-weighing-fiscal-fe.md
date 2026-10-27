# 2026-10-27 — Weighing moisture switch and stable weighing/fiscal tests

- Scope: the "É umidade" switch on the scale discounts (second click lost, filtered list stale); the 2 fiscal tests and the weighing 'Salvando…' test that failed under load.
- Revision: build/weighing-fiscal-fe 6bc02276 + QA 9cbfce74, merged locally as 1ab82a43 (not pushed).
- Gates: frontend QA approved (876 weighing+fiscal tests; 20/20 reruns under load avg 23; lint, typecheck). No tests skipped. Code Reviewer not run (small change, QA reviewed the fix).
- Not run: pnpm e2e, pnpm build.
