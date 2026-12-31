SET LOCAL lock_timeout = '5s';

-- The days an employee was on vacation, off, or missing (#170): only the kind and the days, never a
-- reason (AC-8). A removed one keeps its row, with who and when.
CREATE TABLE staff.absences (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  employee_id UUID NOT NULL REFERENCES staff.employees (id) ON DELETE CASCADE,
  kind        TEXT NOT NULL,
  starts_on   DATE NOT NULL,
  ends_on     DATE NOT NULL,
  created_by  UUID NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  removed_by  UUID NULL,
  removed_at  TIMESTAMPTZ NULL,
  CONSTRAINT absences_kind_check CHECK (
    kind IN ('vacation', 'day_off', 'justified_absence', 'absence')
  ),
  CONSTRAINT absences_days_check CHECK (ends_on >= starts_on),
  CONSTRAINT absences_removed_check CHECK ((removed_by IS NULL) = (removed_at IS NULL))
);
CREATE INDEX absences_employee_idx ON staff.absences (employee_id, starts_on);
CREATE INDEX absences_company_idx ON staff.absences (company_id);
