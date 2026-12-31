-- Read only, no names. Run on production only after the user's yes, before releasing CON-25
-- (an undone load leaves its contract):
--   psql "$DATABASE_URL" -f docs/ops/undone-loads-with-open-fixation.sql
BEGIN TRANSACTION READ ONLY;

-- 1. Contracts whose figures change. A contract by quantity loses the undone loads it counted;
--    a contract by value gains the parts a split sale kept. Grams.
SELECT c.company_id, c.id AS contract_id,
       CASE WHEN c.agreed_value IS NULL THEN 'by_quantity' ELSE 'by_value' END AS mode,
       SUM(l.quantity) AS grams,
       CASE WHEN c.agreed_value IS NULL THEN 'leaves' ELSE 'enters' END AS change
FROM finance.contracts c
JOIN (
  SELECT p.contract_id, i.quantity, FALSE AS kept
  FROM finance.purchases p
  JOIN finance.purchase_items i ON i.purchase_id = p.id
  WHERE p.status = 'reverted' AND p.contract_id IS NOT NULL
  UNION ALL
  SELECT a.contract_id, a.quantity, a.quantity < s.quantity
  FROM finance.sale_allocations a
  JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
  WHERE s.status = 'reverted' AND a.ended_at IS NULL
) l ON l.contract_id = c.id AND l.kept = (c.agreed_value IS NOT NULL)
WHERE c.deleted_at IS NULL
GROUP BY c.company_id, c.id
ORDER BY c.company_id, c.id;

-- 2. Undone sales priced by a fixation whose bill still has an open balance: the fixation's
--    quantity becomes free and could be charged again. Cents.
SELECT s.company_id, s.id AS sale_id, f.contract_id, f.id AS fixation_id, t.id AS title_id,
       (SELECT SUM(n.amount - n.settled) FROM finance.installments n WHERE n.title_id = t.id)
         AS open_cents,
       SUM(i.quantity) AS grams_freed
FROM finance.sales s
JOIN finance.sale_items i ON i.sale_id = s.id
JOIN finance.fixations f ON f.id = i.fixation_id
JOIN finance.titles t ON t.origin = 'fixation' AND t.origin_id = f.id AND t.deleted_at IS NULL
WHERE s.status = 'reverted'
  AND NOT EXISTS (
    SELECT 1 FROM finance.offsets o
    WHERE o.company_id = s.company_id AND o.sale_id = s.id AND o.purpose = 'reversal')
  AND NOT EXISTS (
    SELECT 1 FROM finance.sale_allocations a
    WHERE a.id = i.allocation_id AND a.ended_at IS NULL AND a.quantity < s.quantity)
  AND EXISTS (
    SELECT 1 FROM finance.installments n WHERE n.title_id = t.id AND n.settled < n.amount)
GROUP BY s.company_id, s.id, f.contract_id, f.id, t.id
ORDER BY s.company_id, f.contract_id, s.id;

ROLLBACK;
