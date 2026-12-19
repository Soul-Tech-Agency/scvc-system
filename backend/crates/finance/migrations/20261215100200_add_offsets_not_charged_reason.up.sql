-- #140 amendment A6, A11.1, A11.11, A12.1: the "Não cobrar" reasons hold 10 characters after
-- trimming white space (Unicode spaces included) and no control, bidi, line separator or
-- invisible (zero-width, joiner, Hangul filler) character, written as explicit code points so the result never depends on the collation
-- (OffsetReasonRules in enterprise/value_objects/offset_reason.rs holds the same sets). It
-- constrains only the new purposes, which no existing row has.
SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();

ALTER TABLE finance.offsets
  ADD CONSTRAINT offsets_not_charged_reason_check
    CHECK (purpose NOT IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged')
           OR (reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'
               AND (reversal_reason IS NULL OR reversal_reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]')
               AND length(regexp_replace(reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$', '', 'g')) >= 10
               AND (reversal_reason IS NULL
                    OR length(regexp_replace(reversal_reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$', '', 'g')) >= 10)))
    NOT VALID;

DO $$
DECLARE failing bigint;
BEGIN
  SELECT count(*) INTO failing FROM finance.offsets
   WHERE (purpose NOT IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged')
          OR (reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'
              AND (reversal_reason IS NULL OR reversal_reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]')
              AND length(regexp_replace(reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$', '', 'g')) >= 10
              AND (reversal_reason IS NULL
                   OR length(regexp_replace(reversal_reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$', '', 'g')) >= 10)))
         IS NOT TRUE;
  IF failing > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % offsets break offsets_not_charged_reason_check', failing;
  END IF;
END $$;

ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_not_charged_reason_check;

SELECT finance.assert_offsets_checks_known();
