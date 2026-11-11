-- ADR 0025, S2: an account of kind `card` (Cartão). Replaces the unnamed inline CHECK of
-- finance.accounts.kind (Postgres named it accounts_kind_check) with the same name and three
-- values. Added NOT VALID and validated in the same migration: the table is small, and the lock
-- wait is bounded so the ACCESS EXCLUSIVE request never queues readers behind a long
-- transaction; the deploy retries on 55P03.
SET LOCAL lock_timeout = '5s';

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
  ADD CONSTRAINT accounts_kind_check CHECK (kind IN ('bank', 'cash', 'card')) NOT VALID;

ALTER TABLE finance.accounts VALIDATE CONSTRAINT accounts_kind_check;
