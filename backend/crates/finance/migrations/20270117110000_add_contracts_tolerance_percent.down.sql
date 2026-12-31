SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
    DROP COLUMN tolerance_hundredths;
