SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements
  DROP CONSTRAINT movements_origin_check,
  ADD CONSTRAINT movements_origin_check CHECK (
    origin IN ('manual', 'ticket', 'purchase', 'input_purchase', 'harvest_closing', 'field_application', 'reversal')
  ),
  DROP CONSTRAINT movements_origin_kind_check,
  ADD CONSTRAINT movements_origin_kind_check CHECK (
    (origin = 'manual' AND kind <> 'reversal')
    OR (origin = 'ticket' AND kind IN ('entry', 'exit'))
    OR (origin = 'purchase' AND kind = 'transfer' AND transfer_purpose = 'purchase')
    OR (origin = 'input_purchase' AND kind = 'entry')
    OR (origin = 'harvest_closing' AND kind = 'adjustment')
    OR (origin = 'field_application' AND kind = 'exit')
    OR (origin = 'reversal' AND kind = 'reversal')
  );
