SET LOCAL lock_timeout = '5s';

LOCK TABLE staff.salary_stops, staff.salary_launches IN SHARE ROW EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM staff.salary_stops)
     OR EXISTS (SELECT 1 FROM staff.salary_launches WHERE stopped) THEN
    RAISE EXCEPTION 'staff.salary_stops has rows or stopped months; this down migration would lose them';
  END IF;
END
$$;
ALTER TABLE staff.salary_launches DROP COLUMN stopped;
DROP TABLE staff.salary_stops;
