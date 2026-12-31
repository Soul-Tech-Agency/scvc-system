SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM inventory.movements WHERE input_receipt_id IS NOT NULL) THEN
    RAISE EXCEPTION 'a receipt of an input purchase entered the stock: undoing would lose it';
  END IF;
END $$;

ALTER TABLE inventory.movements DROP COLUMN input_receipt_id;
