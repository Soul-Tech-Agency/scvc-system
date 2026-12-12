-- R2 dry run (ADR 0037 D3 R2): what R2 would touch in finance, per company, without writing.
--
-- Read-only: one BEGIN READ ONLY transaction, closed by ROLLBACK; no CREATE, no temp table, no write.
-- Prints only company ids, sale ids, counts and amounts in cents. No names, no documents.
--
-- Run (a role that can read the finance schema; psql 12 or later for \if):
--   psql -v ON_ERROR_STOP=1 -X -f docs/ops/checks/r2-dry-run.sql "$DATABASE_URL"
--
-- Schema: valid on production (ed520ad6, no finance.sale_allocations) and on origin/main (with
-- B1's finance.sale_allocations, sale_items.allocation_id, offsets.allocation_id). It reads no column
-- that exists only on B2, B3 or B4. The first line printed says which schema it found:
--   has_allocations = f: production. Each sale with contract_id gets the allocation R1's backfill
--     would create (one, whole, active), so the projection covers R1 + R2 together.
--   has_allocations = t: B1 or later. The active allocations are read as they are, and R2 step 1's
--     reconcile is simulated (an active allocation of another contract is ended; a sale with a
--     contract and no active allocation of it gets one, whole).
--
-- Terms used below:
--   contract sale: finance.sales.contract_id IS NOT NULL.
--   target allocation: the single active allocation of a contract sale after R2 step 1.
--   receivable to re-point: a not removed title, origin 'sale', origin_id = a contract sale, same
--     company (R2 step 3 joins on company).
--   commission to re-point: a commission, origin 'sale', origin_id = a contract sale, same company,
--     whose brokerage is of the sale's current contract, any status (R2 step 3).
--   paid share of a commission: as the commissions list computes it (CommissionRepository totals):
--     the brokerage payable's settled sum spread over its 'earned' and 'reverted' commissions in
--     (earned_on, created_at, id) order.
--
-- Output sections:
--   (a) per company: sales R2 would touch, split by why (active allocation, step 1 reconcile of
--       allocations, items or offsets, receivables or commissions to re-point).
--   (b) per company: the receivables to re-point: count, total amount, total settled, count with a
--       live settlement, plus the removed 'sale' titles of contract sales (they stay 'sale').
--   (c) per company: the commissions to re-point: count, total value, live value (earned and
--       reverted, what the payable carries), count with a paid share, paid total; plus the
--       commissions that stay 'sale' (brokerage of another contract), by status.
--   (d) per company: the same receivables and commissions attributed per target allocation, and
--       `matches` = every projected figure equals (b) and (c), with the differences.
--   (e) one row per sale and reason that does not fit the per-allocation format, with numbers.
--       Reason codes:
--         sale_contract_other_company        the sale's contract belongs to another company
--         sale_contract_not_sale_kind        the sale's contract is a purchase contract
--         multiple_active_allocations        more than one active allocation (B1 or later)
--         allocation_not_whole               single active allocation, quantity <> sale quantity
--         allocation_contract_differs        active allocation of a contract other than the sale's
--                                            (or of a sale without a contract): step 1 ends it
--         contract_without_allocation        contract sale with no active allocation of its contract
--                                            (B1 or later): step 1 creates it
--         items_without_allocation           items with allocation_id NULL (B1 or later): step 1
--         items_mixed_allocations            items of one sale on more than one allocation, or
--                                            mixed NULL and not NULL
--         items_allocation_not_target        an item on an allocation that is not the target one
--         items_quantity_differs             sum of item quantities <> sale quantity
--         items_unpriced_in_priced_sale      a 'priced' sale with an unpriced item
--         items_price_differs_from_contract  a fixed contract sale's item price <> contract price
--         receivable_amount_differs          live 'sale' receivable total <> sum of item values
--         receivable_partially_settled       0 < settled < amount
--         receivable_fully_settled           settled = amount (R2 moves it as is)
--         receivable_not_receivable_kind     an origin 'sale' title of kind 'payable'
--         receivable_company_differs         origin 'sale' title of another company: R2 leaves it
--         receivable_on_to_be_fixed_contract a 'sale' title on a to_be_fixed contract sale
--         receivable_on_pending_sale         a live 'sale' title while the sale is 'pending'
--         priced_sale_without_receivable     a 'priced' sale of a fixed contract, value above 0,
--                                            with no live 'sale' title
--         canceled_sale_with_live_receivable a 'canceled' sale whose 'sale' title is not removed
--         canceled_sale_with_live_commission a 'canceled' sale with a 'pending' or 'earned'
--                                            commission
--         reverted_sale_with_live_rows       a 'reverted' sale with a live title or a commission
--                                            not canceled (kept by design; R2 moves them as is)
--         commission_paid                    a commission to re-point with a paid share above 0
--         commission_company_differs         origin 'sale' commission of another company: R2
--                                            leaves it
--         live_commission_other_contract     a commission not canceled whose brokerage is of
--                                            another contract: R2 leaves it 'sale'
--         offset_other_contract              a live barter offset of the sale on another contract
--                                            (stays without allocation in step 1)
--         offset_company_differs             a live offset of another company than its sale

\set QUIET on
\pset footer off
\pset null '-'

BEGIN READ ONLY;
SET LOCAL statement_timeout = '120s';
SET LOCAL lock_timeout = '2s';
SET LOCAL idle_in_transaction_session_timeout = '300s';

SELECT to_regclass('finance.sale_allocations') IS NOT NULL AS has_allocations \gset
\echo has_allocations = :has_allocations

\if :has_allocations
\set alloc_active '(SELECT a.id AS allocation_id, a.sale_id, a.company_id, a.contract_id, a.quantity FROM finance.sale_allocations a WHERE a.ended_at IS NULL)'
\set item_alloc 'i.allocation_id'
\set offset_alloc 'o.allocation_id'
\else
\set alloc_active '(SELECT s.id AS allocation_id, s.id AS sale_id, s.company_id, s.contract_id, s.quantity FROM finance.sales s WHERE s.contract_id IS NOT NULL)'
\set item_alloc 'NULL::uuid'
\set offset_alloc 'NULL::uuid'
\endif

\echo
\echo == (a) sales R2 would touch, per company
WITH active AS :alloc_active,
target AS (
  SELECT a.allocation_id, a.sale_id, a.company_id, a.contract_id
    FROM active a
    JOIN finance.sales s ON s.id = a.sale_id AND s.contract_id = a.contract_id
  UNION ALL
  SELECT gen_random_uuid(), s.id, s.company_id, s.contract_id
    FROM finance.sales s
   WHERE s.contract_id IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM active a WHERE a.sale_id = s.id AND a.contract_id = s.contract_id)
),
reconcile AS (
  SELECT a.sale_id FROM active a JOIN finance.sales s ON s.id = a.sale_id
   WHERE s.contract_id IS DISTINCT FROM a.contract_id
  UNION
  SELECT s.id FROM finance.sales s
   WHERE s.contract_id IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM active a WHERE a.sale_id = s.id AND a.contract_id = s.contract_id)
  UNION
  SELECT i.sale_id FROM finance.sale_items i JOIN finance.sales s ON s.id = i.sale_id
   WHERE s.contract_id IS NOT NULL AND :item_alloc IS NULL
  UNION
  SELECT o.sale_id FROM finance.offsets o JOIN finance.sales s ON s.id = o.sale_id
   WHERE s.contract_id IS NOT NULL AND o.deleted_at IS NULL AND :offset_alloc IS NULL
     AND o.contract_id = s.contract_id AND o.company_id = s.company_id
),
receivables AS (
  SELECT DISTINCT t.origin_id AS sale_id FROM finance.titles t
    JOIN finance.sales s ON s.id = t.origin_id AND s.company_id = t.company_id
   WHERE t.origin = 'sale' AND t.deleted_at IS NULL AND s.contract_id IS NOT NULL
),
commissions AS (
  SELECT DISTINCT c.origin_id AS sale_id FROM finance.commissions c
    JOIN finance.sales s ON s.id = c.origin_id AND s.company_id = c.company_id
    JOIN finance.brokerages b ON b.id = c.brokerage_id AND b.contract_id = s.contract_id
   WHERE c.origin = 'sale'
),
touched AS (
  SELECT sale_id FROM active UNION SELECT sale_id FROM target UNION SELECT sale_id FROM reconcile
  UNION SELECT sale_id FROM receivables UNION SELECT sale_id FROM commissions
)
SELECT s.company_id,
       count(*) AS sales_touched,
       count(*) FILTER (WHERE EXISTS (SELECT 1 FROM active a WHERE a.sale_id = s.id)) AS with_active_allocation,
       count(*) FILTER (WHERE s.id IN (SELECT sale_id FROM reconcile)) AS step1_reconcile,
       count(*) FILTER (WHERE s.id IN (SELECT sale_id FROM receivables)) AS with_receivable_to_repoint,
       count(*) FILTER (WHERE s.id IN (SELECT sale_id FROM commissions)) AS with_commission_to_repoint,
       count(*) FILTER (WHERE s.status = 'pending') AS pending,
       count(*) FILTER (WHERE s.status = 'priced') AS priced,
       count(*) FILTER (WHERE s.status = 'canceled') AS canceled,
       count(*) FILTER (WHERE s.status = 'reverted') AS reverted
  FROM finance.sales s
  JOIN touched x ON x.sale_id = s.id
 GROUP BY s.company_id
 ORDER BY s.company_id;

