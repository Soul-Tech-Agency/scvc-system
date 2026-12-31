SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.settlements ADD COLUMN no_money_moved BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE finance.transactions ADD COLUMN reversal_reason TEXT;
