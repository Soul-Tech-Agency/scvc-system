SET LOCAL lock_timeout = '5s';

DROP TABLE IF EXISTS finance.statement_auto_exclusions;
DROP TABLE IF EXISTS finance.statement_match_transactions;
DROP TABLE IF EXISTS finance.statement_match_lines;
DROP TABLE IF EXISTS finance.statement_matches;
DROP TABLE IF EXISTS finance.bank_statement_lines;
DROP TABLE IF EXISTS finance.bank_statements;
DROP TABLE IF EXISTS finance.bank_statement_files;
DROP TABLE IF EXISTS finance.account_close_settings;
