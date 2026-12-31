SET LOCAL lock_timeout = '5s';

ALTER TABLE staff.time_clock_invitations
  DROP CONSTRAINT time_clock_invitations_employee_id_fkey,
  ADD CONSTRAINT time_clock_invitations_employee_id_fkey
    FOREIGN KEY (employee_id) REFERENCES staff.employees (id) ON DELETE CASCADE;
