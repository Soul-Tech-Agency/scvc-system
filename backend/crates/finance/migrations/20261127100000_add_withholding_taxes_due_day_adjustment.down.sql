SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.withholding_taxes DROP COLUMN due_day_adjustment;
