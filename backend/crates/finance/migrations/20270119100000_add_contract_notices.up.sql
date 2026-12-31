SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
    ADD COLUMN removed_by uuid,
    ADD COLUMN removal_seen_at timestamptz,
    ADD COLUMN over_seen_grams bigint,
    ADD COLUMN outside_seen_grams bigint;
