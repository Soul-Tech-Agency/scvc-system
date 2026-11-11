# weighing-hotfix — stock-refusal texts on weighing tickets (2026-11-11)

**Status:** integrated and pushed: origin/build/first-round @ 6a835e5d (fast-forward from d0f6b907); not deployed.
**Authorization:** user 2026-11-11 ~05:05 CET ("você tem a minha permissão": go to push the hotfix when green; docs/delivery/decisions.md). The user triggers the deploy.

## Scope
- Frontend (weighing): the ticket page, the relaunch dialog and the correction page say the right reason when the stock refuses a ticket for lack of balance, and use the PO sentence for a partner's non-grain refusal (PO texts AC-2a, AC-4a; inbox/reports/po-weighing-ownstock-texts.md). Commits ad36b85e, 69c9bfee, QA tests 5353e8c3, comment removal 5def8a63.
- Test-only, backend: env contract test reads the backup image and environment through the Compose anchors (8bd391b8); router tests remove their temp directories through one shared ScratchStorage (75baa0c9, b6d5903f).
- Origin: user's production report of 2026-11-10 (tickets refused by the stock); SRE diagnosis found no defect, the refusal texts were misleading (inbox/reports/farol-ticket-stock-refusal.md).

## Gates
| Gate | Verdict |
|---|---|
| CR Prisma | APPROVED ad36b85e and delta 69c9bfee |
| QA [Frontend] Fio | APPROVED 69c9bfee (QA tests 5353e8c3) |
| CR Lupa | APPROVED 5524ea50 (8bd391b8, 5def8a63) and b6d5903f |
| QA [Backend] Nível | APPROVED b6d5903f (test-only) |
| Integration checks (Trilho, 6a835e5d) | cargo test -p app 831 passed / 0 failed (incl. env_contract); next build OK; conventions, tsc, eslint OK; vitest: all 626 files green (266 in the full run, 360 in a second run, 2611 tests; 7 load timeouts across runs all green alone); Playwright weighing 500 passed + 11 load timeouts green in an isolated rerun, 41 skipped by design |

QA [Security] not required: texts and test-only changes, no authorization, input or dependency change.

## Known limitations
- The full vitest suite never completed in one run under host load (40-60); coverage was closed by two complementary runs plus isolated reruns.
- The own-stock status/counter split (AC-2a) beyond the texts is not part of this delivery.

## Follow-ups
- Branches cut before 6a835e5d fail `env_contract_tests::the_deploy_compose_backs_up_postgres_to_r2_without_exposing_it` until they merge the base (8bd391b8).
- Report: inbox/reports/trilho-hotfix-weighing.md.
