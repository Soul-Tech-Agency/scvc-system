SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_index x
    JOIN pg_class i ON i.oid = x.indexrelid
    JOIN pg_namespace n ON n.oid = i.relnamespace
    WHERE n.nspname = 'finance' AND i.relname = 'titles_id_company_key' AND x.indisvalid
  ) THEN
    RAISE EXCEPTION 'finance.titles_id_company_key is missing or invalid';
  END IF;
END $$;

ALTER TABLE finance.titles
  ADD CONSTRAINT titles_id_company_key UNIQUE USING INDEX titles_id_company_key;

ALTER TABLE finance.installments
  ADD CONSTRAINT installments_title_company_fkey FOREIGN KEY (title_id, company_id)
  REFERENCES finance.titles (id, company_id) ON DELETE NO ACTION NOT VALID;
