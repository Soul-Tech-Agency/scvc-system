SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.contracts IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.contracts WHERE removal_reason IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.contracts: why a contract was removed is recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.contracts DROP COLUMN removal_reason;
