SET LOCAL lock_timeout = '5s';

-- The minutes expected of an employee on each weekday, Monday to Sunday, from starts_on on (#170).
-- A removed one keeps its row, with who and when.
CREATE TABLE staff.work_schedules (
  employee_id UUID NOT NULL REFERENCES staff.employees (id) ON DELETE CASCADE,
  company_id  UUID NOT NULL,
  starts_on   DATE NOT NULL,
  minutes     INTEGER[] NOT NULL,
  saved_by    UUID NOT NULL,
  saved_at    TIMESTAMPTZ NOT NULL,
  removed_by  UUID NULL,
  removed_at  TIMESTAMPTZ NULL,
  PRIMARY KEY (employee_id, starts_on),
  CONSTRAINT work_schedules_minutes_check CHECK (
    cardinality(minutes) = 7 AND array_position(minutes, NULL) IS NULL
    AND 0 <= ALL (minutes) AND 1440 >= ALL (minutes)
  ),
  CONSTRAINT work_schedules_removed_check CHECK ((removed_by IS NULL) = (removed_at IS NULL))
);
CREATE INDEX work_schedules_company_idx ON staff.work_schedules (company_id);
