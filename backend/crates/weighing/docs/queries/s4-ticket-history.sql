\pset pager off
-- S-4 (ADR 0008): the stock history of one scale ticket, to see who or what reversed it and when.
--
-- What it gives, for the ticket :external_id of the scale :scale_id:
--   1. the ticket: company and scale names, code, direction, weighing and arrival times,
--      removed or not, stock status, the safra a user chose (empty = inventory picks it);
--   2. its stock movements: the ticket's entry or exit and any reversal of it, with dates, the
--      product, the safra each line landed on, and the quantity in kg. The safra of an outbound
--      ticket is chosen by inventory at posting and lives on the movement, not on the ticket;
--   3. the audit records of the ticket, its movements, its sale or withdrawal and their titles:
--      time, action, entity, who kind (user, integration key, system, assistant) and the
--      request's route. No names, no before/after data, no personal fields, no free text.
--      actor_id is the user's or key's id (no name), to look up in Membros or Chaves;
--   4. the ticket's sale or withdrawal in finance, its status, and when its title was removed.
--
-- Personal data: a company registered by its CPF (a farm) has a person's name as its company
-- name. Read the output on screen; do not save it to a file (or delete the file right after),
-- and do not paste it into AI assistants, chats or tickets.
--
-- Read only: one READ ONLY transaction, rolled back at the end; no writes, no DDL, no temporary
-- tables. It gives up after 60 s, after 5 s waiting for a lock, or after 120 s idle in the
-- transaction. Do not run it during a deploy or a migration.
--
-- How to run:
--   psql -h 127.0.0.1 -U leitura -d scvc -X -P pager=off -v ON_ERROR_STOP=1 \
--     -v scale_id='01a18e22-019d-73c4-9c7a-98fa5c851663' -v external_id='31171' \
--     -f s4-ticket-history.sql
--
-- Schema: production lineage build/first-round @ 53779c41.

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';
SET LOCAL idle_in_transaction_session_timeout = '120s';
SET LOCAL TimeZone = 'America/Sao_Paulo';

-- 1. The ticket
SELECT co.name AS company,
       sc.name AS scale,
       t.id AS ticket_id,
       t.scale_code,
       t.external_id,
       t.direction,
       to_char(t.second_weighing_at, 'DD/MM/YYYY HH24:MI:SS') AS weighed_at,
       to_char(t.created_at, 'DD/MM/YYYY HH24:MI:SS') AS received_at,
       to_char(t.deleted_at, 'DD/MM/YYYY HH24:MI:SS') AS removed_in_system_at,
       s.stock_status,
       s.stock_movement_id,
       s.stock_rejection,
       h.name AS safra_chosen_by_user
FROM weighing.tickets t
JOIN weighing.scales sc ON sc.id = t.scale_id
LEFT JOIN party.companies co ON co.id = t.company_id
LEFT JOIN weighing.ticket_stock s ON s.ticket_id = t.id
LEFT JOIN inventory.harvests h ON h.id = s.harvest_id
WHERE t.scale_id = :'scale_id'::uuid
  AND t.external_id = btrim(:'external_id');

-- 2. Its stock movements and their reversals
WITH ticket AS (
  SELECT t.id, t.company_id
  FROM weighing.tickets t
  WHERE t.scale_id = :'scale_id'::uuid
    AND t.external_id = btrim(:'external_id')
),
moves AS (
  SELECT m.*
  FROM inventory.movements m
  JOIN ticket t ON t.company_id = m.company_id
  WHERE m.origin = 'ticket' AND m.origin_id = t.id
  UNION ALL
  SELECT r.*
  FROM inventory.movements r
  JOIN ticket t ON t.company_id = r.company_id
  WHERE r.origin = 'reversal'
    AND r.origin_id IN (SELECT m.id FROM inventory.movements m
                        WHERE m.origin = 'ticket' AND m.origin_id = t.id)
)
SELECT mv.id AS movement_id,
       mv.kind,
       mv.origin,
       mv.origin_id,
       to_char(mv.occurred_at, 'DD/MM/YYYY HH24:MI:SS') AS occurred_at,
       to_char(mv.created_at, 'DD/MM/YYYY HH24:MI:SS') AS recorded_at,
       p.name AS product,
       h.name AS safra,
       ml.owner_id IS NULL AS company_own_stock,
       round(ml.quantity / 1000.0, 3) AS quantity_kg
