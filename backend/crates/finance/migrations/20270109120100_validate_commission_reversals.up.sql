-- Checks the rows that exist against what 20270109120000 widened, while writes go on.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_origin_check;
ALTER TABLE finance.commissions VALIDATE CONSTRAINT commissions_status_check;
