SET LOCAL lock_timeout = '5s';

ALTER TABLE procurement.settings ADD COLUMN approval_from BIGINT CHECK (approval_from > 0);
