SET LOCAL lock_timeout = '5s';

-- ADR 0020 D3-1 step 2. The unique key on titles (id, company_id) already exists:
-- 20261105130000_add_documents (ADR 0016) adds the constraint titles_id_company_key.
-- So there is no index to build here; this step only checks it and adds the foreign key.
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint c
    JOIN pg_index x ON x.indexrelid = c.conindid
    WHERE c.conrelid = 'finance.titles'::regclass AND c.conname = 'titles_id_company_key'
      AND c.contype = 'u' AND x.indisvalid
  ) THEN
    RAISE EXCEPTION 'finance.titles_id_company_key is missing or invalid';
  END IF;
END $$;

ALTER TABLE finance.installments
  ADD CONSTRAINT installments_title_company_fkey FOREIGN KEY (title_id, company_id)
  REFERENCES finance.titles (id, company_id) ON DELETE NO ACTION NOT VALID;
