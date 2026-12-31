SET LOCAL lock_timeout = '5s';

ALTER TABLE auth.sessions DROP COLUMN device_hash;
