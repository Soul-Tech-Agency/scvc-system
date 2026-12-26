# 2026-12-24: release 1, the dashboard and the fixes

**Pode voltar, com o Maestro.** The return through EasyPanel was never tested.

**Published.** `build/first-round` went from 203508eae to f55924157, and the user reported the Deploy done, with everything in order, on 2026-12-25 at 00:50 (Brasília).

## What goes in

| PR | Content |
|---|---|
| #58 | #80 S1: "Resumo" opens the panel each member builds, with cards of one figure or a formula; new module `dashboard` |
| #55 | `party` publishes `MemberRemoved` for each membership that ends; the dashboard is its first subscriber |
| #56 | #89: a refused login answers in constant time |
| #57 | an employee's removal no longer reads the removed record again; smaller release binaries, whose backtraces no longer name functions; test fixes |
| #71 | a stored file stays when its record was saved but the answer was an error (`payroll`, `finance`, `fiscal`, `tasks`); the issuer's name in the export of a removed company; a list opened right after another one stays open; test fixes |
| #87, #90 | typing replaces a filled amount, first in the finance screens and then in every number field |
| #91 | saving a member or an integration key answers 409 when the record changed since it was opened |

The other PRs in the range are documents only.

## Migrations and return

`git diff --name-only 203508eae f55924157 -- '*/migrations/*.up.sql'` lists one file:

- `backend/crates/dashboard/migrations/20261224030000_create_dashboard_tables.up.sql`

Its module does not exist on 203508eae, so the exception of the guide applies ([easypanel.md](../../deploy/easypanel.md), "Voltar para uma versão anterior"): the old `api` starts. Tested outside EasyPanel on 2026-12-24, with the production compose file, release binaries and invented data: 203508eae started on the database migrated by e6bad9c0, whose `backend/` is the one of PR #71, and what was saved after the Deploy was still there.

- **After a return:** the panels stay in the database, but nobody sees them until this release is back. Read in the code, not tested: 203508eae does not publish `MemberRemoved`, so the panel of a member removed during the return is not deleted by that event.
- **The comparison starts at 203508eae.** If production runs an older commit, compare again from that one before a return.

## Upgrade rehearsal

203508eae to f55924157, before the Deploy, on a development machine with debug builds and invented data: 3 companies, 123,149 rows in 255 tables.

| Step | Result |
|---|---|
| Every table that existed, compared before and after | identical |
| The new migration | applied in 5.5 ms |
| 203508eae started again on the upgraded database | starts, and keeps what f55924157 recorded |
| Return by the copy taken before | equal to the copy; what was recorded after it is lost, as expected |
| Migration gate | pass |

After a return without the copy, a `MemberRemoved` still pending is not delivered by 203508eae, and the panel of a member removed meanwhile stays in the database. Not covered: a restore of a real dump of `backup-gate`, the return through EasyPanel, the release images, and `APP_ENV=production`.

## Verification

The last code PR, #91, records the whole §10 on tree f45dc6ff. Below is the first run, up to PR #71; #87 and #90 have theirs in their own PRs.

§10 in cloud machines, recorded in PR #71, on e6bad9c0a, tree 91254ed1. The backend ran on 857cf1a38, whose `backend/` is the same (tree 31d1034c). `main` f6c8892a0 has the same `backend/` (31d1034c) and `frontend/` (ed13d112): only documents changed since.

| Step | Result |
|---|---|
| Backend fmt, clippy, build | pass, 0 warnings |
| Workspace tests | 14,458 passed, 0 failed, 21 skipped, each with its reason in the code |
| Release build and the four release-only tests of `printable_forms` | pass; 35 passed, 0 failed, 0 skipped |
| OpenAPI and `schema.ts` | no diff |
| Migration gate, `cargo deny`, `cargo audit`, licenses | pass |
| Frontend lint, types, build | pass, 0 errors, 4 warnings already on `main` |
| Vitest | 9,399 passed, 0 failed, 812 files |
| e2e, phone | 2,028 passed, 0 failed, 139 skipped |
| e2e, tablet | 2,053 passed, 0 failed, 114 skipped |
| e2e, desktop | 2,081 passed, 0 failed, 86 skipped |
| e2e, desktop dark | 1,211 passed, 0 failed, 29 skipped |

No retries. An earlier tablet run, on 857cf1a38, failed once at `finance-trade.spec.ts:248`. It was a defect of the shared combobox, older than this release, and #71 fixes it.

**Images.** The production images of `api`, `mcp` and the frontend were built from tree 91254ed1 and started in the cloud against an empty Postgres. The API's `/health`, the MCP's resource metadata and the sign-in page answered. Nothing was sent to a registry.

## Not proven

- The return through EasyPanel, and any Deploy of an old commit there.
- The `apt-get install` of the final `api` and `mcp` images: the cloud has no access to that mirror, so local bases took its place.
- The whole compose file with the three production images. The return test used that file, with the release binary in a test image and without `mcp` and the frontend.
- The dashboard against the real API on this exact tree. It passed on 972c96430, PR #58's head: 18 of 18 on desktop, tablet and phone. The other end-to-end specs that need the real API did not run on this release.

## Before and after the Deploy

- **Before:** 768 MiB free for the API and no lower limit on its service, as in the [record of printable forms](2026-12-24-printable-forms-slice-1.md). The API's peak was not measured again.
- **After:** the user reported everything in order. Not received, so not recorded: the SHA shown by EasyPanel, and the `took Ns` and the dump's size of `backup-gate`.
