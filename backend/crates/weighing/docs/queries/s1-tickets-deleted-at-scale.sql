\pset pager off
-- S-1 (ADR 0008, Delta 1 of 2026-12-03): tickets of one scale that are in the system but no
-- longer exist in the scale program, with what is linked to each one.
--
-- What it lists: every ticket of the scale given in :scale_id, not removed in the system,
-- received before :exported_at, whose external_id (the scale's Tickets.Id) is NOT in the list
-- of ids exported from the scale computer (:live_ids). For each one: producer, product, safra,
-- weights, stock status, whether the scale's TicketsLog has an EXCLUSÃO row for it (:deleted_log),
-- and every link the automatic reversal of Delta 1 looks at:
--   sale        finance.sales of the ticket (outbound, company's own stock): status, contract,
--               fixations, its receivable (amount and settled, cents), the NF-e issued for it;
--   withdrawal  finance.withdrawals of the ticket (outbound, a producer's grain): status and its
--               fee receivable;
--   freight     finance.freights of the ticket and its payable;
--   service     the service contract (drying/cleaning) the ticket is linked to, and whether a
--               statement already billed it;
--   closing     a harvest closing that took the ticket (sobra técnica);
--   consumed    inbound ticket in the stock: the owner's balance now in the same product and
--               safra, what it would be after reversing this ticket alone, and after reversing
--               every listed entry of the same owner, product and safra up to this one (oldest
--               first). Below zero means the grain was already sold, bought or withdrawn:
--               inventory refuses the reversal.
--   purchases   inbound: the producer's purchases (contract, fixation, Funrural withheld) in the
--               same product and safra on or after the ticket's date. Informative: a producer's
--               grain is one balance, never split by ticket, so these are not tied to this ticket.
-- would_auto is what Delta 1 would do with the ticket today (true = reverse automatically,
-- false = "Exclusões para revisar"). It is information only: this query changes nothing.
--
-- Read only: one READ ONLY transaction, rolled back at the end; no writes, no DDL, no temporary
-- tables. It gives up after 60 s, or after 5 s waiting for a lock. Do not run it during a deploy
-- or a migration.
--
-- Personal data: the output has producers' names. Read it on screen; do not redirect it to a
-- file (or delete the file right after), do not paste it into AI assistants, chats, tickets or
-- commits, and share it only with the company that owns the scale.
--
-- Inputs, all psql variables:
--   scale_id          the scale's id in the system (Balanças screen, or the scale app's setup).
--   exported_at       when the ids were exported at the scale, with the offset
--                     (e.g. 2026-12-04 10:30:00-03). Tickets received after it are left out, so a
--                     ticket weighed after the export is never listed as deleted.
--   live_ids_file     the file with the scale's Tickets.Id, one per line (export D). Read inside
--                     psql, never passed on the command line, so its size has no limit. Anything
--                     that is not a whole number is ignored (headers, dashes, "rows affected"),
--                     so an SSMS or sqlcmd export works.
--   deleted_log_file  the file with the scale's TicketsLog EXCLUSÃO rows as "Id;DataAlteracao",
--                     one per line (export E; DataAlteracao as the scale wrote it, local time of
--                     the scale PC).
-- A missing or unreadable file counts as empty: 0 ids in the check row, and no listing.
--
-- How to run (bash, Git Bash or WSL, in the folder with the two .txt files):
--   psql "$DATABASE_URL" -X -P pager=off -v ON_ERROR_STOP=1 \
--     -v scale_id='00000000-0000-0000-0000-000000000000' \
--     -v exported_at='2026-12-04 10:30:00-03' \
--     -v live_ids_file=bj-ticket-ids.txt -v deleted_log_file=bj-deleted.txt \
--     -f s1-tickets-deleted-at-scale.sql
--
-- The first result is a check of the inputs. Read it first:
--   - company_name is the company that owns the scale: confirm it is the one you mean before
--     reading the listing;
--   - live_ids_parsed must equal the number of tickets counted at the scale (export F);
--   - exported_at is shown as understood, in São Paulo time.
-- With 0 live ids the listing is empty on purpose (an empty export would otherwise list every
-- ticket).
--
-- Schema: production lineage build/first-round @ 58ac321b. Weights in kg, amounts in cents.

\set live_ids `cat :'live_ids_file' 2>/dev/null | tr -d '\r' | paste -sd, -`
\set deleted_log `cat :'deleted_log_file' 2>/dev/null | tr -d '\r' | paste -sd, -`

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';
SET LOCAL idle_in_transaction_session_timeout = '120s';
SET LOCAL TimeZone = 'America/Sao_Paulo';

WITH live AS (
  SELECT DISTINCT btrim(x) AS external_id
  FROM regexp_split_to_table(:'live_ids', ',') AS x
  WHERE btrim(x) ~ '^[0-9]+$'
),
deleted_log AS (
  SELECT btrim(split_part(btrim(x), ';', 1)) AS external_id,
         max(btrim(split_part(btrim(x), ';', 2))) AS deleted_at_scale
  FROM regexp_split_to_table(:'deleted_log', ',') AS x
  WHERE btrim(x) ~ '^[0-9]+;'
  GROUP BY 1
),
scale_tickets AS (
  SELECT t.id
  FROM weighing.tickets t
  WHERE t.scale_id = :'scale_id'::uuid
    AND t.deleted_at IS NULL
    AND t.created_at <= :'exported_at'::timestamptz
)
SELECT sc.company_id,
       co.name AS company_name,
       sc.name AS scale_name,
       :'exported_at'::timestamptz AS exported_at,
       (SELECT count(*) FROM live) AS live_ids_parsed,
       (SELECT min(external_id::bigint) FROM live) AS live_min_id,
       (SELECT max(external_id::bigint) FROM live) AS live_max_id,
       (SELECT count(*) FROM deleted_log) AS deleted_log_ids_parsed,
       (SELECT count(*) FROM scale_tickets) AS system_tickets_of_scale
FROM (SELECT 1) one
LEFT JOIN weighing.scales sc ON sc.id = :'scale_id'::uuid
LEFT JOIN party.companies co ON co.id = sc.company_id;

WITH live AS (
  SELECT DISTINCT btrim(x) AS external_id
  FROM regexp_split_to_table(:'live_ids', ',') AS x
  WHERE btrim(x) ~ '^[0-9]+$'
),
deleted_log AS (
  SELECT btrim(split_part(btrim(x), ';', 1)) AS external_id,
         max(btrim(split_part(btrim(x), ';', 2))) AS deleted_at_scale
  FROM regexp_split_to_table(:'deleted_log', ',') AS x
  WHERE btrim(x) ~ '^[0-9]+;'
  GROUP BY 1
),
missing AS (
  SELECT t.*
  FROM weighing.tickets t
  WHERE t.scale_id = :'scale_id'::uuid
    AND t.deleted_at IS NULL
    AND t.created_at <= :'exported_at'::timestamptz
    AND EXISTS (SELECT 1 FROM live)
    AND NOT EXISTS (SELECT 1 FROM live l WHERE l.external_id = btrim(t.external_id))
),
stock_line AS (
  SELECT m.id AS ticket_id,
         ml.product_id,
         ml.owner_id,
         ml.harvest_id,
         ml.quantity,
         b.quantity AS balance_now,
         sum(CASE WHEN ml.quantity > 0 THEN ml.quantity ELSE 0 END) OVER (
           PARTITION BY ml.company_id, ml.product_id, ml.owner_id, ml.harvest_id
           ORDER BY m.second_weighing_at, m.external_id
         ) AS entries_reversed_so_far
  FROM missing m
  JOIN weighing.ticket_stock s ON s.ticket_id = m.id
  JOIN inventory.movement_lines ml ON ml.movement_id = s.stock_movement_id AND ml.line = 1
  LEFT JOIN inventory.stock_balances b
    ON b.company_id = ml.company_id
   AND b.product_id = ml.product_id
   AND b.owner_id IS NOT DISTINCT FROM ml.owner_id
   AND b.harvest_id IS NOT DISTINCT FROM ml.harvest_id
  WHERE s.stock_status IN ('posted', 'reversal_requested')
),
title_totals AS (
  SELECT CASE t.origin WHEN 'sale_allocation' THEN 'sale' ELSE t.origin END AS origin,
         COALESCE(a.sale_id, t.origin_id) AS origin_id,
         sum(i.amount)::bigint AS amount,
         sum(i.settled)::bigint AS settled
  FROM finance.titles t
  JOIN finance.installments i ON i.title_id = t.id
  LEFT JOIN finance.sale_allocations a
    ON t.origin = 'sale_allocation' AND a.id = t.origin_id AND a.company_id = t.company_id
  WHERE t.deleted_at IS NULL
    AND t.reversed_by_offset_id IS NULL
    AND ((t.origin IN ('sale', 'sale_allocation')
          AND COALESCE(a.sale_id, t.origin_id) IN (SELECT id FROM finance.sales WHERE ticket_id IN (SELECT id FROM missing)))
      OR (t.origin = 'withdrawal'
          AND t.origin_id IN (SELECT id FROM finance.withdrawals WHERE ticket_id IN (SELECT id FROM missing)))
      OR (t.origin = 'freight'
          AND t.origin_id IN (SELECT id FROM finance.freights WHERE ticket_id IN (SELECT id FROM missing))))
  GROUP BY 1, 2
),
sale_links AS (
  SELECT sa.ticket_id,
         string_agg(
           'venda ' || sa.status
           || coalesce(', contrato ' || coalesce(c.number, c.id::text), '')
           || CASE WHEN EXISTS (SELECT 1 FROM finance.sale_items si
                                WHERE si.sale_id = sa.id AND si.fixation_id IS NOT NULL)
                   THEN ', com fixação' ELSE '' END
           || coalesce(', título ' || tt.amount || ' (baixado ' || tt.settled || ')', '')
           || coalesce((SELECT ', NF-e ' || string_agg(coalesce(inv.series || '-', '') || inv.number
                                                       || ' ' || ii.status, '; ')
                        FROM fiscal.issued_invoices ii
                        JOIN fiscal.invoices inv ON inv.id = ii.invoice_id
                        WHERE ii.sale_id = sa.id
                          AND ii.status IN ('processing', 'authorized')), ''),
           ' | ') AS sale,
         bool_or(c.id IS NOT NULL
                 OR tt.origin_id IS NOT NULL
                 OR EXISTS (SELECT 1 FROM finance.sale_items si
                            WHERE si.sale_id = sa.id AND si.fixation_id IS NOT NULL)
                 OR EXISTS (SELECT 1 FROM fiscal.issued_invoices ii
                            WHERE ii.sale_id = sa.id
                              AND ii.status IN ('processing', 'authorized'))) AS blocks
  FROM finance.sales sa
  LEFT JOIN finance.contracts c ON c.id = sa.contract_id
  LEFT JOIN title_totals tt ON tt.origin = 'sale' AND tt.origin_id = sa.id
  WHERE sa.ticket_id IN (SELECT id FROM missing)
    AND sa.status <> 'canceled'
  GROUP BY sa.ticket_id
),
withdrawal_links AS (
  SELECT w.ticket_id,
         string_agg('retirada ' || w.status
                    || coalesce(', título ' || tt.amount || ' (baixado ' || tt.settled || ')', ''),
                    ' | ') AS withdrawal,
         bool_or(tt.origin_id IS NOT NULL) AS blocks
  FROM finance.withdrawals w
  LEFT JOIN title_totals tt ON tt.origin = 'withdrawal' AND tt.origin_id = w.id
  WHERE w.ticket_id IN (SELECT id FROM missing)
    AND w.status <> 'canceled'
  GROUP BY w.ticket_id
),
freight_links AS (
  SELECT f.ticket_id,
         string_agg('frete ' || f.terms
                    || coalesce(', título ' || tt.amount || ' (baixado ' || tt.settled || ')', ''),
                    ' | ') AS freight
  FROM finance.freights f
  LEFT JOIN title_totals tt ON tt.origin = 'freight' AND tt.origin_id = f.id
  WHERE f.ticket_id IN (SELECT id FROM missing)
    AND f.deleted_at IS NULL
  GROUP BY f.ticket_id
),
service_links AS (
  SELECT l.ticket_id,
         string_agg('contrato de serviço ' || sc.number
                    || CASE WHEN l.statement_id IS NULL THEN ', não faturado' ELSE ', faturado' END,
                    ' | ') AS service
  FROM finance.service_ticket_links l
  JOIN finance.service_contracts sc ON sc.id = l.service_contract_id
  WHERE l.ticket_id IN (SELECT id FROM missing)
  GROUP BY l.ticket_id
),
closing_links AS (
  SELECT ct.ticket_id,
         string_agg('fechamento de safra ' || to_char(hc.closed_at AT TIME ZONE 'America/Sao_Paulo',
                                                       'DD/MM/YYYY')
                    || CASE WHEN hc.reopened_at IS NULL THEN '' ELSE ' (reaberto)' END,
                    ' | ') AS closing
  FROM finance.harvest_closing_tickets ct
  JOIN finance.harvest_closings hc ON hc.id = ct.closing_id
  WHERE ct.ticket_id IN (SELECT id FROM missing)
  GROUP BY ct.ticket_id
),
producer_purchases AS (
  SELECT m.id AS ticket_id,
         count(p.id) AS purchases,
         count(p.id) FILTER (WHERE p.contract_id IS NOT NULL) AS with_contract,
         count(p.id) FILTER (WHERE EXISTS (SELECT 1 FROM finance.purchase_withholdings pw
                                           WHERE pw.purchase_id = p.id
                                             AND pw.status = 'withheld')) AS with_withholding
  FROM missing m
  JOIN stock_line sl ON sl.ticket_id = m.id
  JOIN finance.purchases p
    ON p.company_id = m.company_id
   AND p.producer_id = sl.owner_id
   AND p.product_id = sl.product_id
   AND p.harvest_id IS NOT DISTINCT FROM sl.harvest_id
   AND p.purchased_on >= (m.second_weighing_at AT TIME ZONE 'America/Sao_Paulo')::date
   AND p.status IN ('pending', 'priced')
  WHERE m.direction = 'inbound'
  GROUP BY m.id
)
SELECT m.scale_code,
       m.external_id,
       m.id AS ticket_id,
       CASE m.direction WHEN 'inbound' THEN 'entrada' ELSE 'saída' END AS direction,
       to_char(m.second_weighing_at AT TIME ZONE 'America/Sao_Paulo', 'DD/MM/YYYY HH24:MI') AS weighed_at,
       to_char(m.created_at AT TIME ZONE 'America/Sao_Paulo', 'DD/MM/YYYY HH24:MI') AS received_at,
       coalesce(pa.name, CASE WHEN pal.own_stock THEN 'Estoque próprio' END, tp.name) AS producer,
       pal.external_id AS producer_code_at_scale,
       coalesce(pr.name, tpr.name) AS product,
       h.name AS safra,
       m.gross_weight_kg,
       m.tare_weight_kg,
       m.net_weight_kg,
       round(m.final_weight_grams / 1000.0, 3) AS final_weight_kg,
       round(s.stock_weight_grams / 1000.0, 3) AS stock_weight_kg,
       s.stock_status,
       m.third_party,
       dl.external_id IS NOT NULL AS in_deletion_log,
       dl.deleted_at_scale,
       sl_.sale,
       wl.withdrawal,
       fl.freight,
       svl.service,
       cl.closing,
       CASE WHEN m.direction = 'inbound' AND st.ticket_id IS NOT NULL
            THEN round(st.balance_now / 1000.0, 3) END AS owner_balance_now_kg,
       CASE WHEN m.direction = 'inbound' AND st.ticket_id IS NOT NULL
            THEN round((coalesce(st.balance_now, 0) - st.quantity) / 1000.0, 3) END
         AS owner_balance_after_reversal_kg,
       CASE WHEN m.direction = 'inbound' AND st.ticket_id IS NOT NULL
            THEN round((coalesce(st.balance_now, 0) - st.entries_reversed_so_far) / 1000.0, 3) END
         AS owner_balance_after_listed_reversals_kg,
       pp.purchases AS producer_purchases_since,
       pp.with_contract AS producer_purchases_with_contract,
       pp.with_withholding AS producer_purchases_with_withholding,
       s.stock_status NOT IN ('requested', 'reversal_requested')
         AND NOT coalesce(sl_.blocks, false)
         AND NOT coalesce(wl.blocks, false)
         AND fl.ticket_id IS NULL
         AND svl.ticket_id IS NULL
         AND cl.ticket_id IS NULL
         AND NOT (m.direction = 'inbound' AND st.ticket_id IS NOT NULL
                  AND coalesce(st.balance_now, 0) - st.entries_reversed_so_far < 0) AS would_auto
FROM missing m
LEFT JOIN weighing.ticket_stock s ON s.ticket_id = m.id
LEFT JOIN weighing.ticket_participants tp ON tp.ticket_id = m.id AND tp.partner_type = 'producer'
LEFT JOIN weighing.participant_aliases pal ON pal.id = tp.alias_id
LEFT JOIN party.partners pa ON pa.id = pal.partner_id
LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = m.id
LEFT JOIN weighing.product_aliases pra ON pra.id = tpr.alias_id
LEFT JOIN inventory.products pr ON pr.id = pra.product_id
LEFT JOIN stock_line st ON st.ticket_id = m.id
LEFT JOIN inventory.harvests h ON h.id = coalesce(st.harvest_id, s.harvest_id)
LEFT JOIN deleted_log dl ON dl.external_id = btrim(m.external_id)
LEFT JOIN sale_links sl_ ON sl_.ticket_id = m.id
LEFT JOIN withdrawal_links wl ON wl.ticket_id = m.id
LEFT JOIN freight_links fl ON fl.ticket_id = m.id
LEFT JOIN service_links svl ON svl.ticket_id = m.id
LEFT JOIN closing_links cl ON cl.ticket_id = m.id
LEFT JOIN producer_purchases pp ON pp.ticket_id = m.id
ORDER BY m.second_weighing_at, m.external_id;

ROLLBACK;