\echo
\echo == (b) receivables under origin sale to re-point, per company
WITH titled AS (
  SELECT t.id, t.company_id, t.deleted_at,
         (SELECT COALESCE(sum(i.amount), 0) FROM finance.installments i WHERE i.title_id = t.id) AS amount,
         (SELECT COALESCE(sum(i.settled), 0) FROM finance.installments i WHERE i.title_id = t.id) AS settled,
         EXISTS (SELECT 1 FROM finance.settlements st WHERE st.title_id = t.id AND st.deleted_at IS NULL) AS has_settlement
    FROM finance.titles t
    JOIN finance.sales s ON s.id = t.origin_id AND s.company_id = t.company_id
   WHERE t.origin = 'sale' AND s.contract_id IS NOT NULL
)
SELECT company_id,
       count(*) FILTER (WHERE deleted_at IS NULL) AS receivables,
       COALESCE(sum(amount) FILTER (WHERE deleted_at IS NULL), 0) AS total_amount,
       COALESCE(sum(settled) FILTER (WHERE deleted_at IS NULL), 0) AS total_settled,
       count(*) FILTER (WHERE deleted_at IS NULL AND has_settlement) AS with_settlements,
       count(*) FILTER (WHERE deleted_at IS NOT NULL) AS removed_kept_as_sale
  FROM titled
 GROUP BY company_id
 ORDER BY company_id;

