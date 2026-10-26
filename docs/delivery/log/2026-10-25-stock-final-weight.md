# #45 Stock by the final weight

- **Scope:** a scale ticket sends to the stock its weight after the discounts ("líquido com desconto"), exact to the gram. Spec: [stock-final-weight](../../product/features/stock-final-weight.md).
- **Revision:** merge bdd5817 of `worktree-agent-a144d5a513b66dfec` (66e9a74, ff219ed) into `build/first-round`.
- **Data in production:** migration `20261017190000_add_discount_weight_grams` (with its down file); the user approved the DB change on 2026-10-25.
- **Gates:** backend QA approved (2026-10-17). Integration: fmt, clippy and `cargo test --workspace` pass; openapi.json up to date. QA [Security] and Code Reviewer not run (no auth, personal data or dependency change).
- **Known limitations:** a changed scale resend still answers 409 `ticket_conflict`; the follow-up (a resend updates the ticket) is being specified.
- **Follow-ups:** the resend rule; one unexplained `audit` test failure seen once under a full disk, not reproduced.
