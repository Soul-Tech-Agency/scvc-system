\set ON_ERROR_STOP on
-- Read-only guard for ADR 0049 D16: run after each release that touches
-- weighing's discount writers (S2b and later).
--   psql "$DATABASE_URL" -v since='2026-12-18 00:00:00-03' -f docs/ops/checks/weighing-moisture-null-guard.sql
-- since is the moment the new version started serving. "escritos_desde" (discounts of tickets
-- created since) must be 0: every new discount stores its moisture flag. (An old
-- ticket corrected before S2c may keep a NULL discount whose code stayed: that
-- is the rule, so corrections are not counted there.) Before
-- S2c's backfill, "total" counts the old rows still waiting for it; after S2c it
-- must be 0 too. A non-zero answer goes to the Maestro (a writer forgot the flag).
-- Counts only, no personal data.
BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

SELECT count(*) AS total,
       count(*) FILTER (WHERE t.created_at >= :'since'::timestamptz) AS escritos_desde
FROM weighing.ticket_discounts d
JOIN weighing.tickets t ON t.id = d.ticket_id
WHERE d.moisture IS NULL;

ROLLBACK;
