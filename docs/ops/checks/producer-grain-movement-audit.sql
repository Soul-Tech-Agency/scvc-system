-- Read-only. Audits one producer's grain stock for one product and harvest (and "sem safra"), from every table that moves it:
--   psql "$DATABASE_URL" -X -v ON_ERROR_STOP=1 \
--        -v company_id=<company uuid> \
--        -v producer='<partner uuid, or part of the name>' \
--        -v product='<product uuid, or part of the name>' \
--        -v harvest='<harvest uuid, or part of the name>' \
--        -v tickets='<ticket codes to inspect whatever their owner, comma separated, or empty>' \
--        -f docs/ops/checks/producer-grain-movement-audit.sql
-- Example: -v producer='Marco Filho' -v product='Milho' -v harvest='safrinha 2026' -v tickets='1044,1085,1093,1129'
-- Every variable is required (tickets may be ''). A value is an exact uuid, or at least 3 characters matched against any
-- part of the name, case-insensitive (% and _ are taken literally); check section 1 first.
-- Quantities: kg and sc (60 kg). Dates in Brasília time. It shows only what the app's screens show: names, ticket codes,
-- dates, quantities, contract numbers, and the movement reason. Keep the output outside the repository.
BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';
SET LOCAL idle_in_transaction_session_timeout = '5min';

