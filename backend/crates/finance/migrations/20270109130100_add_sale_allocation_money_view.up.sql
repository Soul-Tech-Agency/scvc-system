-- ADR 0037 R2 8.1 and 14.2, the reading part of step 5b (#121, slice 1-0d2): one place to read the
-- money of an allocation, its own rows and the linked legacy ones. A canceled commission is no money.
-- The allocation's own commissions are read in two parts so the active ones use
-- commissions_origin_active_key. No row changes.
SET LOCAL lock_timeout = '5s';

CREATE VIEW finance.sale_allocation_money AS
SELECT t.company_id, t.origin_id AS allocation_id, t.id AS title_id, NULL::uuid AS commission_id,
       t.reversed_by_offset_id IS NOT NULL AS reversed
FROM finance.titles t
WHERE t.origin = 'sale_allocation' AND t.origin_id IS NOT NULL AND t.deleted_at IS NULL
UNION ALL
SELECT c.company_id, c.origin_id, NULL::uuid, c.id, false
FROM finance.commissions c
WHERE c.origin = 'sale_allocation' AND c.origin_id IS NOT NULL
  AND c.status NOT IN ('canceled', 'reversed')
UNION ALL
SELECT c.company_id, c.origin_id, NULL::uuid, c.id, true
FROM finance.commissions c
WHERE c.origin = 'sale_allocation' AND c.origin_id IS NOT NULL AND c.status = 'reversed'
UNION ALL
SELECT l.company_id, l.allocation_id, t.id, NULL::uuid, t.reversed_by_offset_id IS NOT NULL
FROM finance.sale_allocation_legacy_links l
JOIN finance.titles t ON t.id = l.title_id
WHERE t.deleted_at IS NULL
UNION ALL
SELECT l.company_id, l.allocation_id, NULL::uuid, c.id, c.status = 'reversed'
FROM finance.sale_allocation_legacy_links l
JOIN finance.commissions c ON c.id = l.commission_id
WHERE c.status <> 'canceled';
