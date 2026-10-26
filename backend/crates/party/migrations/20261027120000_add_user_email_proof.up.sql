SET LOCAL lock_timeout = '5s';

ALTER TABLE party.users
  ADD COLUMN email_proven_at TIMESTAMPTZ,
  ADD COLUMN confirmation_channel TEXT CHECK (confirmation_channel IN ('email', 'whatsapp'));
