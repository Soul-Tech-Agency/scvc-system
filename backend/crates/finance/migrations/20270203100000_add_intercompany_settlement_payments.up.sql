-- SOC-22, slice S6a: a balance between two companies paid on both sides at once is a pair of kind
-- 'payment', each record_id the settlement of its company. Only widens the kinds; no row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.intercompany_settlements
  RENAME CONSTRAINT intercompany_settlements_kind_check TO intercompany_settlements_kind_check_old;
ALTER TABLE finance.intercompany_settlements
  ADD CONSTRAINT intercompany_settlements_kind_check
  CHECK (kind IN ('offset', 'not_charged', 'payment'));
ALTER TABLE finance.intercompany_settlements
  DROP CONSTRAINT intercompany_settlements_kind_check_old;
