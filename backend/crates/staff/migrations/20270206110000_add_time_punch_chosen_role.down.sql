SET LOCAL lock_timeout = '5s';

LOCK TABLE staff.time_punches IN SHARE ROW EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM staff.time_punches WHERE chosen_role IS NOT NULL) THEN
    RAISE EXCEPTION 'staff.time_punches has chosen roles; this down migration would lose them';
  END IF;
END
$$;
ALTER TABLE staff.time_punches
  DROP CONSTRAINT time_punches_role_checked_check,
  DROP CONSTRAINT time_punches_chosen_role_check,
  DROP COLUMN role_reason,
  DROP COLUMN role_checked_at,
  DROP COLUMN role_checked_by,
  DROP COLUMN role_accepted,
  DROP COLUMN chosen_role;
