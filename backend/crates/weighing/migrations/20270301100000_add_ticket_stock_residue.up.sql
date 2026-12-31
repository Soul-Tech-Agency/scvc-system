-- What the stock answered about the residue (quirera) of a load's impurity discount: the entry it
-- made in the company's own stock, or why it made none. Additive only: four empty columns and
-- checks every existing row meets. No row is written, and no older ticket gains a residue.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  ADD COLUMN residue_movement_id UUID,
  ADD COLUMN residue_product_id  UUID,
  ADD COLUMN residue_grams       BIGINT,
  ADD COLUMN residue_skipped     TEXT,
  ADD CONSTRAINT ticket_stock_residue_check CHECK (
    num_nonnulls(residue_movement_id, residue_product_id, residue_grams) IN (0, 3)
    AND residue_grams > 0
    AND (residue_movement_id IS NULL OR stock_status IN ('posted', 'reversal_requested'))),
  ADD CONSTRAINT ticket_stock_residue_skipped_check CHECK (
    residue_skipped IS NULL
    OR (residue_skipped IN ('no_residue_product', 'residue_product_unavailable')
        AND residue_movement_id IS NULL
        AND stock_status IN ('posted', 'reversal_requested', 'reverted')));
