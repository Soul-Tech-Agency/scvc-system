# #45 weighing frontend and #46 accounts without e-mail (frontend)

- **Scope:** #45 slices 1-2 screens (decimal weights, the stock weight, "Corrigido pela balança"); #46 sign-up, sign-in, confirm, profile, members, company purge for accounts without e-mail; StepForm error summary on the contract and invoice edit pages; schema.ts regenerated.
- **Revision:** 3e0524c on `build/first-round`.
- **Gates:** frontend QA approved both after fixes (weighing: 2 major, 2 minor; #46: 1 major). Typecheck clean, lint clean, full vitest 5713 passed with 2 pre-existing fiscal failures. e2e not run (machine limit). QA [Security] approved the #46 frontend (0 findings above info; 1 info: transitive fast-uri advisory, unreachable). Code Reviewer not run.
- **Incident:** the weighing dev ran prettier --write by mistake; 40 formatting-only files were reverted, the rest redone without formatting.
- **Follow-ups:** e2e run; the 2 fiscal test failures.
