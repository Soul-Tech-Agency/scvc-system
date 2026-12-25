SET LOCAL lock_timeout = '5s';

-- When EmployeeTerminated was published for the termination in force; NULL while it was not (#88).
ALTER TABLE staff.employees ADD COLUMN termination_published_at TIMESTAMPTZ NULL;
