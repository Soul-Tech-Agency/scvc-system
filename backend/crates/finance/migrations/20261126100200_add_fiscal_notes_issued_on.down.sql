SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.fiscal_notes DROP COLUMN issued_on;
