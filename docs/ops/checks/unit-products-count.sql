-- #144 Q-2 (frac), ADR 0051 D10: read-only count of products measured in whole units ('unit').
-- Run: psql "$DATABASE_URL" -f docs/ops/checks/unit-products-count.sql
-- Writes nothing: READ ONLY transaction, ended by ROLLBACK. Outputs company and product ids and
-- counts only: no names, no partners, no quantities.
-- "Awaiting entry": an input purchase still 'registered' whose stock entry (inventory.movements,
-- origin 'input_purchase', origin_id = the purchase's id, same company) does not exist yet. It
-- holds a whole-unit quantity outside the ledger (ADR 0051 D2, D10).
\set ON_ERROR_STOP on

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

-- 1. Per company: unit products and what they hold.
WITH unit_products AS (
  SELECT p.company_id, p.id, p.deleted_at IS NOT NULL AS removed
  FROM inventory.products p
  WHERE p.unit = 'unit'
),
with_movements AS (
  SELECT DISTINCT l.company_id, l.product_id
  FROM inventory.movement_lines l
  JOIN unit_products u ON u.company_id = l.company_id AND u.id = l.product_id
),
balances AS (
  SELECT b.company_id, b.product_id,
         bool_or(b.quantity <> 0) AS non_zero,
         bool_or(b.quantity < 0) AS negative
  FROM inventory.stock_balances b
  JOIN unit_products u ON u.company_id = b.company_id AND u.id = b.product_id
  GROUP BY b.company_id, b.product_id
),
applications AS (
  SELECT a.company_id, i.product_id,
         bool_or(a.stock_status IN ('requested', 'reversal_requested')) AS awaiting_stock,
         bool_or(a.stock_status = 'rejected') AS rejected,
         bool_or(a.stock_status = 'posted') AS posted
  FROM farming.application_items i
  JOIN farming.applications a ON a.id = i.application_id
  JOIN unit_products u ON u.company_id = a.company_id AND u.id = i.product_id
  GROUP BY a.company_id, i.product_id
),
input_purchases AS (
  SELECT p.company_id, i.product_id,
         true AS any_item,
         bool_or(p.status = 'registered' AND NOT EXISTS (
           SELECT 1 FROM inventory.movements m
           WHERE m.origin = 'input_purchase' AND m.origin_id = p.id AND m.company_id = p.company_id
         )) AS awaiting_entry
  FROM finance.input_purchase_items i
  JOIN finance.input_purchases p ON p.id = i.input_purchase_id
  JOIN unit_products u ON u.company_id = p.company_id AND u.id = i.product_id
  GROUP BY p.company_id, i.product_id
)
SELECT u.company_id,
       count(*) FILTER (WHERE NOT u.removed)                AS products_active,
       count(*) FILTER (WHERE u.removed)                    AS products_removed,
       count(m.product_id)                                  AS with_movements,
       count(*) FILTER (WHERE b.non_zero)                   AS with_non_zero_balance,
       count(*) FILTER (WHERE b.negative)                   AS with_negative_partner_balance,
       count(*) FILTER (WHERE ap.awaiting_stock)            AS with_application_awaiting_stock,
       count(*) FILTER (WHERE ap.rejected)                  AS with_application_rejected,
       count(*) FILTER (WHERE ap.posted)                    AS with_application_posted,
       count(*) FILTER (WHERE ip.any_item)                  AS with_input_purchase_items,
       count(*) FILTER (WHERE ip.awaiting_entry)            AS with_input_purchase_awaiting_entry
FROM unit_products u
LEFT JOIN with_movements m ON m.company_id = u.company_id AND m.product_id = u.id
LEFT JOIN balances b ON b.company_id = u.company_id AND b.product_id = u.id
LEFT JOIN applications ap ON ap.company_id = u.company_id AND ap.product_id = u.id
LEFT JOIN input_purchases ip ON ip.company_id = u.company_id AND ip.product_id = u.id
GROUP BY u.company_id
ORDER BY u.company_id;

-- 2. The unit products that are in any movement line, with what they hold (ids only). A product
--    with an input purchase awaiting its entry but no movement line yet appears only in query 1.
SELECT p.company_id,
       p.id AS product_id,
       p.category,
       p.deleted_at IS NOT NULL AS removed,
       (SELECT count(*) FROM inventory.movement_lines l
         WHERE l.company_id = p.company_id AND l.product_id = p.id) AS movement_lines,
       EXISTS (SELECT 1 FROM inventory.stock_balances b
         WHERE b.company_id = p.company_id AND b.product_id = p.id AND b.quantity <> 0) AS non_zero_balance,
       EXISTS (SELECT 1 FROM farming.application_items i
         JOIN farming.applications a ON a.id = i.application_id
         WHERE a.company_id = p.company_id AND i.product_id = p.id
           AND a.stock_status IN ('requested', 'reversal_requested')) AS application_awaiting_stock,
       EXISTS (SELECT 1 FROM finance.input_purchase_items i
         JOIN finance.input_purchases ip ON ip.id = i.input_purchase_id
         WHERE ip.company_id = p.company_id AND i.product_id = p.id AND ip.status = 'registered'
           AND NOT EXISTS (SELECT 1 FROM inventory.movements m
                           WHERE m.origin = 'input_purchase' AND m.origin_id = ip.id
                             AND m.company_id = ip.company_id)) AS input_purchase_awaiting_entry
FROM inventory.products p
WHERE p.unit = 'unit'
  AND EXISTS (SELECT 1 FROM inventory.movement_lines l
               WHERE l.company_id = p.company_id AND l.product_id = p.id)
ORDER BY p.company_id, p.id;

ROLLBACK;
