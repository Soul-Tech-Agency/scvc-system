SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.purchases DROP COLUMN purchased_at;
