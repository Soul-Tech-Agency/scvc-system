SET LOCAL lock_timeout = '5s';

-- The days of the reference month the launch pays, for the proportional admission month (FOL F2).
-- NULL: launched before this rule, at the full amount, which it keeps.
ALTER TABLE staff.salary_launches
  ADD COLUMN worked_days SMALLINT NULL
  CONSTRAINT salary_launches_worked_days_check CHECK (worked_days BETWEEN 1 AND 31);
