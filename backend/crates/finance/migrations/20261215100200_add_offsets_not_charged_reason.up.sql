-- #140 amendment A6, A11.1, A11.11, A12.1: the "Não cobrar" reasons hold 10 characters after
-- trimming white space (Unicode spaces included) and no control character. It constrains only
-- the new purposes, which no existing row has.
SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();

ALTER TABLE finance.offsets
  ADD CONSTRAINT offsets_not_charged_reason_check
    CHECK (purpose NOT IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged')
           OR (reason !~ '[[:cntrl:]]'
               AND (reversal_reason IS NULL OR reversal_reason !~ '[[:cntrl:]]')
               AND length(regexp_replace(reason, '^[[:space:]\xa0\x2000-\x200b\x3000]+|[[:space:]\xa0\x2000-\x200b\x3000]+$', '', 'g')) >= 10
               AND (reversal_reason IS NULL
                    OR length(regexp_replace(reversal_reason, '^[[:space:]\xa0\x2000-\x200b\x3000]+|[[:space:]\xa0\x2000-\x200b\x3000]+$', '', 'g')) >= 10)))
    NOT VALID;

DO $$
DECLARE failing bigint;
BEGIN
  SELECT count(*) INTO failing FROM finance.offsets
   WHERE (purpose NOT IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged')
          OR (reason !~ '[[:cntrl:]]'
              AND (reversal_reason IS NULL OR reversal_reason !~ '[[:cntrl:]]')
              AND length(regexp_replace(reason, '^[[:space:]\xa0\x2000-\x200b\x3000]+|[[:space:]\xa0\x2000-\x200b\x3000]+$', '', 'g')) >= 10
              AND (reversal_reason IS NULL
                   OR length(regexp_replace(reversal_reason, '^[[:space:]\xa0\x2000-\x200b\x3000]+|[[:space:]\xa0\x2000-\x200b\x3000]+$', '', 'g')) >= 10)))
         IS NOT TRUE;
  IF failing > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % offsets break offsets_not_charged_reason_check', failing;
  END IF;
END $$;

ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_not_charged_reason_check;

SELECT finance.assert_offsets_checks_known();
