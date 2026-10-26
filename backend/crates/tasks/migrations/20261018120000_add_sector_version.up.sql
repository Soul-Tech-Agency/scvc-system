SET LOCAL lock_timeout = '5s';

ALTER TABLE tasks.sectors ADD COLUMN version BIGINT NOT NULL DEFAULT 0;
