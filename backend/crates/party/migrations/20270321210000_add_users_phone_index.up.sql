SET LOCAL lock_timeout = '5s';

CREATE INDEX users_phone_idx ON party.users (phone) WHERE deleted_at IS NULL;
