SET LOCAL lock_timeout = '5s';

DROP INDEX IF EXISTS audit.change_records_other_company_idx;
ALTER TABLE audit.change_records DROP COLUMN IF EXISTS other_company_id;
