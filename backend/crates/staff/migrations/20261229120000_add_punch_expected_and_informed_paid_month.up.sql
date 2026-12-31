SET LOCAL lock_timeout = '5s';

-- Whether the employee appears on the day view without a punch; NULL follows his kind (FOL F16).
ALTER TABLE staff.employees ADD COLUMN expected_to_punch BOOLEAN NULL;

-- The reference month informed as already paid when the salary was first set (FOL F2b).
ALTER TABLE staff.employee_salaries
  ADD COLUMN informed_paid_month DATE NULL
  CONSTRAINT employee_salaries_informed_paid_month_check
    CHECK (informed_paid_month = date_trunc('month', informed_paid_month)::date);
