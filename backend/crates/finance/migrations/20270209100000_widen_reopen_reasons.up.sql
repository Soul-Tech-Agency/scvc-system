SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.account_period_closes
    DROP CONSTRAINT account_period_closes_reopen_reason_check;
ALTER TABLE finance.account_period_closes
    ADD CONSTRAINT account_period_closes_reopen_reason_check
        CHECK (reopen_reason IS NULL OR char_length(reopen_reason) BETWEEN 10 AND 5000) NOT VALID;

ALTER TABLE finance.month_closes
    DROP CONSTRAINT month_closes_reopen_reason_check;
ALTER TABLE finance.month_closes
    ADD CONSTRAINT month_closes_reopen_reason_check
        CHECK (reopen_reason IS NULL OR char_length(reopen_reason) BETWEEN 10 AND 5000) NOT VALID;
