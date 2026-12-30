SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
    ADD COLUMN reopened_at timestamptz,
    ADD COLUMN reopened_by uuid,
    ADD COLUMN reopen_reason text,
    ADD CONSTRAINT contracts_reopening CHECK (
        (reopened_at IS NULL) = (reopened_by IS NULL)
        AND (reopened_at IS NULL) = (reopen_reason IS NULL)
    ) NOT VALID;
