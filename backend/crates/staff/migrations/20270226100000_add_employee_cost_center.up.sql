SET LOCAL lock_timeout = '5s';

-- The payroll cost center his cost goes to by default; NULL is no sector (FOL F14).
ALTER TABLE staff.employees ADD COLUMN cost_center_id UUID NULL;
CREATE INDEX employees_cost_center_idx ON staff.employees (company_id, cost_center_id)
  WHERE cost_center_id IS NOT NULL;
