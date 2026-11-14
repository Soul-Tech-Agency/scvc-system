SET LOCAL lock_timeout = '5s';

LOCK TABLE staff.employee_salary_history, staff.salary_launches IN SHARE ROW EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM staff.employee_salary_history) THEN
    RAISE EXCEPTION 'staff.employee_salary_history has rows; this down migration would lose them';
  END IF;
  IF EXISTS (SELECT 1 FROM staff.salary_launches WHERE pending_amount IS NOT NULL) THEN
    RAISE EXCEPTION 'staff.salary_launches has pending amount changes; this down migration would lose them';
  END IF;
END
$$;
DROP TABLE staff.employee_salary_history;
ALTER TABLE staff.salary_launches
  DROP CONSTRAINT salary_launches_pending_amount_check,
  DROP CONSTRAINT salary_launches_pending_pair_check,
  DROP COLUMN pending_amount,
  DROP COLUMN amount_change_id;
ALTER TABLE staff.employee_salaries DROP CONSTRAINT employee_salaries_employee_company_key;
