SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.settlements ADD COLUMN reversal_reason TEXT;
