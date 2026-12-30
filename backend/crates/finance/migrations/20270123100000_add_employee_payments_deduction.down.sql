SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.employee_payments IN SHARE ROW EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM finance.employee_payments
    WHERE gross_amount IS NOT NULL OR deducted_from IS NOT NULL OR deducted_amount IS NOT NULL
  ) THEN
    RAISE EXCEPTION 'finance.employee_payments has deductions; this down migration would lose them';
  END IF;
END
$$;
ALTER TABLE finance.employee_payments
  DROP CONSTRAINT employee_payments_deduction_check,
  DROP CONSTRAINT employee_payments_deduction_kind_check,
  DROP CONSTRAINT employee_payments_gross_kind_check,
  DROP COLUMN gross_amount,
  DROP COLUMN deducted_from,
  DROP COLUMN deducted_amount;
