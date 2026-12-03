\pset pager off
-- L-1b (ADR 0028): one month's withheld-tax payables against what the competence release sets.
--
-- What it checks: for the month in :month and every (company, tax) with something in that
-- month, the live payable of the month (finance.titles with origin 'monthly_withholding', not
-- removed) against max(W, S), the amount the release's apply_months sets on the next write that
-- touches the month:
--   W = the month's withheld total, exactly as the release's withheld_total reads it:
--       purchase_withholdings with an amount and status 'withheld' or 'reverted', of purchases
--       whose competence is the month,
--       COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date);
--   S = what was settled on the month's payable (the sum of its installments' settled).
-- A (company, tax) with W > 0 and no live payable is listed too (payable_total 0).
-- Every row is listed; differs = true flags payable_total <> max(W, S). The last row is the
-- summary. Amounts are in cents, and also formatted in R$.
--
-- Production lineage: build/first-round @ 53779c41 (the competence release is deployed).
--
-- Read only: one READ ONLY transaction, rolled back at the end; no writes, no DDL, no temporary
-- tables. It gives up after 60 s, after 5 s waiting for a lock, or after 120 s idle in the
-- transaction. Do not run it during a deploy or a migration. The output has company names only
-- (no partners, no people).
--
-- Inputs, psql variables:
--   month       the month, as its first day (e.g. 2026-11-01); any day of the month is taken
--               as that month.
--   company_id  one company's id, or empty ('') for every company.
--
-- How to run:
--   psql -h 127.0.0.1 -U leitura -d scvc -X -P pager=off -v ON_ERROR_STOP=1 \
--     -v month='2026-11-01' -v company_id='' -f l1b-payable-vs-withheld-month.sql
--
-- The first result checks the inputs: the month as understood, the company filter, and how many
-- companies have something in that month. Read it first.

\if :{?company_id}
\else
\set company_id ''
\endif

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';
SET LOCAL idle_in_transaction_session_timeout = '120s';
SET LOCAL TimeZone = 'America/Sao_Paulo';

WITH params AS (
  SELECT date_trunc('month', :'month'::date::timestamp)::date AS month,
         NULLIF(btrim(:'company_id'), '')::uuid AS company_id
),
withheld AS (
  SELECT p.company_id
  FROM finance.purchase_withholdings w
  JOIN finance.purchases p ON p.id = w.purchase_id
  CROSS JOIN params pr
  WHERE w.amount IS NOT NULL
    AND w.status IN ('withheld', 'reverted')
    AND COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date) = pr.month
    AND (pr.company_id IS NULL OR p.company_id = pr.company_id)
),
payables AS (
  SELECT m.company_id
  FROM finance.monthly_withholdings m
  CROSS JOIN params pr
  WHERE m.month = pr.month
    AND (pr.company_id IS NULL OR m.company_id = pr.company_id)
)
SELECT pr.month AS month_understood,
       to_char(pr.month, 'MM/YYYY') AS month_shown,
       pr.company_id AS company_filter,
       (SELECT name FROM party.companies WHERE id = pr.company_id) AS company_filter_name,
       (SELECT count(DISTINCT company_id)
        FROM (SELECT company_id FROM withheld UNION SELECT company_id FROM payables) c) AS companies_in_month
FROM params pr;

WITH params AS (
  SELECT date_trunc('month', :'month'::date::timestamp)::date AS month,
         NULLIF(btrim(:'company_id'), '')::uuid AS company_id
),
withheld AS (
  SELECT p.company_id,
         w.tax_id,
         SUM(w.amount)::bigint AS w
  FROM finance.purchase_withholdings w
  JOIN finance.purchases p ON p.id = w.purchase_id
  CROSS JOIN params pr
  WHERE w.amount IS NOT NULL
    AND w.status IN ('withheld', 'reverted')
    AND COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date) = pr.month
    AND (pr.company_id IS NULL OR p.company_id = pr.company_id)
  GROUP BY p.company_id, w.tax_id
),
payables AS (
  SELECT m.company_id,
         m.tax_id,
         SUM(i.amount)::bigint AS payable_total,
         SUM(i.settled)::bigint AS s
  FROM finance.monthly_withholdings m
  CROSS JOIN params pr
  JOIN finance.titles t
    ON t.origin = 'monthly_withholding'
   AND t.origin_id = m.id
   AND t.company_id = m.company_id
   AND t.deleted_at IS NULL
  JOIN finance.installments i
    ON i.title_id = t.id
   AND (i.company_id IS NULL OR i.company_id = t.company_id)
  WHERE m.month = pr.month
    AND (pr.company_id IS NULL OR m.company_id = pr.company_id)
  GROUP BY m.company_id, m.tax_id
),
rows AS (
  SELECT COALESCE(wh.company_id, pa.company_id) AS company_id,
         COALESCE(wh.tax_id, pa.tax_id) AS tax_id,
         COALESCE(pa.payable_total, 0) AS payable_total,
         COALESCE(wh.w, 0) AS w,
         COALESCE(pa.s, 0) AS s
  FROM withheld wh
  FULL JOIN payables pa
    ON pa.company_id = wh.company_id
   AND pa.tax_id = wh.tax_id
),
listed AS (
  SELECT r.company_id,
         co.name AS company,
         x.name AS tax,
         r.w,
         r.s,
         r.payable_total,
         GREATEST(r.w, r.s) AS expected,
         r.payable_total - GREATEST(r.w, r.s) AS difference,
         r.payable_total <> GREATEST(r.w, r.s) AS differs
  FROM rows r
  LEFT JOIN party.companies co ON co.id = r.company_id
  LEFT JOIN finance.withholding_taxes x
    ON x.id = r.tax_id
   AND x.company_id = r.company_id
)
SELECT company_id,
       company,
       tax,
       (SELECT to_char(month, 'MM/YYYY') FROM params) AS month,
       w,
       s,
       payable_total,
       expected,
       difference,
       differs,
       'R$ ' || translate(to_char(w / 100.0, 'FM999,999,999,990.00'), ',.', '.,') AS w_brl,
       'R$ ' || translate(to_char(s / 100.0, 'FM999,999,999,990.00'), ',.', '.,') AS s_brl,
       'R$ ' || translate(to_char(payable_total / 100.0, 'FM999,999,999,990.00'), ',.', '.,') AS payable_brl,
       'R$ ' || translate(to_char(expected / 100.0, 'FM999,999,999,990.00'), ',.', '.,') AS expected_brl,
       'R$ ' || translate(to_char(difference / 100.0, 'FM999,999,999,990.00'), ',.', '.,') AS difference_brl
FROM (
  SELECT 0 AS ord, company_id, company, tax, w, s, payable_total, expected, difference, differs
  FROM listed
  UNION ALL
  SELECT 1, NULL, 'TOTAL (' || count(*) || ' linhas, ' || count(*) FILTER (WHERE differs) || ' com diferença)',
         NULL, COALESCE(sum(w), 0), COALESCE(sum(s), 0), COALESCE(sum(payable_total), 0),
         COALESCE(sum(expected), 0), COALESCE(sum(difference), 0), bool_or(differs)
  FROM listed
) out
ORDER BY ord, company, tax;

ROLLBACK;
