# 2026-10-27 — #46 accounts without e-mail, slices 2 and 3

- Scope: docs/product/features/accounts-without-email.md slice 2 (the real owner takes a CPF back by WhatsApp; first confirmation wins and purges the other pending sign-ups; AC-9a..AC-9d) and slice 3 (an e-mail logs in only once proven; a sign-up code only through the chosen channel; AC-11..AC-17), backend and screens.
- Revision: backend build/cpf-claim (e8db14b4, 9e626190, 6b746a01, 9e589dc5) merged as 32fde855 and pushed; frontend build/accounts-email-fe (5b8dbfd4, 326ae6d9) merged locally as 1cd7efea (not pushed).
- Gates: backend QA approved twice (slice 2; slice 3 + fixes, workspace 7236 tests, migrations on a disposable DB); QA [Security] backend: slice 2 changes required (M-1 medium, L-2 low), fixed in 6b746a01 and approved (2 info accepted); frontend QA approved after one a11y defect (focus return) fixed; QA [Security] frontend approved, 0 findings (run after the local merge).
- Migrations: party partial unique index on confirmed users' document (user-approved), email_proven_at + confirmation_channel (additive), the fill of email_proven_at from audit (user-approved; needs SELECT on audit.change_records for the migration role).
- Accepted risks: L-1 (a race loser's short session) and I-1 (the decided claim message reveals a pending sign-up), accepted by the Maestro under the user's standing approval; pending sign-ups at deploy keep the old either-contact rule for ≤24 h.
- Follow-ups: slices 4 (phone of e-mail sign-ups) and 5 (other e-mail uses) decided, not specified; "Errei o e-mail" path (idea).
