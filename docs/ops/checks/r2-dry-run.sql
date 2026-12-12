-- R2 dry run: ADR 0037 Delta 7 R2 rev (append-only), section 4, checks DR-0 to DR-10
-- (docs/adr/0037-sale-allocations-r2-append-only.md on agent/adr0037r2).
--
-- Read-only: one BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY, closed by ROLLBACK,
-- so every block reads the same snapshot. No CREATE, no temp table, no write.
-- Every result is per company id. It prints ids, counts, grams and centavos only: no names, no
-- documents, no descriptions.
--
-- Run (a role that can read the finance schema; psql 12 or later):
--   psql -v ON_ERROR_STOP=1 -X -f docs/ops/checks/r2-dry-run.sql "$DATABASE_URL"
-- Save the output with its date: the user's "pode aplicar" refers to a named run, and the run
-- after the release must print DR-0 and DR-9 identical.
-- Safe without PGOPTIONS: the script itself sets, for its transaction only, lock_timeout = '2s'
-- (it never waits on a writer), statement_timeout = '300s', TimeZone = 'UTC' and
-- DateStyle = 'ISO, YMD' (the DR-0 checksums cast timestamps to text, so every run must render
-- them the same way).
--
-- Schemas. The script reads no column that exists only on B2, B3 or B4, and runs on:
--   production (ed520ad6): no finance.sale_allocations. Every sale with contract_id is read as
--     having the one whole active allocation R1's backfill (20261201100000) gives it, with every
--     item on it and the offsets of the sale's contract on it (allocation id = sale id). So DR-1
--     and DR-7 are 0 by construction there: R1's own DO block checks the same on deploy.
--   origin/main (B1) and later: the allocations, items' and offsets' allocation_id as stored.
-- The first block says which one it found (has_allocations).
--
-- Terms (ADR section 4):
--   whole sale (legacy whole sale): a sale with exactly one active allocation whose quantity equals
--     sales.quantity; its allocation is the whole allocation.
--   live: a title with deleted_at NULL; a commission with status <> 'canceled'.
--   resolver: the money of allocation X = the live 'sale_allocation' rows with origin_id X, plus,
--     when X is a whole allocation, the live 'sale' rows of its sale (ADR 2.1, option A).
--   paid share of a commission: as the commissions list computes it (CommissionRepository totals),
--     the brokerage payable's settled sum spread over its 'earned' and 'reverted' commissions in
--     (earned_on, created_at, id) order.
--
-- Blocks, in order (each header names its DR id; the letters are the first version's sections):
--   RUN    date, database, has_allocations, last migration version per schema read.
--   DR-0   per company: count, Σ amount, Σ settled of live titles by origin and kind; count, Σ value
--          of commissions by origin and status; md5 checksums of those titles and commissions.
--          Identical after the release (option A changes no row).
--   DR-1a  sales whose active allocations are not exactly one, of the sale's contract, whole; and
--          active allocations of a sale with contract_id NULL or another contract. Expected none.
--   DR-1b  sales with contract_id and no active allocation. Expected none.
--   DR-1c  per company: items with allocation_id NULL of whole sales (count, Σ grams); then listed.
--   DR-1d  offsets with allocation_id NULL of whole sales whose contract and company are the whole
--          allocation's. Expected none.
--   DR-2   (a, b) per company: whole sales; their live 'sale' receivables: count, Σ amount,
--          Σ settled, open / partial / settled, with an offset settlement, with a live note
--          (finance.fiscal_notes active, operation 'sale' on the sale, or on the title), with
--          fiscal_invoice_id.
--   DR-3   (c) per company: 'sale' commissions of whole sales by status and by "brokerage of the
--          whole allocation's contract": count, Σ value, count with a paid share, Σ paid share,
--          count whose brokerage payable has a settlement. Then the "no" rows listed.
--   DR-4   (d) per company: every live 'sale' receivable classified (a) whole allocation's,
--          (b) remainder's (sale not canceled, no whole allocation, priced by hand, by the lousa or
--          partly allocated), (c) neither (canceled sale, no sale of the title's company, or no
--          allocation and no hand price). Each class is its own predicate: `overlaps` (rows in more
--          than one) and `uncovered` (rows in none) are expected 0; `matches` = both 0 and a + b + c
--          equals all, count and Σ amount. Then the (c) rows listed.
--   DR-5   allocations with live money under both origins (receivable, or commission of one
--          brokerage). Expected none.
--   DR-6   allocations with more than one live receivable, or more than one live commission per
--          brokerage, both origins counted through the resolver. Expected none.
--   DR-7   per contract: delivered, priced grams, priced value, unpriced grams through active
--          allocations and their items vs through sales.contract_id (sales not canceled); only the
--          contracts that differ. Expected none.
--   DR-8   per fixed contract: Σ receivable amount through the resolver vs Σ item value of its
--          active allocations of sales not canceled; the count, then the contracts that differ (an
--          edited installment schedule is legitimate).
--   DR-9   per company: Σ open and Σ settled of live GrainSale receivables, Σ value of live
--          commissions, rows of finance.titles_missing_invoice. Identical after the release.
--   DR-11  per company: preview of the links option (S) would insert (ADR 8.1): live 'sale'
--          receivables of whole sales (count, Σ amount, Σ settled) and 'sale' commissions of whole
--          sales on the brokerage of the whole allocation's contract, any status (count, Σ value, by
--          status). `matches_dr2` and `matches_dr3` compare them with the same totals selected
--          another way (sales with one active allocation, by grouping); expected true.
--   DR-12  titles or commissions the selection would link twice, or to two allocations. Expected
--          none (reason link_twice).
--   DR-13  per company: on production, the sales with contract_id and their grams (what B1 will
--          insert as whole allocations); on a schema with allocations, the sales with contract_id
--          and no active whole allocation. The second part expected 0.
--   DR-14  per contract: Σ receivable amount through the (S) read path ('sale_allocation' rows of
--          its active allocations plus the previewed links) vs through the (A) resolver; only the
--          contracts that differ, after a count per company. Expected none.
--   DR-15  per company, information: linked commissions whose brokerage payable has a settlement;
--          linked receivables with an offset settlement or a live note.
--   DR-16  per company, information for ADR section 9: commissions in status 'reverted' (count,
--          Σ value, Σ paid share); then the 'reverted' sales with a settled receivable, listed.
--   DR-10  (e) sales that don't fit, one row per sale and reason: the lists of DR-1, DR-4 (c),
--          DR-5, DR-6, DR-8 and DR-12, plus the first version's reasons. Reason codes:
--            DR-1a allocations_not_one_whole_of_contract, allocation_of_other_contract
--            DR-1b contract_without_allocation
--            DR-1c items_without_allocation
--            DR-1d offset_without_allocation
--            DR-4c receivable_neither
--            DR-5  money_under_both_origins_receivable, money_under_both_origins_commission
--            DR-6  more_than_one_live_receivable, more_than_one_live_commission
--            DR-8  receivable_differs_from_allocation_value (per sale)
--            DR-12 link_twice
--            info  sale_contract_other_company, sale_contract_not_sale_kind,
--                  receivable_partially_settled, receivable_fully_settled, commission_paid,
--                  priced_sale_without_receivable, canceled_sale_with_live_receivable,
--                  canceled_sale_with_live_commission, live_commission_other_contract,
--                  offset_other_contract, items_quantity_differs
--          `expected` and `found` carry the numbers behind the reason (grams, centavos or counts).

