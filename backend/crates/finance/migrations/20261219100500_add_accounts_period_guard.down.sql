SET LOCAL lock_timeout = '5s';

DROP TRIGGER IF EXISTS accounts_period_guard ON finance.accounts;
DROP FUNCTION IF EXISTS finance.accounts_period_guard();
