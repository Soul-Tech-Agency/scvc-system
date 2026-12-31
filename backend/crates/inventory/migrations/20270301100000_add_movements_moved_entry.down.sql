SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements DROP COLUMN moved_entry_id;
