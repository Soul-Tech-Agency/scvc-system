-- ADR 0028 D1, Delta 1 §6, Delta 2 §5 (M-B): every existing purchase gets the month its
-- withholdings are in today (its purchased_on), with source purchased_on. This copies the month
-- the code used and changes no meaning, so the version is not bumped. The table lock keeps any
-- writer out between the UPDATE and the checks.
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.purchases IN SHARE ROW EXCLUSIVE MODE;

DO $$
DECLARE
  expected BIGINT;
  filled BIGINT;
  wrong BIGINT;
BEGIN
  SELECT count(*) INTO expected FROM finance.purchases WHERE competence IS NULL;

  UPDATE finance.purchases
  SET competence = date_trunc('month', purchased_on::timestamp)::date,
      competence_source = 'purchased_on'
  WHERE competence IS NULL;
  GET DIAGNOSTICS filled = ROW_COUNT;

  IF filled <> expected THEN
    RAISE EXCEPTION 'filled % purchases, expected %', filled, expected;
  END IF;

  SELECT count(*) INTO wrong FROM finance.purchases
  WHERE competence IS DISTINCT FROM date_trunc('month', purchased_on::timestamp)::date
     OR competence_source IS DISTINCT FROM 'purchased_on';
  IF wrong > 0 THEN
    RAISE EXCEPTION '% purchases have a competence other than their purchased_on month', wrong;
  END IF;

  RAISE NOTICE 'competence filled on % purchases', filled;
END $$;
