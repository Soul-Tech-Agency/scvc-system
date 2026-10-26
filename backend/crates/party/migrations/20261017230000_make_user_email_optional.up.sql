SET LOCAL lock_timeout = '5s';

ALTER TABLE party.users ALTER COLUMN email DROP NOT NULL;
