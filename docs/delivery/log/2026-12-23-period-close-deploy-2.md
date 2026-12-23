# 2026-12-23: #129 period close, deploy 2

## Scope

ADR 0045 deploy 2:
- month close and reopen: owner only; the reopen needs a reason; a refusal with `month_accounts_open` lists the open accounts (`CloseRefused.open_accounts`);
- removed accounts out of period close (user decision 2026-12-21);
- frontend: "Fechar mês" and "Reabrir mês" on the month page, the "Falta fechar" line with links, the flag removed, no "(removida)" label.

No migration. The JSON contract is unchanged by the internal `CloseRefused` type changes: `open_accounts` boxed, `differences` a saturating u16.

## Revision

PR #49, merged as 786f489ec. Verified on agent/s2-verify 7244cc886, which merges:
- backend agent/s2a1-int aa89b0c4;
- frontend QA head d21ba6eb;
- the Sicredi hotfix 7422e8277.

Only docs were merged after the verification. `build/first-round` was fast-forwarded to 786f489ec for the user's redeploy.

## Gates

| Part | Gate | Verdict |
|---|---|---|
| Backend | backend-qa | APPROVED |
| Backend | Code Reviewer + DBA | APPROVED (2 doc lows fixed) |
| Backend | QA [Security] | APPROVED, 0 findings |
| Frontend | frontend-qa | APPROVED |
| Frontend | Code Reviewer | APPROVED after L1, L2 and nit |
| Full verification | no owner | All pass. Backend 13528 passed; frontend 9046; e2e 7298 passed and 349 skipped over all 4 projects. Every failure (3 backend, 11 unit, 6 e2e) was load-only and passed when rerun alone. Migration gate vs 147c39f9 and vs 3c31c945 pass. Audit and license: nothing new |

## Known limitations

- Removing an account freezes its closes. Un-removing an account is not supported (ADR 0045 R10.2).
- `account.removed` stays in the contract, unused.

## Follow-ups

- `docs/adr/0045-period-close.openapi.yaml`: describe `removed` as "kept, unused: always false".
- `shared_kernel/docs/errors-and-http.md`: say `ErrorDetail.differences` is widened from u16.
