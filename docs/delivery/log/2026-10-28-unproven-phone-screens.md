# 2026-10-28 — #46 slices 4 to 6 screens: confirming the phone, and the purge channel

- Scope: docs/product/features/accounts-without-email.md (screen parts of AC-20..AC-35), design profile.md, contact-change.md, company-purge.md: the profile shows an unproven phone ("Não confirmado", "Confirmar celular", "Alterar celular"); confirming the current phone by a WhatsApp code, then "Celular confirmado. Agora você também pode entrar com ele."; the company purge sends the code only through a proven channel (an unproven e-mail → WhatsApp, an unproven phone → e-mail), with the spec's lines; the remove-account text names the contact that still logs in. Adding a member by an unproven contact already showed user_not_found under the field.
- Revision: build/phone-fe dc75297.
- Gates: QA [Frontend] approved (164 tests in profile, purge and contact change; texts word for word); Code Reviewer approved (2 low: naming); QA [Security] approved (0 findings, 1 info).
- Not verified: Playwright and 360 px (release checkpoint).
- Follow-ups: tests for the focus after confirming and axe in the two new test files; rename UNPROVEN_EMAIL_BADGE to a neutral name.
