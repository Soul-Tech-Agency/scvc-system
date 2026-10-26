SET LOCAL lock_timeout = '5s';

ALTER TABLE party.companies DROP COLUMN IF EXISTS assistant_enabled;