\echo
\echo == (c) commissions linked to those sales, per company
WITH counted AS (
  SELECT k.id, k.brokerage_id, k.value,
         COALESCE(sum(k.value) OVER (PARTITION BY k.brokerage_id ORDER BY k.earned_on, k.created_at, k.id
                                     ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS before
    FROM finance.commissions k
   WHERE k.status IN ('earned', 'reverted')
), paid AS (
  SELECT t.origin_id AS brokerage_id, t.company_id, sum(i.settled) AS settled
    FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
   WHERE t.origin = 'brokerage' AND t.deleted_at IS NULL
   GROUP BY t.origin_id, t.company_id
), shares AS (
  SELECT k.id, LEAST(k.value, GREATEST(COALESCE(p.settled, 0) - k.before, 0)) AS share
    FROM counted k
    JOIN finance.brokerages b ON b.id = k.brokerage_id
    LEFT JOIN paid p ON p.brokerage_id = k.brokerage_id AND p.company_id = b.company_id
), linked AS (
  SELECT c.company_id, c.status, c.value, COALESCE(sh.share, 0) AS share,
         b.contract_id = s.contract_id AS repoint
    FROM finance.commissions c
    JOIN finance.sales s ON s.id = c.origin_id AND s.company_id = c.company_id
    JOIN finance.brokerages b ON b.id = c.brokerage_id
    LEFT JOIN shares sh ON sh.id = c.id
   WHERE c.origin = 'sale' AND s.contract_id IS NOT NULL
)
SELECT company_id,
       count(*) FILTER (WHERE repoint) AS commissions,
       COALESCE(sum(value) FILTER (WHERE repoint), 0) AS total_value,
       COALESCE(sum(value) FILTER (WHERE repoint AND status IN ('earned', 'reverted')), 0) AS live_value,
       count(*) FILTER (WHERE repoint AND share > 0) AS paid,
       COALESCE(sum(share) FILTER (WHERE repoint), 0) AS paid_total,
       count(*) FILTER (WHERE repoint AND status = 'pending') AS pending,
       count(*) FILTER (WHERE repoint AND status = 'earned') AS earned,
       count(*) FILTER (WHERE repoint AND status = 'canceled') AS canceled,
       count(*) FILTER (WHERE repoint AND status = 'reverted') AS reverted,
       count(*) FILTER (WHERE NOT repoint AND status = 'canceled') AS stay_sale_canceled,
       count(*) FILTER (WHERE NOT repoint AND status <> 'canceled') AS stay_sale_not_canceled
  FROM linked
 GROUP BY company_id
 ORDER BY company_id;

\echo
\echo == (d) projection after R2: the same rows per target allocation, per company
WITH active AS :alloc_active,
target AS (
  SELECT a.allocation_id, a.sale_id, a.company_id, a.contract_id
    FROM active a
    JOIN finance.sales s ON s.id = a.sale_id AND s.contract_id = a.contract_id
  UNION ALL
  SELECT gen_random_uuid(), s.id, s.company_id, s.contract_id
    FROM finance.sales s
   WHERE s.contract_id IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM active a WHERE a.sale_id = s.id AND a.contract_id = s.contract_id)
),
counted AS (
  SELECT k.id, k.brokerage_id, k.value,
         COALESCE(sum(k.value) OVER (PARTITION BY k.brokerage_id ORDER BY k.earned_on, k.created_at, k.id
                                     ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS before
    FROM finance.commissions k
   WHERE k.status IN ('earned', 'reverted')
), paid AS (
  SELECT t.origin_id AS brokerage_id, t.company_id, sum(i.settled) AS settled
    FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
   WHERE t.origin = 'brokerage' AND t.deleted_at IS NULL
   GROUP BY t.origin_id, t.company_id
), shares AS (
  SELECT k.id, LEAST(k.value, GREATEST(COALESCE(p.settled, 0) - k.before, 0)) AS share
    FROM counted k
    JOIN finance.brokerages b ON b.id = k.brokerage_id
    LEFT JOIN paid p ON p.brokerage_id = k.brokerage_id AND p.company_id = b.company_id
),
before_titles AS (
  SELECT t.company_id, count(*) AS n,
         COALESCE(sum((SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = t.id)), 0) AS amount,
         COALESCE(sum((SELECT sum(i.settled) FROM finance.installments i WHERE i.title_id = t.id)), 0) AS settled
    FROM finance.titles t
    JOIN finance.sales s ON s.id = t.origin_id AND s.company_id = t.company_id
   WHERE t.origin = 'sale' AND t.deleted_at IS NULL AND s.contract_id IS NOT NULL
   GROUP BY t.company_id
),
after_titles AS (
  SELECT g.company_id, count(*) AS n,
         COALESCE(sum((SELECT sum(i.amount) FROM finance.installments i WHERE i.title_id = t.id)), 0) AS amount,
         COALESCE(sum((SELECT sum(i.settled) FROM finance.installments i WHERE i.title_id = t.id)), 0) AS settled,
         count(DISTINCT g.allocation_id) AS allocations_with_title,
         count(*) - count(DISTINCT g.allocation_id) AS allocations_extra_titles
    FROM target g
    JOIN finance.titles t ON t.origin = 'sale' AND t.origin_id = g.sale_id
                         AND t.company_id = g.company_id AND t.deleted_at IS NULL
   GROUP BY g.company_id
),
before_commissions AS (
  SELECT c.company_id, count(*) AS n, COALESCE(sum(c.value), 0) AS value,
         COALESCE(sum(sh.share), 0) AS paid
    FROM finance.commissions c
    JOIN finance.sales s ON s.id = c.origin_id AND s.company_id = c.company_id
    JOIN finance.brokerages b ON b.id = c.brokerage_id AND b.contract_id = s.contract_id
    LEFT JOIN shares sh ON sh.id = c.id
   WHERE c.origin = 'sale'
   GROUP BY c.company_id
),
after_commissions AS (
  SELECT g.company_id, count(*) AS n, COALESCE(sum(c.value), 0) AS value,
         COALESCE(sum(sh.share), 0) AS paid,
         count(*) FILTER (WHERE c.status <> 'canceled')
           - count(DISTINCT g.allocation_id) FILTER (WHERE c.status <> 'canceled') AS allocations_extra_live_commissions
    FROM target g
    JOIN finance.commissions c ON c.origin = 'sale' AND c.origin_id = g.sale_id AND c.company_id = g.company_id
    JOIN finance.brokerages b ON b.id = c.brokerage_id AND b.contract_id = g.contract_id
    LEFT JOIN shares sh ON sh.id = c.id
   GROUP BY g.company_id
),
allocations AS (
  SELECT company_id, count(*) AS n FROM target GROUP BY company_id
),
companies AS (
  SELECT company_id FROM allocations UNION SELECT company_id FROM before_titles
  UNION SELECT company_id FROM before_commissions
)
SELECT k.company_id,
       COALESCE(al.n, 0) AS target_allocations,
       COALESCE(at.n, 0) AS receivables_after,
       COALESCE(at.amount, 0) AS amount_after,
       COALESCE(at.settled, 0) AS settled_after,
       COALESCE(ac.n, 0) AS commissions_after,
       COALESCE(ac.value, 0) AS commission_value_after,
       COALESCE(ac.paid, 0) AS commission_paid_after,
       COALESCE(at.n, 0) = COALESCE(bt.n, 0)
         AND COALESCE(at.amount, 0) = COALESCE(bt.amount, 0)
         AND COALESCE(at.settled, 0) = COALESCE(bt.settled, 0)
         AND COALESCE(ac.n, 0) = COALESCE(bc.n, 0)
         AND COALESCE(ac.value, 0) = COALESCE(bc.value, 0)
         AND COALESCE(ac.paid, 0) = COALESCE(bc.paid, 0)
         AND COALESCE(at.allocations_extra_titles, 0) = 0
         AND COALESCE(ac.allocations_extra_live_commissions, 0) = 0 AS matches,
       COALESCE(at.n, 0) - COALESCE(bt.n, 0) AS diff_receivables,
       COALESCE(at.amount, 0) - COALESCE(bt.amount, 0) AS diff_amount,
       COALESCE(at.settled, 0) - COALESCE(bt.settled, 0) AS diff_settled,
       COALESCE(ac.n, 0) - COALESCE(bc.n, 0) AS diff_commissions,
       COALESCE(ac.value, 0) - COALESCE(bc.value, 0) AS diff_commission_value,
       COALESCE(ac.paid, 0) - COALESCE(bc.paid, 0) AS diff_commission_paid,
       COALESCE(at.allocations_extra_titles, 0) AS allocations_extra_titles,
       COALESCE(ac.allocations_extra_live_commissions, 0) AS allocations_extra_live_commissions
  FROM companies k
  LEFT JOIN allocations al ON al.company_id = k.company_id
  LEFT JOIN before_titles bt ON bt.company_id = k.company_id
  LEFT JOIN after_titles at ON at.company_id = k.company_id
  LEFT JOIN before_commissions bc ON bc.company_id = k.company_id
  LEFT JOIN after_commissions ac ON ac.company_id = k.company_id
 ORDER BY k.company_id;

\echo
\echo == (e) sales that do not fit the per-allocation format
WITH active AS :alloc_active,
sale AS (
  SELECT s.id, s.company_id, s.quantity, s.status, s.contract_id,
         c.company_id AS contract_company_id, c.kind AS contract_kind, c.pricing,
         c.price_per_sack AS contract_price
    FROM finance.sales s
    LEFT JOIN finance.contracts c ON c.id = s.contract_id
   WHERE s.contract_id IS NOT NULL
      OR EXISTS (SELECT 1 FROM active a WHERE a.sale_id = s.id)
),
target AS (
  SELECT a.allocation_id, a.sale_id
    FROM active a
    JOIN finance.sales s ON s.id = a.sale_id AND s.contract_id = a.contract_id
),
items AS (
  SELECT i.sale_id,
         sum(i.quantity) AS quantity,
         COALESCE(sum(i.value), 0) AS value,
         count(*) FILTER (WHERE i.price_per_sack IS NULL) AS unpriced,
         count(DISTINCT :item_alloc) AS allocations,
         count(*) FILTER (WHERE :item_alloc IS NULL) AS without_allocation,
         count(*) AS lines
    FROM finance.sale_items i
   GROUP BY i.sale_id
),
receivable AS (
  SELECT t.origin_id AS sale_id, t.id, t.kind, t.company_id, t.deleted_at,
         (SELECT COALESCE(sum(i.amount), 0) FROM finance.installments i WHERE i.title_id = t.id) AS amount,
         (SELECT COALESCE(sum(i.settled), 0) FROM finance.installments i WHERE i.title_id = t.id) AS settled
    FROM finance.titles t
   WHERE t.origin = 'sale'
),
counted AS (
  SELECT k.id, k.brokerage_id, k.value,
         COALESCE(sum(k.value) OVER (PARTITION BY k.brokerage_id ORDER BY k.earned_on, k.created_at, k.id
                                     ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS before
    FROM finance.commissions k
   WHERE k.status IN ('earned', 'reverted')
), paid AS (
  SELECT t.origin_id AS brokerage_id, t.company_id, sum(i.settled) AS settled
    FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
   WHERE t.origin = 'brokerage' AND t.deleted_at IS NULL
   GROUP BY t.origin_id, t.company_id
), shares AS (
  SELECT k.id, LEAST(k.value, GREATEST(COALESCE(p.settled, 0) - k.before, 0)) AS share
    FROM counted k
    JOIN finance.brokerages b ON b.id = k.brokerage_id
    LEFT JOIN paid p ON p.brokerage_id = k.brokerage_id AND p.company_id = b.company_id
),
commission AS (
  SELECT c.origin_id AS sale_id, c.id, c.company_id, c.status, c.value, b.contract_id,
         COALESCE(sh.share, 0) AS share
    FROM finance.commissions c
    JOIN finance.brokerages b ON b.id = c.brokerage_id
    LEFT JOIN shares sh ON sh.id = c.id
   WHERE c.origin = 'sale'
),
findings AS (
  SELECT s.company_id, s.id AS sale_id, 'sale_contract_other_company' AS reason, NULL::bigint AS expected, NULL::bigint AS found
    FROM sale s WHERE s.contract_company_id <> s.company_id
  UNION ALL
  SELECT s.company_id, s.id, 'sale_contract_not_sale_kind', NULL, NULL
    FROM sale s WHERE s.contract_kind <> 'sale'
  UNION ALL
  SELECT s.company_id, s.id, 'multiple_active_allocations', 1, count(*)
    FROM sale s JOIN active a ON a.sale_id = s.id
   GROUP BY s.company_id, s.id HAVING count(*) > 1
  UNION ALL
  SELECT s.company_id, s.id, 'allocation_not_whole', s.quantity, max(a.quantity)
    FROM sale s JOIN active a ON a.sale_id = s.id
   GROUP BY s.company_id, s.id, s.quantity HAVING count(*) = 1 AND max(a.quantity) <> s.quantity
  UNION ALL
  SELECT s.company_id, s.id, 'allocation_contract_differs', NULL, NULL
    FROM sale s WHERE EXISTS (SELECT 1 FROM active a WHERE a.sale_id = s.id AND a.contract_id IS DISTINCT FROM s.contract_id)
  UNION ALL
  SELECT s.company_id, s.id, 'contract_without_allocation', NULL, NULL
    FROM sale s
   WHERE :'has_allocations'::boolean AND s.contract_id IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM active a WHERE a.sale_id = s.id AND a.contract_id = s.contract_id)
  UNION ALL
  SELECT s.company_id, s.id, 'items_without_allocation', 0, i.without_allocation
    FROM sale s JOIN items i ON i.sale_id = s.id
   WHERE :'has_allocations'::boolean AND s.contract_id IS NOT NULL AND i.without_allocation > 0
  UNION ALL
  SELECT s.company_id, s.id, 'items_mixed_allocations', 1, i.allocations + CASE WHEN i.without_allocation > 0 THEN 1 ELSE 0 END
    FROM sale s JOIN items i ON i.sale_id = s.id
   WHERE i.allocations > 1 OR (i.allocations = 1 AND i.without_allocation > 0)
  UNION ALL
  SELECT s.company_id, s.id, 'items_allocation_not_target', NULL, count(*)
    FROM sale s JOIN finance.sale_items i ON i.sale_id = s.id
   WHERE :item_alloc IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM target g WHERE g.sale_id = s.id AND g.allocation_id = :item_alloc)
   GROUP BY s.company_id, s.id
  UNION ALL
  SELECT s.company_id, s.id, 'items_quantity_differs', s.quantity, i.quantity
    FROM sale s JOIN items i ON i.sale_id = s.id WHERE i.quantity <> s.quantity
  UNION ALL
  SELECT s.company_id, s.id, 'items_unpriced_in_priced_sale', 0, i.unpriced
    FROM sale s JOIN items i ON i.sale_id = s.id WHERE s.status = 'priced' AND i.unpriced > 0
  UNION ALL
  SELECT s.company_id, s.id, 'items_price_differs_from_contract', s.contract_price, max(i.price_per_sack)
    FROM sale s JOIN finance.sale_items i ON i.sale_id = s.id
   WHERE s.pricing = 'fixed' AND i.price_per_sack IS NOT NULL AND i.price_per_sack <> s.contract_price
   GROUP BY s.company_id, s.id, s.contract_price
  UNION ALL
  SELECT s.company_id, s.id, 'receivable_amount_differs', COALESCE(i.value, 0), r.amount
    FROM sale s JOIN receivable r ON r.sale_id = s.id AND r.deleted_at IS NULL
    LEFT JOIN items i ON i.sale_id = s.id
   WHERE r.amount <> COALESCE(i.value, 0)
  UNION ALL
  SELECT s.company_id, s.id, 'receivable_partially_settled', r.amount, r.settled
    FROM sale s JOIN receivable r ON r.sale_id = s.id AND r.deleted_at IS NULL
   WHERE r.settled > 0 AND r.settled < r.amount
  UNION ALL
  SELECT s.company_id, s.id, 'receivable_fully_settled', r.amount, r.settled
    FROM sale s JOIN receivable r ON r.sale_id = s.id AND r.deleted_at IS NULL
   WHERE r.settled > 0 AND r.settled = r.amount
  UNION ALL
  SELECT s.company_id, s.id, 'receivable_not_receivable_kind', NULL, NULL
    FROM sale s JOIN receivable r ON r.sale_id = s.id AND r.deleted_at IS NULL
   WHERE r.kind <> 'receivable'
  UNION ALL
  SELECT s.company_id, s.id, 'receivable_company_differs', NULL, NULL
    FROM sale s JOIN receivable r ON r.sale_id = s.id AND r.deleted_at IS NULL
   WHERE r.company_id <> s.company_id
  UNION ALL
  SELECT s.company_id, s.id, 'receivable_on_to_be_fixed_contract', NULL, r.amount
    FROM sale s JOIN receivable r ON r.sale_id = s.id AND r.deleted_at IS NULL
   WHERE s.pricing = 'to_be_fixed'
  UNION ALL
  SELECT s.company_id, s.id, 'receivable_on_pending_sale', NULL, r.amount
    FROM sale s JOIN receivable r ON r.sale_id = s.id AND r.deleted_at IS NULL
   WHERE s.status = 'pending'
  UNION ALL
  SELECT s.company_id, s.id, 'priced_sale_without_receivable', COALESCE(i.value, 0), 0
    FROM sale s LEFT JOIN items i ON i.sale_id = s.id
   WHERE s.status = 'priced' AND s.pricing = 'fixed' AND COALESCE(i.value, 0) > 0
     AND NOT EXISTS (SELECT 1 FROM receivable r WHERE r.sale_id = s.id AND r.deleted_at IS NULL)
  UNION ALL
  SELECT s.company_id, s.id, 'canceled_sale_with_live_receivable', 0, r.amount
    FROM sale s JOIN receivable r ON r.sale_id = s.id AND r.deleted_at IS NULL
   WHERE s.status = 'canceled'
  UNION ALL
  SELECT s.company_id, s.id, 'canceled_sale_with_live_commission', 0, count(*)
    FROM sale s JOIN commission c ON c.sale_id = s.id
   WHERE s.status = 'canceled' AND c.status IN ('pending', 'earned')
   GROUP BY s.company_id, s.id
  UNION ALL
  SELECT s.company_id, s.id, 'reverted_sale_with_live_rows', NULL,
         (SELECT count(*) FROM receivable r WHERE r.sale_id = s.id AND r.deleted_at IS NULL)
         + (SELECT count(*) FROM commission c WHERE c.sale_id = s.id AND c.status <> 'canceled')
    FROM sale s
   WHERE s.status = 'reverted'
     AND (EXISTS (SELECT 1 FROM receivable r WHERE r.sale_id = s.id AND r.deleted_at IS NULL)
          OR EXISTS (SELECT 1 FROM commission c WHERE c.sale_id = s.id AND c.status <> 'canceled'))
  UNION ALL
  SELECT s.company_id, s.id, 'commission_paid', c.value, c.share
    FROM sale s JOIN commission c ON c.sale_id = s.id AND c.company_id = s.company_id
                                 AND c.contract_id = s.contract_id
   WHERE c.share > 0
  UNION ALL
  SELECT s.company_id, s.id, 'commission_company_differs', NULL, NULL
    FROM sale s JOIN commission c ON c.sale_id = s.id
   WHERE c.company_id <> s.company_id
  UNION ALL
  SELECT s.company_id, s.id, 'live_commission_other_contract', NULL, c.value
    FROM sale s JOIN commission c ON c.sale_id = s.id AND c.company_id = s.company_id
   WHERE c.contract_id IS DISTINCT FROM s.contract_id AND c.status <> 'canceled'
  UNION ALL
  SELECT s.company_id, s.id, 'offset_other_contract', NULL, o.amount
    FROM sale s JOIN finance.offsets o ON o.sale_id = s.id
   WHERE o.deleted_at IS NULL AND o.contract_id IS DISTINCT FROM s.contract_id
  UNION ALL
  SELECT s.company_id, s.id, 'offset_company_differs', NULL, o.amount
    FROM sale s JOIN finance.offsets o ON o.sale_id = s.id
   WHERE o.deleted_at IS NULL AND o.company_id <> s.company_id
)
SELECT company_id, sale_id, reason, expected, found
  FROM findings
 ORDER BY company_id, sale_id, reason;

ROLLBACK;
