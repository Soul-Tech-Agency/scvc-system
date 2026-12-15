SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  other bigint;
  failing bigint;
BEGIN
  SELECT count(*) INTO other FROM finance.offsets
   WHERE purpose <> 'barter' OR contract_id IS NULL OR sale_id IS NULL;
  IF other > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % offsets are not barter with their contract and sale', other;
  END IF;
  SELECT count(*) INTO failing FROM finance.offsets
   WHERE (purpose IN ('barter', 'encontro', 'not_charged', 'creditor_forgave')) IS NOT TRUE
      OR (reason IS NULL OR length(reason) BETWEEN 1 AND 200) IS NOT TRUE
      OR ((purpose = 'barter' AND contract_id IS NOT NULL AND sale_id IS NOT NULL)
          OR (purpose <> 'barter' AND contract_id IS NULL AND sale_id IS NULL
              AND allocation_id IS NULL AND reason IS NOT NULL AND created_by IS NOT NULL)) IS NOT TRUE
      OR (purpose = 'barter' OR deleted_at IS NULL
          OR (reversed_by IS NOT NULL AND reversal_reason IS NOT NULL)) IS NOT TRUE
      OR (reversal_reason IS NULL OR length(reversal_reason) BETWEEN 1 AND 200) IS NOT TRUE;
  IF failing > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % offsets break the new checks', failing;
  END IF;
END $$;

ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_purpose_check;
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_reason_check;
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_purpose_shape;
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_reversal_shape;
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_reversal_reason_check;

SELECT finance.assert_offsets_checks_known();
