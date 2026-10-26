# #45 slice 2: a scale resend updates the ticket

- **Scope:** [stock-final-weight](../../product/features/stock-final-weight.md) slice 2, AC-15..AC-24; ticket-correction AC-11; third-party-weighing AC-8. Backend only.
- **Revision:** merge 9571908 of `build/weighing-resend` (513d6ad, 7f3798c); OpenAPI regenerated in 996de2e.
- **Data in production:** migration `20261025120000_add_scale_resend_correction` (nullable `last_sent_fingerprint`; `ticket_corrections.user_id` nullable), approved by the user on 2026-10-25; the down file refuses while scale corrections exist.
- **Gates:** backend QA approved (442 tests, race tests added). QA [Security] approved: 0 critical/high/medium, 1 low open (SEC-1, unbounded corrections by alternating resends from a valid key), 3 info. Integration: fmt, clippy, workspace tests pass; OpenAPI regenerated. Code Reviewer not run.
- **Known limitations:** A, B, A resends leave the ticket as B (by the spec: identical to any version sent). A DomainError after the dry run answers 500 (rare, writes nothing).
- **Follow-ups:** frontend "Corrigido pela balança" (null user_id); per-key rate limit on POST /tickets; key permission text.
