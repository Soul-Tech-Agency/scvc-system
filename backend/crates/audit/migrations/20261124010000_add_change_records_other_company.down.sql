SET LOCAL lock_timeout = '5s';

ALTER TABLE audit.change_records DROP COLUMN IF EXISTS other_company_id;
