-- Loses which entry of residue each ticket made. The movements stay in the stock, and undoing the
-- ticket would no longer take the residue back.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  DROP CONSTRAINT ticket_stock_residue_skipped_check,
  DROP CONSTRAINT ticket_stock_residue_check,
  DROP COLUMN residue_skipped,
  DROP COLUMN residue_grams,
  DROP COLUMN residue_product_id,
  DROP COLUMN residue_movement_id;
