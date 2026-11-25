SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.withdrawals IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.withdrawals WHERE waived_by_service_contract_id IS NOT NULL) THEN
    RAISE EXCEPTION 'waived withdrawals exist: the withdrawal waiver migration cannot be reverted';
  END IF;
END $$;

ALTER TABLE finance.withdrawals DROP CONSTRAINT withdrawals_waived_by_service_contract_fkey;
ALTER TABLE finance.withdrawals DROP COLUMN waived_by_service_contract_id;
