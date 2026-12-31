-- The grams of a withdrawal that were the producer's (EST-18, EST-P4; user, 2026-12-29 and
-- 2026-12-30): the rest is grain he has to buy, and it pays no fee. Only adds: a withdrawal of
-- before stays empty, which reads as its whole quantity, so neither check can refuse it.
-- 20270302100100 validates them.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.withdrawals ADD COLUMN covered_quantity BIGINT;

ALTER TABLE finance.withdrawals
  ADD CONSTRAINT withdrawals_covered_quantity_check
    CHECK (covered_quantity BETWEEN 0 AND quantity) NOT VALID,
  ADD CONSTRAINT withdrawals_waived_within_covered_check
    CHECK (waived_quantity <= COALESCE(covered_quantity, quantity)) NOT VALID;
