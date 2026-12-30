-- Checks the rows that exist against what 20270302100000 added, while writes go on.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.withdrawals
  VALIDATE CONSTRAINT withdrawals_covered_quantity_check,
  VALIDATE CONSTRAINT withdrawals_waived_within_covered_check;
