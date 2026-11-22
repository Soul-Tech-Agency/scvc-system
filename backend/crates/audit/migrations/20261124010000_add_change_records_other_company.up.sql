SET LOCAL lock_timeout = '5s';

ALTER TABLE audit.change_records ADD COLUMN other_company_id UUID;
