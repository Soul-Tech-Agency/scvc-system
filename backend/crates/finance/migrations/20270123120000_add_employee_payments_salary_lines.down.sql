SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.employee_payments IN SHARE ROW EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.employee_payments WHERE salary_lines <> '[]') THEN
    RAISE EXCEPTION 'finance.employee_payments has salary lines; this down migration would lose them';
  END IF;
END
$$;
ALTER TABLE finance.employee_payments DROP COLUMN salary_lines;
