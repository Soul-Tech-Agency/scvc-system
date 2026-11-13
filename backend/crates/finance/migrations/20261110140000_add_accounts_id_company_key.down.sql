SET LOCAL lock_timeout = '5s';
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_constraint fk
             JOIN pg_constraint uk ON uk.conindid = fk.conindid AND uk.contype = 'u'
             WHERE fk.contype = 'f' AND uk.conrelid = 'finance.accounts'::regclass
               AND uk.conname = 'accounts_id_company_key') THEN
    RAISE EXCEPTION 'finance.accounts_id_company_key still referenced by a foreign key: revert the consumers first';
  END IF;
  ALTER TABLE finance.accounts DROP CONSTRAINT IF EXISTS accounts_id_company_key;
END $$;
