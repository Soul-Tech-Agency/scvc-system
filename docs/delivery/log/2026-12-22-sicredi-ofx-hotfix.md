# 2026-12-22: Sicredi OFX statement hotfix

## Scope

Production hotfix. The month-close OFX upload refused valid Sicredi statements with "O extrato é de outra conta". Sicredi files (BANKID 748) carry no BRANCHID: the ACCTID is the branch without leading zeros followed by the zero-padded account with its check digit, 16 digits in all. For bank 748 with no BRANCHID, the statement now matches when the ACCTID is exactly 16 digits, starts with the stripped branch, and the remainder without leading zeros equals the account digits. It must also match no other account of the company. Other banks are unchanged.

Files: `backend/crates/finance/src/enterprise/statement/identity.rs`, its tests, the upload use case tests, and `backend/crates/finance/docs/period-close.md`. No migration, no OpenAPI change, no frontend change.

## Revision

- Dev: agent/ofx-sicredi @ 443f40e91. QA tests: agent/ofx-sicredi-qa @ 7422e8277.
- PR #46 merged into main as 75cd3efa4. `build/first-round` fast-forwarded to 75cd3efa4 for the user's redeploy.

## Gates

| Gate | Verdict |
|---|---|
| backend-qa | APPROVED (finance 3531 passed) |
| Code Reviewer | APPROVED on 443f40e91 |
| QA [Security] | APPROVED on 443f40e91, 0 findings |
| Full verification (no owner) | backend workspace 13468 passed, 0 failed; fmt, clippy, build pass; migration gate vs 3c31c945 and vs 147c39f9 pass; audit and license gates pass; frontend lint, typecheck, 9056 tests and build pass |
| e2e | not completed: stopped at 3869 of 7635 under load. The user accepted the deploy-1 matrix as evidence for this byte-identical frontend |

## Accepted risks

- An identical 16-digit ACCTID can belong to the same account number at two branches (for example 0012 and 0120). If only one of them is registered, a file of the other is accepted. The upload needs a member of the same company and never crosses companies. Accepted by the user on 2026-12-22.
- The release went out without its own e2e run, as above. Accepted by the user on 2026-12-22.

## Follow-ups

- An account registered without its check digit still fails the match (CR L2). Fix the account's registration if a Sicredi upload is refused after the redeploy.
- Optional: a confirmation step on the upload screen for the branch ambiguity.
