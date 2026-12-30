SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
    ADD COLUMN tolerated_at timestamptz,
    ADD COLUMN tolerated_by uuid,
    ADD COLUMN tolerated_missing bigint,
    ADD CONSTRAINT contracts_tolerance_stamp CHECK (
        (tolerated_at IS NULL) = (tolerated_by IS NULL)
        AND (tolerated_at IS NULL) = (tolerated_missing IS NULL)
    );
