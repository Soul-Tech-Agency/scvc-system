-- Read-only. ADR 0050 D2 (#143, AC-16): run on production before the release that adds tax rule
-- versions ("vale a partir de").
--   psql "$DATABASE_URL" -f docs/ops/checks/tax-rule-versions.sql
-- It shows only internal ids and counts: no names, CFOPs, taxes or legal texts.
-- The transaction is READ ONLY and ends with ROLLBACK.
--
-- Expected: query 2's "must be 0" lines are 0. The others are information for the migration's
-- count check (every rule becomes one version, every note points at that version).

\set ON_ERROR_STOP on

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

-- 1. Rules per company and the notes that used them.
SELECT r.company_id,
       count(DISTINCT r.id) FILTER (WHERE r.deleted_at IS NULL) AS rules,
       count(DISTINCT r.id) FILTER (WHERE r.deleted_at IS NOT NULL) AS removed_rules,
       count(DISTINCT s.invoice_id) AS notes_using_them
FROM fiscal.tax_rules r
LEFT JOIN fiscal.issued_invoices s ON s.tax_rule_id = r.id
GROUP BY r.company_id
ORDER BY r.company_id;

-- 2. Checks.
SELECT 'must be 0: two active rules on one scope' AS check_name, count(*) AS found
FROM (
  SELECT company_id, operation, profile_id, destination, ncm
  FROM fiscal.tax_rules
  WHERE deleted_at IS NULL
  GROUP BY company_id, operation, profile_id, destination, ncm
  HAVING count(*) > 1
) duplicates
UNION ALL
SELECT 'must be 0: note pointing at a rule of another company', count(*)
FROM fiscal.issued_invoices s
JOIN fiscal.invoices i ON i.id = s.invoice_id
JOIN fiscal.tax_rules r ON r.id = s.tax_rule_id
WHERE r.company_id <> i.company_id
UNION ALL
SELECT 'info: rules in total (versions the migration creates)', count(*)
FROM fiscal.tax_rules
UNION ALL
SELECT 'info: notes in total (rows that get a version id)', count(*)
FROM fiscal.issued_invoices
UNION ALL
SELECT 'info: notes that used a rule removed since', count(*)
FROM fiscal.issued_invoices s
JOIN fiscal.tax_rules r ON r.id = s.tax_rule_id
WHERE r.deleted_at IS NOT NULL
UNION ALL
SELECT 'info: rules whose taxes are not the schema-1 shape (read as "not filled")', count(*)
FROM fiscal.tax_rules
WHERE NOT (taxes @> '{"schema": 1}') OR taxes IS NULL;

ROLLBACK;
