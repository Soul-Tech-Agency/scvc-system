SET LOCAL lock_timeout = '5s';

ALTER TABLE auth.sessions ADD COLUMN device_hash TEXT NULL;