\echo '== 1. What the parameters matched (partners, products, harvests)'
WITH prm AS (
    SELECT :'company_id'::uuid AS company_id, trim(:'producer') AS producer,
           CASE WHEN length(trim(:'producer')) >= 3
                THEN '%' || replace(replace(replace(trim(:'producer'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS producer_like, trim(:'product') AS product,
           CASE WHEN length(trim(:'product')) >= 3
                THEN '%' || replace(replace(replace(trim(:'product'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS product_like, trim(:'harvest') AS harvest,
           CASE WHEN length(trim(:'harvest')) >= 3
                THEN '%' || replace(replace(replace(trim(:'harvest'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS harvest_like
)
SELECT 'partner' AS matched, p.id, p.name, p.deleted_at IS NOT NULL AS removed, p.merged_into_partner_id::text AS detail
FROM party.partners p, prm
WHERE p.company_id = prm.company_id
  AND (p.id::text = prm.producer OR p.name ILIKE prm.producer_like)
UNION ALL
SELECT 'product', pr.id, pr.name, pr.deleted_at IS NOT NULL, pr.category || '/' || coalesce(pr.subcategory, '') || '/' || pr.unit
FROM inventory.products pr, prm
WHERE pr.company_id = prm.company_id
  AND (pr.id::text = prm.product OR pr.name ILIKE prm.product_like)
UNION ALL
SELECT 'harvest', h.id, h.name, h.deleted_at IS NOT NULL, h.crop || ' ' || h.season || ' ' || h.starts_on || '..' || coalesce(h.ends_on::text, '')
FROM inventory.harvests h, prm
WHERE h.company_id = prm.company_id
  AND (h.id::text = prm.harvest OR h.name ILIKE prm.harvest_like)
ORDER BY 1, 3;

\echo '== 2. Balances of the producer for the product, in every harvest: stored balance vs. sum of the ledger lines'
WITH prm AS (
    SELECT :'company_id'::uuid AS company_id, trim(:'producer') AS producer,
           CASE WHEN length(trim(:'producer')) >= 3
                THEN '%' || replace(replace(replace(trim(:'producer'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS producer_like, trim(:'product') AS product,
           CASE WHEN length(trim(:'product')) >= 3
                THEN '%' || replace(replace(replace(trim(:'product'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS product_like
),
who AS (
    SELECT p.id, p.name FROM party.partners p, prm
    WHERE p.company_id = prm.company_id AND (p.id::text = prm.producer OR p.name ILIKE prm.producer_like)
),
prod AS (
    SELECT pr.id, pr.name FROM inventory.products pr, prm
    WHERE pr.company_id = prm.company_id AND (pr.id::text = prm.product OR pr.name ILIKE prm.product_like)
),
ledger AS (
    SELECT l.owner_id, l.product_id, l.harvest_id, sum(l.quantity) AS quantity, count(*) AS lines
    FROM inventory.movement_lines l, prm
    WHERE l.company_id = prm.company_id
      AND l.owner_id IN (SELECT id FROM who)
      AND l.product_id IN (SELECT id FROM prod)
    GROUP BY l.owner_id, l.product_id, l.harvest_id
),
stored AS (
    SELECT b.owner_id, b.product_id, b.harvest_id, b.quantity
    FROM inventory.stock_balances b, prm
    WHERE b.company_id = prm.company_id
      AND b.owner_id IN (SELECT id FROM who)
      AND b.product_id IN (SELECT id FROM prod)
)
SELECT w.name AS producer,
       pd.name AS product,
       coalesce(h.name, 'sem safra') AS harvest,
       round(coalesce(s.quantity, 0) / 1000.0, 3) AS balance_kg,
       round(coalesce(s.quantity, 0) / 60000.0, 2) AS balance_sc,
       round(coalesce(g.quantity, 0) / 1000.0, 3) AS ledger_kg,
       coalesce(g.lines, 0) AS ledger_lines,
       coalesce(s.quantity, 0) <> coalesce(g.quantity, 0) AS mismatch
FROM stored s
FULL JOIN ledger g ON g.owner_id = s.owner_id AND g.product_id = s.product_id
                  AND g.harvest_id IS NOT DISTINCT FROM s.harvest_id
JOIN who w ON w.id = coalesce(s.owner_id, g.owner_id)
JOIN prod pd ON pd.id = coalesce(s.product_id, g.product_id)
LEFT JOIN inventory.harvests h ON h.id = coalesce(s.harvest_id, g.harvest_id)
ORDER BY w.name, pd.name, h.starts_on NULLS FIRST, h.name;

\echo '== 3. Ledger: every stock line of the producer in the harvest and in "sem safra", in date order, with running balance'
WITH prm AS (
    SELECT :'company_id'::uuid AS company_id, trim(:'producer') AS producer,
           CASE WHEN length(trim(:'producer')) >= 3
                THEN '%' || replace(replace(replace(trim(:'producer'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS producer_like, trim(:'product') AS product,
           CASE WHEN length(trim(:'product')) >= 3
                THEN '%' || replace(replace(replace(trim(:'product'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS product_like, trim(:'harvest') AS harvest,
           CASE WHEN length(trim(:'harvest')) >= 3
                THEN '%' || replace(replace(replace(trim(:'harvest'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS harvest_like
),
who AS (
    SELECT p.id FROM party.partners p, prm
    WHERE p.company_id = prm.company_id AND (p.id::text = prm.producer OR p.name ILIKE prm.producer_like)
),
prod AS (
    SELECT pr.id FROM inventory.products pr, prm
    WHERE pr.company_id = prm.company_id AND (pr.id::text = prm.product OR pr.name ILIKE prm.product_like)
),
crop AS (
    SELECT h.id FROM inventory.harvests h, prm
    WHERE h.company_id = prm.company_id AND (h.id::text = prm.harvest OR h.name ILIKE prm.harvest_like)
),
ledger_rows AS (
    SELECT l.movement_id, l.line, l.owner_id, l.product_id, l.harvest_id, l.quantity,
           m.kind, m.origin, m.origin_id, m.transfer_purpose, m.reason, m.used_in_harvest_id, m.occurred_at, m.created_at
    FROM inventory.movement_lines l
    JOIN inventory.movements m ON m.id = l.movement_id
    CROSS JOIN prm
    WHERE l.company_id = prm.company_id
      AND l.owner_id IN (SELECT id FROM who)
      AND l.product_id IN (SELECT id FROM prod)
      AND (l.harvest_id IN (SELECT id FROM crop) OR l.harvest_id IS NULL)
)
SELECT coalesce(h.name, 'sem safra') AS bucket,
       ow.name AS owner,
       pd.name AS product,
       to_char(r.occurred_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD HH24:MI') AS occurred_at,
       to_char(r.created_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD HH24:MI') AS registered_at,
       r.kind,
       coalesce(r.transfer_purpose, '') AS purpose,
       r.origin,
       CASE r.origin
           WHEN 'ticket' THEN 'ticket ' || coalesce(t.scale_code, '?') || ' (balança ' || coalesce(t.external_id, '?') || ')'
           WHEN 'purchase' THEN 'compra de ' || coalesce(pu.purchased_on::text, '?') || ' [' || coalesce(pu.status, 'sem compra') || ']'
                                || coalesce(' contrato ' || pc.number, '')
           WHEN 'reversal' THEN 'estorno de ' || coalesce(o.kind || '/' || o.origin, '?')
                                || coalesce(' ' || o.transfer_purpose, '')
                                || ' de ' || coalesce(to_char(o.occurred_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD'), '?')
                                || coalesce(' ticket ' || ot.scale_code, '')
                                || ' (' || r.origin_id || ')'
           ELSE coalesce(r.origin_id::text, '')
       END AS origin_detail,
       CASE WHEN cl.movement_id IS NULL THEN ''
            WHEN cl.company_id <> l_company.company_id
                THEN CASE WHEN r.quantity < 0 THEN 'para outra companhia' ELSE 'de outra companhia' END
            ELSE CASE WHEN r.quantity < 0 THEN 'para ' ELSE 'de ' END
                 || CASE WHEN cl.owner_id IS NULL THEN 'estoque da companhia'
                         ELSE coalesce(cp.name, 'parceiro não encontrado') END
                 || ' / ' || CASE WHEN cl.harvest_id IS NULL THEN 'sem safra'
                                  ELSE coalesce(ch.name, 'safra não encontrada') END
       END AS transfer_counterpart,
       coalesce(r.reason, '') AS reason,
       round(r.quantity / 1000.0, 3) AS quantity_kg,
       round(r.quantity / 60000.0, 2) AS quantity_sc,
       round(sum(r.quantity) OVER w / 1000.0, 3) AS running_kg,
       round(sum(r.quantity) OVER w / 60000.0, 2) AS running_sc,
       coalesce(to_char(rv.created_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD') || ' (' || rv.id || ')', '') AS reversed_by,
       (r.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date
           >= (now() AT TIME ZONE 'America/Sao_Paulo')::date - 29 AS in_default_30_day_list,
       r.movement_id
FROM ledger_rows r
CROSS JOIN (SELECT company_id FROM prm) l_company
JOIN party.partners ow ON ow.id = r.owner_id
JOIN inventory.products pd ON pd.id = r.product_id
LEFT JOIN inventory.harvests h ON h.id = r.harvest_id
LEFT JOIN weighing.tickets t ON r.origin = 'ticket' AND t.id = r.origin_id
LEFT JOIN finance.purchases pu ON r.origin = 'purchase' AND pu.id = r.origin_id
LEFT JOIN finance.contracts pc ON pc.id = pu.contract_id
LEFT JOIN inventory.movements o ON r.origin = 'reversal' AND o.id = r.origin_id
LEFT JOIN weighing.tickets ot ON o.origin = 'ticket' AND ot.id = o.origin_id
LEFT JOIN inventory.movement_lines cl ON cl.movement_id = r.movement_id AND cl.line <> r.line
LEFT JOIN party.partners cp ON cp.id = cl.owner_id AND cp.company_id = l_company.company_id
LEFT JOIN inventory.harvests ch ON ch.id = cl.harvest_id AND ch.company_id = l_company.company_id
LEFT JOIN inventory.movements rv ON rv.origin = 'reversal' AND rv.origin_id = r.movement_id
WINDOW w AS (PARTITION BY r.owner_id, r.product_id, r.harvest_id
             ORDER BY r.occurred_at, r.created_at, r.movement_id, r.line)
ORDER BY ow.name, pd.name, h.starts_on NULLS FIRST, r.occurred_at, r.created_at, r.movement_id, r.line;

\echo '== 4. Scale tickets: the producer''s (by link or by the name on the ticket) and the listed codes, with their stock state'
WITH prm AS (
    SELECT :'company_id'::uuid AS company_id, trim(:'producer') AS producer,
           CASE WHEN length(trim(:'producer')) >= 3
                THEN '%' || replace(replace(replace(trim(:'producer'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS producer_like, trim(:'product') AS product,
           CASE WHEN length(trim(:'product')) >= 3
                THEN '%' || replace(replace(replace(trim(:'product'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS product_like,
           array_remove(regexp_split_to_array(trim(:'tickets'), '\s*,\s*'), '') AS codes
),
who AS (
    SELECT p.id FROM party.partners p, prm
    WHERE p.company_id = prm.company_id AND (p.id::text = prm.producer OR p.name ILIKE prm.producer_like)
),
prod AS (
    SELECT pr.id FROM inventory.products pr, prm
    WHERE pr.company_id = prm.company_id AND (pr.id::text = prm.product OR pr.name ILIKE prm.product_like)
),
tk AS (
    SELECT t.*, tp.name AS producer_on_ticket, pa.partner_id AS linked_partner_id, pa.own_stock,
           pal.product_id AS linked_product_id, tpr.name AS product_on_ticket
    FROM weighing.tickets t
    CROSS JOIN prm
    LEFT JOIN LATERAL (
        SELECT x.name, x.alias_id FROM weighing.ticket_participants x
        WHERE x.ticket_id = t.id AND x.partner_type = 'producer' LIMIT 1
    ) tp ON true
    LEFT JOIN weighing.participant_aliases pa ON pa.id = tp.alias_id AND pa.company_id = t.company_id
    LEFT JOIN weighing.ticket_products tpr ON tpr.ticket_id = t.id
    LEFT JOIN weighing.product_aliases pal ON pal.id = tpr.alias_id AND pal.company_id = t.company_id
    WHERE t.company_id = prm.company_id
      AND (t.scale_code = ANY (prm.codes) OR t.external_id = ANY (prm.codes)
           OR ((pa.partner_id IN (SELECT id FROM who) OR tp.name ILIKE prm.producer_like)
               AND (pal.product_id IN (SELECT id FROM prod) OR pal.product_id IS NULL)))
)
SELECT tk.scale_code,
       tk.external_id AS scale_ticket_id,
       tk.direction,
       to_char(tk.second_weighing_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD HH24:MI') AS weighed_at,
       round(tk.final_weight_grams / 1000.0, 3) AS final_kg,
       round(tk.final_weight_grams / 60000.0, 2) AS final_sc,
       tk.producer_on_ticket,
       CASE WHEN tk.own_stock THEN 'estoque da companhia' ELSE coalesce(lp.name, 'sem vínculo') END AS stock_owner_by_link,
       coalesce(tk.product_on_ticket, '') AS product_on_ticket,
       tk.third_party,
       tk.deleted_at IS NOT NULL AS removed,
       coalesce(ts.stock_status, 'sem estado') AS stock_status,
       coalesce(ts.stock_rejection, '') AS stock_rejection,
       coalesce(rh.name, CASE WHEN ts.ticket_id IS NULL THEN '' ELSE 'sem safra' END) AS requested_harvest,
       coalesce(round(ts.negative_balance_grams / 60000.0, 2)::text, '') AS left_balance_sc,
       coalesce(mv.movements, '') AS stock_movements
FROM tk
LEFT JOIN party.partners lp ON lp.id = tk.linked_partner_id
LEFT JOIN weighing.ticket_stock ts ON ts.ticket_id = tk.id
LEFT JOIN inventory.harvests rh ON rh.id = ts.harvest_id
LEFT JOIN LATERAL (
    SELECT string_agg(
               to_char(m.occurred_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD') || ' ' || m.kind
               || ' ' || round(l.quantity / 1000.0, 3) || ' kg dono ' || coalesce(op.name, 'companhia')
               || ' safra ' || coalesce(mh.name, 'sem safra')
               || CASE WHEN r.id IS NULL THEN '' ELSE ' ESTORNADO em ' || to_char(r.created_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD') END,
               ' | ' ORDER BY m.created_at) AS movements
    FROM inventory.movements m
    JOIN inventory.movement_lines l ON l.movement_id = m.id
    LEFT JOIN party.partners op ON op.id = l.owner_id
    LEFT JOIN inventory.harvests mh ON mh.id = l.harvest_id
    LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id
    WHERE m.origin = 'ticket' AND m.origin_id = tk.id AND m.company_id = tk.company_id
) mv ON true
ORDER BY tk.second_weighing_at, tk.scale_code;

\echo '== 5. Grain purchases from the producer (finance), with the stock transfer they made'
WITH prm AS (
    SELECT :'company_id'::uuid AS company_id, trim(:'producer') AS producer,
           CASE WHEN length(trim(:'producer')) >= 3
                THEN '%' || replace(replace(replace(trim(:'producer'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS producer_like, trim(:'product') AS product,
           CASE WHEN length(trim(:'product')) >= 3
                THEN '%' || replace(replace(replace(trim(:'product'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS product_like
),
who AS (
    SELECT p.id FROM party.partners p, prm
    WHERE p.company_id = prm.company_id AND (p.id::text = prm.producer OR p.name ILIKE prm.producer_like)
),
prod AS (
    SELECT pr.id FROM inventory.products pr, prm
    WHERE pr.company_id = prm.company_id AND (pr.id::text = prm.product OR pr.name ILIKE prm.product_like)
)
SELECT pw.name AS producer,
       pu.purchased_on,
       to_char(pu.created_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD HH24:MI') AS registered_at,
       round(pu.quantity / 1000.0, 3) AS quantity_kg,
       round(pu.quantity / 60000.0, 2) AS quantity_sc,
       coalesce(h.name, 'sem safra') AS harvest,
       coalesce(c.number, '') AS contract,
       pu.status,
       coalesce(pu.rejection_code, '') AS rejection_code,
       coalesce(pu.stock_movement_id::text, (SELECT m.id::text FROM inventory.movements m
                                             WHERE m.origin = 'purchase' AND m.origin_id = pu.id), 'sem movimento') AS stock_movement,
       coalesce((SELECT to_char(r.created_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD')
                 FROM inventory.movements m
                 JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id
                 WHERE m.origin = 'purchase' AND m.origin_id = pu.id), '') AS transfer_reversed_on
FROM finance.purchases pu
CROSS JOIN prm
JOIN party.partners pw ON pw.id = pu.producer_id
LEFT JOIN inventory.harvests h ON h.id = pu.harvest_id
LEFT JOIN finance.contracts c ON c.id = pu.contract_id
WHERE pu.company_id = prm.company_id
  AND pu.producer_id IN (SELECT id FROM who)
  AND pu.product_id IN (SELECT id FROM prod)
ORDER BY pu.purchased_on, pu.created_at;

\echo '== 6. Withdrawals of the producer (finance), with their ticket and stock movement'
WITH prm AS (
    SELECT :'company_id'::uuid AS company_id, trim(:'producer') AS producer,
           CASE WHEN length(trim(:'producer')) >= 3
                THEN '%' || replace(replace(replace(trim(:'producer'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS producer_like, trim(:'product') AS product,
           CASE WHEN length(trim(:'product')) >= 3
                THEN '%' || replace(replace(replace(trim(:'product'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS product_like
),
who AS (
    SELECT p.id FROM party.partners p, prm
    WHERE p.company_id = prm.company_id AND (p.id::text = prm.producer OR p.name ILIKE prm.producer_like)
),
prod AS (
    SELECT pr.id FROM inventory.products pr, prm
    WHERE pr.company_id = prm.company_id AND (pr.id::text = prm.product OR pr.name ILIKE prm.product_like)
)
SELECT pw.name AS producer,
       wd.withdrawn_on,
       round(wd.quantity / 1000.0, 3) AS quantity_kg,
       round(wd.quantity / 60000.0, 2) AS quantity_sc,
       coalesce(h.name, 'sem safra') AS harvest,
       wd.status,
       coalesce(t.scale_code, '') AS ticket,
       wd.movement_id
FROM finance.withdrawals wd
CROSS JOIN prm
JOIN party.partners pw ON pw.id = wd.producer_id
LEFT JOIN inventory.harvests h ON h.id = wd.harvest_id
LEFT JOIN weighing.tickets t ON t.id = wd.ticket_id
WHERE wd.company_id = prm.company_id
  AND wd.producer_id IN (SELECT id FROM who)
  AND wd.product_id IN (SELECT id FROM prod)
ORDER BY wd.withdrawn_on, wd.created_at;

\echo '== 7. Contracts with the producer for the product (finance)'
WITH prm AS (
    SELECT :'company_id'::uuid AS company_id, trim(:'producer') AS producer,
           CASE WHEN length(trim(:'producer')) >= 3
                THEN '%' || replace(replace(replace(trim(:'producer'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS producer_like, trim(:'product') AS product,
           CASE WHEN length(trim(:'product')) >= 3
                THEN '%' || replace(replace(replace(trim(:'product'), '\', '\\'), '%', '\%'), '_', '\_') || '%' END AS product_like
),
who AS (
    SELECT p.id FROM party.partners p, prm
    WHERE p.company_id = prm.company_id AND (p.id::text = prm.producer OR p.name ILIKE prm.producer_like)
),
prod AS (
    SELECT pr.id FROM inventory.products pr, prm
    WHERE pr.company_id = prm.company_id AND (pr.id::text = prm.product OR pr.name ILIKE prm.product_like)
)
SELECT pw.name AS producer,
       coalesce(c.number, '') AS contract,
       c.kind,
       round(c.quantity / 1000.0, 3) AS quantity_kg,
       round(c.quantity / 60000.0, 2) AS quantity_sc,
       coalesce(h.name, 'sem safra') AS harvest,
       c.pricing,
       c.delivery_from,
       c.delivery_until,
       to_char(c.closed_at AT TIME ZONE 'America/Sao_Paulo', 'YYYY-MM-DD') AS closed_on,
       c.deleted_at IS NOT NULL AS removed,
       (SELECT count(*) FROM finance.purchases pu WHERE pu.contract_id = c.id) AS purchases
FROM finance.contracts c
CROSS JOIN prm
JOIN party.partners pw ON pw.id = c.partner_id
LEFT JOIN inventory.harvests h ON h.id = c.harvest_id
WHERE c.company_id = prm.company_id
  AND c.partner_id IN (SELECT id FROM who)
  AND c.product_id IN (SELECT id FROM prod)
ORDER BY c.created_at;

ROLLBACK;
