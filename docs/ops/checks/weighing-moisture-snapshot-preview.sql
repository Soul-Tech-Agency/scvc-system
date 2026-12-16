\set ON_ERROR_STOP on
-- Read-only preview for ADR 0049 D16 (user decision 18 (a), 2026-12-16): the
-- one-time backfill (S2c) that freezes the moisture mark on every scale discount
-- that still follows its code's live mark (ticket_discounts.moisture IS NULL),
-- and, for Q-22 (a), the scale codes that would get the unit "%".
--   psql "$DATABASE_URL" -f docs/ops/checks/weighing-moisture-snapshot-preview.sql
-- Run it only after S2b is released (from then on new discounts are frozen as
-- they are written, so the NULL rows below are the old ones only). Show the
-- result to the user before the "pode aplicar". If any code's moisture mark or
-- unit changes between that answer and the deploy day, run it again on the
-- deploy day and show the new result.
-- It shows no personal data: company ids, harvest ids and names, counts and
-- sacas only; no partner, plate, code, name or ticket number.
-- At the moment the backfill runs, no figure changes: each discount gets the
-- mark it is read with today. From then on a later change of a code's mark no
-- longer moves these tickets, whether they were frozen as "umidade" or as
-- "sem umidade".
-- Totals: line 0 is the whole backfill. In query 1 a ticket with discounts
-- frozen both ways appears in both groups, so the per-group ticket counts
-- cannot be summed; use line 0 for the totals.
BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

-- 0. Total, with exactly the backfill's WHERE.
SELECT count(*) AS descontos_a_congelar,
       count(DISTINCT d.ticket_id) AS tickets
FROM weighing.ticket_discounts d
JOIN weighing.discount_aliases da ON da.id = d.alias_id
WHERE d.moisture IS NULL;

-- 1. Discounts and tickets to freeze, by company, harvest and the value they get.
WITH pending AS (
  SELECT d.ticket_id, da.moisture AS frozen
  FROM weighing.ticket_discounts d
  JOIN weighing.discount_aliases da ON da.id = d.alias_id
  WHERE d.moisture IS NULL
),
ticket_harvest AS (
  SELECT t.id AS ticket_id, t.company_id,
         COALESCE(
           (SELECT ml.harvest_id FROM inventory.movement_lines ml
            WHERE ml.movement_id = k.stock_movement_id ORDER BY ml.line LIMIT 1),
           k.harvest_id) AS harvest_id
  FROM weighing.tickets t
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  WHERE t.id IN (SELECT ticket_id FROM pending)
)
SELECT th.company_id,
       h.id AS harvest_id,
       COALESCE(min(h.name), 'sem safra ou não lançado') AS safra,
       CASE WHEN p.frozen THEN 'umidade' ELSE 'sem umidade' END AS fica_como,
       count(DISTINCT p.ticket_id) AS tickets,
       count(*) AS descontos
FROM pending p
JOIN ticket_harvest th ON th.ticket_id = p.ticket_id
LEFT JOIN inventory.harvests h ON h.id = th.harvest_id
GROUP BY th.company_id, h.id, fica_como
ORDER BY th.company_id, safra, h.id, fica_como;

-- 2. Dried sacas per harvest that stop following later mark changes, with the
-- reader's full rule (find_inbound_totals' final_kg_with_moisture): inbound,
-- not removed, not pesagem avulsa, final weight above 0, a product alias linked
-- to a product, and at least one of these discounts frozen as moisture with
-- kilograms above 0; in 60 kg sacas.
WITH dried AS (
  SELECT t.id, t.company_id, t.final_weight_grams,
         COALESCE(
           (SELECT ml.harvest_id FROM inventory.movement_lines ml
            WHERE ml.movement_id = k.stock_movement_id ORDER BY ml.line LIMIT 1),
           k.harvest_id) AS harvest_id
  FROM weighing.tickets t
  JOIN weighing.ticket_products p ON p.ticket_id = t.id
  JOIN weighing.product_aliases a ON a.id = p.alias_id
  LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  WHERE t.direction = 'inbound' AND t.deleted_at IS NULL AND NOT t.third_party
    AND t.final_weight_grams > 0 AND a.product_id IS NOT NULL
    AND EXISTS (
      SELECT 1 FROM weighing.ticket_discounts d
      JOIN weighing.discount_aliases da ON da.id = d.alias_id
      WHERE d.ticket_id = t.id AND d.moisture IS NULL AND da.moisture
        AND d.weight_grams > 0)
)
SELECT dr.company_id,
       h.id AS harvest_id,
       COALESCE(min(h.name), 'sem safra ou não lançado') AS safra,
       count(*) AS tickets_secos,
       round(sum(dr.final_weight_grams) / 60000.0, 2) AS sacas_secas
FROM dried dr
LEFT JOIN inventory.harvests h ON h.id = dr.harvest_id
GROUP BY dr.company_id, h.id
ORDER BY dr.company_id, safra, h.id;

-- 3. Q-22 (a): the scale codes that would get the unit "%", by company, with
-- exactly the fill's WHERE (scale codes only, marked moisture, no unit yet).
SELECT da.company_id, count(*) AS codigos_a_receber_porcento
FROM weighing.discount_aliases da
JOIN weighing.scales s ON s.id = da.scale_id
WHERE s.kind = 'scale' AND da.moisture AND da.unit IS NULL
GROUP BY da.company_id
ORDER BY da.company_id;

ROLLBACK;
