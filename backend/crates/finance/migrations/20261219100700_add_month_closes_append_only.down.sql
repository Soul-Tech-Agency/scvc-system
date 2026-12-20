SET LOCAL lock_timeout = '5s';

DROP TRIGGER IF EXISTS month_closes_append_only_truncate ON finance.month_closes;
DROP TRIGGER IF EXISTS month_closes_append_only ON finance.month_closes;
