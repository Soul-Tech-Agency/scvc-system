SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM pg_attribute
    WHERE attrelid = 'finance.installments'::regclass AND attname = 'company_id' AND attnotnull
  ) THEN
    RAISE EXCEPTION 'finance.installments.company_id is NOT NULL: undo the contract step first';
  END IF;
END $$;

ALTER TABLE finance.installments DROP COLUMN company_id;
