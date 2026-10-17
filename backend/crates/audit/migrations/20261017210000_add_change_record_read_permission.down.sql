SET LOCAL lock_timeout = '5s';

ALTER TABLE audit.change_records DROP COLUMN read_permission;
