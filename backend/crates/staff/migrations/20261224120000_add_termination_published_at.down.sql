SET LOCAL lock_timeout = '5s';

ALTER TABLE staff.employees DROP COLUMN termination_published_at;
