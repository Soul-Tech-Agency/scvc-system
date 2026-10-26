SET LOCAL lock_timeout = '5s';

ALTER TABLE audit.change_records DROP COLUMN assistant_connection_id;
ALTER TABLE audit.request_records DROP COLUMN assistant_connection_id;
