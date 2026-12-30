SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.settlements ADD COLUMN adjustment_reason TEXT;
