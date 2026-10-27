SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM inventory.movements WHERE origin = 'field_application') THEN
    RAISE EXCEPTION 'inventory.movements has field application movements';
  END IF;
END
$$;

ALTER TABLE inventory.movements
  DROP CONSTRAINT movements_origin_check,
  ADD CONSTRAINT movements_origin_check CHECK (
    origin IN ('manual', 'ticket', 'purchase', 'input_purchase', 'harvest_closing', 'reversal')
  ),
  DROP CONSTRAINT movements_origin_kind_check,
  ADD CONSTRAINT movements_origin_kind_check CHECK (
    (origin = 'manual' AND kind <> 'reversal')
    OR (origin = 'ticket' AND kind IN ('entry', 'exit'))
    OR (origin = 'purchase' AND kind = 'transfer' AND transfer_purpose = 'purchase')
    OR (origin = 'input_purchase' AND kind = 'entry')
    OR (origin = 'harvest_closing' AND kind = 'adjustment')
    OR (origin = 'reversal' AND kind = 'reversal')
  );
