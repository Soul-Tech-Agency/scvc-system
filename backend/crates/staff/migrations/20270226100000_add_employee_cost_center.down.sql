SET LOCAL lock_timeout = '5s';

DROP INDEX staff.employees_cost_center_idx;
ALTER TABLE staff.employees DROP COLUMN cost_center_id;
