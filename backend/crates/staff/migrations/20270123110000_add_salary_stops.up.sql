SET LOCAL lock_timeout = '5s';

-- The reference months a member stopped launching (FOL F7); last_month NULL: until resumed.
CREATE TABLE staff.salary_stops (
  employee_id UUID NOT NULL REFERENCES staff.employees (id),
  company_id  UUID NOT NULL,
  first_month DATE NOT NULL,
  last_month  DATE NULL,
  reason      TEXT NOT NULL,
  PRIMARY KEY (employee_id, first_month),
  CONSTRAINT salary_stops_first_month_check
    CHECK (first_month = date_trunc('month', first_month)::date),
  CONSTRAINT salary_stops_last_month_check
    CHECK (last_month = date_trunc('month', last_month)::date AND last_month >= first_month)
);
CREATE INDEX salary_stops_company_idx ON staff.salary_stops (company_id);

-- Tells a month canceled by a stop from one canceled by a termination.
ALTER TABLE staff.salary_launches ADD COLUMN stopped BOOLEAN NOT NULL DEFAULT false;
