SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.repeating_salary_lines, finance.employee_payments IN SHARE ROW EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.repeating_salary_lines)
    OR EXISTS (
      SELECT 1 FROM finance.employee_payments WHERE salary_lines @> '[{"repeating": true}]'
    ) THEN
    RAISE EXCEPTION 'there are repeating salary lines; this down migration would lose them';
  END IF;
END
$$;
DROP TABLE finance.repeating_salary_lines;
