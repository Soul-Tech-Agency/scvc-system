SET LOCAL lock_timeout = '5s';

ALTER TABLE staff.employee_salaries DROP COLUMN informed_paid_month;
ALTER TABLE staff.employees DROP COLUMN expected_to_punch;
