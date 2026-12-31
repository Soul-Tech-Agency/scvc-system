SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
    DROP COLUMN reopened_at,
    DROP COLUMN reopened_by,
    DROP COLUMN reopen_reason;
