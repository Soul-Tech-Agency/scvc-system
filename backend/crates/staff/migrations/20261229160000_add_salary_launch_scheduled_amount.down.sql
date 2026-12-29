SET LOCAL lock_timeout = '5s';

LOCK TABLE staff.salary_launches IN SHARE ROW EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM staff.salary_launches WHERE scheduled_amount IS NOT NULL) THEN
    RAISE EXCEPTION 'staff.salary_launches has edited amounts; this down migration would lose them';
  END IF;
END
$$;
ALTER TABLE staff.salary_launches DROP COLUMN scheduled_amount;
