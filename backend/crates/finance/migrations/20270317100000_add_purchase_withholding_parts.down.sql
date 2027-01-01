SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.purchase_withholding_parts IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.purchase_withholding_parts) THEN
    RAISE EXCEPTION 'there are withheld amounts on two guides; this down migration would lose them';
  END IF;
END
$$;
DROP TABLE finance.purchase_withholding_parts;
