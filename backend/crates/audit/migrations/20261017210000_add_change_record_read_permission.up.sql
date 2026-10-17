SET LOCAL lock_timeout = '5s';

ALTER TABLE audit.change_records ADD COLUMN read_permission TEXT;