\set QUIET on
\pset footer off
\pset null '-'

BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '300s';
SET LOCAL lock_timeout = '2s';
SET LOCAL TimeZone = 'UTC';
SET LOCAL DateStyle = 'ISO, YMD';
SET LOCAL idle_in_transaction_session_timeout = '600s';

SELECT to_regclass('finance.sale_allocations') IS NOT NULL AS has_allocations \gset

\if :has_allocations
\set active '(SELECT a.id AS allocation_id, a.sale_id, a.company_id, a.contract_id, a.quantity FROM finance.sale_allocations a WHERE a.ended_at IS NULL)'
\set item_alloc 'i.allocation_id'
\set offset_alloc 'o.allocation_id'
\else
\set active '(SELECT s.id AS allocation_id, s.id AS sale_id, s.company_id, s.contract_id, s.quantity FROM finance.sales s WHERE s.contract_id IS NOT NULL)'
\set item_alloc '(SELECT x.id FROM finance.sales x WHERE x.id = i.sale_id AND x.contract_id IS NOT NULL)'
\set offset_alloc '(SELECT x.id FROM finance.sales x WHERE x.id = o.sale_id AND x.contract_id = o.contract_id AND x.company_id = o.company_id)'
\endif

\set whole '(SELECT a.allocation_id, a.sale_id, a.company_id, a.contract_id, a.quantity FROM ' :active ' a JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id WHERE a.quantity = s.quantity AND NOT EXISTS (SELECT 1 FROM ' :active ' b WHERE b.sale_id = a.sale_id AND b.allocation_id <> a.allocation_id))'
\set titled '(SELECT t.id, t.company_id, t.kind, t.category_id, t.origin, t.origin_id, t.version, t.deleted_at, t.fiscal_invoice_id, (SELECT COALESCE(sum(i.amount), 0) FROM finance.installments i WHERE i.title_id = t.id) AS amount, (SELECT COALESCE(sum(i.settled), 0) FROM finance.installments i WHERE i.title_id = t.id) AS settled FROM finance.titles t)'
\set shares '(SELECT k.id, LEAST(k.value, GREATEST(COALESCE(p.settled, 0) - k.before, 0)) AS share FROM (SELECT c.id, c.brokerage_id, c.company_id, c.value, COALESCE(sum(c.value) OVER (PARTITION BY c.brokerage_id ORDER BY c.earned_on, c.created_at, c.id ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS before FROM finance.commissions c WHERE c.status IN (''earned'', ''reverted'')) k LEFT JOIN (SELECT t.origin_id AS brokerage_id, t.company_id, sum(i.settled) AS settled FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id WHERE t.origin = ''brokerage'' AND t.deleted_at IS NULL GROUP BY t.origin_id, t.company_id) p ON p.brokerage_id = k.brokerage_id AND p.company_id = k.company_id)'
\set money_titles '(SELECT a.company_id, a.sale_id, a.allocation_id, t.id AS title_id FROM ' :active ' a JOIN finance.titles t ON t.origin = ''sale_allocation'' AND t.origin_id = a.allocation_id AND t.deleted_at IS NULL UNION ALL SELECT w.company_id, w.sale_id, w.allocation_id, t.id FROM ' :whole ' w JOIN finance.titles t ON t.origin = ''sale'' AND t.origin_id = w.sale_id AND t.company_id = w.company_id AND t.deleted_at IS NULL)'
\set money_commissions '(SELECT a.company_id, a.sale_id, a.allocation_id, c.brokerage_id, c.id AS commission_id FROM ' :active ' a JOIN finance.commissions c ON c.origin = ''sale_allocation'' AND c.origin_id = a.allocation_id AND c.status <> ''canceled'' UNION ALL SELECT w.company_id, w.sale_id, w.allocation_id, c.brokerage_id, c.id FROM ' :whole ' w JOIN finance.commissions c ON c.origin = ''sale'' AND c.origin_id = w.sale_id AND c.company_id = w.company_id AND c.status <> ''canceled'')'
\set money_by_allocation '(SELECT m.allocation_id, count(DISTINCT m.title_id) AS receivables, COALESCE(sum(i.amount), 0) AS amount FROM ' :money_titles ' m LEFT JOIN finance.installments i ON i.title_id = m.title_id GROUP BY m.allocation_id)'
\set dr4 '(SELECT t.company_id, t.id AS title_id, t.origin_id AS sale_id, t.amount, t.settled, s.status AS sale_status, (s.id IS NOT NULL AND s.status <> ''canceled'' AND EXISTS (SELECT 1 FROM ' :whole ' w WHERE w.sale_id = s.id)) AS is_a, (s.id IS NOT NULL AND s.status <> ''canceled'' AND NOT EXISTS (SELECT 1 FROM ' :whole ' w WHERE w.sale_id = s.id) AND (s.price_per_sack IS NOT NULL OR EXISTS (SELECT 1 FROM finance.sale_items i WHERE i.sale_id = s.id AND i.board_price_id IS NOT NULL) OR EXISTS (SELECT 1 FROM ' :active ' a WHERE a.sale_id = s.id))) AS is_b, (s.id IS NULL OR s.status = ''canceled'' OR (NOT EXISTS (SELECT 1 FROM ' :whole ' w WHERE w.sale_id = s.id) AND s.price_per_sack IS NULL AND NOT EXISTS (SELECT 1 FROM finance.sale_items i WHERE i.sale_id = s.id AND i.board_price_id IS NOT NULL) AND NOT EXISTS (SELECT 1 FROM ' :active ' a WHERE a.sale_id = s.id))) AS is_c FROM ' :titled ' t LEFT JOIN finance.sales s ON s.id = t.origin_id AND s.company_id = t.company_id WHERE t.origin = ''sale'' AND t.deleted_at IS NULL)'
\set link_titles '(SELECT w.company_id, w.sale_id, w.allocation_id, w.contract_id, t.id AS title_id FROM ' :whole ' w JOIN finance.titles t ON t.origin = ''sale'' AND t.origin_id = w.sale_id AND t.company_id = w.company_id AND t.deleted_at IS NULL)'
\set link_commissions '(SELECT w.company_id, w.sale_id, w.allocation_id, w.contract_id, c.id AS commission_id, c.brokerage_id, c.status, c.value FROM ' :whole ' w JOIN finance.commissions c ON c.origin = ''sale'' AND c.origin_id = w.sale_id AND c.company_id = w.company_id JOIN finance.brokerages b ON b.id = c.brokerage_id AND b.contract_id = w.contract_id)'

