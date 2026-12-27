SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.purchases ADD COLUMN purchased_at TIMESTAMPTZ;
