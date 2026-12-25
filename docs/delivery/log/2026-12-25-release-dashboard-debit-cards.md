# 2026-12-25: release 2, the ready-made Dashboard, debit cards and phone fixes

**Só para a frente.** The previous `api` does not start on the migrated database. If something fails, publish a fix.

**Published.** `build/first-round` went from f55924157 to 26cb3b504, and the user reported it published, with everything in order, on 2026-12-25 at 15:37 (Brasília).

## What goes in

| PR | Content |
|---|---|
| #93 | uploads in parts, the access of a terminated employee ends by itself, fixes |
| #97 | company per tab, remembered filters, screens removed from the menu, debit cards (#146, slice C1), the ready-made Dashboard (#80, slices G1 and G2), forms and lists on phones |
| #98 | the fiscal profile compares a last number with the notes of its series |

The other PRs in the range are documents or test workflows only.

Not included: PR #99, credit cards, the Dashboard's grid, charts and typed formulas, and the conversion of today's card accounts.

## Migrations and return

Three migrations, which only add tables and one empty column:

- `backend/crates/finance/migrations/20261224100000_add_cards.up.sql`
- `backend/app/migrations/20261224120000_create_upload_sessions.up.sql`
- `backend/crates/staff/migrations/20261224120000_add_termination_published_at.up.sql`

The last resort is the dump of this Deploy restored together with f55924157: it loses everything recorded since, and the accesses that ended come back ([easypanel.md](../../deploy/easypanel.md), "Voltar para uma versão anterior").

## Verification

26cb3b504 has the same tree as 7d23d713c, where Backend, Frontend, E2E nightly, E2E real backend and License gate passed (runs in PR #98). On `build/first-round`, at 26cb3b504, before the Deploy:

| Workflow | Run | Result |
|---|---|---|
| Backend (migration gate from f55924157) | 51822376129 | pass |
| Frontend | 51822379422 | pass |
| Tests nightly (full suites) | 51822382715 | pass |

**Upgrade rehearsal:** f55924157 to 6cb3f59d3, with invented data, recorded in PR #97. The commits after it bring no migration. It covers the return by the dump.

## Not proven

- The rehearsal did not cover the production images, `APP_ENV=production`, the `mcp`, stored files, a real dump of `backup-gate`, the return through EasyPanel, or people using the system during the switch.
- Not received, so not recorded: the SHA shown by EasyPanel, and the `took Ns` and the dump's size of `backup-gate`.
- The repository has no run of the Deploy workflow for this release.
- `PRODUCTION_REF` still names an older commit. The user changes it after reading the SHA in EasyPanel; until then, Backend runs need `migration-base-ref` with the published commit.
