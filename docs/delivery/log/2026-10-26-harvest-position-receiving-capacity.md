# #21 slice 2 harvest position and #31 receiving capacity panel (backend)

- **Scope:** [harvest-position](../../product/features/harvest-position.md) slice 2 (balance per owner, house/third-party/silo totals); [receiving-capacity-panel](../../product/features/receiving-capacity-panel.md) slices 1-2; inventory `find_grain_balances`; finance settings with shareholders and payment terms.
- **Revision:** merge 5b7b92a of `build/integration-e` (22ff7d8) into `build/first-round`.
- **Data in production:** finance `20261026120000_add_shareholders_and_payment_terms` (additive).
- **Gates:** backend QA approved (checked sums fixed); QA [Security] approved (L-1 fixed: at most 50 shareholders, one query; L-2 open for the user: who sees the shareholders' names). Integration E: backend QA approved, workspace 6692 tests, OpenAPI consistent, cargo audit clean. Code Reviewer not run.
- **Known limitations:** no screens yet; holidays count as business days (as the spec says).
- **Follow-ups:** the panel and settings screens; schema.ts; the receiving_capacity permission label.
