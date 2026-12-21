-- Read-only. Counts a company's negative partner balances per product category (ADR 0042 amendment #140, A11.8, slice I-K8):
--   psql "$DATABASE_URL" -v company_id=<company uuid> -f docs/ops/checks/negative-partner-balances-by-category.sql
-- It shows no names: only categories, counts, and the summed quantity in the unit's smallest step (g, mL, or units).
-- Keep the output outside the repository.
BEGIN READ ONLY;

SELECT p.category,
       p.subcategory,
       p.unit,
       count(*) AS negative_balances,
       count(DISTINCT b.owner_id) AS partners,
       sum(b.quantity) AS total_quantity
FROM inventory.stock_balances b
JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
WHERE b.company_id = :'company_id'::uuid
  AND b.owner_id IS NOT NULL
  AND b.quantity < 0
GROUP BY p.category, p.subcategory, p.unit
ORDER BY p.category, p.subcategory NULLS FIRST, p.unit;

ROLLBACK;
