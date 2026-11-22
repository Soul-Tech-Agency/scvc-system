SET LOCAL lock_timeout = '5s';

CREATE INDEX change_records_other_company_idx
  ON audit.change_records (other_company_id, occurred_at, id)
  WHERE other_company_id IS NOT NULL;
