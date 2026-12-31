SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.withdrawals WHERE covered_quantity IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.withdrawals: covered quantities are recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.withdrawals
  DROP CONSTRAINT withdrawals_waived_within_covered_check,
  DROP CONSTRAINT withdrawals_covered_quantity_check,
  DROP COLUMN covered_quantity;
