SET LOCAL lock_timeout = '5s';

-- FOL F5 (FOL-34): what is added to and taken off an employee's automatic salary every month. One
-- row per employee; `periods` holds, oldest first, each first month and the lines that hold from
-- it until the next one.
CREATE TABLE finance.repeating_salary_lines (
  company_id UUID NOT NULL,
  employee_id UUID NOT NULL,
  version BIGINT NOT NULL DEFAULT 1,
  periods JSONB NOT NULL,
  PRIMARY KEY (company_id, employee_id),
  CONSTRAINT repeating_salary_lines_periods_check CHECK (jsonb_typeof(periods) = 'array')
);
