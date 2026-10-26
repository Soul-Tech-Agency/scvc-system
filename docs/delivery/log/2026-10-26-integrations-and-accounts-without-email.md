# Backend Integrations A+B, and #46 accounts without e-mail

- **Scope:** tasks (#35) and staff (#34/#36 slice 1) wired into `app`; dependency advisories fixed (webpki-roots, rustls-webpki, ctutils, inout); #46 [accounts-without-email](../../product/features/accounts-without-email.md) AC-1..AC-10 with AC-9a, backend.
- **Revision:** merge e65a86a of `build/integration-backend` (43af627) into `build/first-round`.
- **Data in production:** party `20261017230000_make_user_email_optional` (widening), party `20261025120000_add_user_replacements` (additive); both with guarded down files.
- **Gates:** #46 backend QA approved; QA [Security] first Changes Required (1 high, 1 low), recheck approved (S-1 fixed, S-2 accepted by the Maestro under the user's standing approval). Integration A: backend QA and QA [Security] approved (1 info open: staff check_account reveals whether a user id exists). Integration B: backend QA approved. Workspace: fmt, clippy, 6452 tests passed, OpenAPI consistent; cargo audit and deny clean. Code Reviewer not run.
- **Accepted risks:** S-2 (a CPF can be taken while its owner's sign-up is pending), the replacement cap can block an owner for up to 1 h (Maestro, provisional).
- **Known limitations:** tasks shows no name for members who left (provisional); no screens for tasks, staff, accounts without e-mail yet.
- **Follow-ups:** frontend `schema.ts`; party query for names of members who left; CatchPanic layer in app.
