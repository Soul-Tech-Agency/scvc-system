-- Read-only preview for ADR 0049 D16 (user decision 18 (a), 2026-12-16): the
-- one-time backfill that freezes the moisture mark on every scale discount
-- that still follows its code's live mark (ticket_discounts.moisture IS NULL).
-- Run it and show the result to the user before the "pode aplicar":
--   psql "$DATABASE_URL" -f docs/ops/checks/weighing-moisture-snapshot-preview.sql
-- It shows no personal data: company ids, harvest names, counts and sacas only;
-- no partner, plate, code, name or ticket number.
-- At the moment the backfill runs, no figure changes: each discount gets the
-- mark it is read with today. What changes is that, from then on, a later change
-- of a code's mark no longer moves these tickets.
BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';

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
  JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  WHERE t.id IN (SELECT ticket_id FROM pending)
)
SELECT th.company_id,
       COALESCE(h.name, 'sem safra ou não lançado') AS safra,
       CASE WHEN p.frozen THEN 'umidade' ELSE 'sem umidade' END AS fica_como,
       count(DISTINCT p.ticket_id) AS tickets,
       count(*) AS descontos
FROM pending p
JOIN ticket_harvest th ON th.ticket_id = p.ticket_id
LEFT JOIN inventory.harvests h ON h.id = th.harvest_id
GROUP BY th.company_id, safra, fica_como
ORDER BY th.company_id, safra, fica_como;

-- 2. Dried sacas per harvest that stop following later mark changes: the
-- inbound tickets, not removed, not pesagem avulsa, with a final weight above 0
-- and at least one of these discounts frozen as moisture with kilograms above 0
-- (the same rule as find_inbound_totals' final_kg_with_moisture), in 60 kg sacas.
WITH dried AS (
  SELECT t.id, t.company_id, t.final_weight_grams,
         COALESCE(
           (SELECT ml.harvest_id FROM inventory.movement_lines ml
            WHERE ml.movement_id = k.stock_movement_id ORDER BY ml.line LIMIT 1),
           k.harvest_id) AS harvest_id
  FROM weighing.tickets t
  JOIN weighing.ticket_stock k ON k.ticket_id = t.id
  WHERE t.direction = 'inbound' AND t.deleted_at IS NULL AND NOT t.third_party
    AND t.final_weight_grams > 0
    AND EXISTS (
      SELECT 1 FROM weighing.ticket_discounts d
      JOIN weighing.discount_aliases da ON da.id = d.alias_id
      WHERE d.ticket_id = t.id AND d.moisture IS NULL AND da.moisture
        AND d.weight_grams > 0)
)
SELECT dr.company_id,
       COALESCE(h.name, 'sem safra ou não lançado') AS safra,
       count(*) AS tickets_secos,
       round(sum(dr.final_weight_grams) / 60000.0, 2) AS sacas_secas
FROM dried dr
LEFT JOIN inventory.harvests h ON h.id = dr.harvest_id
GROUP BY dr.company_id, safra
ORDER BY dr.company_id, safra;

ROLLBACK;
