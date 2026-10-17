SET LOCAL lock_timeout = '5s';

DROP INDEX finance.contracts_number_key;
ALTER TABLE finance.contracts DROP COLUMN number;
