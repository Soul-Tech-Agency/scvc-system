SET LOCAL lock_timeout = '5s';

DROP TABLE staff.salary_launches;
DROP TABLE staff.employee_salaries;

LOCK TABLE staff.employees IN SHARE ROW EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM staff.employees WHERE kind = 'contractor') THEN
    RAISE EXCEPTION 'staff.employees has PJ (contractor) employees; this down migration would lose them';
  END IF;
END
$$;
ALTER TABLE staff.employees DROP CONSTRAINT employees_kind_check;
ALTER TABLE staff.employees ADD CONSTRAINT employees_kind_check
  CHECK (kind IN ('registered', 'day_laborer'));
