SET LOCAL lock_timeout = '5s';

ALTER TABLE tasks.sectors DROP COLUMN version;
