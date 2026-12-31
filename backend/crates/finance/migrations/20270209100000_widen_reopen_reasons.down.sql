SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.account_period_closes, finance.month_closes IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.account_period_closes WHERE char_length(reopen_reason) > 200)
     OR EXISTS (SELECT 1 FROM finance.month_closes WHERE char_length(reopen_reason) > 200) THEN
    RAISE EXCEPTION 'finance has reopen reasons longer than 200 characters: this migration does not go back';
  END IF;
END $$;

ALTER TABLE finance.account_period_closes
    DROP CONSTRAINT account_period_closes_reopen_reason_check;
ALTER TABLE finance.account_period_closes
    ADD CONSTRAINT account_period_closes_reopen_reason_check
        CHECK (reopen_reason IS NULL OR char_length(reopen_reason) BETWEEN 10 AND 200);

ALTER TABLE finance.month_closes
    DROP CONSTRAINT month_closes_reopen_reason_check;
ALTER TABLE finance.month_closes
    ADD CONSTRAINT month_closes_reopen_reason_check
        CHECK (reopen_reason IS NULL OR char_length(reopen_reason) BETWEEN 10 AND 200);
