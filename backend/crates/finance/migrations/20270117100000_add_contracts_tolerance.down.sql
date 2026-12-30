SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
    DROP CONSTRAINT contracts_tolerance_stamp,
    DROP COLUMN tolerated_at,
    DROP COLUMN tolerated_by,
    DROP COLUMN tolerated_missing;
