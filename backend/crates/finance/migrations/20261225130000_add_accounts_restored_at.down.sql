SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.accounts IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.accounts WHERE restored_at IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.accounts holds restored accounts: roll forward';
  END IF;
END $$;
ALTER TABLE finance.accounts DROP COLUMN restored_at;
