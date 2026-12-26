SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.accounts ADD COLUMN restored_at TIMESTAMPTZ;