FROM moves mv
LEFT JOIN inventory.movement_lines ml ON ml.movement_id = mv.id
LEFT JOIN inventory.products p ON p.id = ml.product_id
LEFT JOIN inventory.harvests h ON h.id = ml.harvest_id
ORDER BY mv.created_at, mv.id, ml.line;

-- 3. The audit records (no names, no data, no personal fields)
WITH ticket AS (
  SELECT t.id, t.company_id
  FROM weighing.tickets t
  WHERE t.scale_id = :'scale_id'::uuid
    AND t.external_id = btrim(:'external_id')
),
movement_ids AS (
  SELECT m.id FROM inventory.movements m JOIN ticket t ON t.company_id = m.company_id
  WHERE m.origin = 'ticket' AND m.origin_id = t.id
),
reversal_ids AS (
  SELECT r.id FROM inventory.movements r JOIN ticket t ON t.company_id = r.company_id
  WHERE r.origin = 'reversal' AND r.origin_id IN (SELECT id FROM movement_ids)
),
commercial_ids AS (
  SELECT sa.id FROM finance.sales sa JOIN ticket t ON t.id = sa.ticket_id
  UNION ALL
  SELECT w.id FROM finance.withdrawals w JOIN ticket t ON t.id = w.ticket_id
),
title_ids AS (
  SELECT ti.id FROM finance.titles ti
  WHERE ti.origin IN ('sale', 'withdrawal') AND ti.origin_id IN (SELECT id FROM commercial_ids)
),
ids AS (
  SELECT id FROM ticket
  UNION SELECT id FROM movement_ids
  UNION SELECT id FROM reversal_ids
  UNION SELECT id FROM commercial_ids
  UNION SELECT id FROM title_ids
)
SELECT to_char(c.occurred_at, 'DD/MM/YYYY HH24:MI:SS') AS occurred_at,
       c.action,
       c.entity,
       c.entity_id,
       CASE WHEN c.assistant_connection_id IS NOT NULL THEN 'assistant' ELSE c.actor_kind END AS actor_kind,
       c.actor_id,
       rr.method,
       rr.route,
       rr.status AS http_status,
       c.request_id
FROM audit.change_records c
LEFT JOIN LATERAL (
  SELECT r.method, r.route, r.status
  FROM audit.request_records r
  WHERE r.company_id = c.company_id
    AND r.request_id = c.request_id
    AND r.occurred_at BETWEEN c.occurred_at - interval '1 hour' AND c.occurred_at + interval '1 hour'
  LIMIT 1
) rr ON true
WHERE c.company_id = (SELECT company_id FROM ticket)
  AND c.entity IN ('ticket', 'movement', 'sale', 'withdrawal', 'title')
  AND c.entity_id IN (SELECT id FROM ids)
ORDER BY c.occurred_at, c.id;

-- 4. Its sale or withdrawal in finance
WITH ticket AS (
  SELECT t.id
  FROM weighing.tickets t
  WHERE t.scale_id = :'scale_id'::uuid
    AND t.external_id = btrim(:'external_id')
),
commercial AS (
  SELECT 'venda' AS kind, sa.id, sa.status, sa.movement_id, sa.created_at, sa.quantity, sa.harvest_id
  FROM finance.sales sa JOIN ticket t ON t.id = sa.ticket_id
  UNION ALL
  SELECT 'retirada', w.id, w.status, w.movement_id, w.created_at, w.quantity, w.harvest_id
  FROM finance.withdrawals w JOIN ticket t ON t.id = w.ticket_id
)
SELECT cm.kind,
       cm.id,
       cm.status,
       to_char(cm.created_at, 'DD/MM/YYYY HH24:MI:SS') AS created_at,
       round(cm.quantity / 1000.0, 3) AS quantity_kg,
       h.name AS safra,
       to_char(rv.occurred_at, 'DD/MM/YYYY HH24:MI:SS') AS stock_reversed_at,
       ti.id AS title_id,
       to_char(ti.deleted_at, 'DD/MM/YYYY HH24:MI:SS') AS title_removed_at
FROM commercial cm
LEFT JOIN inventory.harvests h ON h.id = cm.harvest_id
LEFT JOIN inventory.movements rv ON rv.origin = 'reversal' AND rv.origin_id = cm.movement_id
LEFT JOIN finance.titles ti
  ON ti.origin = CASE cm.kind WHEN 'venda' THEN 'sale' ELSE 'withdrawal' END
 AND ti.origin_id = cm.id
ORDER BY cm.created_at;

ROLLBACK;
