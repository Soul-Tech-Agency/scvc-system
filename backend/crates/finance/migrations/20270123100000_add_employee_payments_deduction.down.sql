SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.employee_payments
  DROP CONSTRAINT employee_payments_deduction_check,
  DROP CONSTRAINT employee_payments_deduction_kind_check,
  DROP CONSTRAINT employee_payments_gross_kind_check,
  DROP COLUMN gross_amount,
  DROP COLUMN deducted_from,
  DROP COLUMN deducted_amount;
