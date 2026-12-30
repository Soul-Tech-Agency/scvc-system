SET LOCAL lock_timeout = '5s';

-- FOL F1 (FOL-31): the advance comes off the month's salary. `amount` stays what is paid. Every
-- existing row keeps NULL in the three columns: nothing was deducted from it.
ALTER TABLE finance.employee_payments
  ADD COLUMN gross_amount BIGINT CHECK (gross_amount > 0),
  ADD COLUMN deducted_from UUID,
  ADD COLUMN deducted_amount BIGINT CHECK (deducted_amount >= 0),
  ADD CONSTRAINT employee_payments_deduction_check
    CHECK ((deducted_from IS NULL) = (deducted_amount IS NULL)),
  ADD CONSTRAINT employee_payments_deduction_kind_check
    CHECK (deducted_from IS NULL OR kind = 'advance'),
  ADD CONSTRAINT employee_payments_gross_kind_check
    CHECK (gross_amount IS NULL OR kind = 'salary');
