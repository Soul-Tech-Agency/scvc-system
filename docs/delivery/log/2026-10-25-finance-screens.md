# #43, #28, #29 finance screens: contract number, broker and commissions, quality standards

- **Scope:** frontend of [contract-number](../../product/features/contract-number.md), [contract-broker](../../product/features/contract-broker.md), [sale-contract-quality-standard](../../product/features/sale-contract-quality-standard.md).
- **Revision:** c757e7d on `build/first-round`.
- **Gates:** frontend QA approved after 3 defects were fixed (1306 tests passed, typecheck and lint clean). e2e not run yet (runs in the integration step). Code Reviewer and QA [Security] not run on this frontend change.
- **Known limitations:** the contract edit page lacks the error summary (shared StepForm gap, being fixed); the broker due-date dialog closes silently when the broker was removed (no text in the spec).
- **Follow-ups:** StepForm errorSummary; SearchInput Enter-only mode (local copy in finance); full e2e run.
