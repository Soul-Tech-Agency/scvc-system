SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts ADD COLUMN number TEXT;

DO $$
BEGIN
  IF EXISTS (
    SELECT 1
    FROM finance.contracts
    WHERE number IS NOT NULL AND deleted_at IS NULL
    GROUP BY company_id, kind, lower(number)
    HAVING count(*) > 1
  ) THEN
    RAISE EXCEPTION 'finance.contracts: contracts of the same company and kind share a number';
  END IF;
END $$;

CREATE UNIQUE INDEX contracts_number_key ON finance.contracts (company_id, kind, lower(number))
  WHERE deleted_at IS NULL AND number IS NOT NULL;
