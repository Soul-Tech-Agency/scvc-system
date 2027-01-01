SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.salary_advance_parts IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.salary_advance_parts) THEN
    RAISE EXCEPTION 'there are advances taken off salaries of other months; this down migration would lose them';
  END IF;
END
$$;
DROP TABLE finance.salary_advance_parts;
