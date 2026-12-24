# 2026-12-24: printable forms, slice 1 (#87)

- **Merged:** PR #53, merge 203508eae; its content is the tested revision ed786b14c. Production is untouched: `build/first-round` stays at 786f489ec.
- **Verification:** §10 in the cloud; commands, counts, exceptions and what did not run are in the PR body. Backend 14,217 passed; e2e desktop 2,074 passed; the forms screens passed axe in the dark theme for the first time.
- **Failures that also happen on main:** 8 OFX upload tests on Node 24.8 and later, 1 cameras test (intermittent), and `finance-contract-buyers-qa.spec.ts:99` (intermittent). The first nine have a reviewed test-only fix, not published yet.
- **Decisions of the user:** the issued PDF is not stored by the browser (`no-store`); the AC-71 golden PDF is approved.
- **Migration:** one, additive (`printable_forms`).

## Before the production deploy

1. Full e2e matrix of §10 on the exact `main` revision.
2. Migration gate on the revision to deploy.
3. `build/first-round` and the redeploy are the user's.

## Follow-ups

- "R$" and "CEP" separated from their value by a line break in the PDF.
- Size of the binary with the PDF engine.
- Study of `rsa` 0.10 (RUSTSEC-2023-0071), started in the cloud.
- The three documentation notes of QA [Security].
