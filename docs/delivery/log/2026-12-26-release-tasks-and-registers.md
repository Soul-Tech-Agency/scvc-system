# 2026-12-26: release 3, tasks with quotes, steps and comments, registers sent again, and removed accounts

**Só para a frente.** The previous `api` does not start on the migrated database. If something fails, publish a fix.

**Published.** Production went from 26cb3b504 to 56b3e9e6007defcd7aed6e7369665a6904f59b75. On 2026-12-26 the owner read the version in EasyPanel: "Merge pull request #105 from Soul-Tech-Agency/agent/release-fourth", which is the commit 56b3e9e60. The time of the Deploy was not informed.

## What goes in

| PR | Content |
|---|---|
| #99 | registers of the finance module sent again after a lost answer, still one record; a conta a pagar or a purchase of insumos as the expense of a purchase request; quotes with model, quantity, freight, link and notes; the session of a tab |
| #102 | the same for the registers of stock, scale, fields, contracts, partners and employees; "Contas removidas", with the restore of an account; forms left while they save |
| #103 | the invoice import opens clean after signing in again |
| #105 | quotes, steps, comments and history in the task; where the forms go after a register |

The other PRs in the range, #100, #101 and #104, are documents or test workflows only.

## Migrations and return

Eleven migrations, which only add tables, columns and indexes:

- `backend/crates/party/migrations/20261225140000_add_write_idempotency.up.sql`
- `backend/crates/inventory/migrations/20261225130000_add_write_idempotency.up.sql`
- `backend/crates/weighing/migrations/20261225130100_add_write_idempotency.up.sql`
- `backend/crates/finance/migrations/20261224180000_add_purchase_request_to_expenses.up.sql`
- `backend/crates/finance/migrations/20261225120000_add_write_idempotency.up.sql`
- `backend/crates/finance/migrations/20261225130000_add_accounts_restored_at.up.sql`
- `backend/crates/tasks/migrations/20261226120000_create_task_steps.up.sql`
- `backend/crates/tasks/migrations/20261227120000_create_task_comments_and_events.up.sql`
- `backend/crates/staff/migrations/20261225150000_add_write_idempotency.up.sql`
- `backend/crates/procurement/migrations/20261224150000_add_quote_details_and_marks.up.sql`
- `backend/crates/farming/migrations/20261225130200_add_write_idempotency.up.sql`

The last resort is the dump of this Deploy restored together with 26cb3b504: it loses everything recorded since ([easypanel.md](../../deploy/easypanel.md), "Voltar para uma versão anterior").

## Verification

On `build/first-round`, at 56b3e9e60:

| Workflow | Run | Result |
|---|---|---|
| Backend (migration gate from 26cb3b504: 0 blocking, 0 warnings) | 51854430890 | pass |
| Frontend | 51854433810 | pass |
| Tests nightly (full suites) | 51854436686 | pass |

E2E nightly, E2E real backend and License gate passed on 804a9943a (runs in PR #105). 56b3e9e60 adds to it only test workflows and `docs/deploy/ci.md`.

## Not proven

- Not informed, so not recorded: the time of the Deploy, and the `took Ns` and the dump's size of `backup-gate`.
- No rehearsal of this exact upgrade with the production compose file was found. The migration gate upgraded a database with invented data from 26cb3b504.
- The repository has no run of the Deploy workflow for this release.
- `PRODUCTION_REF` still names an older commit. The user changes it; until then, Backend runs need `migration-base-ref` with the published commit.
