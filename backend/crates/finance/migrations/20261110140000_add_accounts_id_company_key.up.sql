SET LOCAL lock_timeout = '5s';
DO $$
DECLARE def text;
BEGIN
  SELECT pg_get_constraintdef(c.oid) INTO def FROM pg_constraint c
   WHERE c.conrelid = 'finance.accounts'::regclass
     AND c.conname = 'accounts_id_company_key' AND c.contype = 'u';
  IF def IS NULL THEN
    IF to_regclass('finance.accounts_id_company_key') IS NOT NULL THEN
      RAISE EXCEPTION 'finance.accounts_id_company_key exists but is not a unique constraint of finance.accounts';
    END IF;
    ALTER TABLE finance.accounts ADD CONSTRAINT accounts_id_company_key UNIQUE (id, company_id);
  ELSIF def <> 'UNIQUE (id, company_id)' THEN
    RAISE EXCEPTION 'finance.accounts_id_company_key exists with another definition: %', def;
  END IF;
END $$;
