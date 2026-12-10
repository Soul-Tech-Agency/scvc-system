\pset pager off
-- S-2 (ADR 0008, Delta 1, Revision 1 §R3): a scale's volume of tickets per day, for the daily
-- cap of automatic reversals.
--
-- What it gives, for the scale in :scale_id over the last :days days (by the second weighing,
-- in America/Sao_Paulo; tickets removed in the system count too, they were weighed):
--   1. a summary: days with tickets, tickets, the average per day with tickets (A), the 90th
--      percentile and the maximum per day, and the cap the proposed formula gives,
--      max(3, ceil(0.10 * A)), capped at 20;
--   2. the tickets of each day with tickets, newest first, to see the season.
-- Only counts: no names, plates or weights.
--
-- Read only: one READ ONLY transaction, rolled back at the end; no writes, no DDL, no temporary
-- tables. It gives up after 60 s, or after 5 s waiting for a lock. Do not run it during a deploy
-- or a migration.
--
-- How to run:
--   psql "$DATABASE_URL" -X -P pager=off -v ON_ERROR_STOP=1 \
--     -v scale_id='00000000-0000-0000-0000-000000000000' -v days=90 \
--     -f s2-scale-tickets-per-day.sql
--
-- The first result names the company that owns the scale (company_name): confirm it is the one
-- you mean before reading the numbers.
--
-- Schema: production lineage build/first-round @ 58ac321b.

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';
SET LOCAL idle_in_transaction_session_timeout = '120s';
SET LOCAL TimeZone = 'America/Sao_Paulo';

WITH per_day AS (
  SELECT (t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date AS day,
         count(*) AS tickets
  FROM weighing.tickets t
  WHERE t.scale_id = :'scale_id'::uuid
    AND t.second_weighing_at >= now() - make_interval(days => :'days'::int)
  GROUP BY 1
)
SELECT (SELECT sc.company_id FROM weighing.scales sc WHERE sc.id = :'scale_id'::uuid) AS company_id,
       (SELECT co.name FROM weighing.scales sc JOIN party.companies co ON co.id = sc.company_id
        WHERE sc.id = :'scale_id'::uuid) AS company_name,
       (SELECT name FROM weighing.scales WHERE id = :'scale_id'::uuid) AS scale_name,
       :'days'::int AS days_looked_at,
       count(*) AS days_with_tickets,
       coalesce(sum(tickets), 0) AS tickets,
       round(avg(tickets), 2) AS avg_per_day_with_tickets,
       percentile_disc(0.9) WITHIN GROUP (ORDER BY tickets) AS p90_per_day,
       max(tickets) AS max_per_day,
       least(20, greatest(3, ceil(0.10 * coalesce(avg(tickets), 0))))::int AS proposed_daily_cap
FROM per_day;

SELECT (t.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date AS day,
       count(*) AS tickets,
       count(*) FILTER (WHERE t.direction = 'inbound') AS inbound,
       count(*) FILTER (WHERE t.direction = 'outbound') AS outbound
FROM weighing.tickets t
WHERE t.scale_id = :'scale_id'::uuid
  AND t.second_weighing_at >= now() - make_interval(days => :'days'::int)
GROUP BY 1
ORDER BY 1 DESC;

ROLLBACK;
