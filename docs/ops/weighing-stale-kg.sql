-- Read-only. Run on production before releasing the weighing kg-column drop (build/scale-event-id 0eb26f7e):
--   psql "$DATABASE_URL" -f docs/ops/weighing-stale-kg.sql
-- Both counts must be 0, or the migration stops (safely, dropping nothing).
SELECT 'tickets' AS table_name, count(*) AS mismatches
FROM weighing.tickets
WHERE discount_weight_kg IS NOT NULL AND discount_weight_kg::numeric * 1000 <> discount_weight_grams
UNION ALL
SELECT 'ticket_discounts', count(*)
FROM weighing.ticket_discounts
WHERE weight_kg IS NOT NULL AND weight_kg::numeric * 1000 <> weight_grams;
