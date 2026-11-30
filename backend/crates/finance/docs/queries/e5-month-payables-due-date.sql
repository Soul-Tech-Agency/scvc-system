-- 5e (spec funrural-due-date.md, AC-24; DEV-4): existing month payables whose installments are
-- not due on the date The due date gives, listed for the user before the clerk corrects anything.
--
-- The computed date, per (company, tax, competence month), with the tax's current due_day and the
-- adjustment previous_business_day (the default every tax has at the release):
--   1. the tax's due_day of the month after the competence month;
--   2. a day that month lacks is its last day;
--   3. a day that is not a business day becomes the nearest earlier business day;
--   4. when that would fall before the first day of that month, the nearest later business day.
-- Business day: Monday to Friday, not a banking holiday (shared_kernel::calendar::banking_holidays):
-- 01/01, 21/04, 01/05, 07/09, 12/10, 02/11, 15/11, 20/11 (from 2024), 25/12, Good Friday, Carnival
-- Monday and Tuesday, and Corpus Christi, for every year the months cover.
--
-- Only the live payable of each month (finance.titles, origin 'monthly_withholding', not removed)
-- and only months where no installment is due on the computed date, in three parts:
--   to_correct            never had a settlement row (reversed included), one installment;
--   several_installments  never had a settlement row, more than one installment;
--   ever_settled          has a settlement row, reversed or not.
-- Each row: company, tax, competence, the installments' current dates (in their order), and the
-- computed date. No producer data.
--
-- Read only: one READ ONLY transaction, rolled back at the end; no writes, no DDL, no temporary
-- tables.
--
-- How to run: read-only, so nothing can be written even by mistake. Use a read-only role (one
-- with only SELECT on the finance schema), or force read-only on the session:
--   PGOPTIONS='-c default_transaction_read_only=on' \
--     psql "$DATABASE_URL" -X -v ON_ERROR_STOP=1 -f e5-month-payables-due-date.sql
--
-- The output is internal company data (companies, taxes, amounts by month): keep it inside the
-- team and the user, never in tickets, chats, or public places, and delete local copies when done.

BEGIN READ ONLY;
SET LOCAL statement_timeout = '60s';
SET LOCAL lock_timeout = '5s';

WITH months AS (
  SELECT m.company_id,
         m.tax_id,
         x.name AS tax,
         x.due_day,
         m.month AS competence,
         t.id AS title_id,
         (m.month + interval '1 month')::date AS next_month
  FROM finance.monthly_withholdings m
  JOIN finance.withholding_taxes x
    ON x.id = m.tax_id
   AND x.company_id = m.company_id
  JOIN finance.titles t
    ON t.origin = 'monthly_withholding'
   AND t.origin_id = m.id
   AND t.company_id = m.company_id
   AND t.deleted_at IS NULL
),
years AS (
  SELECT generate_series(
           COALESCE(MIN(extract(year FROM next_month)::int), 2000),
           COALESCE(MAX(extract(year FROM next_month)::int), 2000) + 1
         ) AS y
  FROM months
),
easter AS (
  SELECT y,
         make_date(y, (h + l - 7 * mm + 114) / 31, (h + l - 7 * mm + 114) % 31 + 1) AS sunday
  FROM (
    SELECT y, h, l, (a + 11 * h + 22 * l) / 451 AS mm
    FROM (
      SELECT y, a, h, (32 + 2 * e + 2 * i - h - k) % 7 AS l
      FROM (
        SELECT y, a, e, i, k, (19 * a + b - d - g + 15) % 30 AS h
        FROM (
          SELECT y,
                 y % 19 AS a,
                 y / 100 AS b,
                 (y / 100) / 4 AS d,
                 (y / 100) % 4 AS e,
                 ((y / 100) - ((y / 100) + 8) / 25 + 1) / 3 AS g,
                 (y % 100) / 4 AS i,
                 (y % 100) % 4 AS k
          FROM years
        ) s1
      ) s2
    ) s3
  ) s4
),
holidays AS (
  SELECT make_date(years.y, f.mo, f.dd) AS day
  FROM years
  CROSS JOIN (VALUES (1, 1), (4, 21), (5, 1), (9, 7), (10, 12), (11, 2), (11, 15), (12, 25))
    AS f (mo, dd)
  UNION
  SELECT make_date(y, 11, 20) FROM years WHERE y >= 2024
  UNION
  SELECT sunday + o.days
  FROM easter
  CROSS JOIN (VALUES (-2), (-48), (-47), (60)) AS o (days)
),
based AS (
  SELECT ms.*,
         make_date(
           extract(year FROM ms.next_month)::int,
           extract(month FROM ms.next_month)::int,
           LEAST(ms.due_day::int,
                 extract(day FROM (ms.next_month + interval '1 month - 1 day'))::int)
         ) AS base_day
  FROM months ms
),
computed AS (
  SELECT b.*,
         COALESCE(
           (SELECT MAX(d::date)
            FROM generate_series(b.next_month::timestamp, b.base_day::timestamp, interval '1 day') d
            WHERE extract(isodow FROM d) < 6
              AND d::date NOT IN (SELECT day FROM holidays)),
           (SELECT MIN(d::date)
            FROM generate_series((b.base_day + 1)::timestamp, (b.base_day + 15)::timestamp,
                                 interval '1 day') d
            WHERE extract(isodow FROM d) < 6
              AND d::date NOT IN (SELECT day FROM holidays))
         ) AS computed_on
  FROM based b
),
payables AS (
  SELECT c.company_id,
         c.tax,
         c.competence,
         c.computed_on,
         COUNT(i.number) AS installments,
         string_agg(to_char(i.due_on, 'YYYY-MM-DD'), ', ' ORDER BY i.number) AS current_due_on,
         bool_and(i.due_on <> c.computed_on) AS differs,
         EXISTS (
           SELECT 1 FROM finance.settlements s
           WHERE s.title_id = c.title_id AND s.company_id = c.company_id
         ) AS ever_settled
  FROM computed c
  JOIN finance.installments i ON i.title_id = c.title_id
  GROUP BY c.company_id, c.tax, c.competence, c.computed_on, c.title_id
)
SELECT CASE
         WHEN p.ever_settled THEN 'ever_settled'
         WHEN p.installments > 1 THEN 'several_installments'
         ELSE 'to_correct'
       END AS part,
       p.company_id,
       p.tax,
       p.competence,
       p.current_due_on,
       p.computed_on
FROM payables p
WHERE p.differs
ORDER BY CASE
           WHEN p.ever_settled THEN 3
           WHEN p.installments > 1 THEN 2
           ELSE 1
         END,
         p.company_id, p.tax, p.competence;

ROLLBACK;
