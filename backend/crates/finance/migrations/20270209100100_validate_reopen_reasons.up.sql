SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.account_period_closes VALIDATE CONSTRAINT account_period_closes_reopen_reason_check;
ALTER TABLE finance.month_closes VALIDATE CONSTRAINT month_closes_reopen_reason_check;