SELECT to_regclass('finance._sqlx_migrations') IS NOT NULL AS has_migrations_table \gset

\echo == RUN
\if :has_migrations_table
SELECT now() AS run_at, current_database() AS database, :'has_allocations'::boolean AS has_allocations,
       (SELECT max(version) FROM finance._sqlx_migrations) AS finance_migration;
\else
SELECT now() AS run_at, current_database() AS database, :'has_allocations'::boolean AS has_allocations,
       NULL::bigint AS finance_migration;
\endif

\echo
\echo == DR-0 live titles of origin sale and sale_allocation, per company, origin and kind
SELECT t.company_id, t.origin, t.kind, count(*) AS titles, sum(t.amount) AS amount, sum(t.settled) AS settled
  FROM :titled t
 WHERE t.origin IN ('sale', 'sale_allocation') AND t.deleted_at IS NULL
 GROUP BY 1, 2, 3
 ORDER BY 1, 2, 3;

\echo
\echo == DR-0 commissions of origin sale and sale_allocation, per company, origin and status
SELECT c.company_id, c.origin, c.status, count(*) AS commissions, COALESCE(sum(c.value), 0) AS value
  FROM finance.commissions c
 WHERE c.origin IN ('sale', 'sale_allocation')
 GROUP BY 1, 2, 3
 ORDER BY 1, 2, 3;

\echo
\echo == DR-0 checksums per company (titles: every row of those origins, removed ones too)
WITH t AS (
  SELECT t.company_id,
         md5(string_agg(t.id::text || '|' || t.origin || '|' || t.origin_id::text || '|' || t.version::text
                        || '|' || t.amount::text || '|' || t.settled::text || '|' || COALESCE(t.deleted_at::text, ''),
                        ',' ORDER BY t.id)) AS titles_md5,
         count(*) AS titles
    FROM :titled t
   WHERE t.origin IN ('sale', 'sale_allocation')
   GROUP BY t.company_id
), c AS (
  SELECT c.company_id,
         md5(string_agg(c.id::text || '|' || c.origin || '|' || c.origin_id::text || '|' || c.status
                        || '|' || COALESCE(c.value::text, '') || '|' || c.brokerage_id::text,
                        ',' ORDER BY c.id)) AS commissions_md5,
         count(*) AS commissions
    FROM finance.commissions c
   WHERE c.origin IN ('sale', 'sale_allocation')
   GROUP BY c.company_id
)
SELECT COALESCE(t.company_id, c.company_id) AS company_id, t.titles, t.titles_md5, c.commissions, c.commissions_md5
  FROM t FULL JOIN c ON c.company_id = t.company_id
 ORDER BY 1;

\echo
\echo == DR-1a sales whose active allocations are not one whole allocation of the contract of the sale (expected none)
SELECT s.company_id, s.id AS sale_id, s.ticket_id, s.contract_id AS sale_contract_id,
       count(a.allocation_id) AS active_allocations,
       count(a.allocation_id) FILTER (WHERE a.contract_id = s.contract_id) AS of_sale_contract,
       COALESCE(sum(a.quantity), 0) AS allocated_grams, s.quantity AS sale_grams,
       string_agg(a.contract_id::text, ' ' ORDER BY a.contract_id) AS allocation_contract_ids
  FROM finance.sales s
  JOIN :active a ON a.sale_id = s.id
 GROUP BY s.company_id, s.id, s.ticket_id, s.contract_id, s.quantity
HAVING s.contract_id IS NULL
    OR count(a.allocation_id) <> 1
    OR bool_or(a.contract_id <> s.contract_id)
    OR max(a.quantity) <> s.quantity
 ORDER BY 1, 2;

\echo
\echo == DR-1b sales with a contract and no active allocation (expected none)
SELECT s.company_id, s.id AS sale_id, s.ticket_id, s.contract_id, s.status
  FROM finance.sales s
 WHERE s.contract_id IS NOT NULL
   AND NOT EXISTS (SELECT 1 FROM :active a WHERE a.sale_id = s.id)
 ORDER BY 1, 2;

\echo
\echo == DR-1c items with allocation_id NULL of whole sales, per company (expected none)
SELECT w.company_id, count(*) AS items, COALESCE(sum(i.quantity), 0) AS grams, count(DISTINCT w.sale_id) AS sales
  FROM :whole w
  JOIN finance.sale_items i ON i.sale_id = w.sale_id
 WHERE :item_alloc IS NULL
 GROUP BY w.company_id
 ORDER BY 1;

\echo
\echo == DR-1d offsets with allocation_id NULL on the contract and company of the whole allocation (expected none)
SELECT w.company_id, w.sale_id, o.id AS offset_id, o.amount, o.deleted_at IS NOT NULL AS removed
  FROM :whole w
  JOIN finance.offsets o ON o.sale_id = w.sale_id AND o.contract_id = w.contract_id AND o.company_id = w.company_id
 WHERE :offset_alloc IS NULL
 ORDER BY 1, 2, 3;

