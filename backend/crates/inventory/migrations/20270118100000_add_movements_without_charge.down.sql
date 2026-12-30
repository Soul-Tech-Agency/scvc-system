SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements DROP COLUMN without_charge;
