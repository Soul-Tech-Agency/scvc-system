SET LOCAL lock_timeout = '5s';

-- The days a recounted month will pay once finance accepts its new amount (FOL F2); NULL: none waiting.
ALTER TABLE staff.salary_launches
  ADD COLUMN pending_worked_days SMALLINT NULL
  CONSTRAINT salary_launches_pending_worked_days_check CHECK (pending_worked_days BETWEEN 1 AND 31);
