SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.settlements DROP COLUMN adjustment_reason;
