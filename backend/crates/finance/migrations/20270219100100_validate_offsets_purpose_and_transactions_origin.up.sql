SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_purpose_check;
ALTER TABLE finance.transactions VALIDATE CONSTRAINT transactions_origin_check;
