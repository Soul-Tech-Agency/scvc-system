-- ADR 0046 D2.1, D9 and R2.9 (#127), migration M-I2, slice G1: the origins grain_debt (a
-- transfer) and ticket_residue (an entry), and the transfer purpose debt_waived. Widened by
-- content: each CHECK must be one of its known texts, so the order with other widenings never
-- matters. The new CHECKs are NOT VALID; 20261216100300 validates them.
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  origin_before CONSTANT text :=
    $t$CHECK ((origin = ANY (ARRAY['manual'::text, 'ticket'::text, 'purchase'::text, 'input_purchase'::text, 'harvest_closing'::text, 'field_application'::text, 'reversal'::text])))$t$;
  origin_kind_before CONSTANT text :=
    $t$CHECK ((((origin = 'manual'::text) AND (kind <> 'reversal'::text)) OR ((origin = 'ticket'::text) AND (kind = ANY (ARRAY['entry'::text, 'exit'::text]))) OR ((origin = 'purchase'::text) AND (kind = 'transfer'::text) AND (transfer_purpose = 'purchase'::text)) OR ((origin = 'input_purchase'::text) AND (kind = 'entry'::text)) OR ((origin = 'harvest_closing'::text) AND (kind = 'adjustment'::text)) OR ((origin = 'field_application'::text) AND (kind = 'exit'::text)) OR ((origin = 'reversal'::text) AND (kind = 'reversal'::text))))$t$;
  purpose_before CONSTANT text :=
    $t$CHECK ((transfer_purpose = ANY (ARRAY['purchase'::text, 'sale'::text, 'correction'::text])))$t$;
  live text;
BEGIN
  SELECT pg_get_constraintdef(oid) INTO live FROM pg_constraint
  WHERE conrelid = 'inventory.movements'::regclass AND conname = 'movements_origin_check';
  IF live IS DISTINCT FROM origin_before THEN
    RAISE EXCEPTION 'inventory.movements_origin_check is not in a known shape: %', live;
  END IF;
  SELECT pg_get_constraintdef(oid) INTO live FROM pg_constraint
  WHERE conrelid = 'inventory.movements'::regclass AND conname = 'movements_origin_kind_check';
  IF live IS DISTINCT FROM origin_kind_before THEN
    RAISE EXCEPTION 'inventory.movements_origin_kind_check is not in a known shape: %', live;
  END IF;
  SELECT pg_get_constraintdef(oid) INTO live FROM pg_constraint
  WHERE conrelid = 'inventory.movements'::regclass AND conname = 'movements_transfer_purpose_check';
  IF live IS DISTINCT FROM purpose_before THEN
    RAISE EXCEPTION 'inventory.movements_transfer_purpose_check is not in a known shape: %', live;
  END IF;
END $$;

ALTER TABLE inventory.movements
  DROP CONSTRAINT movements_origin_check,
  ADD CONSTRAINT movements_origin_check CHECK (
    origin IN ('manual', 'ticket', 'purchase', 'input_purchase', 'harvest_closing', 'field_application', 'reversal', 'grain_debt', 'ticket_residue')
  ) NOT VALID,
  DROP CONSTRAINT movements_origin_kind_check,
  ADD CONSTRAINT movements_origin_kind_check CHECK (
    (origin = 'manual' AND kind <> 'reversal')
    OR (origin = 'ticket' AND kind IN ('entry', 'exit'))
    OR (origin = 'purchase' AND kind = 'transfer' AND transfer_purpose = 'purchase')
    OR (origin = 'input_purchase' AND kind = 'entry')
    OR (origin = 'harvest_closing' AND kind = 'adjustment')
    OR (origin = 'field_application' AND kind = 'exit')
    OR (origin = 'reversal' AND kind = 'reversal')
    OR (origin = 'grain_debt' AND kind = 'transfer')
    OR (origin = 'ticket_residue' AND kind = 'entry')
  ) NOT VALID,
  DROP CONSTRAINT movements_transfer_purpose_check,
  ADD CONSTRAINT movements_transfer_purpose_check CHECK (
    transfer_purpose IN ('purchase', 'sale', 'correction', 'debt_waived')
  ) NOT VALID;
