-- Run only after the code that reads finance.transactions.version is rolled back. Loses only
-- the counters.
SET LOCAL lock_timeout = '3s';

ALTER TABLE finance.transactions DROP COLUMN version;
