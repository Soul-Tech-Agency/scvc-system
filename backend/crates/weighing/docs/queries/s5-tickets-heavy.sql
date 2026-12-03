\pset pager off
-- S-5 (user decision 2026-12-03 on weight limits): heavy scale tickets and heavy farm loads
-- already in the system, before the limits are enforced.
--
-- The decided limits: 100 t is the cap; a confirmation from 80 t gross on a scale ticket and
-- from 60 t net on a farm load, inclusive; tickets imported from the scale at 80 t or more, and
-- above 100 t, are accepted and marked for review.
--
-- What it gives, for one company (:company_id) or every company (empty):
--   1. the inputs as understood and the companies counted;
--   2. each scale ticket with a gross weight of 80 t or more: company, scale, code, the scale's
--      id, direction, gross, tare and net kg, the second weighing (São Paulo time), stock
--      status, removed or not, and how it entered (the actor of its weighing.ticket.register
--      audit record: the scale's integration key, a user by hand, or the assistant);
--   3. a summary of the tickets per company: 80 to 100 t, above 100 t (removed tickets left
--      out of the counts);
--   4. each farm load (farming harvest record, not removed) with a net weight of 60 t or more:
--      company, field, safra, date, net and final kg, the ticket code typed on it;
--   5. a summary of the loads per company: 60 to 100 t, above 100 t (should be 0: the farm
--      already caps a load at 100 t).
-- Only counts and ids: no producer names, no plates, no notes.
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
--     -v company_id='' -f s5-tickets-heavy.sql
--
-- Schema: production lineage build/first-round @ 53779c41.

\if :{?company_id}
\else
\set company_id ''
\endif

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';
SET LOCAL idle_in_transaction_session_timeout = '120s';
SET LOCAL TimeZone = 'America/Sao_Paulo';

-- 1. Inputs
SELECT NULLIF(btrim(:'company_id'), '')::uuid AS company_filter,
       (SELECT name FROM party.companies WHERE id = NULLIF(btrim(:'company_id'), '')::uuid) AS company_filter_name,
       (SELECT count(DISTINCT t.company_id) FROM weighing.tickets t
        WHERE t.gross_weight_kg >= 80000
          AND (NULLIF(btrim(:'company_id'), '')::uuid IS NULL OR t.company_id = NULLIF(btrim(:'company_id'), '')::uuid))
         AS companies_with_heavy_tickets,
       (SELECT count(DISTINCT h.company_id) FROM farming.harvest_records h
        WHERE h.deleted_at IS NULL AND h.net_grams >= 60000000
          AND (NULLIF(btrim(:'company_id'), '')::uuid IS NULL OR h.company_id = NULLIF(btrim(:'company_id'), '')::uuid))
         AS companies_with_heavy_loads;

-- 2. Scale tickets with a gross weight of 80 t or more
SELECT t.company_id,
       co.name AS company,
       sc.name AS scale,
       t.scale_code,
       t.external_id,
       t.id AS ticket_id,
       t.direction,
       CASE WHEN t.gross_weight_kg > 100000 THEN '> 100 t' ELSE '80 a 100 t' END AS band,
       t.gross_weight_kg,
       t.tare_weight_kg,
       t.net_weight_kg,
       to_char(t.second_weighing_at, 'DD/MM/YYYY HH24:MI') AS weighed_at,
       s.stock_status,
       t.deleted_at IS NOT NULL AS removed,
       COALESCE((
         SELECT CASE
                  WHEN c.assistant_connection_id IS NOT NULL THEN 'assistente'
                  WHEN c.actor_kind = 'integration' THEN 'balança (chave de integração)'
                  WHEN c.actor_kind = 'user' THEN 'à mão (usuário)'
                  ELSE c.actor_kind
                END
         FROM audit.change_records c
         WHERE c.entity = 'ticket'
           AND c.entity_id = t.id
           AND c.action = 'weighing.ticket.register'
           AND c.company_id = t.company_id
         ORDER BY c.occurred_at
         LIMIT 1), 'sem registro de auditoria') AS entered_by
FROM weighing.tickets t
JOIN weighing.scales sc ON sc.id = t.scale_id
LEFT JOIN party.companies co ON co.id = t.company_id
LEFT JOIN weighing.ticket_stock s ON s.ticket_id = t.id
WHERE t.gross_weight_kg >= 80000
  AND (NULLIF(btrim(:'company_id'), '')::uuid IS NULL OR t.company_id = NULLIF(btrim(:'company_id'), '')::uuid)
ORDER BY co.name, t.company_id, t.gross_weight_kg DESC, t.second_weighing_at;

-- 3. Summary of the tickets per company (removed tickets left out)
SELECT t.company_id,
       co.name AS company,
       count(*) FILTER (WHERE t.gross_weight_kg <= 100000) AS tickets_80_to_100_t,
       count(*) FILTER (WHERE t.gross_weight_kg > 100000) AS tickets_above_100_t,
       count(*) AS tickets_80_t_or_more,
       max(t.gross_weight_kg) AS heaviest_gross_kg
FROM weighing.tickets t
LEFT JOIN party.companies co ON co.id = t.company_id
WHERE t.gross_weight_kg >= 80000
  AND t.deleted_at IS NULL
  AND (NULLIF(btrim(:'company_id'), '')::uuid IS NULL OR t.company_id = NULLIF(btrim(:'company_id'), '')::uuid)
GROUP BY t.company_id, co.name
ORDER BY co.name, t.company_id;

-- 4. Farm loads with a net weight of 60 t or more
SELECT h.company_id,
       co.name AS company,
       h.id AS harvest_record_id,
       f.name AS field,
       hv.name AS safra,
       to_char(h.harvested_on, 'DD/MM/YYYY') AS harvested_on,
       CASE WHEN h.net_grams > 100000000 THEN '> 100 t' ELSE '60 a 100 t' END AS band,
       round(h.net_grams / 1000.0, 3) AS net_kg,
       round(h.final_grams / 1000.0, 3) AS final_kg,
       h.ticket_code
FROM farming.harvest_records h
JOIN farming.plantings p ON p.id = h.planting_id
JOIN farming.fields f ON f.id = p.field_id
LEFT JOIN inventory.harvests hv ON hv.id = p.harvest_id
LEFT JOIN party.companies co ON co.id = h.company_id
WHERE h.deleted_at IS NULL
  AND h.net_grams >= 60000000
  AND (NULLIF(btrim(:'company_id'), '')::uuid IS NULL OR h.company_id = NULLIF(btrim(:'company_id'), '')::uuid)
ORDER BY co.name, h.company_id, h.net_grams DESC, h.harvested_on;

-- 5. Summary of the loads per company
SELECT h.company_id,
       co.name AS company,
       count(*) FILTER (WHERE h.net_grams <= 100000000) AS loads_60_to_100_t,
       count(*) FILTER (WHERE h.net_grams > 100000000) AS loads_above_100_t,
       count(*) AS loads_60_t_or_more,
       round(max(h.net_grams) / 1000.0, 3) AS heaviest_net_kg
FROM farming.harvest_records h
LEFT JOIN party.companies co ON co.id = h.company_id
WHERE h.deleted_at IS NULL
  AND h.net_grams >= 60000000
  AND (NULLIF(btrim(:'company_id'), '')::uuid IS NULL OR h.company_id = NULLIF(btrim(:'company_id'), '')::uuid)
GROUP BY h.company_id, co.name
ORDER BY co.name, h.company_id;

ROLLBACK;
