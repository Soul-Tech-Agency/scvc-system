-- Checks the rows that exist against what 20270113100000, 20270117110000 and 20270117120000 added
-- NOT VALID, while writes go on.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
  VALIDATE CONSTRAINT contracts_tolerance_percent,
  VALIDATE CONSTRAINT contracts_reopening;
ALTER TABLE finance.purchases VALIDATE CONSTRAINT purchases_producer_note_check;
