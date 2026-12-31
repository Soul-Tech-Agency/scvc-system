-- Grain given from one partner to another without money, apart from an ordinary correction. A new
-- nullable column: no existing row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements ADD COLUMN without_charge BOOLEAN;
