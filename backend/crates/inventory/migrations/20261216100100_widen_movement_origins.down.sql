SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM inventory.movements
    WHERE origin IN ('grain_debt', 'ticket_residue') OR transfer_purpose = 'debt_waived'
  ) THEN
    RAISE EXCEPTION 'inventory.movements has grain-debt, residue or debt-waived movements';
  END IF;
END $$;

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
  ),
  DROP CONSTRAINT movements_transfer_purpose_check,
  ADD CONSTRAINT movements_transfer_purpose_check CHECK (
    transfer_purpose IN ('purchase', 'sale', 'correction')
  );
