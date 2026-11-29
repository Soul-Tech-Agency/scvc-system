# 2026-11-29 Phase 1 Vitest flake fixes (agent/cif2)

- Scope: tracker 1.F-12. Tests made deterministic (test code only): pending-label checks held the request on a promise instead of a fixed MSW delay (ticket-page-states, weighing-dialogs-states, scales-page-states, alias-pages-states, scale-form-states, movement-form-errors, assistant-consent-page-qa, contract-number-qa), strict amount reads and file-scoped unhandled-request failure (round 1), address-fields 30 s timeout. One product fix: the assistant's attach page showed success when the API refused one file and another was sent, dropping the refusal message; success now needs every kept file Anexado (screen spec assistant-attach.md); files refused at choosing time (device check, unreadable XML) are not kept.
- Revision: agent/cif2 9f3ed0fd.
- Gates: Code Reviewer approved cc77e76c (round 1) and cc77e76c..9f3ed0fd (3 minor); QA Frontend approved the attach fix (0 defects, 2 minor spec gaps). Light gate (tests, UI behaviour already specified).
- Full run: local, GitHub Actions unavailable (billing; user decision 2026-11-29): Vitest full suite, `CI=true`, 4 workers, 676 files, 7 899/7 899 green in 5 345 s, load 9–17. Lint and typecheck green. Backend unchanged by this branch.
- Known limitations: no GitHub run on main for this merge until billing is settled.
- Accepted risks: none.
- Follow-ups: QA's 8 missing attach-page test cases; XML preview network/5xx as a retryable failure (pre-existing behaviour); designer: attach button label with nothing pending and the announcement total; scale-form-states delay(400) optional hold.
- Approval: user "pode aplicar o cif2" (2026-11-29).
