SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  current_purposes text[];
  failing bigint;
BEGIN
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO current_purposes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), $re$'([a-z_]+)'::text$re$, 'g')
           WITH ORDINALITY AS m(value, n)
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_purpose_check';
  SELECT count(*) INTO failing FROM finance.offsets
   WHERE (purpose = ANY (current_purposes)) IS NOT TRUE
      OR ((purpose = 'barter' AND contract_id IS NOT NULL AND sale_id IS NOT NULL)
           OR (purpose <> 'barter' AND contract_id IS NULL AND sale_id IS NULL
               AND allocation_id IS NULL AND reason IS NOT NULL AND created_by IS NOT NULL)
           OR (purpose = 'reversal' AND contract_id IS NULL AND reason IS NOT NULL
               AND reason_code IS NOT NULL AND (allocation_id IS NULL OR sale_id IS NOT NULL)
               AND deleted_at IS NULL AND reversed_by IS NULL AND reversal_reason IS NULL)) IS NOT TRUE
      OR (reason_code IS NULL
           OR (purpose = 'reversal'
               AND reason_code IN ('ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed',
                                  'remainder_repriced', 'fixation_released'))) IS NOT TRUE;
  IF failing > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % offsets break the reversal checks', failing;
  END IF;
END $$;

ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_purpose_check;
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_purpose_shape;
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_reason_code_check;

SELECT finance.assert_offsets_checks_known();
