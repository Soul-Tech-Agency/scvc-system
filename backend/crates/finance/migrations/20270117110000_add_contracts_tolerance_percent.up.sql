SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
    ADD COLUMN tolerance_hundredths integer,
    ADD CONSTRAINT contracts_tolerance_percent CHECK (tolerance_hundredths BETWEEN 1 AND 10000) NOT VALID;