\echo
\echo == DR-2 legacy receivables: live sale titles of whole sales, per company
WITH r AS (
  SELECT w.company_id, w.sale_id, t.id, t.amount, t.settled, t.fiscal_invoice_id,
         EXISTS (SELECT 1 FROM finance.settlements st
                  WHERE st.title_id = t.id AND st.deleted_at IS NULL AND st.kind = 'offset') AS with_offset,
         EXISTS (SELECT 1 FROM finance.fiscal_notes n
                  WHERE n.company_id = w.company_id AND n.status = 'active'
                    AND ((n.operation = 'sale' AND n.operation_id = w.sale_id) OR n.title_id = t.id)) AS with_note
    FROM :whole w
    JOIN :titled t ON t.origin = 'sale' AND t.origin_id = w.sale_id AND t.company_id = w.company_id
                  AND t.deleted_at IS NULL
), s AS (
  SELECT company_id, count(*) AS whole_sales FROM :whole GROUP BY company_id
)
SELECT s.company_id, s.whole_sales,
       count(r.id) AS receivables,
       COALESCE(sum(r.amount), 0) AS amount,
       COALESCE(sum(r.settled), 0) AS settled,
       count(r.id) FILTER (WHERE r.settled = 0) AS open,
       count(r.id) FILTER (WHERE r.settled > 0 AND r.settled < r.amount) AS partial,
       count(r.id) FILTER (WHERE r.settled > 0 AND r.settled = r.amount) AS fully_settled,
       count(r.id) FILTER (WHERE r.with_offset) AS with_offset,
       count(r.id) FILTER (WHERE r.with_note) AS with_live_note,
       count(r.id) FILTER (WHERE r.fiscal_invoice_id IS NOT NULL) AS with_fiscal_invoice_id
  FROM s LEFT JOIN r ON r.company_id = s.company_id
 GROUP BY s.company_id, s.whole_sales
 ORDER BY 1;

\echo
\echo == DR-3 legacy commissions: sale commissions of whole sales, per company, status and contract
WITH k AS (
  SELECT w.company_id, c.id, w.sale_id, c.status, c.value, c.brokerage_id,
         b.contract_id = w.contract_id AS of_whole_contract,
         COALESCE(sh.share, 0) AS share,
         EXISTS (SELECT 1 FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
                  WHERE t.origin = 'brokerage' AND t.origin_id = c.brokerage_id AND t.deleted_at IS NULL
                    AND i.settled > 0) AS payable_settled
    FROM :whole w
    JOIN finance.commissions c ON c.origin = 'sale' AND c.origin_id = w.sale_id AND c.company_id = w.company_id
    JOIN finance.brokerages b ON b.id = c.brokerage_id
    LEFT JOIN :shares sh ON sh.id = c.id
)
SELECT company_id, status, of_whole_contract, count(*) AS commissions, COALESCE(sum(value), 0) AS value,
       count(*) FILTER (WHERE share > 0) AS with_paid_share, COALESCE(sum(share), 0) AS paid_share,
       count(*) FILTER (WHERE payable_settled) AS payable_settled
  FROM k
 GROUP BY 1, 2, 3
 ORDER BY 1, 2, 3;

\echo
\echo == DR-3 commissions of whole sales on the brokerage of another contract (stay sale as history)
SELECT w.company_id, w.sale_id, c.id AS commission_id, c.status, c.value, b.contract_id AS brokerage_contract_id
  FROM :whole w
  JOIN finance.commissions c ON c.origin = 'sale' AND c.origin_id = w.sale_id AND c.company_id = w.company_id
  JOIN finance.brokerages b ON b.id = c.brokerage_id
 WHERE b.contract_id <> w.contract_id
 ORDER BY 1, 2, 3;

\echo
\echo == DR-4 classification of every live sale receivable, per company
WITH r AS (
  SELECT d.company_id, d.amount, COALESCE(d.is_a, false) AS is_a, COALESCE(d.is_b, false) AS is_b,
         COALESCE(d.is_c, false) AS is_c,
         COALESCE(d.is_a, false)::int + COALESCE(d.is_b, false)::int + COALESCE(d.is_c, false)::int AS classes
    FROM :dr4 d
)
SELECT company_id,
       count(*) FILTER (WHERE is_a) AS a_whole, COALESCE(sum(amount) FILTER (WHERE is_a), 0) AS a_amount,
       count(*) FILTER (WHERE is_b) AS b_remainder, COALESCE(sum(amount) FILTER (WHERE is_b), 0) AS b_amount,
       count(*) FILTER (WHERE is_c) AS c_neither, COALESCE(sum(amount) FILTER (WHERE is_c), 0) AS c_amount,
       count(*) AS all_live, sum(amount) AS all_amount,
       count(*) FILTER (WHERE classes > 1) AS overlaps,
       count(*) FILTER (WHERE classes = 0) AS uncovered,
       count(*) FILTER (WHERE classes > 1) = 0
         AND count(*) FILTER (WHERE classes = 0) = 0
         AND count(*) FILTER (WHERE is_a) + count(*) FILTER (WHERE is_b) + count(*) FILTER (WHERE is_c) = count(*)
         AND COALESCE(sum(amount) FILTER (WHERE is_a), 0) + COALESCE(sum(amount) FILTER (WHERE is_b), 0)
             + COALESCE(sum(amount) FILTER (WHERE is_c), 0) = sum(amount) AS matches
  FROM r
 GROUP BY company_id
 ORDER BY 1;

\echo
\echo == DR-4 (c) live sale receivables of no allocation and no hand price, or of a canceled sale, or of no sale of the same company
SELECT d.company_id, d.sale_id, d.title_id, d.amount, d.settled, d.sale_status
  FROM :dr4 d
 WHERE d.is_c
 ORDER BY 1, 2, 3;

\echo
\echo == DR-5 allocations with live money under both origins (expected none)
SELECT w.company_id, w.sale_id, w.allocation_id, 'receivable' AS money, NULL::uuid AS brokerage_id
  FROM :whole w
 WHERE EXISTS (SELECT 1 FROM finance.titles t WHERE t.origin = 'sale' AND t.origin_id = w.sale_id
                  AND t.company_id = w.company_id AND t.deleted_at IS NULL)
   AND EXISTS (SELECT 1 FROM finance.titles t WHERE t.origin = 'sale_allocation' AND t.origin_id = w.allocation_id
                  AND t.deleted_at IS NULL)
UNION ALL
SELECT w.company_id, w.sale_id, w.allocation_id, 'commission', c.brokerage_id
  FROM :whole w
  JOIN finance.commissions c ON c.origin = 'sale' AND c.origin_id = w.sale_id AND c.company_id = w.company_id
                            AND c.status <> 'canceled'
 WHERE EXISTS (SELECT 1 FROM finance.commissions n WHERE n.origin = 'sale_allocation' AND n.origin_id = w.allocation_id
                  AND n.brokerage_id = c.brokerage_id AND n.status <> 'canceled')
 ORDER BY 1, 2, 4;

\echo
\echo == DR-6 allocations with more than one live receivable or live commission per brokerage, through the resolver (expected none)
SELECT company_id, sale_id, allocation_id, 'receivables' AS money, NULL::uuid AS brokerage_id, count(*) AS live
  FROM :money_titles m GROUP BY 1, 2, 3 HAVING count(*) > 1
UNION ALL
SELECT company_id, sale_id, allocation_id, 'commissions', brokerage_id, count(*)
  FROM :money_commissions m GROUP BY 1, 2, 3, 5 HAVING count(*) > 1
 ORDER BY 1, 2, 4;

