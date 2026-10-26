SET LOCAL lock_timeout = '5s';

ALTER TABLE audit.request_records ADD COLUMN assistant_connection_id UUID;
ALTER TABLE audit.change_records ADD COLUMN assistant_connection_id UUID;
