-- Checks the rows that exist against what 20270107120000 added, while writes go on.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_origin_check;
ALTER TABLE finance.categories VALIDATE CONSTRAINT categories_system_key_check;
ALTER TABLE finance.contracts
  VALIDATE CONSTRAINT contracts_shortfall_owed_by_check,
  VALIDATE CONSTRAINT contracts_shortfall_positive_check,
  VALIDATE CONSTRAINT contracts_shortfall_check;
