# Full e2e matrix on main b5699ef3 (pre-deploy gate), 2026-12-18/19

**Revision:** `main` b5699ef3 (PR #24 on top of PR #21, ADR 0050 fiscal train, #127 grain debts, #140 Não cobrar, #132 manual ticket, scale B2/B3, int-1216). Production runs 3c31c945.
**Run by:** Maestro (account 2, then account 3), worktree `e2e-matrix-1218`, rule [delivery-and-resources.md](../../ops/delivery-and-resources.md) §10.6 "Before a production deploy".
**Verdict: GREEN.** No failure that reproduces alone.

| Step | Command | Result |
|---|---|---|
| Build | release backend; `NEXT_PUBLIC_API_URL=http://localhost:8080 pnpm build`; `pnpm start --port 3199` | pass |
| Matrix (desktop, tablet, mobile; desktop-dark `@visual`) | `playwright test --workers=8` | 6372 passed, 914 failed, 349 skipped, 1 did not run (5.0 h). Load 20–27 (above 18): failures were timeouts. |
| Rerun of the failures | `--last-failed --workers=3 --retries=0` (load 8–11) | 906 passed, 8 failed |
| Each remaining failure alone | `--last-failed --workers=1 --retries=0` | 8 passed |
| Real-backend specs (skipped in the matrix: they need `E2E_BACKEND_LOG`) | release `app` on 8080, own Postgres; `e2e/real-backend --workers=2` | 22 passed, 35 failed (429 from the auth limiter: 20/min per IP), 30 skipped by the specs |
| Real-backend failures | `--last-failed --workers=1` | 28 passed, 7 failed (5 still 429) |
| Each alone, 65 s apart | `--workers=1 --retries=0` | 7 passed |

**Notes**
- 8 workers with the server at load 20–27 made the run invalid as evidence: 718 plain test timeouts. The rule's "lower the workers when tests time out from load" applies; next time start at 6 workers or wait for load < 18.
- The real-backend specs share one IP and the auth limiter (`app/src/middleware/rate_limit.rs`, 20 per 60 s). They must run with `--workers=1` and a pause, or the runbook needs a note. Follow-up (Fast, docs/test): document it in `docs/ops/server-setup.md` "Real-backend e2e".
- Cleanup done: backend and Next.js stopped, container `scvc-system-e2ematrix-postgres` removed, `backend/target` and test results deleted.

## Deploy checklist (Database Architect, read-only review, 3c31c945 → b5699ef3)

Summary; the full checklist was handed to the user with the deploy package.
- `build/first-round` fast-forwards to b5699ef3 (3c31c945 is an ancestor). The code equals PR #21's verified 52f4b145 (diff docs-only). 32 new migrations, none modified; only new dependency `hkdf 0.13`.
- **Rollback:** once a new migration commits, the 3c31c945 image cannot start (sqlx VersionMissing). Back only through the `backup-gate` dump or a fix forward. Pre-checks run minutes before the click; avoid the daily backup window.
- **Before:** PostgreSQL 16.x; `_sqlx_migrations` maxima equal 3c31c945's (party 20261112100000, notification 20261030220100, inventory 20261104100000, weighing 20261203120000, finance 20261211100000, fiscal 20261107120000; 0 failed); `partner-documents-precheck.sql`; `nfe-numbering-per-environment.sql` (stop if production notes > 0); `tax-rule-versions.sql`; the read-only substitute for `nfe-numbering-before-n2.sql` (needs the user's OK); B2 offsets orphan check = 0; idle-in-transaction query empty; every psql session closed.
- **Settings:** EasyPanel zero-downtime OFF; backup gate log line `backup gate: ok`.
- **During:** three `CREATE INDEX CONCURRENTLY` (inventory ×2 with guards, finance ×1 without a guard).
- **After:** invalid-index query (mandatory for `finance.sales_grain_debt_action_id_idx`); original `nfe-numbering-before-n2.sql` as confirmation.

## Open with the user
- OK for the N2 pre-check substitution.
- Authorization to fast-forward `build/first-round` to b5699ef3.
- The deploy itself (user, EasyPanel Deploy button).
