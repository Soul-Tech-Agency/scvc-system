SET LOCAL lock_timeout = '5s';

ALTER TABLE party.users ADD COLUMN replacements TIMESTAMPTZ[] NOT NULL DEFAULT '{}';
