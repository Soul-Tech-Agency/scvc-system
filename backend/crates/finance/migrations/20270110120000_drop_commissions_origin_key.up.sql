-- ADR 0037 R2 12.2 and 13.2 (#121, approved by the user on 2026-12-13): commissions_origin_active_key
-- carries the rule of one active commission per delivery; the older index also counted the reversed
-- ones and would refuse the commission of a re-issue.
SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_indexes
                  WHERE schemaname = 'finance' AND indexname = 'commissions_origin_active_key') THEN
    RAISE EXCEPTION 'finance.commissions: commissions_origin_active_key is missing; apply add_commission_reversals first';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_indexes
                  WHERE schemaname = 'finance' AND indexname = 'commissions_inactive_origin_idx') THEN
    RAISE EXCEPTION 'finance.commissions: commissions_inactive_origin_idx is missing; apply add_commissions_inactive_origin_index first';
  END IF;
END $$;

DROP INDEX finance.commissions_origin_key;
