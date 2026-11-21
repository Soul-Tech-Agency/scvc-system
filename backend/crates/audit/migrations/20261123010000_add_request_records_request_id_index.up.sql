SET LOCAL lock_timeout = '5s';

CREATE INDEX request_records_request_idx ON audit.request_records (request_id);
