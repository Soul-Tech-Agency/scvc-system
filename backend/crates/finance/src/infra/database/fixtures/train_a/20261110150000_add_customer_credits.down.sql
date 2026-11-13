-- Development only: production is forward-fix (ADR 0024 Delta 1, C5).
SET LOCAL lock_timeout = '5s';

DROP TABLE finance.credit_use_parts;
DROP TABLE finance.credit_uses;
DROP TABLE finance.customer_credits;

-- The contracts key may have been added by another wave too (ADR 0012 G2): drop it only while no
-- foreign key depends on it. The accounts key belongs to 20261110140000_add_accounts_id_company_key.
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint fk
    JOIN pg_constraint uk ON uk.conindid = fk.conindid AND uk.contype = 'u'
    WHERE fk.contype = 'f' AND uk.conrelid = 'finance.contracts'::regclass
      AND uk.conname = 'contracts_id_company_key'
  ) THEN
    ALTER TABLE finance.contracts DROP CONSTRAINT IF EXISTS contracts_id_company_key;
  END IF;
END $$;
