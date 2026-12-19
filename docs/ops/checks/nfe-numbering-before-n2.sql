-- Read-only. ADR 0050 D3.4 N2 (the invoice-number index swap, which needs the user's approval):
-- run on production after N1 ran and before N2 is released.
--   psql "$DATABASE_URL" -f docs/ops/checks/nfe-numbering-before-n2.sql
-- It shows only counts: no names, documents, access keys, recipients or amounts.
-- The transaction is READ ONLY and ends with ROLLBACK.
--
-- Expected: query 1 gives the size for R10 (under about 1,000,000 rows: the single-transaction N2;
-- at or above: the three-migration CONCURRENTLY plan); the N2 task records it. Every line of
-- query 2 is 0, or N2's guard would stop the migration.
-- series and number are TEXT: every numeric comparison goes through a guarded cast.

\set ON_ERROR_STOP on

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

-- 1. Size of fiscal.invoices (all rows, issued, received).
SELECT count(*) AS invoices_total,
       count(*) FILTER (WHERE direction = 'issued') AS invoices_issued,
       count(*) FILTER (WHERE direction = 'received') AS invoices_received
FROM fiscal.invoices;

-- 2. N2's guards. Every line must be 0.
SELECT 'issued_note_without_environment' AS check_name, count(*) AS found
FROM fiscal.invoices
WHERE direction = 'issued' AND environment IS NULL
UNION ALL
SELECT 'environment_differs_from_issue_row', count(*)
FROM fiscal.invoices i
JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
WHERE i.environment IS DISTINCT FROM s.environment
UNION ALL
SELECT 'received_note_with_environment', count(*)
FROM fiscal.invoices
WHERE direction <> 'issued' AND environment IS NOT NULL
UNION ALL
SELECT 'issued_number_not_1_to_999999999', count(*)
FROM fiscal.invoices
WHERE direction = 'issued' AND number !~ '^[1-9][0-9]{0,8}$'
UNION ALL
SELECT 'issued_series_not_numeric', count(*)
FROM fiscal.invoices
WHERE direction = 'issued' AND (series IS NULL OR series !~ '^[0-9]{1,3}$')
UNION ALL
SELECT 'duplicate_under_new_key (company, environment, series, number)', count(*)
FROM (
  SELECT company_id, environment, series, number
  FROM fiscal.invoices
  WHERE direction = 'issued'
  GROUP BY company_id, environment, series, number
  HAVING count(*) > 1
) duplicates
UNION ALL
SELECT 'same_series_and_number_in_both_environments', count(*)
FROM (
  SELECT company_id,
         CASE WHEN series ~ '^[0-9]{1,3}$' THEN series::int END AS series_number,
         CASE WHEN number ~ '^[0-9]{1,9}$' THEN number::bigint END AS note_number
  FROM fiscal.invoices
  WHERE direction = 'issued'
    AND series ~ '^[0-9]{1,3}$'
    AND number ~ '^[0-9]{1,9}$'
  GROUP BY 1, 2, 3
  HAVING count(DISTINCT environment) > 1
) both_environments;

ROLLBACK;
