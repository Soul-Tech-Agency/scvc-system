SET LOCAL lock_timeout = '5s';

-- What the salary gives for a month whose amount was edited by hand (FOL F2); NULL: not edited.
ALTER TABLE staff.salary_launches
  ADD COLUMN scheduled_amount BIGINT NULL
  CONSTRAINT salary_launches_scheduled_amount_check CHECK (scheduled_amount > 0);
