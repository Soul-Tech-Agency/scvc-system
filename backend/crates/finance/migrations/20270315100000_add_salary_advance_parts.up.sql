SET LOCAL lock_timeout = '5s';

-- What salaries of other months took from an advance bigger than its own month's salary. Its own
-- month's part stays in `employee_payments.deducted_amount`.
CREATE TABLE finance.salary_advance_parts (
  company_id UUID NOT NULL,
  advance_id UUID NOT NULL REFERENCES finance.employee_payments (id) ON DELETE CASCADE,
  salary_id UUID NOT NULL REFERENCES finance.employee_payments (id) ON DELETE CASCADE,
  amount BIGINT NOT NULL CHECK (amount > 0),
  PRIMARY KEY (advance_id, salary_id)
);
CREATE INDEX salary_advance_parts_salary_idx ON finance.salary_advance_parts (salary_id);
