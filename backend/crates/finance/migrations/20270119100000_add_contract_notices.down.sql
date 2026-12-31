SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
    DROP COLUMN removed_by,
    DROP COLUMN removal_seen_at,
    DROP COLUMN over_seen_grams,
    DROP COLUMN outside_seen_grams;
