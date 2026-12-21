SET LOCAL lock_timeout = '5s';

DROP TRIGGER IF EXISTS account_period_closes_append_only_truncate ON finance.account_period_closes;
DROP TRIGGER IF EXISTS account_period_closes_append_only ON finance.account_period_closes;
DROP FUNCTION IF EXISTS finance.close_append_only();
