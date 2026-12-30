-- ADR 0043 9.2 (#121): the canceled and reversed commissions by origin, read by the commissions of a
-- delivery and by finance.sale_allocation_money. It replaces commissions_origin_key, dropped next, for
-- the rows commissions_origin_active_key leaves out. Only adds.
SET LOCAL lock_timeout = '5s';

CREATE INDEX commissions_inactive_origin_idx ON finance.commissions (origin, origin_id)
  WHERE status IN ('canceled', 'reversed');
