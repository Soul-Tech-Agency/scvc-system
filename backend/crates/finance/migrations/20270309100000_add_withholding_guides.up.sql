-- The month's guide each withheld amount is on, and the purchase a guide's reversal came from (#155,
-- part 4). Read before any version writes them. Only adds; no row changes: an empty guide_title_id
-- means the month's first guide.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.purchase_withholdings
  ADD COLUMN guide_title_id UUID
    CONSTRAINT purchase_withholdings_guide_fkey
      REFERENCES finance.titles (id) ON DELETE SET NULL;
CREATE INDEX purchase_withholdings_guide_idx
  ON finance.purchase_withholdings (guide_title_id) WHERE guide_title_id IS NOT NULL;

ALTER TABLE finance.offsets
  ADD COLUMN purchase_id UUID
    CONSTRAINT offsets_purchase_fkey REFERENCES finance.purchases (id);
CREATE INDEX offsets_purchase_idx
  ON finance.offsets (purchase_id) WHERE purchase_id IS NOT NULL;
