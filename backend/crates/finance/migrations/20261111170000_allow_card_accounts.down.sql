-- Refuses while any card account exists (it would break the two-value CHECK and lose data).
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.accounts IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.accounts WHERE kind = 'card') THEN
    RAISE EXCEPTION 'card accounts exist: the card accounts migration cannot be reverted';
  END IF;
END $$;

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conrelid = 'finance.accounts'::regclass
      AND conname = 'accounts_kind_check'
      AND contype = 'c'
  ) THEN
    RAISE EXCEPTION 'finance.accounts_kind_check is missing or not a CHECK';
  END IF;
END $$;

ALTER TABLE finance.accounts DROP CONSTRAINT accounts_kind_check;

ALTER TABLE finance.accounts
  ADD CONSTRAINT accounts_kind_check CHECK (kind IN ('bank', 'cash')) NOT VALID;

ALTER TABLE finance.accounts VALIDATE CONSTRAINT accounts_kind_check;
