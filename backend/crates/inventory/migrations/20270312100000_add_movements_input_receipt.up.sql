-- The receipt that brought an entry of an input purchase that comes in parts, so one receipt can be
-- undone without the others. A new nullable column: no existing row changes. No index: the entries
-- of a purchase are found by their origin.
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements ADD COLUMN input_receipt_id UUID;
