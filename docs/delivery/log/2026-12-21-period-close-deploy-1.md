# 2026-12-21: #129 period close, deploy 1

- Scope: slice 1 (OFX statement upload, reconciliation, close and reopen per account, statements export and retention) plus the S2-A1 month reads (month list, month page). "Fechar mês"/"Reabrir mês" hidden (`MONTH_CLOSE_ENABLED = false`); no month write routes. Spec docs/product/features/period-close.md; ADR 0045 (R12, R13).
- Revision: PR #45, merge 147c39f9 on main; `build/first-round` moved to it for the user's deploy.
- Gates: backend-qa, frontend-qa, CR+DBA, QA [Security] all APPROVED (see board history); full §10 verification on cc36ca07 + main: backend 13442 pass, migration gate vs production 3c31c945 pass (42 additive migrations), audit and license gate pass, vitest 9053, build, e2e --workers=4 7243 pass (38 load flakes passed alone; 1 stale menu expectation fixed in e41b3b0f, rerun green: e2e spec 29 pass, vitest 9056).
- Known limits: no committed e2e spec for the #129 screens (vitest and a manual browser check); overlapping exports of one company share the page-1 snapshot (one export per company binding).
- Accepted risks: none new.
- Follow-ups: deploy 2 (month close/reopen, `CloseRefused.open_accounts` UI); Pending item 3 (removing an account with closes) for the user.
- Deployed: waiting on the user's EasyPanel deploy.
