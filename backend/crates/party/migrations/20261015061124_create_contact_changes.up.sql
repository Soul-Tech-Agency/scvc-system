SET LOCAL lock_timeout = '5s';

CREATE TABLE party.contact_changes (
  id          UUID PRIMARY KEY,
  user_id     UUID NOT NULL REFERENCES party.users (id) ON DELETE CASCADE,
  channel     TEXT NOT NULL CHECK (channel IN ('email', 'whatsapp')),
  destination TEXT NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX contact_changes_user_channel_key ON party.contact_changes (user_id, channel);
