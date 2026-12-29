ALTER TABLE finance.contracts
    ADD COLUMN tolerated_at timestamptz,
    ADD COLUMN tolerated_by uuid,
    ADD CONSTRAINT contracts_tolerance_stamp CHECK ((tolerated_at IS NULL) = (tolerated_by IS NULL));
