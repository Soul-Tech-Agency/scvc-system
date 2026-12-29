ALTER TABLE finance.contracts
    DROP CONSTRAINT contracts_tolerance_stamp,
    DROP COLUMN tolerated_at,
    DROP COLUMN tolerated_by;