\echo
\echo == DR-7 contracts whose figures through allocations differ from those through sales.contract_id (expected none)
WITH by_alloc AS (
  SELECT a.contract_id, a.company_id,
         sum(i.quantity) AS delivered,
         COALESCE(sum(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0) AS priced,
         COALESCE(sum(i.value), 0) AS priced_value,
         COALESCE(sum(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0) AS unpriced
    FROM :active a
    JOIN finance.sales s ON s.id = a.sale_id AND s.status <> 'canceled'
    JOIN finance.sale_items i ON i.sale_id = s.id AND :item_alloc = a.allocation_id
   GROUP BY a.contract_id, a.company_id
), by_sale AS (
  SELECT s.contract_id, s.company_id,
         sum(i.quantity) AS delivered,
         COALESCE(sum(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0) AS priced,
         COALESCE(sum(i.value), 0) AS priced_value,
         COALESCE(sum(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0) AS unpriced
    FROM finance.sales s
    JOIN finance.sale_items i ON i.sale_id = s.id
   WHERE s.contract_id IS NOT NULL AND s.status <> 'canceled'
   GROUP BY s.contract_id, s.company_id
)
SELECT COALESCE(x.company_id, y.company_id) AS company_id, COALESCE(x.contract_id, y.contract_id) AS contract_id,
       x.delivered AS delivered_alloc, y.delivered AS delivered_sale,
       x.priced AS priced_alloc, y.priced AS priced_sale,
       x.priced_value AS value_alloc, y.priced_value AS value_sale,
       x.unpriced AS unpriced_alloc, y.unpriced AS unpriced_sale
  FROM by_alloc x
  FULL JOIN by_sale y ON y.contract_id = x.contract_id AND y.company_id = x.company_id
 WHERE (x.delivered, x.priced, x.priced_value, x.unpriced) IS DISTINCT FROM (y.delivered, y.priced, y.priced_value, y.unpriced)
 ORDER BY 1, 2;

\echo
\echo == DR-8 fixed contracts: receivables through the resolver vs value of their allocations (count, then the differing ones)
WITH alloc_value AS (
  SELECT a.company_id, a.contract_id, a.allocation_id, a.sale_id,
         (SELECT COALESCE(sum(i.value), 0) FROM finance.sale_items i
           WHERE i.sale_id = a.sale_id AND :item_alloc = a.allocation_id) AS value
    FROM :active a
    JOIN finance.sales s ON s.id = a.sale_id AND s.status <> 'canceled'
    JOIN finance.contracts c ON c.id = a.contract_id AND c.pricing = 'fixed'
), alloc_money AS (
  SELECT v.company_id, v.contract_id, v.allocation_id, v.sale_id, v.value, COALESCE(m.amount, 0) AS receivable
    FROM alloc_value v
    LEFT JOIN :money_by_allocation m ON m.allocation_id = v.allocation_id
), per_contract AS (
  SELECT company_id, contract_id, sum(value) AS allocations_value, sum(receivable) AS receivables
    FROM alloc_money GROUP BY company_id, contract_id
)
SELECT company_id, count(*) AS fixed_contracts, count(*) FILTER (WHERE allocations_value <> receivables) AS differing
  FROM per_contract GROUP BY company_id ORDER BY 1;

WITH alloc_value AS (
  SELECT a.company_id, a.contract_id, a.allocation_id, a.sale_id,
         (SELECT COALESCE(sum(i.value), 0) FROM finance.sale_items i
           WHERE i.sale_id = a.sale_id AND :item_alloc = a.allocation_id) AS value
    FROM :active a
    JOIN finance.sales s ON s.id = a.sale_id AND s.status <> 'canceled'
    JOIN finance.contracts c ON c.id = a.contract_id AND c.pricing = 'fixed'
), alloc_money AS (
  SELECT v.company_id, v.contract_id, v.value, COALESCE(m.amount, 0) AS receivable
    FROM alloc_value v
    LEFT JOIN :money_by_allocation m ON m.allocation_id = v.allocation_id
)
SELECT company_id, contract_id, sum(value) AS allocations_value, sum(receivable) AS receivables,
       sum(receivable) - sum(value) AS difference
  FROM alloc_money
 GROUP BY company_id, contract_id
HAVING sum(value) <> sum(receivable)
 ORDER BY 1, 2;

\echo
\echo == DR-9 company totals that must not change with the release
WITH companies AS (
  SELECT company_id FROM finance.titles UNION SELECT company_id FROM finance.commissions
), grain AS (
  SELECT t.company_id, sum(t.amount - t.settled) AS open, sum(t.settled) AS settled, count(*) AS receivables
    FROM :titled t
    JOIN finance.categories g ON g.id = t.category_id AND g.system_key = 'grain_sale'
   WHERE t.kind = 'receivable' AND t.deleted_at IS NULL
   GROUP BY t.company_id
), comm AS (
  SELECT company_id, COALESCE(sum(value), 0) AS live_value, count(*) AS live
    FROM finance.commissions WHERE status <> 'canceled' GROUP BY company_id
), missing AS (
  SELECT company_id, count(*) AS titles FROM finance.titles_missing_invoice GROUP BY company_id
)
SELECT k.company_id,
       COALESCE(g.receivables, 0) AS grain_sale_receivables, COALESCE(g.open, 0) AS grain_sale_open,
       COALESCE(g.settled, 0) AS grain_sale_settled,
       COALESCE(c.live, 0) AS live_commissions, COALESCE(c.live_value, 0) AS live_commission_value,
       COALESCE(m.titles, 0) AS titles_missing_invoice
  FROM companies k
  LEFT JOIN grain g ON g.company_id = k.company_id
  LEFT JOIN comm c ON c.company_id = k.company_id
  LEFT JOIN missing m ON m.company_id = k.company_id
 ORDER BY 1;

\echo
\echo == DR-11 preview of the links option S would insert, per company
WITH one_whole AS (
  SELECT a.sale_id, max(a.contract_id::text)::uuid AS contract_id
    FROM :active a
    JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
   GROUP BY a.sale_id, s.quantity
  HAVING count(*) = 1 AND max(a.quantity) = s.quantity
), recv AS (
  SELECT l.company_id, count(*) AS n, COALESCE(sum(t.amount), 0) AS amount, COALESCE(sum(t.settled), 0) AS settled
    FROM :link_titles l JOIN :titled t ON t.id = l.title_id
   GROUP BY l.company_id
), recv_check AS (
  SELECT t.company_id, count(*) AS n, COALESCE(sum(t.amount), 0) AS amount
    FROM :titled t
    JOIN finance.sales s ON s.id = t.origin_id AND s.company_id = t.company_id
    JOIN one_whole o ON o.sale_id = s.id
   WHERE t.origin = 'sale' AND t.deleted_at IS NULL
   GROUP BY t.company_id
), comm AS (
  SELECT l.company_id, count(*) AS n, COALESCE(sum(l.value), 0) AS value,
         count(*) FILTER (WHERE l.status = 'pending') AS pending,
         count(*) FILTER (WHERE l.status = 'earned') AS earned,
         count(*) FILTER (WHERE l.status = 'canceled') AS canceled,
         count(*) FILTER (WHERE l.status = 'reverted') AS reverted
    FROM :link_commissions l
   GROUP BY l.company_id
), comm_check AS (
  SELECT c.company_id, count(*) AS n, COALESCE(sum(c.value), 0) AS value
    FROM finance.commissions c
    JOIN finance.sales s ON s.id = c.origin_id AND s.company_id = c.company_id
    JOIN one_whole o ON o.sale_id = s.id
    JOIN finance.brokerages b ON b.id = c.brokerage_id AND b.contract_id = o.contract_id
   WHERE c.origin = 'sale'
   GROUP BY c.company_id
), companies AS (
  SELECT company_id FROM recv UNION SELECT company_id FROM recv_check
  UNION SELECT company_id FROM comm UNION SELECT company_id FROM comm_check
)
SELECT k.company_id,
       COALESCE(r.n, 0) AS link_receivables, COALESCE(r.amount, 0) AS amount, COALESCE(r.settled, 0) AS settled,
       COALESCE(c.n, 0) AS link_commissions, COALESCE(c.value, 0) AS value,
       COALESCE(c.pending, 0) AS pending, COALESCE(c.earned, 0) AS earned,
       COALESCE(c.canceled, 0) AS canceled, COALESCE(c.reverted, 0) AS reverted,
       (COALESCE(r.n, 0), COALESCE(r.amount, 0)) = (COALESCE(rc.n, 0), COALESCE(rc.amount, 0)) AS matches_dr2,
       (COALESCE(c.n, 0), COALESCE(c.value, 0)) = (COALESCE(cc.n, 0), COALESCE(cc.value, 0)) AS matches_dr3
  FROM companies k
  LEFT JOIN recv r ON r.company_id = k.company_id
  LEFT JOIN recv_check rc ON rc.company_id = k.company_id
  LEFT JOIN comm c ON c.company_id = k.company_id
  LEFT JOIN comm_check cc ON cc.company_id = k.company_id
 ORDER BY 1;

\echo
\echo == DR-12 rows the link selection would link twice or to two allocations (expected none)
SELECT l.company_id, 'title' AS row_kind, l.title_id AS row_id, count(*) AS links,
       count(DISTINCT l.allocation_id) AS allocations
  FROM :link_titles l
 GROUP BY l.company_id, l.title_id
HAVING count(*) > 1
UNION ALL
SELECT l.company_id, 'commission', l.commission_id, count(*), count(DISTINCT l.allocation_id)
  FROM :link_commissions l
 GROUP BY l.company_id, l.commission_id
HAVING count(*) > 1
 ORDER BY 1, 2, 3;

\echo
\echo == DR-13 allocations the links need, per company (without_whole_allocation expected 0)
SELECT s.company_id,
       count(*) AS sales_with_contract,
       COALESCE(sum(s.quantity), 0) AS grams,
       CASE WHEN :'has_allocations'::boolean THEN 0 ELSE count(*) END AS b1_will_insert,
       count(*) FILTER (WHERE NOT EXISTS (SELECT 1 FROM :whole w WHERE w.sale_id = s.id)) AS without_whole_allocation,
       COALESCE(sum(s.quantity) FILTER (WHERE NOT EXISTS (SELECT 1 FROM :whole w WHERE w.sale_id = s.id)), 0) AS without_whole_grams
  FROM finance.sales s
 WHERE s.contract_id IS NOT NULL
 GROUP BY s.company_id
 ORDER BY 1;

\echo
\echo == DR-14 per contract: receivables through the S read path vs the A resolver (count, then the differing ones)
WITH s_path AS (
  SELECT a.company_id, a.contract_id, t.id AS title_id
    FROM :active a
    JOIN finance.titles t ON t.origin = 'sale_allocation' AND t.origin_id = a.allocation_id AND t.deleted_at IS NULL
  UNION ALL
  SELECT l.company_id, l.contract_id, l.title_id
    FROM :link_titles l
), s_sum AS (
  SELECT p.company_id, p.contract_id, COALESCE(sum(i.amount), 0) AS amount
    FROM s_path p LEFT JOIN finance.installments i ON i.title_id = p.title_id
   GROUP BY p.company_id, p.contract_id
), a_sum AS (
  SELECT a.company_id, a.contract_id, COALESCE(sum(m.amount), 0) AS amount
    FROM :active a JOIN :money_by_allocation m ON m.allocation_id = a.allocation_id
   GROUP BY a.company_id, a.contract_id
), both_paths AS (
  SELECT COALESCE(x.company_id, y.company_id) AS company_id, COALESCE(x.contract_id, y.contract_id) AS contract_id,
         COALESCE(x.amount, 0) AS s_amount, COALESCE(y.amount, 0) AS a_amount
    FROM s_sum x FULL JOIN a_sum y ON y.contract_id = x.contract_id AND y.company_id = x.company_id
)
SELECT company_id, count(*) AS contracts, count(*) FILTER (WHERE s_amount <> a_amount) AS differing
  FROM both_paths GROUP BY company_id ORDER BY 1;

WITH s_path AS (
  SELECT a.company_id, a.contract_id, t.id AS title_id
    FROM :active a
    JOIN finance.titles t ON t.origin = 'sale_allocation' AND t.origin_id = a.allocation_id AND t.deleted_at IS NULL
  UNION ALL
  SELECT l.company_id, l.contract_id, l.title_id
    FROM :link_titles l
), s_sum AS (
  SELECT p.company_id, p.contract_id, COALESCE(sum(i.amount), 0) AS amount
    FROM s_path p LEFT JOIN finance.installments i ON i.title_id = p.title_id
   GROUP BY p.company_id, p.contract_id
), a_sum AS (
  SELECT a.company_id, a.contract_id, COALESCE(sum(m.amount), 0) AS amount
    FROM :active a JOIN :money_by_allocation m ON m.allocation_id = a.allocation_id
   GROUP BY a.company_id, a.contract_id
)
SELECT COALESCE(x.company_id, y.company_id) AS company_id, COALESCE(x.contract_id, y.contract_id) AS contract_id,
       COALESCE(x.amount, 0) AS s_amount, COALESCE(y.amount, 0) AS a_amount,
       COALESCE(x.amount, 0) - COALESCE(y.amount, 0) AS difference
  FROM s_sum x FULL JOIN a_sum y ON y.contract_id = x.contract_id AND y.company_id = x.company_id
 WHERE COALESCE(x.amount, 0) <> COALESCE(y.amount, 0)
 ORDER BY 1, 2;

\echo
\echo == DR-15 linked rows that are paid, offset or invoiced, per company (information)
WITH settled_payables AS (
  SELECT DISTINCT t.origin_id AS brokerage_id
    FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
   WHERE t.origin = 'brokerage' AND t.deleted_at IS NULL AND i.settled > 0
), comm AS (
  SELECT l.company_id, count(*) AS n, COALESCE(sum(l.value), 0) AS value
    FROM :link_commissions l JOIN settled_payables p ON p.brokerage_id = l.brokerage_id
   GROUP BY l.company_id
), offset_titles AS (
  SELECT l.company_id, l.title_id
    FROM :link_titles l
   WHERE EXISTS (SELECT 1 FROM finance.settlements st
                  WHERE st.title_id = l.title_id AND st.deleted_at IS NULL AND st.kind = 'offset')
), noted_titles AS (
  SELECT l.company_id, l.title_id
    FROM :link_titles l
    JOIN finance.fiscal_notes n ON n.company_id = l.company_id AND n.status = 'active'
                               AND n.operation = 'sale' AND n.operation_id = l.sale_id
  UNION
  SELECT l.company_id, l.title_id
    FROM :link_titles l
    JOIN finance.fiscal_notes n ON n.status = 'active' AND n.title_id = l.title_id
), companies AS (
  SELECT company_id FROM comm UNION SELECT company_id FROM offset_titles UNION SELECT company_id FROM noted_titles
)
SELECT k.company_id,
       COALESCE(c.n, 0) AS commissions_payable_settled, COALESCE(c.value, 0) AS commissions_value,
       (SELECT count(*) FROM offset_titles o WHERE o.company_id = k.company_id) AS receivables_with_offset,
       (SELECT count(*) FROM noted_titles n WHERE n.company_id = k.company_id) AS receivables_with_live_note
  FROM companies k
  LEFT JOIN comm c ON c.company_id = k.company_id
 ORDER BY 1;

\echo
\echo == DR-16 reverted commissions, per company (information for ADR section 9)
SELECT c.company_id, count(*) AS reverted_commissions, COALESCE(sum(c.value), 0) AS value,
       COALESCE(sum(sh.share), 0) AS paid_share
  FROM finance.commissions c
  LEFT JOIN :shares sh ON sh.id = c.id
 WHERE c.status = 'reverted'
 GROUP BY c.company_id
 ORDER BY 1;

\echo
\echo == DR-16 reverted sales with a settled receivable (information)
WITH receivables AS (
  SELECT s.company_id, s.id AS sale_id, t.id AS title_id
    FROM finance.sales s
    JOIN finance.titles t ON t.origin = 'sale' AND t.origin_id = s.id AND t.company_id = s.company_id
                         AND t.deleted_at IS NULL
   WHERE s.status = 'reverted'
  UNION ALL
  SELECT s.company_id, s.id, t.id
    FROM finance.sales s
    JOIN :active a ON a.sale_id = s.id
    JOIN finance.titles t ON t.origin = 'sale_allocation' AND t.origin_id = a.allocation_id AND t.deleted_at IS NULL
   WHERE s.status = 'reverted'
)
SELECT r.company_id, r.sale_id, count(DISTINCT r.title_id) AS settled_receivables, sum(i.settled) AS settled
  FROM receivables r
  JOIN finance.installments i ON i.title_id = r.title_id
 GROUP BY r.company_id, r.sale_id
HAVING sum(i.settled) > 0
 ORDER BY 1, 2;

\echo
\echo == DR-10 sales that do not fit, by reason
WITH sale AS (
  SELECT s.id, s.company_id, s.quantity, s.status, s.contract_id, s.price_per_sack,
         c.company_id AS contract_company_id, c.kind AS contract_kind, c.pricing
    FROM finance.sales s
    LEFT JOIN finance.contracts c ON c.id = s.contract_id
   WHERE s.id IN (SELECT x.id FROM finance.sales x WHERE x.contract_id IS NOT NULL
                  UNION SELECT a.sale_id FROM :active a)
), receivable AS (
  SELECT t.origin_id AS sale_id, t.company_id, t.amount, t.settled
    FROM :titled t WHERE t.origin = 'sale' AND t.origin_id IS NOT NULL AND t.deleted_at IS NULL
), commission AS (
  SELECT c.origin_id AS sale_id, c.company_id, c.status, c.value, b.contract_id, COALESCE(sh.share, 0) AS share
    FROM finance.commissions c
    JOIN finance.brokerages b ON b.id = c.brokerage_id
    LEFT JOIN :shares sh ON sh.id = c.id
   WHERE c.origin = 'sale'
), alloc_value AS (
  SELECT a.company_id, a.allocation_id, a.sale_id,
         (SELECT COALESCE(sum(i.value), 0) FROM finance.sale_items i
           WHERE i.sale_id = a.sale_id AND :item_alloc = a.allocation_id) AS value,
         COALESCE(m.amount, 0) AS receivable
    FROM :active a
    JOIN finance.sales s ON s.id = a.sale_id AND s.status <> 'canceled'
    JOIN finance.contracts c ON c.id = a.contract_id AND c.pricing = 'fixed'
    LEFT JOIN :money_by_allocation m ON m.allocation_id = a.allocation_id
), findings AS (
  SELECT s.company_id, s.id AS sale_id, 'DR-1a' AS dr, 'allocations_not_one_whole_of_contract' AS reason,
         1::bigint AS expected, count(a.allocation_id) AS found
    FROM sale s LEFT JOIN :active a ON a.sale_id = s.id
   WHERE s.contract_id IS NOT NULL
   GROUP BY s.company_id, s.id, s.contract_id, s.quantity
  HAVING count(a.allocation_id) > 0
     AND (count(a.allocation_id) <> 1 OR bool_or(a.contract_id <> s.contract_id) OR max(a.quantity) <> s.quantity)
  UNION ALL
  SELECT s.company_id, s.id, 'DR-1a', 'allocation_of_other_contract', NULL, count(*)
    FROM sale s JOIN :active a ON a.sale_id = s.id
   WHERE a.contract_id IS DISTINCT FROM s.contract_id
   GROUP BY s.company_id, s.id
  UNION ALL
  SELECT s.company_id, s.id, 'DR-1b', 'contract_without_allocation', 1, 0
    FROM sale s
   WHERE s.contract_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM :active a WHERE a.sale_id = s.id)
  UNION ALL
  SELECT w.company_id, w.sale_id, 'DR-1c', 'items_without_allocation', 0, sum(i.quantity)
    FROM :whole w JOIN finance.sale_items i ON i.sale_id = w.sale_id
   WHERE :item_alloc IS NULL
   GROUP BY w.company_id, w.sale_id
  UNION ALL
  SELECT w.company_id, w.sale_id, 'DR-1d', 'offset_without_allocation', 0, sum(o.amount)
    FROM :whole w
    JOIN finance.offsets o ON o.sale_id = w.sale_id AND o.contract_id = w.contract_id AND o.company_id = w.company_id
   WHERE :offset_alloc IS NULL
   GROUP BY w.company_id, w.sale_id
  UNION ALL
  SELECT d.company_id, d.sale_id, 'DR-4c', 'receivable_neither', NULL, d.amount
    FROM :dr4 d
   WHERE d.is_c
  UNION ALL
  SELECT w.company_id, w.sale_id, 'DR-5', 'money_under_both_origins_receivable', 0, 1
    FROM :whole w
   WHERE EXISTS (SELECT 1 FROM finance.titles t WHERE t.origin = 'sale' AND t.origin_id = w.sale_id
                    AND t.company_id = w.company_id AND t.deleted_at IS NULL)
     AND EXISTS (SELECT 1 FROM finance.titles t WHERE t.origin = 'sale_allocation'
                    AND t.origin_id = w.allocation_id AND t.deleted_at IS NULL)
  UNION ALL
  SELECT w.company_id, w.sale_id, 'DR-5', 'money_under_both_origins_commission', 0, count(*)
    FROM :whole w
    JOIN finance.commissions c ON c.origin = 'sale' AND c.origin_id = w.sale_id AND c.company_id = w.company_id
                              AND c.status <> 'canceled'
    JOIN finance.commissions n ON n.origin = 'sale_allocation' AND n.origin_id = w.allocation_id
                              AND n.brokerage_id = c.brokerage_id AND n.status <> 'canceled'
   GROUP BY w.company_id, w.sale_id
  UNION ALL
  SELECT m.company_id, m.sale_id, 'DR-6', 'more_than_one_live_receivable', 1, count(*)
    FROM :money_titles m
   GROUP BY m.company_id, m.sale_id, m.allocation_id
  HAVING count(*) > 1
  UNION ALL
  SELECT m.company_id, m.sale_id, 'DR-6', 'more_than_one_live_commission', 1, count(*)
    FROM :money_commissions m
   GROUP BY m.company_id, m.sale_id, m.allocation_id, m.brokerage_id
  HAVING count(*) > 1
  UNION ALL
  SELECT l.company_id, l.sale_id, 'DR-12', 'link_twice', 1, count(*)
    FROM :link_titles l GROUP BY l.company_id, l.sale_id, l.title_id HAVING count(*) > 1
  UNION ALL
  SELECT l.company_id, l.sale_id, 'DR-12', 'link_twice', 1, count(*)
    FROM :link_commissions l GROUP BY l.company_id, l.sale_id, l.commission_id HAVING count(*) > 1
  UNION ALL
  SELECT v.company_id, v.sale_id, 'DR-8', 'receivable_differs_from_allocation_value', v.value, v.receivable
    FROM alloc_value v
   WHERE v.value <> v.receivable
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'sale_contract_other_company', NULL, NULL
    FROM sale s WHERE s.contract_company_id <> s.company_id
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'sale_contract_not_sale_kind', NULL, NULL
    FROM sale s WHERE s.contract_kind <> 'sale'
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'items_quantity_differs', s.quantity, sum(i.quantity)
    FROM sale s JOIN finance.sale_items i ON i.sale_id = s.id
   GROUP BY s.company_id, s.id, s.quantity HAVING sum(i.quantity) <> s.quantity
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'receivable_partially_settled', r.amount, r.settled
    FROM sale s JOIN receivable r ON r.sale_id = s.id WHERE r.settled > 0 AND r.settled < r.amount
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'receivable_fully_settled', r.amount, r.settled
    FROM sale s JOIN receivable r ON r.sale_id = s.id WHERE r.settled > 0 AND r.settled = r.amount
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'priced_sale_without_receivable',
         (SELECT COALESCE(sum(i.value), 0) FROM finance.sale_items i WHERE i.sale_id = s.id), 0
    FROM sale s
   WHERE s.status = 'priced' AND s.pricing = 'fixed'
     AND (SELECT COALESCE(sum(i.value), 0) FROM finance.sale_items i WHERE i.sale_id = s.id) > 0
     AND NOT EXISTS (SELECT 1 FROM receivable r WHERE r.sale_id = s.id)
     AND NOT EXISTS (SELECT 1 FROM :active a
                       JOIN finance.titles t ON t.origin = 'sale_allocation' AND t.origin_id = a.allocation_id
                                            AND t.deleted_at IS NULL
                      WHERE a.sale_id = s.id)
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'canceled_sale_with_live_receivable', 0, r.amount
    FROM sale s JOIN receivable r ON r.sale_id = s.id WHERE s.status = 'canceled'
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'canceled_sale_with_live_commission', 0, count(*)
    FROM sale s JOIN commission c ON c.sale_id = s.id
   WHERE s.status = 'canceled' AND c.status IN ('pending', 'earned')
   GROUP BY s.company_id, s.id
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'commission_paid', c.value, c.share
    FROM sale s JOIN commission c ON c.sale_id = s.id AND c.company_id = s.company_id
   WHERE c.share > 0
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'live_commission_other_contract', NULL, c.value
    FROM sale s JOIN commission c ON c.sale_id = s.id AND c.company_id = s.company_id
   WHERE c.contract_id IS DISTINCT FROM s.contract_id AND c.status <> 'canceled'
  UNION ALL
  SELECT s.company_id, s.id, 'info', 'offset_other_contract', NULL, o.amount
    FROM sale s JOIN finance.offsets o ON o.sale_id = s.id
   WHERE o.deleted_at IS NULL AND o.contract_id IS DISTINCT FROM s.contract_id
)
SELECT company_id, sale_id, dr, reason, expected, found
  FROM findings
 ORDER BY company_id, sale_id, dr, reason;

ROLLBACK;
