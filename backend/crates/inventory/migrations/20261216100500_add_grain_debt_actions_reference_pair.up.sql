-- ADR 0046 G1 review (DBA D1, D2): the index the reversal's foreign key and lookups use, and the
-- reference board price recorded as a pair. inventory.grain_debt_actions is new and empty when
-- this runs; the DO block still proves no row breaks the CHECK.
SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM inventory.grain_debt_actions
    WHERE (reference_board_price_id IS NULL) <> (reference_price_per_sack IS NULL)
  ) THEN
    RAISE EXCEPTION 'inventory.grain_debt_actions has a reference board price without its pair; the CHECK was not added';
  END IF;
END $$;

ALTER TABLE inventory.grain_debt_actions
  ADD CONSTRAINT grain_debt_actions_reference_pair_check
    CHECK ((reference_board_price_id IS NULL) = (reference_price_per_sack IS NULL));

CREATE INDEX IF NOT EXISTS grain_debt_actions_reversal_movement_idx
  ON inventory.grain_debt_actions (company_id, reversal_movement_id)
  WHERE reversal_movement_id IS NOT NULL;
