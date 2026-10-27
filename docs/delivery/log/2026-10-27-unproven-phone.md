# 2026-10-27 — #46 slices 4 to 6 backend: an unproven phone, and the other uses of an unproven contact

- Scope: docs/product/features/accounts-without-email.md slices 4-6 (AC-17..AC-35): a phone logs in only once a WhatsApp code proved it (sign-up by WhatsApp, a phone contact change, or confirming the current phone); an unproven phone answers like an unknown one (no enumeration); GET /me phone_proven; adding a member, the company purge code and notices treat an unproven e-mail or phone as absent; MemberAdded says which contact to log in with. Fill migration 20261028000100_fill_user_phone_proven_at (approved by the user on 2026-10-27; fills only phone_proven_at where NULL).
- Revision: build/unproven-phone 7cd30c7, 59405f7, 2967c8c (fill), 50c87ac and 4b157f1 (docs), d513ee8 (QA tests), 86e887c (microsecond clock, review LOW 2).
- Gates: QA [Backend] approved (workspace 7508 passed / 0 failed; 3 tests added: end-to-end login of an unproven phone, adding by an unproven contact, the fill rerun and down); Code Reviewer approved (2 low, LOW 2 fixed in 86e887c); QA [Security] approved (0 findings, 3 info; the fill tests rerun alone).
- PROVISÓRIA: a UserConfirmed event without a channel proves neither contact (none exist: no production before slice 3).
- Integration: the regenerated schema.ts makes UserData.phone_proven required, so the frontend test factory aUser() sets phone_proven: true (DevOps, authorized by Maestro).
- Not done: the slice 4-6 screens ("Confirmar celular" exists in contact-change-dialog.tsx, not verified against this spec): a frontend task.
