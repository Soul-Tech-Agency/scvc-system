SET LOCAL lock_timeout = '5s';

-- FOL F3 (FOL-23): what the accountant adds to and takes off a month's automatic salary, each
-- one with its name, kind (`add` or `deduct`), amount in cents and remark. No existing row has any.
ALTER TABLE finance.employee_payments
  ADD COLUMN salary_lines JSONB NOT NULL DEFAULT '[]',
  ADD CONSTRAINT employee_payments_salary_lines_check
    CHECK (jsonb_typeof(salary_lines) = 'array'),
  ADD CONSTRAINT employee_payments_salary_lines_kind_check
    CHECK (salary_lines = '[]' OR (kind = 'salary' AND gross_amount IS NOT NULL));
