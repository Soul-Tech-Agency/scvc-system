SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.input_purchases, finance.input_receipts, finance.input_receipt_items,
  finance.input_purchase_closings IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.input_receipts)
    OR EXISTS (SELECT 1 FROM finance.input_purchase_closings)
    OR EXISTS (SELECT 1 FROM finance.input_purchases
               WHERE awaits_delivery OR undone_at IS NOT NULL) THEN
    RAISE EXCEPTION 'there are input purchases received, closed, waiting or undone; this down migration would lose them';
  END IF;
END
$$;
DROP TABLE finance.input_purchase_closings;
DROP TABLE finance.input_receipt_items;
DROP TABLE finance.input_receipts;
ALTER TABLE finance.input_purchases
  DROP COLUMN awaits_delivery,
  DROP COLUMN undone_at,
  DROP COLUMN undone_by,
  DROP COLUMN undo_reason;
