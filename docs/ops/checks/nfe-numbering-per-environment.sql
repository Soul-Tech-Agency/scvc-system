-- Read-only. ADR 0050 D3 (#17 slice 0, AC-19, AC-22): run on production before the release that
-- gives each environment its own counter, and again before the invoice-number index swap (N2).
--   psql "$DATABASE_URL" -f docs/ops/checks/nfe-numbering-per-environment.sql
-- It shows only internal ids, series, environments, numbers and counts: no names, documents,
-- access keys, recipients or amounts. The transaction is READ ONLY and ends with ROLLBACK.
--
-- Expected: every line of query 2 is 0. "production_notes" above 0 stops the release (AC-22) and
-- goes to the user. Any other line above 0 goes to the Architect and the DBA before N1 or N2 runs.

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;

-- 1. Issued notes per company, series and environment.
SELECT i.company_id,
       i.series,
       coalesce(s.environment, '(no issue row)') AS environment,
       count(*) AS notes,
       count(*) FILTER (WHERE s.status = 'processing') AS processing,
       count(*) FILTER (WHERE s.status = 'authorized') AS authorized,
       count(*) FILTER (WHERE s.status = 'rejected') AS rejected,
       count(*) FILTER (WHERE s.status = 'denied') AS denied,
       count(*) FILTER (WHERE s.status = 'canceled') AS canceled,
       min(CASE WHEN i.number ~ '^[0-9]{1,9}$' THEN i.number::bigint END) AS lowest_number,
       max(CASE WHEN i.number ~ '^[0-9]{1,9}$' THEN i.number::bigint END) AS highest_number
FROM fiscal.invoices i
LEFT JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
WHERE i.direction = 'issued'
GROUP BY i.company_id, i.series, s.environment
ORDER BY i.company_id, i.series, s.environment;

-- 2. Conflicts. Every line must be 0.
SELECT 'production_notes (AC-22: above 0 stops the release)' AS check_name, count(*) AS found
FROM fiscal.issued_invoices
WHERE environment = 'production'
UNION ALL
SELECT 'issued_note_without_issue_row', count(*)
FROM fiscal.invoices i
WHERE i.direction = 'issued'
  AND NOT EXISTS (SELECT 1 FROM fiscal.issued_invoices s WHERE s.invoice_id = i.id)
UNION ALL
SELECT 'issue_row_on_a_received_note', count(*)
FROM fiscal.issued_invoices s
JOIN fiscal.invoices i ON i.id = s.invoice_id
WHERE i.direction <> 'issued'
UNION ALL
SELECT 'issued_number_not_1_to_999999999', count(*)
FROM fiscal.invoices
WHERE direction = 'issued' AND number !~ '^[1-9][0-9]{0,8}$'
UNION ALL
SELECT 'same_series_and_number_in_both_environments', count(*)
FROM (
  SELECT i.company_id, i.series, i.number
  FROM fiscal.invoices i
  JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
  WHERE i.direction = 'issued'
  GROUP BY i.company_id, i.series, i.number
  HAVING count(DISTINCT s.environment) > 1
) both_environments
UNION ALL
SELECT 'duplicate_under_new_key (company, environment, series, number)', count(*)
FROM (
  SELECT i.company_id, s.environment, i.series, i.number
  FROM fiscal.invoices i
  JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
  WHERE i.direction = 'issued'
  GROUP BY i.company_id, s.environment, i.series, i.number
  HAVING count(*) > 1
) duplicates
UNION ALL
SELECT 'homologation_counter_at_or_below_an_issued_number', count(*)
FROM fiscal.profiles p
WHERE EXISTS (
  SELECT 1
  FROM fiscal.invoices i
  JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
  WHERE i.company_id = p.company_id
    AND i.direction = 'issued'
    AND s.environment = 'homologation'
    AND i.series = p.series::text
    AND i.number ~ '^[0-9]{1,9}$'
    AND i.number::bigint >= p.next_number
);

-- 3. Profiles: environment, series, today's single counter, and their notes (no names).
SELECT p.company_id,
       p.environment,
       p.series,
       p.next_number AS next_number_today,
       (SELECT count(*) FROM fiscal.invoices i
        WHERE i.company_id = p.company_id AND i.direction = 'issued') AS issued_notes
FROM fiscal.profiles p
ORDER BY p.company_id;

ROLLBACK;
