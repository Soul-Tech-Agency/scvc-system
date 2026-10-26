SET LOCAL lock_timeout = '5s';

ALTER TABLE party.companies ADD COLUMN IF NOT EXISTS assistant_enabled BOOLEAN NOT NULL DEFAULT false;
