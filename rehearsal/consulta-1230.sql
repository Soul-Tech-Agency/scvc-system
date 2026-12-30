BEGIN TRANSACTION READ ONLY, ISOLATION LEVEL REPEATABLE READ;
-- Read-only. How to read each result: LEIA.md. Only ids, numbers and dates: no name, document, phone or address.
-- psql only: each query is kept once in a psql variable, to give the count and the rows.
\set ON_ERROR_STOP on
\pset footer off
\pset null '-'
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '2s';
SET LOCAL idle_in_transaction_session_timeout = '120s';
SET LOCAL TimeZone = 'America/Sao_Paulo';
SET LOCAL DateStyle = 'ISO, YMD';

SELECT $q$
WITH loads AS (
  SELECT p.contract_id, p.company_id, 'purchase' AS load, p.id AS load_id, NULL::uuid AS ticket_id, p.status,
         (SELECT sum(i.quantity) FROM finance.purchase_items i WHERE i.purchase_id = p.id) AS quantity,
         COALESCE(p.stock_movement_id, (SELECT m.id FROM inventory.movements m
                                        WHERE m.origin = 'purchase' AND m.origin_id = p.id)) AS movement_id
  FROM finance.purchases p
  WHERE p.contract_id IS NOT NULL AND p.status <> 'canceled'
  UNION ALL
  SELECT a.contract_id, a.company_id, 'sale', s.id, s.ticket_id, s.status, a.quantity, s.movement_id
  FROM finance.sale_allocations a
  JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
  WHERE a.ended_at IS NULL AND s.status <> 'canceled'
), totals AS (
  SELECT contract_id, sum(quantity) AS stored,
         COALESCE(sum(quantity) FILTER (WHERE status <> 'reverted'), 0) AS recalculated
  FROM loads GROUP BY contract_id
)
SELECT c.company_id, c.id AS contract_id,
       CASE WHEN c.number ~ '^[0-9][0-9./-]*$' THEN c.number END AS contract_number,
       c.kind, c.closed_at IS NOT NULL AS closed, l.load, l.load_id, l.ticket_id,
       r.created_at::date AS undone_on,
       round(l.quantity / 1000.0, 3) AS load_kg,
       round(c.quantity / 1000.0, 3) AS agreed_kg,
       round(t.stored / 1000.0, 3) AS delivered_stored_kg,
       round(t.recalculated / 1000.0, 3) AS delivered_recalculated_kg,
       round(GREATEST(c.quantity - t.stored, 0) / 1000.0, 3) AS remaining_stored_kg,
       round(GREATEST(c.quantity - t.recalculated, 0) / 1000.0, 3) AS remaining_recalculated_kg,
       round((t.stored - t.recalculated) / 1000.0, 3) AS difference_kg
FROM loads l
JOIN totals t ON t.contract_id = l.contract_id
JOIN finance.contracts c ON c.id = l.contract_id AND c.company_id = l.company_id
LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = l.movement_id AND r.company_id = l.company_id
WHERE l.status = 'reverted' AND c.quantity IS NOT NULL AND c.deleted_at IS NULL
$q$ AS a \gset

SELECT $q$
SELECT t.company_id, t.id AS ticket_id, t.scale_code AS ticket_code, t.second_weighing_at::date AS weighed_on,
       t.direction, t.gross_weight_kg, t.tare_weight_kg, t.net_weight_kg,
       CASE WHEN s.kind = 'manual' THEN 'by hand' ELSE 'scale' END AS origin,
       c.corrected_on AS weight_corrected_on, k.stock_status, t.deleted_at::date AS removed_on,
       v.status AS scale_deletion
FROM weighing.tickets t
JOIN weighing.scales s ON s.id = t.scale_id
LEFT JOIN weighing.ticket_stock k ON k.ticket_id = t.id
LEFT JOIN LATERAL (SELECT max(x.corrected_at)::date AS corrected_on FROM weighing.ticket_corrections x
                   WHERE x.ticket_id = t.id AND x.fields && ARRAY['gross_weight_kg', 'tare_weight_kg']) c ON true
