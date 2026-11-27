-- L-1 (ADR 0028): monthly withheld-tax payables that differ from what the release would set.
--
-- What it checks: for every (company, tax, month), the live payable of that month
-- (finance.titles with origin 'monthly_withholding', not removed) against max(W, S), the
-- amount the release's apply_months sets on the next write that touches the month:
--   W = the month's withheld total: purchase_withholdings with status 'withheld' or
--       'reverted', grouped by the purchase month (date_trunc('month', purchased_on));
--   S = what was settled on the month's payable (the sum of its installments' settled).
-- A month with W > 0 and no live payable is listed too (payable_total 0).
-- Only rows where payable_total <> max(W, S) are listed. Amounts are in cents.
--
-- Production has no competence column before the release, so W is grouped by the purchase
-- month. After the release, the release groups by
-- COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date) instead.
--
-- Read only: one READ ONLY transaction, rolled back at the end; no writes, no DDL, no
-- temporary tables. It gives up after 60 s, or after 5 s waiting for a lock.
--
-- Do not run it during a deploy or a migration.
--
-- installments.company_id is nullable while its backfill is pending: an installment with a
-- NULL company_id is matched by its title only.
--
-- How to run (as a user that can read the finance schema):
--   psql "$DATABASE_URL" -X -v ON_ERROR_STOP=1 -f l1-payable-vs-withheld.sql

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

WITH withheld AS (
  SELECT p.company_id,
         w.tax_id,
         date_trunc('month', p.purchased_on::timestamp)::date AS month,
         SUM(w.amount)::bigint AS w
  FROM finance.purchase_withholdings w
  JOIN finance.purchases p ON p.id = w.purchase_id
  WHERE w.amount IS NOT NULL
    AND w.status IN ('withheld', 'reverted')
  GROUP BY p.company_id, w.tax_id, date_trunc('month', p.purchased_on::timestamp)::date
),
payables AS (
  SELECT m.company_id,
         m.tax_id,
         m.month,
         SUM(i.amount)::bigint AS payable_total,
         SUM(i.settled)::bigint AS s
  FROM finance.monthly_withholdings m
  JOIN finance.titles t
    ON t.origin = 'monthly_withholding'
   AND t.origin_id = m.id
   AND t.company_id = m.company_id
   AND t.deleted_at IS NULL
  JOIN finance.installments i
    ON i.title_id = t.id
   AND (i.company_id IS NULL OR i.company_id = t.company_id)
  GROUP BY m.company_id, m.tax_id, m.month
),
months AS (
  SELECT COALESCE(wh.company_id, pa.company_id) AS company_id,
         COALESCE(wh.tax_id, pa.tax_id) AS tax_id,
         COALESCE(wh.month, pa.month) AS month,
         COALESCE(pa.payable_total, 0) AS payable_total,
         COALESCE(wh.w, 0) AS w,
         COALESCE(pa.s, 0) AS s
  FROM withheld wh
  FULL JOIN payables pa
    ON pa.company_id = wh.company_id
   AND pa.tax_id = wh.tax_id
   AND pa.month = wh.month
)
SELECT ms.company_id,
       x.name AS tax,
       ms.month,
       ms.payable_total,
       ms.w,
       ms.s,
       GREATEST(ms.w, ms.s) AS expected,
       ms.payable_total - GREATEST(ms.w, ms.s) AS difference
FROM months ms
LEFT JOIN finance.withholding_taxes x
  ON x.id = ms.tax_id
 AND x.company_id = ms.company_id
WHERE ms.payable_total <> GREATEST(ms.w, ms.s)
ORDER BY ms.company_id, x.name, ms.month;

ROLLBACK;
