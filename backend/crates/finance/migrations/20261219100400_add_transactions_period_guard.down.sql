SET LOCAL lock_timeout = '5s';

DROP TRIGGER IF EXISTS transactions_period_guard_truncate ON finance.transactions;
DROP TRIGGER IF EXISTS transactions_period_guard ON finance.transactions;
DROP FUNCTION IF EXISTS finance.transactions_period_guard();
DROP FUNCTION IF EXISTS finance.check_transaction_period(uuid, uuid, date);