LEFT JOIN LATERAL (SELECT x.status FROM weighing.ticket_scale_removals x
                   WHERE x.ticket_id = t.id ORDER BY x.detected_at DESC LIMIT 1) v ON true
WHERE t.gross_weight_kg > 100000 -- the tare and the net are never above the gross
$q$ AS b \gset

SELECT $q$
WITH undone AS (
  SELECT s.company_id, 'sale' AS operation, s.id AS operation_id, 'sale' AS origin, s.id AS origin_id, s.movement_id
  FROM finance.sales s WHERE s.status = 'reverted'
  UNION ALL
  SELECT s.company_id, 'sale', s.id, 'sale_allocation', a.id, s.movement_id
  FROM finance.sales s JOIN finance.sale_allocations a ON a.sale_id = s.id AND a.company_id = s.company_id
  WHERE s.status = 'reverted'
  UNION ALL
  SELECT p.company_id, 'purchase', p.id, 'purchase', p.id,
         COALESCE(p.stock_movement_id, (SELECT m.id FROM inventory.movements m
                                        WHERE m.origin = 'purchase' AND m.origin_id = p.id))
  FROM finance.purchases p WHERE p.status = 'reverted'
  UNION ALL
  SELECT p.company_id, 'input_purchase', p.id, 'input_purchase', p.id, NULL
  FROM finance.input_purchases p WHERE p.status = 'reverted'
)
SELECT u.company_id, u.operation, u.operation_id, t.id AS bill_id, t.kind AS bill_kind,
       round(i.amount / 100.0, 2) AS bill_amount, round(i.settled / 100.0, 2) AS still_paid,
       round((i.amount - i.settled) / 100.0, 2) AS open_balance, round(v.amount / 100.0, 2) AS reversed_amount,
       COALESCE(r.created_at, (SELECT max(m2.created_at) FROM inventory.movements m
                               JOIN inventory.movements m2 ON m2.origin = 'reversal' AND m2.origin_id = m.id
                               WHERE u.operation = 'input_purchase' AND m.origin = 'input_purchase'
                                 AND m.origin_id = u.operation_id))::date AS undone_on,
       v.reversed_at::date AS payment_reversed_on
FROM undone u
JOIN finance.titles t ON t.company_id = u.company_id AND t.origin = u.origin AND t.origin_id = u.origin_id
  AND t.deleted_at IS NULL
JOIN LATERAL (SELECT sum(x.amount) AS amount, sum(x.settled) AS settled
              FROM finance.installments x WHERE x.title_id = t.id) i ON i.amount > i.settled
JOIN LATERAL (SELECT max(x.deleted_at) AS reversed_at, sum(x.amount) AS amount
              FROM finance.settlements x WHERE x.title_id = t.id AND x.deleted_at IS NOT NULL) v
  ON v.reversed_at IS NOT NULL
LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = u.movement_id AND r.company_id = u.company_id
$q$ AS c \gset

\echo '== A count: undone loads still counted, contracts'
SELECT count(*) AS undone_loads, count(DISTINCT contract_id) AS contracts FROM (:a) q;
\echo '== A rows: at most 50, latest undo first'
SELECT * FROM (:a) q ORDER BY undone_on DESC NULLS LAST, contract_id, load_id LIMIT 50;
\echo '== B count: tickets above 100 t'
SELECT count(*) AS tickets FROM (:b) q;
\echo '== B rows: at most 50, latest weighing first'
SELECT * FROM (:b) q ORDER BY weighed_on DESC, ticket_id LIMIT 50;
\echo '== C count: open bills of undone operations with a reversed payment'
SELECT count(*) AS bills, COALESCE(sum(open_balance) FILTER (WHERE bill_kind = 'receivable'), 0) AS open_to_receive,
       COALESCE(sum(open_balance) FILTER (WHERE bill_kind = 'payable'), 0) AS open_to_pay FROM (:c) q;
\echo '== C rows: at most 50, latest reversal first'
SELECT * FROM (:c) q ORDER BY payment_reversed_on DESC, bill_id LIMIT 50;
\echo '== END'
ROLLBACK;
