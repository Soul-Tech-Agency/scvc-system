SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.intercompany_settlements IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.intercompany_settlements WHERE kind = 'payment') THEN
    RAISE EXCEPTION 'finance has balances paid on both sides: this migration does not go back';
  END IF;
END $$;

ALTER TABLE finance.intercompany_settlements
  DROP CONSTRAINT intercompany_settlements_kind_check;
ALTER TABLE finance.intercompany_settlements
  ADD CONSTRAINT intercompany_settlements_kind_check CHECK (kind IN ('offset', 'not_charged'));
